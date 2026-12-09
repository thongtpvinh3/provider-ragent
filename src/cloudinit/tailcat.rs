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
    vec![vec!["sh".into(), "-ec".into(), r#"
echo '[INFO] [Tailcat] Step 01: Detecting service manager'

if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
    echo '[INFO] [Tailcat] Service manager: systemd'
    echo '[INFO] [Tailcat] Step 02: Validating services'
    systemctl cat cloud-cockpit-tailcat.service >/dev/null
    systemctl cat cloud-cockpit-register.timer >/dev/null

    echo '[INFO] [Tailcat] Step 03: Initializing Tailcat'
    systemctl enable cloud-cockpit-tailcat.service
    systemctl restart cloud-cockpit-tailcat.service

    echo '[INFO] [Tailcat] Step 04: Initializing registration'
    systemctl enable --now cloud-cockpit-register.timer

    echo '[INFO] [Tailcat] Step 05: Verifying services'
    systemctl is-active --quiet cloud-cockpit-tailcat.service
    systemctl is-active --quiet cloud-cockpit-register.timer
elif command -v rc-service >/dev/null 2>&1 && command -v rc-update >/dev/null 2>&1; then
    echo '[INFO] [Tailcat] Service manager: OpenRC'
    echo '[INFO] [Tailcat] Step 02: Validating services'
    rc-service -e cloud-cockpit-tailcat
    rc-service -e cloud-cockpit-register

    echo '[INFO] [Tailcat] Step 03: Initializing Tailcat'
    rc-update add cloud-cockpit-tailcat default
    rc-service cloud-cockpit-tailcat restart

    echo '[INFO] [Tailcat] Step 04: Initializing registration'
    rc-update add cloud-cockpit-register default
    rc-service cloud-cockpit-register restart

    echo '[INFO] [Tailcat] Step 05: Verifying services'
    rc-service cloud-cockpit-tailcat status
    rc-service cloud-cockpit-register status
else
    echo '[ERROR] [Tailcat] Unsupported service manager' >&2
    exit 1
fi

echo '[INFO] [Tailcat] Guest initialization completed'
"#.into()]]
}