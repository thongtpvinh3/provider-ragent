use super::{client, identity, model::Identity, provider_id};
use uuid::Uuid;

#[test]
fn test_provider_identity() {
    let temp = tempfile::tempdir().unwrap();
    let id = Uuid::new_v4();
    let path = identity::prepare(temp.path()).unwrap();

    let value = Identity {
        provider_id: id,
        access_token: "a".repeat(32),
        control_plane_url: "https://cockpit.example.com".into(),
    };

    identity::save(&path, &value).unwrap();

    assert_eq!(provider_id(temp.path()).unwrap(), id);
    assert!(temp.path().join("registration/identity.json").is_file());
}

#[test]
fn test_unregistered_provider() {
    let temp = tempfile::tempdir().unwrap();
    assert!(provider_id(temp.path()).is_err());
}

#[test]
fn test_registration_endpoint() {
    let url = client::endpoint("https://cockpit.example.com", "register").unwrap();
    assert_eq!(url.as_str(), "https://cockpit.example.com/api/v1/agent/register");
}

#[test]
fn test_heartbeat_endpoint() {
    let url = client::endpoint("https://cockpit.example.com", "heartbeat").unwrap();
    assert_eq!(url.as_str(), "https://cockpit.example.com/api/v1/agent/heartbeat");
}

#[test]
fn test_unregistered_provider_optional_identity() {
    let temp = tempfile::tempdir().unwrap();

    assert!(super::provider_id_if_registered(temp.path()).unwrap().is_none());
}

#[test]
fn test_registered_provider_optional_identity() {
    let temp = tempfile::tempdir().unwrap();
    let id = Uuid::new_v4();
    let path = identity::prepare(temp.path()).unwrap();

    identity::save(&path, &Identity {
        provider_id: id,
        access_token: "a".repeat(32),
        control_plane_url: "https://cockpit.example.com".into(),
    }).unwrap();

    assert_eq!(super::provider_id_if_registered(temp.path()).unwrap(), Some(id));
}

#[test]
fn test_invalid_provider_identity() {
    let temp = tempfile::tempdir().unwrap();
    let path = identity::prepare(temp.path()).unwrap();

    std::fs::write(path, "invalid json").unwrap();

    assert!(super::provider_id_if_registered(temp.path()).is_err());
}

