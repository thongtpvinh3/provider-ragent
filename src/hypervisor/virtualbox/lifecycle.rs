use anyhow::{ensure, Result};
use uuid::Uuid;
use crate::hypervisor::VmState;
use super::{command::execute, machine};

pub(super) fn start(id: Uuid) -> Result<()> {
    ensure!(machine::state(id)? == VmState::Stopped, "VM must be stopped");
    execute(&["startvm", &id.to_string(), "--type", "headless"])?;
    Ok(())
}

pub(super) fn stop(id: Uuid) -> Result<()> {
    ensure!(machine::state(id)? == VmState::Running, "VM must be running");
    execute(&["controlvm", &id.to_string(), "acpipowerbutton"])?;
    Ok(())
}