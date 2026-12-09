import copy
import json
import os
import secrets
import sys
import uuid
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import re

AGENT = '/api/v1/agent/'
MOCK = '/api/v1/mock/'

GUEST_CALLBACK_URL = os.getenv('MOCK_GUEST_CALLBACK_URL', 'http://10.0.2.2:18080').rstrip('/')
ENROLLMENT_TOKEN = os.getenv('MOCK_ENROLLMENT_TOKEN', 'mock-enrollment-token')
ADMIN_TOKEN = os.getenv('MOCK_ADMIN_TOKEN', 'mock-admin-token')
CONTRACT_TEST = '--contract-test' in sys.argv

STATE_FILE = Path(os.getenv('MOCK_STATE_FILE', str(Path(__file__).with_name('mock_state.json'))))
HEARTBEAT_FAULT = Path(__file__).with_name('heartbeat_fault.json')
REGISTRATION_FAULT = Path(__file__).with_name('registration_fault')

EMPTY_ACTIONS = {'GET_HOST_INFO', 'GET_RESOURCE_INFO', 'LIST_VMS'}
VM_ACTIONS = {'GET_VM', 'START_VM', 'STOP_VM', 'DELETE_VM'}
ACTIONS = EMPTY_ACTIONS | VM_ACTIONS | {'CREATE_VM'}

STATE = {
    'provider': None,
    'access_token': None,
    'heartbeat': None,
    'inventory': None,
    'commands': [],
    'remote_access': {}
}


def now():
    return datetime.now(timezone.utc)


def timestamp(value=None):
    return (value or now()).isoformat().replace('+00:00', 'Z')


def log(message):
    print(f'[INFO] [Mock] {message}', flush=True)


class StateWriteError(Exception):
    pass


def save_state():
    if not CONTRACT_TEST:
        temporary = STATE_FILE.with_name(STATE_FILE.name + '.tmp')
        try:
            temporary.write_text(json.dumps(STATE, indent=2), encoding='utf-8')
            temporary.replace(STATE_FILE)
        except OSError as error:
            raise StateWriteError(str(error)) from error


def load_state():
    if not CONTRACT_TEST and STATE_FILE.exists():
        STATE.update(json.loads(STATE_FILE.read_text(encoding='utf-8')))
        log('Saved state loaded')


def valid_id(value):
    if not isinstance(value, str):
        raise ValueError('Invalid UUID')

    parsed = uuid.UUID(value)

    if parsed.int == 0:
        raise ValueError('Invalid UUID')

    return str(parsed)


def validate_payload(action, payload):
    if not isinstance(payload, dict):
        raise ValueError('Payload must be an object')

    if action in EMPTY_ACTIONS:
        if payload:
            raise ValueError('Payload must be empty')

    elif action in VM_ACTIONS:
        if set(payload) != {'vm_id'}:
            raise ValueError('Expected vm_id')

        payload['vm_id'] = valid_id(payload['vm_id'])

    elif action == 'CREATE_VM':
        if set(payload) - {'vm_id', 'request'} or not isinstance(payload.get('request'), dict):
            raise ValueError('Expected CREATE_VM request')

        payload['vm_id'] = valid_id(payload['vm_id']) if 'vm_id' in payload else str(uuid.uuid4())
        request = payload['request']

        for key in ('name', 'image', 'ssh_public_key'):
            if not isinstance(request.get(key), str) or not request[key].strip():
                raise ValueError(f'Missing or invalid {key}')

        resources = request.get('resources')

        if not isinstance(resources, dict):
            raise ValueError('Missing resources')

        for key, limit in (('vcpus', 2**32 - 1), ('memory_mib', 2**64 - 1), ('disk_gib', 2**64 - 1)):
            if type(resources.get(key)) is not int or not 0 < resources[key] <= limit:
                raise ValueError(f'Invalid resource: {key}')

        if request.get('network', 'nat') != 'nat':
            raise ValueError('Only NAT is supported')

        for key in ('packages', 'port_forwards'):
            if not isinstance(request.get(key, []), list):
                raise ValueError(f'Invalid {key}')