#[test]
fn test_heartbeat_contract() {
    let id = Uuid::new_v4();
    let request = super::model::HeartbeatRequest::idle(id);
    let data = serde_json::to_value(request).unwrap();

    assert_eq!(data["provider_id"], id.to_string());
    assert_eq!(data["agent_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(data["worker_state"], "IDLE");
    assert!(data["current_command_id"].is_null());
    assert!(data["hypervisor_up"].is_null());
}

#[test]
fn test_command_action_contract() {
    use super::model::CommandAction;

    let actions = [
        (CommandAction::GetHostInfo, "GET_HOST_INFO"),
        (CommandAction::GetResourceInfo, "GET_RESOURCE_INFO"),
        (CommandAction::CreateVm, "CREATE_VM"),
        (CommandAction::StartVm, "START_VM"),
        (CommandAction::StopVm, "STOP_VM"),
        (CommandAction::DeleteVm, "DELETE_VM"),
        (CommandAction::GetVm, "GET_VM"),
        (CommandAction::ListVms, "LIST_VMS"),
    ];

    for (action, expected) in actions {
        assert_eq!(serde_json::to_value(action).unwrap(), expected);
    }
}

#[test]
fn test_command_contract() {
    use super::model::{RemoteCommand, CommandAction, VmPayload};

    let command_id = Uuid::new_v4();
    let provider_id = Uuid::new_v4();
    let vm_id = Uuid::new_v4();

    let data = serde_json::json!({
        "command_id": command_id,
        "provider_id": provider_id,
        "action": "START_VM",
        "payload": {"vm_id": vm_id},
        "created_at": "2026-12-04T08:00:00Z",
        "expires_at": "2026-12-04T08:05:00Z"
    });

    let command: RemoteCommand = serde_json::from_value(data).unwrap();
    let payload: VmPayload = serde_json::from_value(command.payload.clone()).unwrap();

    assert_eq!(command.command_id, command_id);
    assert_eq!(command.provider_id, provider_id);
    assert_eq!(command.action().unwrap(), CommandAction::StartVm);
    assert_eq!(payload.vm_id, vm_id);
}

#[test]
fn test_unknown_command() {
    use super::model::RemoteCommand;

    let command: RemoteCommand = serde_json::from_value(serde_json::json!({
        "command_id": Uuid::new_v4(),
        "provider_id": Uuid::new_v4(),
        "action": "UNSUPPORTED_ACTION",
        "payload": {},
        "created_at": "2026-12-04T08:00:00Z",
        "expires_at": "2026-12-04T08:05:00Z"
    })).unwrap();

    assert_eq!(command.action, "UNSUPPORTED_ACTION");
    assert!(command.action().is_err());
}

#[test]
fn test_success_result() {
    use super::model::{CommandResult, VmStateResult};
    use crate::hypervisor::VmState;

    let id = Uuid::new_v4();
    let result = CommandResult::succeeded(VmStateResult { vm_id: id, state: VmState::Running }, 1200).unwrap();

    assert!(result.validate().is_ok());

    let data = serde_json::to_value(result).unwrap();

    assert_eq!(data["status"], "SUCCEEDED");
    assert_eq!(data["result"]["vm_id"], id.to_string());
    assert_eq!(data["result"]["state"], "running");
    assert!(data["error"].is_null());
    assert_eq!(data["duration_ms"], 1200);
}

#[test]
fn test_failed_result() {
    use super::model::{CommandResult, ErrorCode};

    let result = CommandResult::failed(ErrorCode::InsufficientResources, "Not enough memory".into(), 100);

    assert!(result.validate().is_ok());

    let data = serde_json::to_value(result).unwrap();

    assert_eq!(data["status"], "FAILED");
    assert_eq!(data["error"]["code"], "INSUFFICIENT_RESOURCES");
    assert!(data["result"].is_null());
}

#[test]
fn test_unknown_result() {
    use super::model::{CommandResult, ErrorCode};

    let result = CommandResult::unknown(ErrorCode::CommandTimeout, "Operation interrupted".into(), 30000);

    assert!(result.validate().is_ok());
    assert_eq!(serde_json::to_value(result).unwrap()["status"], "UNKNOWN");
}

#[test]
fn test_invalid_result() {
    use super::model::{CommandResult, CommandStatus};

    let result = CommandResult {
        status: CommandStatus::Running,
        result: None,
        error: None,
        duration_ms: 100,
    };

    assert!(result.validate().is_err());
}

#[test]
fn test_command_endpoint() {
    let id = Uuid::new_v4();
    let action = format!("commands/{id}/ack");
    let url = client::endpoint("https://cockpit.example.com", &action).unwrap();

    assert_eq!(url.as_str(), format!("https://cockpit.example.com/api/v1/agent/commands/{id}/ack"));
}

#[test]
fn test_claim_endpoint() {
    let url = client::endpoint("https://cockpit.example.com", "commands/claim").unwrap();

    assert_eq!(url.as_str(), "https://cockpit.example.com/api/v1/agent/commands/claim");
}

#[test]
fn test_local_http_endpoint() {
    let url = client::endpoint("http://127.0.0.1:18080", "register").unwrap();

    assert_eq!(url.as_str(), "http://127.0.0.1:18080/api/v1/agent/register");
}

#[test]
fn test_insecure_endpoint() {
    assert!(client::endpoint("http://cockpit.example.com", "register").is_err());
    assert!(client::endpoint("https://user:password@cockpit.example.com", "register").is_err());
    assert!(client::endpoint("https://cockpit.example.com?token=secret", "register").is_err());
}

#[test]
fn test_invalid_authentication_token() {
    assert!(client::validate_token("").is_err());
    assert!(client::validate_token("invalid\n token").is_err());
    assert!(client::validate_access_token("short-token").is_err());
    assert!(client::validate_access_token(&"a".repeat(32)).is_ok());
}

#[test]
fn test_response_size_limit() {
    let data = br#"{"value":123}"#;

    assert!(client::read_json::<serde_json::Value>(&data[..], 100).is_ok());
    assert!(client::read_json::<serde_json::Value>(&data[..], 5).is_err());
}

#[test]
fn test_retryable_error() {
    use super::error::{self, HttpError, TransportError};
    use reqwest::StatusCode;

    assert!(error::is_retryable(&TransportError.into()));

    for status in [StatusCode::REQUEST_TIMEOUT, StatusCode::TOO_MANY_REQUESTS, StatusCode::SERVICE_UNAVAILABLE] {
        assert!(error::is_retryable(&HttpError { status, response: None, retry_after: None }.into()));
    }

    for status in [StatusCode::BAD_REQUEST, StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN, StatusCode::CONFLICT] {
        assert!(!error::is_retryable(&HttpError { status, response: None, retry_after: None }.into()));
    }
}

#[test]
#[ignore]
fn test_mock_contract() {
    use super::client::{RemoteClient, REGISTER_TIMEOUT, REQUEST_TIMEOUT};
    use super::model::*;
    use super::error::HttpError;
    use crate::host::HostInfo;
    use crate::resource::{HostCapacity, Resources, ResourceStatus};
    use reqwest::StatusCode;

    let server = "http://127.0.0.1:18080";

    let host = HostInfo {
        hostname: "test-provider".into(),
        os: "Test OS".into(),
        kernel_version: "test".into(),
        architecture: "x86_64".into(),
        uptime_seconds: 3600,
        hypervisor: "kvm".into(),
        cpu_model: Some("Test CPU".into()),
        cpu_cores: 8,
        physical_cpu_cores: Some(4),
        memory_total_mib: 16384,
        memory_used_mib: 4096,
        memory_available_mib: 12288,
        disk_total_bytes: 536870912000,
        disk_available_bytes: 429496729600,
    };

    let allocatable = Resources { vcpus: 6, memory_mib: 12288, disk_gib: 180 };

    let resources = ResourceStatus {
        capacity: HostCapacity { logical_cpus: 8, memory_mib: 16384, disk_gib: 200 },
        allocatable,
        allocated: Resources::default(),
        available: allocatable,
        overallocated: Resources::default(),
    };

    let request = RegistrationRequest {
        agent_version: env!("CARGO_PKG_VERSION").into(),
        protocol_version: PROTOCOL_VERSION,
        host,
        resources,
    };

    let registration = RemoteClient::new(server, "mock-enrollment-token", REGISTER_TIMEOUT).unwrap();
    let identity = registration.register(&request).unwrap();

    assert!(!identity.provider_id.is_nil());

    let client = RemoteClient::new(server, &identity.access_token, REQUEST_TIMEOUT).unwrap();

    client.heartbeat(&HeartbeatRequest::idle(identity.provider_id)).unwrap();

    let command = client.claim(identity.provider_id).unwrap().unwrap();
    let duplicate = client.claim(identity.provider_id).unwrap().unwrap();

    assert_eq!(command.command_id, duplicate.command_id);
    assert_eq!(command.payload, duplicate.payload);
    assert_eq!(command.action().unwrap(), CommandAction::GetHostInfo);

    client.ack(command.command_id).unwrap();
    client.ack(command.command_id).unwrap();

    assert!(client.claim(identity.provider_id).unwrap().is_none());

    let result = CommandResult::succeeded(&request.host, 10).unwrap();

    client.result(command.command_id, &result).unwrap();
    client.result(command.command_id, &result).unwrap();

    let conflicting = CommandResult::failed(ErrorCode::InternalError, "Conflicting result".into(), 10);
    let error = client.result(command.command_id, &conflicting).unwrap_err();

    assert_eq!(error.downcast_ref::<HttpError>().unwrap().status, StatusCode::CONFLICT);

    let snapshot = InventorySnapshot {
        observed_at: command.created_at,
        host: request.host,
        resources: request.resources,
        instances: Vec::new(),
        images: Vec::new(),
    };

    client.inventory(&snapshot).unwrap();

    assert!(client.claim(identity.provider_id).unwrap().is_none());

    let invalid = RemoteClient::new(server, "invalid-token", REQUEST_TIMEOUT).unwrap();
    let error = invalid.heartbeat(&HeartbeatRequest::idle(identity.provider_id)).unwrap_err();

    assert_eq!(error.downcast_ref::<HttpError>().unwrap().status, StatusCode::UNAUTHORIZED);
}

#[test]
fn test_exponential_backoff() {
    use super::connection::retry_delay;
    use std::time::Duration;

    for (index, seconds) in [5, 10, 20, 40, 60, 60, 60].into_iter().enumerate() {
        assert_eq!(retry_delay(index as u32 + 1, None, 0), Duration::from_secs(seconds));
    }

    assert_eq!(retry_delay(u32::MAX, None, 0), Duration::from_secs(60));
}

#[test]
fn test_backoff_jitter() {
    use super::connection::retry_delay;
    use std::time::Duration;

    assert_eq!(retry_delay(1, None, 0), Duration::from_secs(5));
    assert_eq!(retry_delay(1, None, 255), Duration::from_secs(6));
    assert_eq!(retry_delay(4, None, 255), Duration::from_secs(48));
    assert_eq!(retry_delay(5, None, 255), Duration::from_secs(60));
}

#[test]
fn test_retry_after_delay() {
    use super::connection::retry_delay;
    use std::time::Duration;

    assert_eq!(retry_delay(1, Some(30), 0), Duration::from_secs(30));
    assert_eq!(retry_delay(2, Some(3), 0), Duration::from_secs(10));
    assert_eq!(retry_delay(5, Some(120), 0), Duration::from_secs(120));
}

#[test]
fn test_connection_state() {
    use super::connection::{Connection, ConnectionState};
    use std::time::Duration;

    let mut connection = Connection::new();

    assert_eq!(connection.state(), ConnectionState::Connecting);

    connection.connected();

    assert_eq!(connection.state(), ConnectionState::Online);
    assert_eq!(connection.failures(), 0);

    assert_eq!(connection.disconnected(None, 0), Duration::from_secs(5));
    assert_eq!(connection.state(), ConnectionState::Reconnecting);
    assert_eq!(connection.failures(), 1);

    assert_eq!(connection.disconnected(None, 0), Duration::from_secs(10));
    assert_eq!(connection.failures(), 2);

    connection.connected();

    assert_eq!(connection.state(), ConnectionState::Online);
    assert_eq!(connection.failures(), 0);

    assert_eq!(connection.disconnected(None, 0), Duration::from_secs(5));
}

#[test]
fn test_authentication_error() {
    use super::error::{self, HttpError};
    use reqwest::StatusCode;

    for status in [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN] {
        let error = HttpError { status, response: None, retry_after: None }.into();

        assert!(error::is_authentication_error(&error));
        assert!(!error::is_retryable(&error));
    }
}

#[test]
fn test_retry_after_error() {
    use super::error::{self, HttpError};
    use reqwest::StatusCode;

    let error = HttpError {
        status: StatusCode::TOO_MANY_REQUESTS,
        response: None,
        retry_after: Some(30),
    }.into();

    assert!(error::is_retryable(&error));
    assert_eq!(error::retry_after(&error), Some(30));
}

#[test]
fn test_pending_registration() {
    let temp = tempfile::tempdir().unwrap();

    identity::prepare(temp.path()).unwrap();
    identity::begin(temp.path()).unwrap();

    assert!(identity::pending(temp.path()).unwrap());
    assert!(identity::prepare(temp.path()).is_err());
    assert!(identity::begin(temp.path()).is_err());
    assert!(super::provider_id_if_registered(temp.path()).is_err());

    let status = super::registration_status(temp.path()).unwrap();
    assert_eq!(status["status"], "RECONCILIATION_REQUIRED");

    identity::clear_pending(temp.path()).unwrap();

    assert!(!identity::pending(temp.path()).unwrap());
    assert!(identity::prepare(temp.path()).is_ok());
}

#[test]
fn test_registered_identity_with_pending_marker() {
    let temp = tempfile::tempdir().unwrap();
    let path = identity::prepare(temp.path()).unwrap();
    let id = Uuid::new_v4();

    identity::begin(temp.path()).unwrap();

    identity::save(&path, &Identity {
        provider_id: id,
        access_token: "a".repeat(32),
        control_plane_url: "https://cockpit.example.com".into(),
    }).unwrap();

    assert_eq!(provider_id(temp.path()).unwrap(), id);
    assert!(identity::prepare(temp.path()).is_err());

    let status = super::registration_status(temp.path()).unwrap();

    assert_eq!(status["status"], "REGISTERED");
    assert_eq!(status["provider_id"], id.to_string());
    assert_eq!(status["registration_pending"], true);
    assert!(status.get("access_token").is_none());

    identity::clear_pending(temp.path()).unwrap();
    assert!(!identity::pending(temp.path()).unwrap());
}

#[test]
fn test_invalid_identity_url() {
    let temp = tempfile::tempdir().unwrap();
    let path = identity::prepare(temp.path()).unwrap();

    let value = Identity {
        provider_id: Uuid::new_v4(),
        access_token: "a".repeat(32),
        control_plane_url: "http://cockpit.example.com".into(),
    };

    assert!(identity::save(&path, &value).is_err());

    std::fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();

    assert!(provider_id(temp.path()).is_err());
}

#[test]
fn test_duplicate_identity_save() {
    let temp = tempfile::tempdir().unwrap();
    let path = identity::prepare(temp.path()).unwrap();

    let value = Identity {
        provider_id: Uuid::new_v4(),
        access_token: "a".repeat(32),
        control_plane_url: "https://cockpit.example.com".into(),
    };

    identity::save(&path, &value).unwrap();

    assert!(identity::save(&path, &value).is_err());
    assert!(identity::prepare(temp.path()).is_err());
    assert_eq!(provider_id(temp.path()).unwrap(), value.provider_id);
}

fn journal_command(provider_id: Uuid) -> super::model::RemoteCommand {
    super::model::RemoteCommand {
        command_id: Uuid::new_v4(),
        provider_id,
        action: "GET_HOST_INFO".into(),
        payload: serde_json::json!({}),
        created_at: "2026-12-05T01:00:00Z".into(),
        expires_at: "2026-12-05T01:05:00Z".into(),
    }
}

#[test]
fn test_journal_append() {
    use super::journal::Journal;
    use super::model::CommandResult;

    let temp = tempfile::tempdir().unwrap();
    let provider = Uuid::new_v4();
    let command = journal_command(provider);

    identity::prepare(temp.path()).unwrap();

    let mut journal = Journal::open(temp.path(), provider).unwrap();
    let result = CommandResult::succeeded(serde_json::json!({"ok": true}), 10).unwrap();

    journal.received(&command).unwrap();
    journal.executing(command.command_id).unwrap();
    journal.completed(command.command_id, &result).unwrap();
    journal.reported(command.command_id).unwrap();

    drop(journal);

    let data = std::fs::read_to_string(temp.path().join("registration/commands.jsonl")).unwrap();
    let records: Vec<serde_json::Value> = data.lines().map(|line| serde_json::from_str(line).unwrap()).collect();

    assert_eq!(records.len(), 4);
    assert_eq!(records[0]["state"], "RECEIVED");
    assert_eq!(records[1]["state"], "EXECUTING");
    assert_eq!(records[2]["state"], "COMPLETED");
    assert_eq!(records[3]["state"], "REPORTED");

    let mut journal = Journal::open(temp.path(), provider).unwrap();

    assert!(journal.ensure_ready().is_ok());
    assert!(journal.received(&command).is_err());
}

#[test]
fn test_journal_unfinished_command() {
    use super::journal::Journal;

    let temp = tempfile::tempdir().unwrap();
    let provider = Uuid::new_v4();
    let command = journal_command(provider);

    identity::prepare(temp.path()).unwrap();

    let mut journal = Journal::open(temp.path(), provider).unwrap();

    journal.received(&command).unwrap();
    journal.executing(command.command_id).unwrap();

    drop(journal);

    let journal = Journal::open(temp.path(), provider).unwrap();

    assert!(journal.ensure_ready().is_err());
}

#[test]
fn test_journal_invalid_transition() {
    use super::journal::Journal;

    let temp = tempfile::tempdir().unwrap();
    let provider = Uuid::new_v4();
    let command = journal_command(provider);

    identity::prepare(temp.path()).unwrap();

    let mut journal = Journal::open(temp.path(), provider).unwrap();

    journal.received(&command).unwrap();

    assert!(journal.reported(command.command_id).is_err());
}

#[test]
fn test_journal_incomplete_record() {
    use super::journal::Journal;

    let temp = tempfile::tempdir().unwrap();
    let provider = Uuid::new_v4();

    identity::prepare(temp.path()).unwrap();

    std::fs::write(temp.path().join("registration/commands.jsonl"), "{\"state\":").unwrap();

    assert!(Journal::open(temp.path(), provider).is_err());
}

#[test]
fn test_journal_unknown_result() {
    use super::journal::Journal;
    use super::model::{CommandResult, ErrorCode};

    let temp = tempfile::tempdir().unwrap();
    let provider = Uuid::new_v4();
    let command = journal_command(provider);

    identity::prepare(temp.path()).unwrap();

    let mut journal = Journal::open(temp.path(), provider).unwrap();
    let result = CommandResult::unknown(ErrorCode::RecoveryRequired, "Execution interrupted".into(), 0);

    journal.received(&command).unwrap();
    journal.executing(command.command_id).unwrap();
    journal.completed(command.command_id, &result).unwrap();
    journal.reported(command.command_id).unwrap();

    drop(journal);

    let journal = Journal::open(temp.path(), provider).unwrap();

    assert!(journal.ensure_ready().is_err());
}

#[test]
fn test_journal_resume_completed() {
    use super::journal::{Journal, Pending};
    use super::model::CommandResult;

    let temp = tempfile::tempdir().unwrap();
    let provider = Uuid::new_v4();
    let command = journal_command(provider);

    identity::prepare(temp.path()).unwrap();

    let mut journal = Journal::open(temp.path(), provider).unwrap();
    let result = CommandResult::succeeded(serde_json::json!({"ok": true}), 10).unwrap();

    journal.received(&command).unwrap();
    journal.executing(command.command_id).unwrap();
    journal.completed(command.command_id, &result).unwrap();

    drop(journal);

    let journal = Journal::open(temp.path(), provider).unwrap();

    match journal.pending().unwrap() {
        Pending::Completed(id, saved) => {
            assert_eq!(id, command.command_id);
            assert_eq!(serde_json::to_value(saved).unwrap(), serde_json::to_value(result).unwrap());
        }
        _ => panic!("Expected completed command"),
    }
}

#[test]
fn test_journal_continue_after_failure() {
    use super::journal::{Journal, Pending};
    use super::model::{CommandResult, ErrorCode};

    let temp = tempfile::tempdir().unwrap();
    let provider = Uuid::new_v4();
    let command = journal_command(provider);

    identity::prepare(temp.path()).unwrap();

    let mut journal = Journal::open(temp.path(), provider).unwrap();
    let result = CommandResult::failed(ErrorCode::InternalError, "Provisioning failed; rollback completed".into(), 10);

    journal.received(&command).unwrap();
    journal.executing(command.command_id).unwrap();
    journal.completed(command.command_id, &result).unwrap();
    journal.reported(command.command_id).unwrap();

    assert!(matches!(journal.pending().unwrap(), Pending::Ready));

    let next = journal_command(provider);

    assert!(journal.received(&next).is_ok());
}

#[test]
fn test_journal_reconciliation() {
    use super::journal::{Journal, Pending};
    use super::model::{CommandResult, ErrorCode};

    let temp = tempfile::tempdir().unwrap();
    let provider = Uuid::new_v4();
    let command = journal_command(provider);

    identity::prepare(temp.path()).unwrap();

    let mut journal = Journal::open(temp.path(), provider).unwrap();
    let result = CommandResult::unknown(ErrorCode::RecoveryRequired, "Interrupted operation".into(), 0);

    journal.received(&command).unwrap();
    journal.executing(command.command_id).unwrap();
    journal.completed(command.command_id, &result).unwrap();
    journal.reported(command.command_id).unwrap();

    assert!(matches!(journal.pending().unwrap(), Pending::Blocked(id) if id == command.command_id));

    let result = CommandResult::failed(ErrorCode::InternalError, "Resources released".into(), 0);

    journal.reconciling(command.command_id, &result).unwrap();
    journal.reconciled(command.command_id, &result).unwrap();

    drop(journal);

    let journal = Journal::open(temp.path(), provider).unwrap();

    assert!(matches!(journal.pending().unwrap(), Pending::Ready));
}

#[test]
fn test_journal_recovery_after_restart() {
    use super::journal::{Journal, Pending};
    use super::model::{CommandResult, ErrorCode};

    let temp = tempfile::tempdir().unwrap();
    let provider = Uuid::new_v4();
    let command = journal_command(provider);
    let id = command.command_id;

    identity::prepare(temp.path()).unwrap();

    let mut journal = Journal::open(temp.path(), provider).unwrap();
    let unknown = CommandResult::unknown(ErrorCode::RecoveryRequired, "Operation interrupted".into(), 1000);

    journal.received(&command).unwrap();
    journal.executing(id).unwrap();
    journal.completed(id, &unknown).unwrap();
    journal.reported(id).unwrap();

    drop(journal);

    let mut journal = Journal::open(temp.path(), provider).unwrap();

    assert!(matches!(journal.pending().unwrap(), Pending::Blocked(value) if value == id));

    let (saved, duration) = journal.blocked_command().unwrap();

    assert_eq!(saved.command_id, id);
    assert_eq!(duration, 1000);

    let result = CommandResult::failed(ErrorCode::InternalError, "Operation recovered".into(), duration);

    journal.reconciling(id, &result).unwrap();

    drop(journal);

    let mut journal = Journal::open(temp.path(), provider).unwrap();

    match journal.pending().unwrap() {
        Pending::Reconciling(value, saved) => {
            assert_eq!(value, id);
            assert_eq!(serde_json::to_value(saved).unwrap(), serde_json::to_value(&result).unwrap());
        }
        _ => panic!("Expected pending recovery"),
    }

    journal.reconciled(id, &result).unwrap();

    drop(journal);

    let journal = Journal::open(temp.path(), provider).unwrap();

    assert!(matches!(journal.pending().unwrap(), Pending::Ready));
}
