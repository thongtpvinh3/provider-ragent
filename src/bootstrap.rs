use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{collections::BTreeMap, env, fs, path::{Path, PathBuf}};

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Config {
    data_dir: Option<PathBuf>,
    vbox_manage: Option<PathBuf>,
    qemu_img: Option<PathBuf>,
    iso_generator: Option<PathBuf>,
    image_server: Option<String>,
    control_plane_url: Option<String>,
    prometheus_url: Option<String>,
    monitoring_provider_id: Option<uuid::Uuid>,
    monitoring_golden_images: Vec<String>,
    guest_prometheus_url: Option<String>,
    guest_allow_host_loopback: bool,
}

/* 	Đọc file agent.json */
fn load_config() -> Result<(Config, PathBuf)> {
    let explicit = env::var_os("AGENT_CONFIG");
    let path = explicit.clone().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("agent.json"));
    let path = std::path::absolute(path)?;

    let config = match fs::read(&path) {
        Ok(data) => {
            let data = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&data);
            serde_json::from_slice(data).with_context(|| format!("Invalid config: {}", path.display()))?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && explicit.is_none() => Config::default(),
        Err(error) => return Err(error).with_context(|| format!("Cannot read {}", path.display())),
    };

    let directory = path.parent().context("Invalid config directory")?;
    Ok((config, directory.to_path_buf()))
}

/* Kiểm tra đường dẫn executable */
fn validate_path(path: PathBuf) -> Result<PathBuf> {
    ensure!(path.is_absolute() && path.is_file(), "Invalid executable: {}", path.display());
    Ok(path)
}

/* Tìm executable trong PATH */
fn search_path(name: &str) -> Option<PathBuf> {
    env::var_os("PATH").and_then(|paths| {
        env::split_paths(&paths)
            .filter(|directory| directory.is_absolute())
            .map(|directory| directory.join(name))
            .find(|path| path.is_file())
    })
}

/* 	Đọc Windows Registry 32/64-bit */
#[cfg(windows)]
fn registry_paths(key: &str, value: &str) -> Vec<PathBuf> {
    use winreg::{RegKey, enums::*};

    let registry = RegKey::predef(HKEY_LOCAL_MACHINE);

    [KEY_WOW64_64KEY, KEY_WOW64_32KEY].into_iter()
        .filter_map(|view| registry.open_subkey_with_flags(key, KEY_READ | view).ok())
        .filter_map(|entry| entry.get_value::<String, _>(value).ok())
        .map(PathBuf::from)
        .collect()
}

/* 	Đọc các biến môi trường cài đặt */
#[cfg(windows)]
fn environment_paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().filter_map(|name| env::var_os(name))
        .map(PathBuf::from)
        .collect()
}

