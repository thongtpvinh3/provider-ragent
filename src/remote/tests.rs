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