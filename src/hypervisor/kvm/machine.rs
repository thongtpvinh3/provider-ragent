use anyhow::{ensure, Result};
use std::{fs, io::Write, path::Path};
use uuid::Uuid;
use crate::command::path;
use crate::resource::Resources;
use crate::hypervisor::VmState;
use super::{command::execute, domain};

/* Đăng ký VM từ XML */
pub(super) fn define(id: Uuid, resources: Resources, disk: &Path, seed: &Path, dir: &Path) -> Result<()> {
    ensure!(state(id)? == VmState::Missing, "VM already exists");
    eprintln!("[INFO] [Hypervisor/KVM] Generating Domain XML for VM {id}");

    let xml = domain::generate(id, resources, disk, seed)?;
    let config = dir.join("domain.xml");

    fs::write(&config, xml)?;
    eprintln!("[INFO] [Hypervisor/KVM] Domain configuration saved: {}", config.display());
    eprintln!("[INFO] [Hypervisor/KVM] Registering domain {id}");

    execute(&["define", path(&config)?])?;
    eprintln!("[INFO] [Hypervisor/KVM] Domain {id} registered");

    Ok(())
}

/* Truy vấn sự tồn tại và trạng thái VM */
pub(super) fn state(id: Uuid) -> Result<VmState> {
    let id = id.to_string();
    let domains = execute(&["list", "--all", "--uuid"])?;

    if !domains.lines().any(|value| value.trim() == id.as_str()) {
        return Ok(VmState::Missing);
    }

    let state = execute(&["domstate", &id])?;

    Ok(match state.as_str() {
        "running" => VmState::Running,
        "shut off" => VmState::Stopped,
        _ => VmState::Other,
    })
}

/* Thay đổi cấu hình CPU và RAM */
pub(super) fn resize(id: Uuid, resources: Resources) -> Result<()> {
    ensure!(state(id)? == VmState::Stopped, "VM must be stopped");
    eprintln!("[INFO] [Hypervisor/KVM] Reading inactive Domain XML for VM {id}");

    let xml = execute(&["dumpxml", &id.to_string(), "--inactive"])?;
    eprintln!("[INFO] [Hypervisor/KVM] Updating domain CPU and memory configuration");

    let domain = domain::resize(&xml, resources)?;
    let mut file = tempfile::NamedTempFile::new()?;

    domain.write(file.as_file_mut())?;
    file.flush()?;
    eprintln!("[INFO] [Hypervisor/KVM] Redefining domain {id}");

    execute(&["define", path(file.path())?])?;
    Ok(())
}

/* Hủy đăng ký VM */
pub(super) fn delete(id: Uuid) -> Result<()> {
    ensure!(state(id)? == VmState::Stopped, "VM must be stopped");
    eprintln!("[INFO] [Hypervisor/KVM] Undefining domain {id}");
    execute(&["undefine", &id.to_string()])?;
    Ok(())
}