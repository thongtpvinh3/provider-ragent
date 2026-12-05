import json
import secrets
import uuid
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import os


BASE = "/api/v1/agent/"
ENROLLMENT_TOKEN = "mock-enrollment-token"
STATE = {"provider_id": None, "access_token": None, "command": None, "status": None, "result": None, "inventory": None}
HEARTBEAT_FAULT = Path(__file__).with_name("heartbeat_fault.json")
REGISTRATION_FAULT = Path(__file__).with_name("registration_fault")


class Handler(BaseHTTPRequestHandler):
    def reply(self, status, data=None, headers=None):
        body = json.dumps(data).encode() if data is not None else b""
        self.send_response(status)
        if data is not None:
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
        for name, value in (headers or {}).items():
            self.send_header(name, str(value))
        self.end_headers()
        if body:
            self.wfile.write(body)

    def error(self, status, code, message):
        self.reply(status, {"code": code, "message": message})

    def authorized(self, token):
        authorization = self.headers.get("Authorization", "")
        expected = "Bearer " + token if token is not None else ""
        valid = token is not None and secrets.compare_digest(authorization.encode(), expected.encode())

        self.log_message("[AUTH] Endpoint: %s", self.path)
        self.log_message("[AUTH] Authorization header present: %s", bool(authorization))
        self.log_message("[AUTH] Bearer scheme: %s", authorization.startswith("Bearer "))
        self.log_message("[AUTH] Received header length: %d", len(authorization))
        self.log_message("[AUTH] Expected header length: %d", len(expected))
        self.log_message("[AUTH] Authentication result: %s", "SUCCESS" if valid else "FAILED")

        return valid

    def read_json(self):
        length = int(self.headers.get("Content-Length", "0"))
        if not 0 < length <= 1048576:
            raise ValueError("Invalid body length")
        data = json.loads(self.rfile.read(length))
        if not isinstance(data, dict):
            raise ValueError("Expected JSON object")
        return data

    def do_POST(self):
        if not self.path.startswith(BASE):
            return self.error(404, "NOT_FOUND", "Unknown endpoint")

        action = self.path[len(BASE):]
        token = ENROLLMENT_TOKEN if action == "register" else STATE["access_token"]
        if not self.authorized(token):
            return self.error(401, "UNAUTHORIZED", "Invalid token")

        try:
            data = self.read_json()
        except (ValueError, UnicodeError):
            return self.error(400, "INVALID_REQUEST", "Invalid JSON body")

        if action == "register":
            if STATE["provider_id"] is not None:
                return self.error(409, "CONFLICT", "Enrollment token already used")
            if data.get("protocol_version") != 1:
                return self.error(422, "UNSUPPORTED_PROTOCOL_VERSION", "Unsupported protocol")
            if not all(key in data for key in ("agent_version", "host", "resources")):
                return self.error(400, "INVALID_REQUEST", "Missing registration fields")

            provider_id = str(uuid.uuid4())
            access_token = secrets.token_urlsafe(32)
            now = datetime.now(timezone.utc)
            vm_id = str(uuid.uuid4())

            command = {
                "command_id": str(uuid.uuid4()),
                "provider_id": provider_id,
                "action": "CREATE_VM",
                "payload": {
                    "vm_id": vm_id,
                    "request": {
                        "name": "test-vm-01",
                        "image": "debian-13-golden",
                        "resources": {
                            "vcpus": 1,
                            "memory_mib": 1024,
                            "disk_gib": 20
                        },
                        "ssh_public_key": os.environ["MOCK_SSH_PUBLIC_KEY"],
                        "network": "nat",
                        "packages": [],
                        "port_forwards": []
                    }
                },
                "created_at": now.isoformat().replace("+00:00", "Z"),
                "expires_at": (now + timedelta(hours=1)).isoformat().replace("+00:00", "Z")
            }

            print(f"[INFO] Created command: {command['command_id']}", flush=True)
            print(f"[INFO] Command action: CREATE_VM", flush=True)
            print(f"[INFO] VM ID: {vm_id}", flush=True)
            print("[INFO] Resources: 1 vCPU, 1024 MiB RAM, 20 GiB Disk", flush=True)

            STATE.update(provider_id=provider_id, access_token=access_token, command=command, status="PENDING")

            if REGISTRATION_FAULT.exists():
                self.log_message("Simulated registration response loss")
                self.close_connection = True
                return

            return self.reply(201, {"provider_id": provider_id, "access_token": access_token})

        if action == "heartbeat":
            if data.get("provider_id") != STATE["provider_id"]:
                return self.error(403, "FORBIDDEN", "Provider mismatch")
            if data.get("worker_state") not in ("IDLE", "BUSY"):
                return self.error(400, "INVALID_REQUEST", "Invalid worker state")
            if self.heartbeat_fault():
                return
            return self.reply(204)

        if action == "inventory":
            if not all(key in data for key in ("observed_at", "host", "resources", "instances", "images")):
                return self.error(400, "INVALID_REQUEST", "Missing inventory fields")
            STATE["inventory"] = data
            return self.reply(204)

        command = STATE["command"]

        if STATE["status"] in ("PENDING", "DISPATCHED") and datetime.now(timezone.utc) >= datetime.fromisoformat(command["expires_at"].replace("Z", "+00:00")):
            STATE["status"] = "EXPIRED"

        if action == "commands/claim":
            if STATE["status"] in ("PENDING", "DISPATCHED"):
                STATE["status"] = "DISPATCHED"
                return self.reply(200, command)
            return self.reply(204)

        parts = action.split("/")

        if len(parts) != 3 or parts[0] != "commands" or parts[1] != command["command_id"]:
            return self.error(404, "NOT_FOUND", "Unknown command")

        if parts[2] == "ack":
            if STATE["status"] not in ("DISPATCHED", "RUNNING"):
                return self.error(409, "CONFLICT", "Cannot acknowledge command")
            if parts[2] == "ack":
                if STATE["status"] not in ("DISPATCHED", "RUNNING"):
                    return self.error(409, "CONFLICT", "Cannot acknowledge command")
                STATE["status"] = "RUNNING"
                print(f"[INFO] Command {command['command_id']} acknowledged", flush=True)
                return self.reply(204)
            STATE["status"] = "RUNNING"
            return self.reply(204)

        if parts[2] == "result":
            status = data.get("status")
            valid = (status == "SUCCEEDED" and isinstance(data.get("result"), (dict, list)) and data.get("error") is None) or (status in ("FAILED", "UNKNOWN") and data.get("result") is None and isinstance(data.get("error"), dict))

            if not valid or type(data.get("duration_ms")) is not int or not 0 <= data["duration_ms"] <= 2**63 - 1:
                return self.error(400, "INVALID_REQUEST", "Invalid command result")

            if STATE["result"] == data:
                return self.reply(204)

            if STATE["status"] != "RUNNING" and not (STATE["status"] == "UNKNOWN" and status in ("SUCCEEDED", "FAILED")):
                return self.error(409, "CONFLICT", "Cannot report command result")

            if action == "commands/claim":
                if STATE["status"] in ("PENDING", "DISPATCHED"):
                    STATE["status"] = "DISPATCHED"
                    print(f"[INFO] Command {command['command_id']} dispatched", flush=True)
                    return self.reply(200, command)
                return self.reply(204)

            STATE.update(status=status, result=data)

            print(f"[INFO] Command {command['command_id']} completed", flush=True)
            print(f"[INFO] Command status: {status}", flush=True)
            print(json.dumps(data, indent=4), flush=True)

            return self.reply(204)
        return self.error(404, "NOT_FOUND", "Unknown endpoint")

    def heartbeat_fault(self):
        if not HEARTBEAT_FAULT.exists():
            return False
        try:
            fault = json.loads(HEARTBEAT_FAULT.read_text(encoding="utf-8-sig"))
            status = fault["status"]
            retry_after = fault.get("retry_after")
            if type(status) is not int or not 400 <= status <= 599:
                raise ValueError("Invalid fault status")
            if retry_after is not None and (type(retry_after) is not int or retry_after < 0):
                raise ValueError("Invalid retry delay")
            headers = {"Retry-After": retry_after} if retry_after is not None else None
            self.reply(status, {"code": "MOCK_FAULT", "message": "Simulated heartbeat failure"}, headers)
        except (OSError, ValueError, KeyError, TypeError):
            self.reply(503, {"code": "INVALID_FAULT_CONFIG", "message": "Invalid mock fault configuration"})
        return True


if __name__ == "__main__":
    print("Mock Cloud Cockpit: http://127.0.0.1:18080", flush=True)
    HTTPServer(("127.0.0.1", 18080), Handler).serve_forever()