def enqueue(data):
    action = data.get('action')

    if not isinstance(action, str) or action not in ACTIONS:
        raise ValueError('Unsupported command action')

    payload = data.get('payload', {})
    validate_payload(action, payload)

    ttl = data.get('ttl_seconds', 3600)

    if type(ttl) is not int or not 0 < ttl <= 86400:
        raise ValueError('Invalid ttl_seconds')

    if action == 'CREATE_VM':
        vm_id = payload['vm_id']

        if any(item['command']['action'] == 'CREATE_VM' and item['command']['payload']['vm_id'] == vm_id for item in STATE['commands']):
            raise ValueError('VM ID already used')

        request = payload['request']
        tailcat = request.get('guest_tailcat')

        if tailcat is not None:
            if not isinstance(tailcat, dict):
                raise ValueError('Invalid guest_tailcat')

            key = tailcat.get('client_public_key')

            if not isinstance(key, str) or not re.fullmatch(r'nodekey:[0-9a-fA-F]{64}', key):
                raise ValueError('Invalid Tailcat public key')

            request['guest_tailcat'] = {
                'client_public_key': key,
                'registration_url': f'{GUEST_CALLBACK_URL}/api/v1/vms/{vm_id}/remote-access',
                'registration_token': secrets.token_urlsafe(32)
            }

            log(f'[Tailcat] Prepared registration configuration for VM {vm_id}')
    created = now()

    command = {
        'command_id': str(uuid.uuid4()),
        'provider_id': STATE['provider']['provider_id'],
        'action': action,
        'payload': payload,
        'created_at': timestamp(created),
        'expires_at': timestamp(created + timedelta(seconds=ttl))
    }

    record = {'command': command, 'status': 'PENDING', 'result': None}
    STATE['commands'].append(record)

    return record


def find_command(command_id):
    return next((record for record in STATE['commands'] if record['command']['command_id'] == command_id), None)


def expire_pending():
    changed = False

    for record in STATE['commands']:
        if record['status'] == 'PENDING' and now() >= datetime.fromisoformat(record['command']['expires_at'].replace('Z', '+00:00')):
            record['status'] = 'EXPIRED'
            changed = True

    return changed


