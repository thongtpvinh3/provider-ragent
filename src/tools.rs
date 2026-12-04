use anyhow::{ensure, Context, Result};
use std::{env, path::{Path, PathBuf}};
use crate::config::Config;

#[derive(Debug, Clone, Default)]
pub struct Tools {
    directory: PathBuf,
    vbox_manage: Option<PathBuf>,
    qemu_img: Option<PathBuf>,
    iso_generator: Option<PathBuf>,
}

impl Tools {
    pub fn new(config: &Config, directory: &Path) -> Self {
        Self {
            directory: directory.to_path_buf(),
            vbox_manage: config.vbox_manage.clone(),
            qemu_img: config.qemu_img.clone(),
            iso_generator: config.iso_generator.clone(),
        }
    }

    pub fn vbox_manage(&self) -> Result<PathBuf> {
        resolve("VBoxManage.exe", "VBOX_MANAGE_PATH", self.vbox_manage.as_deref(), &self.directory)
    }

    pub fn qemu_img(&self) -> Result<PathBuf> {
        let name = if cfg!(windows) { "qemu-img.exe" } else { "qemu-img" };
        resolve(name, "QEMU_IMG_PATH", self.qemu_img.as_deref(), &self.directory)
    }

    pub fn iso_generator(&self) -> Result<PathBuf> {
        let name = if cfg!(windows) { "oscdimg.exe" } else { "genisoimage" };
        resolve(name, "CLOUDINIT_ISO_TOOL", self.iso_generator.as_deref(), &self.directory)
    }

    pub fn virsh(&self) -> Result<PathBuf> {
        search_path("virsh").context("Cannot locate virsh")
    }
}

fn validate_path(path: PathBuf) -> Result<PathBuf> {
    ensure!(path.is_absolute() && path.is_file(), "Invalid executable: {}", path.display());
    Ok(path)
}

fn search_path(name: &str) -> Option<PathBuf> {
    env::var_os("PATH").and_then(|paths| {
        env::split_paths(&paths)
            .filter(|directory| directory.is_absolute())
            .map(|directory| directory.join(name))
            .find(|path| path.is_file())
    })
}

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

#[cfg(windows)]
fn environment_paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().filter_map(|name| env::var_os(name)).map(PathBuf::from).collect()
}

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
                    candidates.push(root.join("Assessment and Deployment Kit").join("Deployment Tools").join(architecture).join("Oscdimg").join(name));
                }
            }
        }
        _ => (),
    }

    candidates
}

fn resolve(name: &str, variable: &str, configured: Option<&Path>, directory: &Path) -> Result<PathBuf> {
    if let Some(path) = configured {
        return validate_path(directory.join(path)).with_context(|| format!("Invalid configuration for {name}"));
    }

    if let Some(path) = env::var_os(variable) {
        return validate_path(PathBuf::from(path)).with_context(|| format!("Invalid environment variable {variable}"));
    }

    #[cfg(windows)]
    for path in windows_candidates(name) {
        if path.is_absolute() && path.is_file() {
            return Ok(path);
        }
    }

    search_path(name).with_context(|| format!("Cannot locate {name}. Install it or configure agent.json"))
}