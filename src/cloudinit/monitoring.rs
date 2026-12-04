use anyhow::{ensure, Context, Result};
use reqwest::Url;
use std::net::IpAddr;
use super::model::{CloudInitConfig, GuestMonitoringConfig};

pub const METRICS_PORT: u16 = 9100; // Port mặc định của Node Exporter
pub(super) const ALLOY_CONFIG: &str = "/etc/alloy/config.alloy";
pub(super) const TOKEN_FILE: &str = "/etc/alloy/remote-write.token";

/* */
pub(super) fn validate_remote_write(config: &GuestMonitoringConfig) -> Result<()> {
    ensure!(!config.provider_id.is_nil(), "Invalid Provider ID");

    let url = Url::parse(&config.prometheus_url)?;
    let host = url.host_str().context("Missing Prometheus hostname")?;

    ensure!(url.username().is_empty() && url.password().is_none(), "Invalid Prometheus URL");
    ensure!(url.query().is_none() && url.fragment().is_none(), "Invalid Prometheus URL");
    ensure!(url.path().ends_with("/api/v1/write"), "Invalid Remote Write endpoint");

    let loopback = host.eq_ignore_ascii_case("localhost") || host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());

    ensure!(!loopback, "Guest cannot use a loopback Prometheus URL");

    if config.allow_host_loopback {
        ensure!(url.scheme() == "http" && host == "10.0.2.2", "Invalid VirtualBox test endpoint");
        ensure!(config.bearer_token.is_none(), "Bearer token cannot be sent over HTTP");
    } else {
        ensure!(url.scheme() == "https", "Guest Prometheus requires HTTPS");
        let token = config.bearer_token.as_deref().context("Missing COCKPIT_GUEST_METRICS_TOKEN")?;
        ensure!(!token.is_empty() && token.bytes().all(|c| c.is_ascii_graphic()), "Invalid Guest Monitoring token");
    }

    Ok(())
}

/* Sinh danh sách lệnh khởi động và kiểm tra Node Exporter */
pub(super) fn commands() -> Vec<Vec<String>> {
    vec![vec!["sh".into(), "-ec".into(), concat!(
        "alloy validate /etc/alloy/config.alloy\n",
        "systemctl enable --now prometheus-node-exporter.service\n",
        "systemctl enable alloy.service\n",
        "systemctl restart alloy.service\n",
        "systemctl is-active --quiet prometheus-node-exporter.service\n",
        "systemctl is-active --quiet alloy.service"
    ).into()]]
}

pub(super) fn alloy_config(config: &CloudInitConfig, monitoring: &GuestMonitoringConfig) -> Result<String> {
    let url = Url::parse(&monitoring.prometheus_url)?;
    let authentication = if monitoring.bearer_token.is_some() {
        format!("\n bearer_token_file = {}", serde_json::to_string(TOKEN_FILE)?)
    } else {
        String::new()
    };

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
        follow_redirects = false{authentication}
    }}
}}
"#,
               port = METRICS_PORT,
               provider_id = monitoring.provider_id,
               vm_id = config.instance_id,
               hostname = config.hostname,
               url = serde_json::to_string(url.as_str())?,
               authentication = authentication,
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