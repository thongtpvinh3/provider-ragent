use super::*;
use uuid::Uuid;

const TEST_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINdamAGCsQq31Uv+08lkBzoO4XLz2qYjJa8CGmj3B1Ea test-only";

fn config() -> CloudInitConfig {
    CloudInitConfig::new(Uuid::new_v4(), "worker-01".into(), TEST_KEY.into())
}

#[test]
fn test_render() {
    let files = render(&config()).unwrap();
    let userdata: serde_json::Value = serde_json::from_str(files.userdata.strip_prefix("#cloud-config\n").unwrap()).unwrap();

    assert_eq!(userdata["hostname"], "worker-01");
    assert_eq!(userdata["ssh_pwauth"], false);
    assert!(userdata["packages"].as_array().unwrap().iter().any(|value| value == "prometheus-node-exporter"));
}

#[test]
fn test_invalid_key() {
    let mut config = config();
    config.ssh_public_keys = vec!["invalid".into()];

    assert!(render(&config).is_err());
}

#[test]
#[ignore]
fn test_seed_iso() {
    let temp = tempfile::tempdir().unwrap();
    let path = prepare(temp.path(), &config()).unwrap();

    assert!(path.is_file());
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
}