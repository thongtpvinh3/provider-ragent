use anyhow::{ensure, Context, Result};
use reqwest::Url;
use std::net::IpAddr;
use super::model::{CloudInitConfig, GuestMonitoringConfig, GuestOs};

pub const METRICS_PORT: u16 = 9100; // Port mặc định của Node Exporter

/* Xác định package cần cài đặt theo Guest OS */
pub(super) fn package(_: GuestOs) -> &'static str {
    "prometheus-node-exporter"
}

/* Sinh danh sách lệnh khởi động và kiểm tra Node Exporter */
pub(super) fn commands(_: GuestOs) -> Vec<Vec<String>> {
    vec![
        vec!["systemctl".into(), "enable".into(), "--now".into(), "prometheus-node-exporter.service".into()],
        vec!["systemctl".into(), "is-active".into(), "prometheus-node-exporter.service".into()],
    ]
}

pub(super) fn validate_remote_write(config: &GuestMonitoringConfig) -> Result<()> {
    ensure!(!config.provider_id.is_nil(), "Invalid Provider ID");

    let url = Url::parse(&config.prometheus_url)?;
    let host = url.host_str().context("Missing Prometheus hostname")?;

    ensure!(url.username().is_empty() && url.password().is_none(), "Invalid Prometheus URL");
    ensure!(url.query().is_none() && url.fragment().is_none(), "Invalid Prometheus URL");
    ensure!(url.path().ends_with("/api/v1/write"), "Invalid Remote Write endpoint");

    let loopback = host.eq_ignore_ascii_case("localhost")
        || host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());

    ensure!(!loopback, "Guest cannot use a loopback Prometheus URL");

    if config.allow_host_loopback {
        ensure!(url.scheme() == "http" && host == "10.0.2.2", "Invalid VirtualBox test endpoint");
    } else {
        ensure!(url.scheme() == "https", "Guest Prometheus requires HTTPS");
    }

    Ok(())
}

pub(super) fn alloy_config(config: &CloudInitConfig, monitoring: &GuestMonitoringConfig) -> Result<String> {
    let url = Url::parse(&monitoring.prometheus_url)?;

    Ok(format!(r#"prometheus.scrape "guest" {{
    targets = [{{
        "__address__" = "127.0.0.1:{port}",
        "provider_id" = "{provider_id}",
        "vm_id" = "{vm_id}",
        "node_type" = "vm",
        "instance" = "{hostname}",
    }}]

    job_name = "cockpit-guest"
    scrape_interval = "15s"
    forward_to = [prometheus.remote_write.central.receiver]
}}

prometheus.remote_write "central" {{
    endpoint {{
        url = {url}
    }}
}}
"#,
               port = METRICS_PORT,
               provider_id = monitoring.provider_id,
               vm_id = config.instance_id,
               hostname = config.hostname,
               url = serde_json::to_string(url.as_str())?,
    ))
}

pub(super) fn golden_commands() -> Vec<Vec<String>> {
    vec![
        vec!["sh".into(), "-ec".into(), concat!(
        "alloy validate /etc/alloy/config.alloy\n",
        "systemctl enable --now prometheus-node-exporter.service\n",
        "systemctl enable alloy.service\n",
        "systemctl restart alloy.service\n",
        "systemctl is-active --quiet prometheus-node-exporter.service\n",
        "systemctl is-active --quiet alloy.service"
        ).into()],
    ]
}