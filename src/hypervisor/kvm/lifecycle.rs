use anyhow::{ensure, Result};
use uuid::Uuid;
use crate::hypervisor::VmState;
use super::{command::execute, machine};

/* Khởi động VM */
pub(super) fn start(id: Uuid) -> Result<()> {
    ensure!(machine::state(id)? == VmState::Stopped, "VM must be stopped");
    eprintln!("[INFO] [Hypervisor/KVM] Executing start for VM {id}");
    execute(&["start", &id.to_string()])?;
    Ok(())
}

/* Gửi yc shutdown an toàn */
pub(super) fn stop(id: Uuid) -> Result<()> {
    ensure!(machine::state(id)? == VmState::Running, "VM must be running");
    eprintln!("[INFO] [Hypervisor/KVM] Requesting graceful shutdown for VM {id}");
    execute(&["shutdown", &id.to_string()])?;
    Ok(())
}