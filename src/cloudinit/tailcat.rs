use anyhow::{ensure, Result};
use reqwest::Url;
use serde_json::{json, Value};
use super::model::GuestTailcatConfig;

pub(super) fn validate(config: &GuestTailcatConfig) -> Result<()> {
    eprintln!("[INFO] [Tailcat] Validating client public key");

    let key = config.client_public_key.strip_prefix("nodekey:").unwrap_or("");
    ensure!(key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit()), "Invalid Tailcat client public key");

    eprintln!("[INFO] [Tailcat] Validating registration URL");

    let url = Url::parse(&config.registration_url)?;
    ensure!(matches!(url.scheme(), "http" | "https"), "Invalid registration protocol");
    ensure!(url.host_str().is_some(), "Missing registration hostname");
    ensure!(url.username().is_empty() && url.password().is_none(), "Invalid registration URL");
    ensure!(config.registration_url.bytes().all(|c| c.is_ascii_graphic() && !matches!(c, b'"' | b'\'' | b'\\')), "Invalid registration URL characters");

    eprintln!("[INFO] [Tailcat] Validating registration token");

    let token = &config.registration_token;
    ensure!(token.len() >= 32 && token.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')), "Invalid registration token");

    eprintln!("[INFO] [Tailcat] Configuration validated");

    Ok(())
}

pub(super) fn files(config: &GuestTailcatConfig) -> Vec<Value> {
    eprintln!("[INFO] [Tailcat] Generating guest configuration files");

    vec![
        json!({
            "path": "/etc/cloud-cockpit/tailcat.env",
            "owner": "root:root",
            "permissions": "0600",
            "content": format!("TAILCAT_CLIENT_KEY={}\n", config.client_public_key)
        }),
        json!({
            "path": "/etc/cloud-cockpit/registration.env",
            "owner": "root:root",
            "permissions": "0600",
            "content": format!("REGISTER_URL={}\nREGISTER_TOKEN={}\n", config.registration_url, config.registration_token)
        })
    ]
}

pub(super) fn commands() -> Vec<Vec<String>> {
    vec![vec!["sh".into(), "-ec".into(), concat!(
    "echo '[INFO] [Tailcat] Enabling SSH tunnel service'\n",
    "systemctl enable cloud-cockpit-tailcat.service\n",
    "systemctl restart cloud-cockpit-tailcat.service\n",
    "echo '[INFO] [Tailcat] Checking service status'\n",
    "systemctl is-active --quiet cloud-cockpit-tailcat.service\n",
    "echo '[INFO] [Tailcat] Starting registration timer'\n",
    "systemctl enable --now cloud-cockpit-register.timer\n",
    "echo '[INFO] [Tailcat] Guest initialization completed'"
    ).into()]]
}