/* Tổng hợp các vị trí có thể chứa executable */
#[cfg(windows)]
fn windows_candidates(name: &str) -> Vec<PathBuf> {
    let program_files = environment_paths(&["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]);
    let app_path = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{name}");
    let mut candidates = registry_paths(&app_path, "");

    match name {
        "VBoxManage.exe" => {
            let mut roots = registry_paths(r"SOFTWARE\Oracle\VirtualBox", "InstallDir");

            roots.extend(environment_paths(&["VBOX_MSI_INSTALL_PATH", "VBOX_INSTALL_PATH"]));
            roots.extend(program_files.iter().map(|root| root.join(r"Oracle\VirtualBox")));

            candidates.extend(roots.iter().map(|root| root.join(name)));
        }
        "qemu-img.exe" => {
            let mut roots = registry_paths(r"SOFTWARE\QEMU", "Install_Dir");

            roots.extend(program_files.iter().map(|root| root.join("qemu")));
            candidates.extend(roots.iter().map(|root| root.join(name)));
        }
        "oscdimg.exe" => {
            let mut roots = registry_paths(r"SOFTWARE\Microsoft\Windows Kits\Installed Roots", "KitsRoot10");

            roots.extend(program_files.iter().map(|root| root.join(r"Windows Kits\10")));

            for root in roots {
                for architecture in ["amd64", "x86"] {
                    candidates.push(root.join("Assessment and Deployment Kit")
                        .join("Deployment Tools")
                        .join(architecture)
                        .join("Oscdimg")
                        .join(name));
                }
            }
        }
        _ => (),
    }

    candidates
}

/* Tìm đường dẫn theo thứ tự ưu tiên */
fn resolve(name: &str, variable: &str, configured: Option<PathBuf>, directory: &Path) -> Result<PathBuf> {
    if let Some(path) = configured {
        return validate_path(directory.join(path)).with_context(|| format!("Invalid configuration for {name}"));
    }

    if let Some(path) = env::var_os(variable) {
        return validate_path(PathBuf::from(path)).with_context(|| format!("Invalid environment variable {variable}"));
    }

    #[cfg(windows)]
    {
        for path in windows_candidates(name) {
            if path.is_absolute() && path.is_file() {
                return Ok(path);
            }
        }
    }

    search_path(name).with_context(|| format!("Cannot locate {name}. Install it or configure agent.json"))
}

fn prepare_data_dir(configured: Option<PathBuf>, directory: &Path) -> Result<PathBuf> {
    let root = match configured {
        Some(path) => {
            ensure!(!path.as_os_str().is_empty(), "Invalid data directory");
            directory.join(path)
        }
        None => env::var_os("AGENT_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| directory.join("data")),
    };

    let root = std::path::absolute(root)?;

    fs::create_dir_all(&root)
        .with_context(|| format!("Cannot create {}", root.display()))?;

    for name in ["images", "instances"] {
        let path = root.join(name);
        fs::create_dir_all(&path).with_context(|| format!("Cannot create {}", path.display()))?;
    }

    Ok(root)
}

pub(super) fn control_plane_url() -> Result<String> {
    let (config, _) = load_config()?;
    let server = config.control_plane_url.context("Missing control_plane_url in agent.json")?;
    ensure!(!server.trim().is_empty(), "Invalid Control Plane URL");
    Ok(server.trim().to_string())
}

pub(super) fn guest_monitoring(image_id: &str) -> Result<Option<provider_ragent::cloudinit::GuestMonitoringConfig>> {
    let (config, _) = load_config()?;

    if !config.monitoring_golden_images.iter().any(|id| id == image_id) {
        return Ok(None);
    }

    let provider_id = config.monitoring_provider_id.context("Missing monitoring_provider_id")?;
    let prometheus_url = config.guest_prometheus_url.context("Missing guest_prometheus_url")?;

    Ok(Some(provider_ragent::cloudinit::GuestMonitoringConfig {
        provider_id,
        prometheus_url,
        allow_host_loopback: config.guest_allow_host_loopback,
    }))
}

pub(super) unsafe fn init() -> Result<(BTreeMap<&'static str, PathBuf>, Option<String>)> {
    ensure!(cfg!(any(target_os = "linux", target_os = "windows")), "Unsupported operating system");
    let (config, directory) = load_config()?;
    let tools = [
        (
            "VBOX_MANAGE_PATH",
            "VBoxManage.exe",
            config.vbox_manage,
        ),
        (
            "QEMU_IMG_PATH",
            if cfg!(windows) { "qemu-img.exe" } else { "qemu-img" },
            config.qemu_img,
        ),
        (
            "CLOUDINIT_ISO_TOOL",
            if cfg!(windows) { "oscdimg.exe" } else { "genisoimage" },
            config.iso_generator,
        ),
    ];

    let mut environment = BTreeMap::new();
    for (variable, name, configured) in tools {
        if variable == "VBOX_MANAGE_PATH" && !cfg!(windows) {
            continue;
        }
        environment.insert(variable, resolve(name, variable, configured, &directory)?);
    }

    let root = prepare_data_dir(config.data_dir, &directory)?;
    environment.insert("AGENT_DATA_DIR", root);

    for (&variable, path) in &environment {
        unsafe {
            env::set_var(variable, path);
        }
    }
    Ok((environment, config.image_server))
}

pub(super) fn prometheus_url() -> Result<String> {
    let (config, _) = load_config()?;
    let server = config.prometheus_url.context("Missing prometheus_url in agent.json")?;
    ensure!(!server.trim().is_empty(), "Invalid Prometheus URL");
    Ok(server.trim().to_string())
}

pub(super) fn monitoring_provider_id() -> Result<uuid::Uuid> {
    let (config, _) = load_config()?;
    let id = config.monitoring_provider_id.context("Missing monitoring_provider_id")?;
    ensure!(!id.is_nil(), "Invalid monitoring Provider ID");
    Ok(id)
}