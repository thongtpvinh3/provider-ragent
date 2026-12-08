/***
       Đăng ký và quản lý systemd service.
*/
use anyhow::{ensure, Result};
use std::{fs, fs::OpenOptions, io::Write, os::unix::fs::PermissionsExt, path::Path, process::Command, thread, time::Duration};

pub const SERVICE_NAME: &str = "provider-ragent.service";

const SERVICE_PATH: &str = "/etc/systemd/system/provider-ragent.service";

const SERVICE: &str = r#"[Unit]
Description=Cloud Cockpit Provider Agent
Wants=network-online.target
After=network-online.target libvirtd.service virtqemud.service virtnetworkd.service

[Service]
Type=simple
User=root
Group=root
WorkingDirectory=/opt/provider-ragent
Environment=AGENT_CONFIG=/opt/provider-ragent/agent.json
Environment=PATH=/usr/sbin:/usr/bin:/sbin:/bin
ExecStart=/opt/provider-ragent/provider-ragent run
Restart=on-failure
RestartSec=5
TimeoutStopSec=30
UMask=0066
StandardOutput=journal
StandardError=journal
SyslogIdentifier=provider-ragent

[Install]
WantedBy=multi-user.target
"#;

pub fn check_existing() -> Result<()> {
    eprintln!("[INFO] [Service] Checking systemd availability");

    ensure!(Path::new("/run/systemd/system").is_dir(), "systemd is required");

    let output = Command::new("systemctl").args(["list-unit-files", SERVICE_NAME, "--no-legend", "--no-pager"]).output()?;
    ensure!(output.status.success(), "Cannot query systemd services");

    let units = String::from_utf8(output.stdout)?;

    ensure!(!units.lines().any(|line| line.split_whitespace().next() == Some(SERVICE_NAME)), "Provider Agent service already exists");

    ensure!(fs::symlink_metadata(SERVICE_PATH).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound), "Provider Agent service file already exists or is inaccessible");

    eprintln!("[INFO] [Service] No existing service detected");

    Ok(())
}

pub fn register() -> Result<()> {
    eprintln!("[INFO] [Service] Creating systemd unit file");

    let mut file = OpenOptions::new().write(true).create_new(true).open(SERVICE_PATH)?;

    file.write_all(SERVICE.as_bytes())?;
    file.sync_all()?;

    fs::set_permissions(SERVICE_PATH, fs::Permissions::from_mode(0o644))?;

    eprintln!("[INFO] [Service] Reloading systemd configuration");
    systemctl(&["daemon-reload"])?;

    eprintln!("[INFO] [Service] Provider Agent service registered");

    Ok(())
}

pub fn start() -> Result<()> {
    eprintln!("[INFO] [Service] Enabling Provider Agent autostart");
    systemctl(&["enable", SERVICE_NAME])?;

    eprintln!("[INFO] [Service] Starting Provider Agent service");
    systemctl(&["start", SERVICE_NAME])?;

    Ok(())
}

pub fn verify() -> Result<()> {
    for _ in 0..15 {
        if active()? {
            let pid = main_pid()?;

            if pid > 0 {
                thread::sleep(Duration::from_secs(3));

                ensure!(active()?, "Provider Agent stopped after startup");
                ensure!(main_pid()? == pid, "Provider Agent restarted after startup");

                eprintln!("[INFO] [Service] Provider Agent is running");
                eprintln!("[INFO] [Service] Agent process ID: {pid}");

                return Ok(());
            }
        }

        thread::sleep(Duration::from_secs(1));
    }

    anyhow::bail!("Provider Agent startup timed out")
}

fn active() -> Result<bool> {
    let status = Command::new("systemctl").args(["is-active", "--quiet", SERVICE_NAME]).status()?;
    Ok(status.success())
}

fn main_pid() -> Result<u32> {
    let output = Command::new("systemctl").args(["show", SERVICE_NAME, "--property=MainPID", "--value"]).output()?;

    ensure!(output.status.success(), "Cannot query Provider Agent process");

    Ok(String::from_utf8(output.stdout)?.trim().parse()?)
}

fn systemctl(args: &[&str]) -> Result<()> {
    let status = Command::new("systemctl").args(args).status()?;

    ensure!(status.success(), "systemctl {} failed", args.join(" "));

    Ok(())
}

pub fn logs() {
    let _ = Command::new("journalctl").args(["-u", SERVICE_NAME, "-b", "-n", "30", "--no-pager"]).status();
}
