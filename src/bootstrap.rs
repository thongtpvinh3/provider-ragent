use anyhow::{ensure, Context, Result};
use std::{collections::BTreeMap, env, fs, path::{Path, PathBuf}};
use crate::config::{Config, load_config};
use crate::tools::Tools;

/* 	Lưu cấu hình và môi trường hoạt động */
#[derive(Clone)]
pub struct Runtime {
    pub config: Config,
    pub data_dir: PathBuf,
    pub tools: Tools,
}

/* Khởi tạo Runtime */
pub fn init() -> Result<Runtime> {
    ensure!(cfg!(any(target_os = "linux", target_os = "windows")), "Unsupported operating system");

    let (config, directory) = load_config()?;
    let data_dir = prepare_data_dir(config.data_dir.clone(), &directory)?;
    let tools = Tools::new(&config, &directory);

    Ok(Runtime { config, data_dir, tools })
}

impl Runtime {

    /* Tìm kiếm toàn bộ dependency */
    pub fn doctor(&self) -> Result<BTreeMap<&'static str, PathBuf>> {
        let mut paths = BTreeMap::new();
        paths.insert("AGENT_DATA_DIR", self.data_dir.clone());

        if cfg!(windows) {
            paths.insert("VBOX_MANAGE_PATH", self.tools.vbox_manage()?);
        } else {
            paths.insert("VIRSH_PATH", self.tools.virsh()?);
        }

        paths.insert("QEMU_IMG_PATH", self.tools.qemu_img()?);
        paths.insert("CLOUDINIT_ISO_TOOL", self.tools.iso_generator()?);

        Ok(paths)
    }
}

/* 	Chuẩn bị thư mục dữ liệu */
fn prepare_data_dir(configured: Option<PathBuf>, directory: &Path) -> Result<PathBuf> {
    let root = match configured {
        Some(path) => {
            ensure!(!path.as_os_str().is_empty(), "Invalid data directory");
            directory.join(path)
        }
        None => env::var_os("AGENT_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| directory.join("data")),
    };

    let root = std::path::absolute(root)?;

    for name in ["images", "instances"] {
        let path = root.join(name);
        fs::create_dir_all(&path).with_context(|| format!("Cannot create {}", path.display()))?;
    }

    Ok(root)
}

pub fn prepare_install(source: &Path, target: &Path, default_data: &Path) -> Result<PathBuf> {
    use serde_json::{json, Value};

    eprintln!("[INFO] [Installer] Loading Agent configuration");

    let bytes = fs::read(source)?;
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    let mut settings: Value = serde_json::from_slice(bytes)?;
    let config: Config = serde_json::from_value(settings.clone())?;
    let directory = std::path::absolute(source)?.parent().context("Invalid configuration directory")?.to_path_buf();

    config.resource()?;
    config.control_plane_url()?;
    config.prometheus_url()?;

    let token = config.enrollment_token.as_deref().context("Missing enrollment_token in agent.json")?;
    ensure!(!token.trim().is_empty(), "Invalid enrollment token");

    let guest_url = config.guest_prometheus_url.as_deref().context("Missing guest_prometheus_url")?;
    let guest_url = reqwest::Url::parse(guest_url)?;

    if config.guest_allow_host_loopback {
        ensure!(cfg!(windows), "Guest host loopback requires VirtualBox");
        ensure!(guest_url.scheme() == "http" && guest_url.host_str() == Some("10.0.2.2"), "Invalid VirtualBox test endpoint");
        ensure!(config.guest_metrics_token.is_none(), "Bearer token cannot be sent over HTTP");
    } else {
        ensure!(guest_url.scheme() == "https", "Guest Prometheus requires HTTPS");
        let token = config.guest_metrics_token.as_deref().context("Missing guest_metrics_token")?;
        ensure!(!token.is_empty() && token.bytes().all(|c| c.is_ascii_graphic()), "Invalid Guest Monitoring token");
    }

    let data = config.data_dir.clone().unwrap_or_else(|| default_data.to_path_buf());
    ensure!(data.is_absolute() && data.parent().is_some(), "Data directory must be an absolute non-root path");
    ensure!(fs::symlink_metadata(&data).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound), "Data directory already exists or cannot be accessed");

    let tools = Tools::new(&config, &directory);

    eprintln!("[INFO] [Installer] Checking system dependencies");

    let hypervisor = if cfg!(windows) {
        ("vbox_manage", tools.vbox_manage())
    } else {
        ("virsh", tools.virsh())
    };

    let mut missing = Vec::new();

    for (name, result) in [hypervisor, ("qemu_img", tools.qemu_img()), ("iso_generator", tools.iso_generator())] {
        match result {
            Ok(path) => {
                eprintln!("[INFO] [Installer] {name}: {}", path.display());

                if name != "virsh" {
                    settings[name] = json!(path);
                }
            }
            Err(error) => {
                eprintln!("[ERROR] [Installer] {name}: {error:#}");
                missing.push(name);
            }
        }
    }

    ensure!(missing.is_empty(), "Missing dependencies: {}", missing.join(", "));

    settings["data_dir"] = json!(data);
    fs::write(target, serde_json::to_vec_pretty(&settings)?)?;

    eprintln!("[INFO] [Installer] Configuration validated");
    eprintln!("[INFO] [Installer] Control Plane: {}", config.control_plane_url()?);
    eprintln!("[INFO] [Installer] Storage pool: {} GiB", config.resource()?.storage_pool_gib);
    eprintln!("[INFO] [Installer] All dependencies are available");

    Ok(data)
}