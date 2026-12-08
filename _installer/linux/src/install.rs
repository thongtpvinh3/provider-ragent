/***
   Điều phối toàn bộ quy trình cài đặt.
*/
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{env, fs, io::ErrorKind, os::unix::fs::{MetadataExt, PermissionsExt}, path::{Path, PathBuf}, process::{Command, Stdio}};
use xmltree::Element;
use crate::service;

const AGENT: &[u8] = include_bytes!("../../../target/x86_64-unknown-linux-gnu/release/provider-ragent");

const INSTALL_DIR: &str = "/opt/provider-ragent";
const DEFAULT_DATA_DIR: &str = "/var/lib/libvirt/images/provider-ragent";

pub fn run() -> Result<()> {
    let executable = env::current_exe()?;
    let source = executable.parent().context("Invalid installer directory")?;
    let config = source.join("agent.json");
    let root = PathBuf::from(INSTALL_DIR);
    let default_data = PathBuf::from(DEFAULT_DATA_DIR);

    eprintln!("[INFO] [Installer] Checking installation configuration");
    ensure!(config.is_file(), "agent.json not found");

    eprintln!("[INFO] [Installer] Checking existing installation");
    service::check_existing()?;
    check_absent(&root)?;

    eprintln!("[INFO] [Installer] Extracting embedded Agent");

    let temporary = tempfile::tempdir()?;
    let agent = temporary.path().join("provider-ragent");
    let prepared = temporary.path().join("agent.json");

    fs::write(&agent, AGENT)?;
    permissions(&agent, 0o700)?;

    eprintln!("[INFO] [Installer] Running Agent pre-installation check");

    let status = Command::new(&agent).arg("prepare-install").arg(&config).arg(&prepared).arg(&default_data).stdout(Stdio::null()).status()?;
    ensure!(status.success(), "Agent pre-installation check failed");

    let settings: Value = serde_json::from_slice(&fs::read(&prepared)?)?;
    let data: PathBuf = serde_json::from_value(settings["data_dir"].clone())?;

    eprintln!("[INFO] [Installer] Validating data directory");
    check_data(&data, &root)?;

    eprintln!("[INFO] [Installer] Checking KVM Hypervisor");
    ensure!(Path::new("/dev/kvm").exists(), "KVM device is unavailable");

    virsh(&["domcapabilities", "--virttype", "kvm", "--arch", "x86_64", "--machine", "q35"])?;

    eprintln!("[INFO] [Installer] KVM Hypervisor is available");

    eprintln!("[INFO] [Installer] Checking default NAT network");
    check_network()?;

    eprintln!("[INFO] [Installer] Creating installation directory: {}", root.display());
    create_directory(&root, 0o700)?;

    eprintln!("[INFO] [Installer] Creating data directory: {}", data.display());
    create_directory(&data, 0o711)?;
    create_directory(&data.join("images"), 0o711)?;
    create_directory(&data.join("instances"), 0o711)?;

    eprintln!("[INFO] [Installer] Installing Agent executable");
    fs::copy(&agent, root.join("provider-ragent"))?;
    permissions(&root.join("provider-ragent"), 0o700)?;

    eprintln!("[INFO] [Installer] Installing Agent configuration");
    fs::copy(&prepared, root.join("agent.json"))?;
    permissions(&root.join("agent.json"), 0o600)?;

    eprintln!("[INFO] [Installer] Installation permissions configured");

    eprintln!("[INFO] [Installer] Validating Provider resources");
    validate_resources(&root)?;

    eprintln!("[INFO] [Installer] Preparing virtual network");
    prepare_network()?;

    eprintln!("[INFO] [Installer] Registering Provider Agent service");
    service::register()?;

    eprintln!("[INFO] [Installer] Starting Provider Agent");
    service::start()?;

    eprintln!("[INFO] [Installer] Verifying Provider Agent status");

    if let Err(error) = service::verify() {
        eprintln!("[ERROR] [Installer] Agent runtime log:");
        service::logs();
        return Err(error);
    }

    eprintln!("[INFO] [Installer] Installation completed successfully");

    println!("\n========== Provider Agent ==========");
    println!("Platform        : Linux x86_64");
    println!("Hypervisor      : KVM");
    println!("Runtime mode    : System Service");
    println!("Runtime user    : root");
    println!("Service name    : {}", service::SERVICE_NAME);
    println!("Service status  : Running");
    println!("Startup type    : At Boot");
    println!("Control Plane   : {}", settings["control_plane_url"].as_str().unwrap_or("-"));
    println!("Installation    : {}", root.display());
    println!("Data directory  : {}", data.display());
    println!("Storage pool    : {} GiB", settings["resource"]["storage_pool_gib"]);
    println!("Log command     : journalctl -u {}", service::SERVICE_NAME);
    println!("Provider ready  : Check runtime log");
    println!("====================================");

    Ok(())
}

