use super::*;
use serde_json::Value;
use uuid::Uuid;

const TEST_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINdamAGCsQq31Uv+08lkBzoO4XLz2qYjJa8CGmj3B1Ea test-only";

fn config() -> CloudInitConfig {
    CloudInitConfig::new(Uuid::new_v4(), "worker-01".into(), TEST_KEY.into())
}

fn golden_config() -> CloudInitConfig {
    let mut config = config();
    config.guest_os = "debian".into();

    config.guest_monitoring = Some(GuestMonitoringConfig {
        provider_id: Uuid::new_v4(),
        prometheus_url: "https://metrics.example.com/api/v1/write".into(),
        bearer_token: Some("test-token".into()),
        allow_host_loopback: false,
    });

    config
}

fn userdata(config: &CloudInitConfig) -> Value {
    let files = render(config).unwrap();
    serde_json::from_str(files.userdata.strip_prefix("#cloud-config\n").unwrap()).unwrap()
}

#[test]
fn test_render() {
    let data = userdata(&config());

    assert_eq!(data["hostname"], "worker-01");
    assert_eq!(data["ssh_pwauth"], false);
    assert_eq!(data["packages"], serde_json::json!([]));
}

#[test]
fn test_invalid_key() {
    let mut config = config();
    config.ssh_public_keys = vec!["invalid".into()];

    assert!(render(&config).is_err());
}

#[test]
fn test_no_monitoring_packages() {
    let data = userdata(&golden_config());

    assert_eq!(data["package_update"], false);
    assert_eq!(data["package_upgrade"], false);
    assert_eq!(data["packages"], serde_json::json!([]));
}

#[test]
fn test_user_packages() {
    let mut config = golden_config();
    config.packages = vec!["nginx".into(), "curl".into()];

    let data = userdata(&config);

    assert_eq!(data["package_update"], true);
    assert_eq!(data["packages"], serde_json::json!(["curl", "nginx"]));
}

#[test]
fn test_alloy_configuration() {
    let config = golden_config();
    let data = userdata(&config);
    let file = &data["write_files"][0];
    let content = file["content"].as_str().unwrap();

    assert_eq!(file["path"], "/etc/alloy/config.alloy");
    assert_eq!(file["permissions"], "0640");
    assert!(content.contains(config.instance_id.to_string().as_str()));
    assert!(content.contains(config.guest_monitoring.as_ref().unwrap().provider_id.to_string().as_str()));
    assert!(content.contains("prometheus.remote_write.central.receiver"));
    assert!(content.contains("bearer_token_file"));
    assert!(!content.contains("test-token"));
}

#[test]
fn test_token_file() {
    let data = userdata(&golden_config());
    let file = &data["write_files"][1];

    assert_eq!(file["path"], "/etc/alloy/remote-write.token");
    assert_eq!(file["owner"], "root:alloy");
    assert_eq!(file["permissions"], "0640");
    assert_eq!(file["content"], "test-token");
}

#[test]
fn test_monitoring_commands() {
    let data = userdata(&golden_config());
    let commands = data["runcmd"][0][2].as_str().unwrap();

    assert!(commands.contains("alloy validate"));
    assert!(commands.contains("systemctl enable --now"));
    assert!(commands.contains("systemctl restart alloy.service"));
    assert!(commands.contains("rc-service"));
    assert!(commands.contains("rc-update"));
    assert!(!commands.contains("apt install"));
}

#[test]
fn test_missing_token() {
    let mut config = golden_config();
    config.guest_monitoring.as_mut().unwrap().bearer_token = None;

    assert!(render(&config).is_err());
}

#[test]
fn test_invalid_token() {
    let mut config = golden_config();

    for token in ["", "invalid token", "token\n"] {
        config.guest_monitoring.as_mut().unwrap().bearer_token = Some(token.into());
        assert!(render(&config).is_err());
    }
}

#[test]
fn test_invalid_guest_prometheus_url() {
    let mut config = golden_config();
    config.guest_monitoring.as_mut().unwrap().prometheus_url = "https://127.0.0.1:9090/api/v1/write".into();

    assert!(render(&config).is_err());
}

#[test]
fn test_insecure_remote_write() {
    let mut config = golden_config();
    config.guest_monitoring.as_mut().unwrap().prometheus_url = "http://metrics.example.com/api/v1/write".into();

    assert!(render(&config).is_err());
}

#[test]
fn test_virtualbox_endpoint() {
    let mut config = golden_config();
    let monitoring = config.guest_monitoring.as_mut().unwrap();

    monitoring.prometheus_url = "http://10.0.2.2:9090/api/v1/write".into();
    monitoring.allow_host_loopback = true;
    monitoring.bearer_token = None;

    let data = userdata(&config);
    let files = data["write_files"].as_array().unwrap();

    assert_eq!(files.len(), 1);
    assert!(!files[0]["content"].as_str().unwrap().contains("bearer_token_file"));
}

#[test]
fn test_virtualbox_endpoint_with_token() {
    let mut config = golden_config();
    let monitoring = config.guest_monitoring.as_mut().unwrap();

    monitoring.prometheus_url = "http://10.0.2.2:9090/api/v1/write".into();
    monitoring.allow_host_loopback = true;

    assert!(render(&config).is_err());
}

#[test]
fn test_without_monitoring() {
    let data = userdata(&config());

    assert_eq!(data["write_files"], serde_json::json!([]));
    assert_eq!(data["runcmd"], serde_json::json!([]));
}

#[test]
#[ignore]
fn test_seed_iso() {
    let temp = tempfile::tempdir().unwrap();
    let program = crate::tools::Tools::default().iso_generator().unwrap();
    let path = prepare(&program, temp.path(), &golden_config()).unwrap();

    assert!(path.is_file());
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
}

#[test]
fn test_tailcat_configuration() {
    let mut config = golden_config();

    config.guest_tailcat = Some(GuestTailcatConfig {
        client_public_key: format!("nodekey:{}", "a".repeat(64)),
        registration_url: "http://10.0.2.2:18080/api/v1/vms/test/remote-access".into(),
        registration_token: "a".repeat(32),
    });

    let data = userdata(&config);
    let files = data["write_files"].as_array().unwrap();
    let commands = data["runcmd"].to_string();

    assert!(files.iter().any(|file| file["path"] == "/etc/cloud-cockpit/tailcat.env"));
    assert!(files.iter().any(|file| file["path"] == "/etc/cloud-cockpit/registration.env"));
    assert!(commands.contains("systemctl restart cloud-cockpit-tailcat.service"));
    assert!(commands.contains("systemctl enable --now cloud-cockpit-register.timer"));
}

#[test]
fn test_invalid_tailcat_key() {
    let mut config = config();

    config.guest_tailcat = Some(GuestTailcatConfig {
        client_public_key: "invalid".into(),
        registration_url: "http://10.0.2.2:18080/api/v1/vms/test/remote-access".into(),
        registration_token: "a".repeat(32),
    });

    assert!(render(&config).is_err());
}

#[test]
fn test_multiple_guest_operating_systems() {
    for os in ["ubuntu", "debian", "fedora", "alpine", "arch", "rocky", "almalinux", "rhel", "opensuse", "custom-linux"] {
        let mut config = golden_config();
        config.guest_os = os.into();

        let files = render(&config).unwrap();

        assert!(files.userdata.starts_with("#cloud-config"));
        assert!(files.userdata.contains("alloy validate"));
    }
}

#[test]
fn test_invalid_guest_operating_system() {
    let mut config = golden_config();
    config.guest_os = String::new();

    assert!(render(&config).is_err());
}