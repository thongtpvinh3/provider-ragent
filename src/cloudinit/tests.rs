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
    let program = crate::tools::Tools::default().iso_generator().unwrap();
    let path = prepare(&program, temp.path(), &config()).unwrap();

    assert!(path.is_file());
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
}

fn golden_config() -> CloudInitConfig {
    let mut config = config();
    config.guest_os = GuestOs::Debian;
    config.install_monitoring = false;

    config.guest_monitoring = Some(GuestMonitoringConfig {
        provider_id: Uuid::new_v4(),
        prometheus_url: "http://10.0.2.2:9090/api/v1/write".into(),
        allow_host_loopback: true,
    });

    config
}

#[test]
fn test_golden_image_packages() {
    let files = render(&golden_config()).unwrap();
    let userdata: serde_json::Value = serde_json::from_str(files.userdata.strip_prefix("#cloud-config\n").unwrap()).unwrap();

    assert_eq!(userdata["package_update"], false);
    assert_eq!(userdata["package_upgrade"], false);
    assert_eq!(userdata["packages"], serde_json::json!([]));
}

#[test]
fn test_alloy_configuration() {
    let config = golden_config();
    let files = render(&config).unwrap();
    let userdata: serde_json::Value = serde_json::from_str(files.userdata.strip_prefix("#cloud-config\n").unwrap()).unwrap();

    let file = &userdata["write_files"][0];
    let content = file["content"].as_str().unwrap();

    assert_eq!(file["path"], "/etc/alloy/config.alloy");
    assert!(content.contains(config.instance_id.to_string().as_str()));
    assert!(content.contains(config.guest_monitoring.as_ref().unwrap().provider_id.to_string().as_str()));
    assert!(content.contains("http://10.0.2.2:9090/api/v1/write"));
    assert!(content.contains("prometheus.remote_write.central.receiver"));
    assert!(userdata["runcmd"].to_string().contains("systemctl restart alloy.service"));
}

#[test]
fn test_invalid_guest_prometheus_url() {
    let mut config = golden_config();
    config.guest_monitoring.as_mut().unwrap().prometheus_url = "http://127.0.0.1:9090/api/v1/write".into();

    assert!(render(&config).is_err());
}

#[test]
fn test_insecure_guest_prometheus_url() {
    let mut config = golden_config();
    let monitoring = config.guest_monitoring.as_mut().unwrap();

    monitoring.prometheus_url = "http://metrics.example.com/api/v1/write".into();
    monitoring.allow_host_loopback = false;

    assert!(render(&config).is_err());
}