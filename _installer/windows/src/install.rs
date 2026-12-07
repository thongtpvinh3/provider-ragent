use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{env, fs, path::{Path, PathBuf}, process::{Command, Stdio}};
use crate::task;

const AGENT: &[u8] = include_bytes!("../../../target/x86_64-pc-windows-msvc/release/provider-ragent.exe");

pub fn run(sid: &str) -> Result<()> {
    eprintln!("[INFO] [Installer] Administrator privileges verified");
    eprintln!("[INFO] [Installer] Target user SID: {sid}");

    let executable = env::current_exe()?;
    let source = executable.parent().context("Invalid installer directory")?;
    let config = source.join("agent.json");

    ensure!(config.is_file(), "agent.json not found");

    let root = PathBuf::from(env::var_os("ProgramFiles").context("Missing ProgramFiles")?).join("ProviderRagent");
    let default_data = root.join("data");

    eprintln!("[INFO] [Installer] Checking existing installation");
    task::check_existing()?;
    ensure!(!root.exists(), "Installation directory already exists: {}", root.display());

    eprintln!("[INFO] [Installer] Extracting embedded Agent");

    let temporary = tempfile::tempdir()?;
    let agent = temporary.path().join("provider-ragent.exe");
    let prepared = temporary.path().join("agent.json");

    fs::write(&agent, AGENT)?;

    let status = Command::new(&agent).arg("prepare-install").arg(&config).arg(&prepared).arg(&default_data).stdout(Stdio::null()).stderr(Stdio::inherit()).status()?;
    ensure!(status.success(), "Agent pre-installation check failed");

    let settings: Value = serde_json::from_slice(&fs::read(&prepared)?)?;
    let data: PathBuf = serde_json::from_value(settings["data_dir"].clone())?;

    ensure!(!data.exists(), "Data directory already exists");

    if data != default_data {
        ensure!(data.parent().is_some_and(Path::is_dir), "Data directory parent does not exist");
    }

    eprintln!("[INFO] [Installer] Creating installation directory");
    fs::create_dir(&root)?;
    protect(&root)?;

    let logs = root.join("logs");

    fs::create_dir(&logs)?;
    fs::create_dir(&data)?;
    protect(&data)?;

    eprintln!("[INFO] [Installer] Installing Agent executable");
    fs::copy(&agent, root.join("provider-ragent.exe"))?;

    eprintln!("[INFO] [Installer] Installing Agent configuration");
    fs::copy(&prepared, root.join("agent.json"))?;

    eprintln!("[INFO] [Installer] Granting user access to installation directory");
    grant(&root, sid, "RX")?;

    eprintln!("[INFO] [Installer] Granting user access to data directory");
    grant(&data, sid, "M")?;

    eprintln!("[INFO] [Installer] Granting user access to log directory");
    grant(&logs, sid, "M")?;

    eprintln!("[INFO] [Installer] User permissions configured");

    eprintln!("[INFO] [Installer] Registering Provider Agent task");
    task::register(&root, sid)?;

    eprintln!("[INFO] [Installer] Starting Provider Agent");
    task::start()?;

    eprintln!("[INFO] [Installer] Verifying Provider Agent status");

    if let Err(error) = task::verify() {
        let log = logs.join("agent.log");

        if let Ok(bytes) = fs::read(&log) {
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();

            eprintln!("[ERROR] [Installer] Agent runtime log:");

            for line in &lines[lines.len().saturating_sub(30)..] {
                eprintln!("{line}");
            }
        }

        return Err(error);
    }

    eprintln!("[INFO] [Installer] Installation completed successfully");

    println!("\n========== Provider Agent ==========");
    println!("Platform        : Windows x64");
    println!("Hypervisor      : VirtualBox");
    println!("Runtime mode    : Current User");
    println!("Run level       : Limited");
    println!("User SID        : {sid}");
    println!("Task name       : {}", task::TASK_NAME);
    println!("Task status     : Running");
    println!("Startup type    : At Logon");
    println!("Control Plane   : {}", settings["control_plane_url"].as_str().unwrap_or("-"));
    println!("Installation    : {}", root.display());
    println!("Data directory  : {}", data.display());
    println!("Log file        : {}", logs.join("agent.log").display());
    println!("Storage pool    : {} GiB", settings["resource"]["storage_pool_gib"]);
    println!("Provider ready  : Check runtime log");
    println!("====================================");

    Ok(())
}

fn protect(path: &Path) -> Result<()> {
    acl(path, &["/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F"])
}

fn grant(path: &Path, sid: &str, permission: &str) -> Result<()> {
    acl(path, &["/grant:r", &format!("*{sid}:(OI)(CI){permission}")])
}

fn acl(path: &Path, arguments: &[&str]) -> Result<()> {
    let system = PathBuf::from(env::var_os("SystemRoot").context("Missing SystemRoot")?);
    let status = Command::new(system.join("System32/icacls.exe")).arg(path).args(arguments).status()?;

    ensure!(status.success(), "Cannot configure permissions: {}", path.display());
    Ok(())
}