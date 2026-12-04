use anyhow::{ensure, Result};
use std::path::Path;
use uuid::Uuid;
use crate::hypervisor::VmState;
use super::{command::execute, machine};

pub(super) fn start(program: &Path, id: Uuid) -> Result<()> {
    ensure!(machine::state(program, id)? == VmState::Stopped, "VM must be stopped");
    eprintln!("[INFO] [Hypervisor/VirtualBox] Starting VM {id} in headless mode");
    execute(program, &["startvm", &id.to_string(), "--type", "headless"])?;
    Ok(())
}

pub(super) fn stop(program: &Path, id: Uuid) -> Result<()> {
    ensure!(machine::state(program, id)? == VmState::Running, "VM must be running");
    eprintln!("[INFO] [Hypervisor/VirtualBox] Sending ACPI power button event to VM {id}");
    execute(program, &["controlvm", &id.to_string(), "acpipowerbutton"])?;
    Ok(())
}