fn check_absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => anyhow::bail!("Path already exists: {}", path.display()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn check_data(data: &Path, root: &Path) -> Result<()> {
    ensure!(data.is_absolute(), "Data directory must be absolute");
    ensure!(!data.starts_with(root), "Data directory must be outside installation directory");

    check_absent(data)?;

    let parent = data.parent().context("Invalid data directory")?;

    ensure!(parent.is_dir(), "Data directory parent does not exist");
    ensure!(fs::canonicalize(parent)? == parent, "Data directory parent must not contain symbolic links");

    for directory in parent.ancestors() {
        let metadata = fs::metadata(directory)?;
        ensure!(metadata.uid() == 0 && metadata.mode() & 0o022 == 0, "Unsafe data directory parent: {}", directory.display());
        ensure!(metadata.mode() & 0o001 != 0, "Data directory parent is not accessible to QEMU: {}", directory.display());
    }

    Ok(())
}

fn create_directory(path: &Path, mode: u32) -> Result<()> {
    fs::create_dir(path)?;
    permissions(path, mode)
}

fn permissions(path: &Path, mode: u32) -> Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    Ok(())
}

fn virsh(args: &[&str]) -> Result<String> {
    let output = Command::new("virsh").args(["-c", "qemu:///system"]).args(args).env("LC_ALL", "C").output()?;

    ensure!(output.status.success(), "virsh {} failed: {}", args.join(" "), String::from_utf8_lossy(&output.stderr).trim());

    Ok(String::from_utf8(output.stdout)?)
}

fn check_network() -> Result<()> {
    let xml = virsh(&["net-dumpxml", "default", "--inactive"])?;
    let network = Element::parse(xml.as_bytes())?;
    let forward = network.get_child("forward").context("Missing network forwarding configuration")?;

    ensure!(forward.attributes.get("mode").map(String::as_str) == Some("nat"), "Default network is not NAT");

    eprintln!("[INFO] [Installer] Default NAT network validated");

    Ok(())
}

fn prepare_network() -> Result<()> {
    let active = virsh(&["net-list", "--name"])?;

    if !active.lines().any(|name| name.trim() == "default") {
        eprintln!("[INFO] [Installer] Starting default NAT network");
        virsh(&["net-start", "default"])?;
    } else {
        eprintln!("[INFO] [Installer] Default NAT network is already active");
    }

    eprintln!("[INFO] [Installer] Enabling default network autostart");
    virsh(&["net-autostart", "default"])?;

    eprintln!("[INFO] [Installer] Virtual network initialized");

    Ok(())
}

fn validate_resources(root: &Path) -> Result<()> {
    let status = Command::new(root.join("provider-ragent")).arg("resource").current_dir(root).env("AGENT_CONFIG", root.join("agent.json")).stdout(Stdio::null()).status()?;

    ensure!(status.success(), "Provider resource validation failed");

    eprintln!("[INFO] [Installer] Provider resources validated");

    Ok(())
}
