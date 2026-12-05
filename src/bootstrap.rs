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