class Handler(BaseHTTPRequestHandler):
    def reply(self, status, data=None, headers=None):
        body = json.dumps(data).encode() if data is not None else b''
        self.send_response(status)

        if data is not None:
            self.send_header('Content-Type', 'application/json')

        if status != 204:
            self.send_header('Content-Length', str(len(body)))

        for name, value in (headers or {}).items():
            self.send_header(name, str(value))

        self.end_headers()

        if body:
            self.wfile.write(body)

    def error(self, status, code, message):
        self.reply(status, {'code': code, 'message': message})

    def authorized(self, token):
        return token is not None and secrets.compare_digest(self.headers.get('Authorization', '').encode(), ('Bearer ' + token).encode())

    def read_json(self):
        length = int(self.headers.get('Content-Length', '0'))

        if not 0 < length <= 1048576:
            raise ValueError('Invalid body length')

        data = json.loads(self.rfile.read(length))

        if not isinstance(data, dict):
            raise ValueError('Expected JSON object')

        return data

    def log_request(self, code='-', size='-'):
        if str(code) == '204' and self.path in (AGENT + 'heartbeat', AGENT + 'commands/claim'):
            return

        super().log_request(code, size)

    def do_GET(self):
        if self.path == MOCK + 'health':
            return self.reply(200, {'status': 'UP'})

        if not self.path.startswith(MOCK):
            return self.error(404, 'NOT_FOUND', 'Unknown endpoint')

        if not self.authorized(ADMIN_TOKEN):
            return self.error(401, 'UNAUTHORIZED', 'Invalid admin token')

        action = self.path[len(MOCK):]

        if action in ('provider', 'heartbeat', 'inventory', 'remote_access'):
            return self.reply(200, {action: STATE[action]})

        if action == 'commands':
            return self.reply(200, STATE['commands'])

        if action.startswith('commands/'):
            record = find_command(action.split('/', 1)[1])

            if record is not None:
                return self.reply(200, record)

        return self.error(404, 'NOT_FOUND', 'Unknown endpoint or command')

    def do_POST(self):
        if self.path == MOCK + 'commands':
            token = ADMIN_TOKEN
        elif self.path.startswith(AGENT):
            token = ENROLLMENT_TOKEN if self.path == AGENT + 'register' else STATE['access_token']
        else:
            return self.error(404, 'NOT_FOUND', 'Unknown endpoint')

        if not self.authorized(token):
            return self.error(401, 'UNAUTHORIZED', 'Invalid token')

        before = copy.deepcopy(STATE)

        try:
            data = self.read_json()

            if self.path == MOCK + 'commands':
                if STATE['provider'] is None:
                    return self.error(409, 'CONFLICT', 'Provider is not registered')

                record = enqueue(data)
                save_state()

                log(f"Queued {record['command']['action']}: {record['command']['command_id']}")

                return self.reply(201, record)

            return self.agent_post(self.path[len(AGENT):], data)

        except (ValueError, UnicodeError) as error:
            return self.error(400, 'INVALID_REQUEST', str(error))

        except StateWriteError as error:
            STATE.clear()
            STATE.update(before)

            log(f'State write failed: {error}')

            return self.error(503, 'STATE_WRITE_FAILED', 'Cannot save mock state')

    def agent_post(self, action, data):
        if action == 'register':
            if STATE['provider'] is not None:
                return self.error(409, 'CONFLICT', 'Enrollment token already used')

            if data.get('protocol_version') != 1:
                return self.error(422, 'UNSUPPORTED_PROTOCOL_VERSION', 'Unsupported protocol')

            if not all(key in data for key in ('agent_version', 'host', 'resources')):
                return self.error(400, 'INVALID_REQUEST', 'Missing registration fields')

            provider_id = str(uuid.uuid4())
            access_token = secrets.token_urlsafe(32)

            STATE.update(
                provider={'provider_id': provider_id, 'registered_at': timestamp(), 'registration': data},
                access_token=access_token
            )

            if CONTRACT_TEST:
                enqueue({'action': 'GET_HOST_INFO'})

            save_state()

            log(f'Provider registered: {provider_id}')

            if REGISTRATION_FAULT.exists():
                log('Simulated registration response loss')
                self.close_connection = True
                return

            return self.reply(201, {'provider_id': provider_id, 'access_token': access_token})

        if action == 'heartbeat':
            if data.get('provider_id') != STATE['provider']['provider_id']:
                return self.error(403, 'FORBIDDEN', 'Provider mismatch')

            if data.get('worker_state') not in ('IDLE', 'BUSY'):
                return self.error(400, 'INVALID_REQUEST', 'Invalid worker state')

            if self.heartbeat_fault():
                return

            previous = STATE['heartbeat']
            STATE['heartbeat'] = {'received_at': timestamp(), 'data': data}

            save_state()

            if previous is None or any(previous['data'].get(key) != data.get(key) for key in ('worker_state', 'current_command_id', 'hypervisor_up')):
                log(f"Heartbeat: {data['worker_state']}, hypervisor_up={data.get('hypervisor_up')}")

            return self.reply(204)

        if action == 'inventory':
            if not all(key in data for key in ('observed_at', 'host', 'resources', 'instances', 'images')):
                return self.error(400, 'INVALID_REQUEST', 'Missing inventory fields')

            STATE['inventory'] = data
            save_state()

            log('Inventory updated')

            return self.reply(204)

        if action == 'commands/claim':
            changed = expire_pending()

            if any(record['status'] in ('RUNNING', 'UNKNOWN') for record in STATE['commands']):
                if changed:
                    save_state()

                return self.reply(204)

            record = next((item for item in STATE['commands'] if item['status'] == 'DISPATCHED'), None)

            if record is None:
                record = next((item for item in STATE['commands'] if item['status'] == 'PENDING'), None)

                if record is None:
                    if changed:
                        save_state()

                    return self.reply(204)

                record['status'] = 'DISPATCHED'
                changed = True

                log(f"Dispatching {record['command']['action']}: {record['command']['command_id']}")

            if changed:
                save_state()

            return self.reply(200, record['command'])

        parts = action.split('/')

        if len(parts) != 3 or parts[0] != 'commands':
            return self.error(404, 'NOT_FOUND', 'Unknown endpoint')

        record = find_command(parts[1])

        if record is None:
            return self.error(404, 'NOT_FOUND', 'Unknown command')

        if parts[2] == 'ack':
            if record['status'] not in ('DISPATCHED', 'RUNNING'):
                return self.error(409, 'CONFLICT', 'Cannot acknowledge command')

            if record['status'] == 'DISPATCHED':
                record['status'] = 'RUNNING'
                save_state()

                log(f'Command acknowledged: {parts[1]}')

            return self.reply(204)

        if parts[2] == 'result':
            status = data.get('status')

            valid = (status == 'SUCCEEDED' and isinstance(data.get('result'), (dict, list)) and data.get('error') is None) or (status in ('FAILED', 'UNKNOWN') and data.get('result') is None and isinstance(data.get('error'), dict))

            if not valid or type(data.get('duration_ms')) is not int or not 0 <= data['duration_ms'] <= 2**63 - 1:
                return self.error(400, 'INVALID_REQUEST', 'Invalid command result')

            if record['result'] == data:
                return self.reply(204)

            if record['status'] != 'RUNNING' and not (record['status'] == 'UNKNOWN' and status in ('SUCCEEDED', 'FAILED')):
                return self.error(409, 'CONFLICT', 'Cannot report command result')

            record.update(status=status, result=data)

            deleted = status == 'SUCCEEDED' and record['command']['action'] == 'DELETE_VM'

            if deleted:
                vm_id = record['command']['payload']['vm_id']
                STATE['remote_access'].pop(vm_id, None)

            save_state()

            if deleted:
                log(f'[Tailcat] Registration revoked for VM {vm_id}')

            log(f'Command completed: {parts[1]} -> {status}')

            return self.reply(204)

        return self.error(404, 'NOT_FOUND', 'Unknown endpoint')

    def heartbeat_fault(self):
        if not HEARTBEAT_FAULT.exists():
            return False

        try:
            fault = json.loads(HEARTBEAT_FAULT.read_text(encoding='utf-8-sig'))
            status = fault['status']
            retry_after = fault.get('retry_after')

            if type(status) is not int or not 400 <= status <= 599:
                raise ValueError('Invalid fault status')

            if retry_after is not None and (type(retry_after) is not int or retry_after < 0):
                raise ValueError('Invalid retry delay')

            headers = {'Retry-After': retry_after} if retry_after is not None else None

            self.reply(status, {'code': 'MOCK_FAULT', 'message': 'Simulated heartbeat failure'}, headers)

        except (OSError, ValueError, KeyError, TypeError):
            self.error(503, 'INVALID_FAULT_CONFIG', 'Invalid mock fault configuration')

        return True

    def do_PUT(self):
        parts = self.path.strip('/').split('/')

        if len(parts) != 5 or parts[:3] != ['api', 'v1', 'vms'] or parts[4] != 'remote-access':
            return self.error(404, 'NOT_FOUND', 'Unknown endpoint')

        vm_id = parts[3]

        record = next((item for item in reversed(STATE['commands']) if item['status'] == 'SUCCEEDED' and item['command']['action'] in ('CREATE_VM', 'DELETE_VM') and item['command']['payload'].get('vm_id') == vm_id), None)

        if record is None or record['command']['action'] == 'DELETE_VM':
            return self.error(404, 'NOT_FOUND', 'VM not found')

        tailcat = record['command']['payload']['request'].get('guest_tailcat') or {}

        if not self.authorized(tailcat.get('registration_token')):
            log(f'[Tailcat] Registration rejected for VM {vm_id}')
            return self.error(401, 'UNAUTHORIZED', 'Invalid VM token')

        try:
            data = self.read_json()
            address = data.get('address')

            if not isinstance(address, str) or not re.fullmatch(r'tc[A-Za-z0-9_=-]{1,4094}', address):
                raise ValueError('Invalid Tailcat address')

            if data.get('protocol') != 'ssh' or data.get('transport') != 'tailcat' or data.get('port') != 22:
                raise ValueError('Invalid remote access data')

        except (ValueError, UnicodeError):
            return self.error(400, 'INVALID_REQUEST', 'Invalid remote access data')

        access = {
            'transport': 'tailcat',
            'protocol': 'ssh',
            'address': address,
            'port': 22
        }

        if STATE['remote_access'].get(vm_id) == access:
            return self.reply(204)

        before = copy.deepcopy(STATE)
        STATE['remote_access'][vm_id] = access

        try:
            save_state()
        except StateWriteError:
            STATE.clear()
            STATE.update(before)
            log(f'[Tailcat] Cannot save address for VM {vm_id}')
            return self.error(503, 'STATE_WRITE_FAILED', 'Cannot save remote access')

        log(f'[Tailcat] Address registered for VM {vm_id}')

        return self.reply(204)


if __name__ == '__main__':
    if '--reset' in sys.argv:
        STATE_FILE.unlink(missing_ok=True)
        HEARTBEAT_FAULT.unlink(missing_ok=True)
        REGISTRATION_FAULT.unlink(missing_ok=True)
        log('Mock state and fault configurations reset')

    load_state()

    log('Listening at http://127.0.0.1:18080')

    HTTPServer(('127.0.0.1', 18080), Handler).serve_forever()