use anyhow::{ensure, Context, Result};
use std::path::Path;
use uuid::Uuid;
use crate::command::path;
use crate::resource::Resources;
use crate::hypervisor::VmState;
use super::{command::execute, network};

pub(super) fn define(id: Uuid, resources: Resources, disk: &Path, seed: &Path, dir: &Path) -> Result<()> {
    ensure!(state(id)? == VmState::Missing, "VM already exists");

    let name = format!("cc-{id}");
    let id = id.to_string();

    execute(&["createvm", "--name", &name, "--uuid", &id, "--platform-architecture", "x86", "--ostype", "Ubuntu_64", "--basefolder", path(dir)?, "--register"])?;

    execute(&[
        "modifyvm", &id,
        "--cpus", &resources.vcpus.to_string(),
        "--memory", &resources.memory_mib.to_string(),
        "--firmware", "bios",
        "--acpi", "on",
        "--ioapic", "on",
        "--boot1", "disk",
        "--boot2", "none",
        "--boot3", "none",
        "--boot4", "none",
        "--graphicscontroller", "vmsvga",
    ])?;

    execute(&["storagectl", &id, "--name", "SATA", "--add", "sata", "--controller", "IntelAhci", "--portcount", "2", "--bootable", "on"])?;

    attach(&id, "0", "hdd", disk)?;
    attach(&id, "1", "dvddrive", seed)?;
    network::configure_nat(&id)?;

    Ok(())
}

fn attach(id: &str, port: &str, media_type: &str, medium: &Path) -> Result<()> {
    execute(&["storageattach", id, "--storagectl", "SATA", "--port", port, "--device", "0", "--type", media_type, "--medium", path(medium)?])?;
    Ok(())
}

pub(super) fn state(id: Uuid) -> Result<VmState> {
    let id = id.to_string();
    let suffix = format!("{{{id}}}");
    let machines = execute(&["list", "vms"])?;

    if !machines.lines().any(|line| line.trim().ends_with(suffix.as_str())) {
        return Ok(VmState::Missing);
    }

    let info = execute(&["showvminfo", &id, "--machinereadable"])?;
    let state = info.lines().find_map(|line| line.strip_prefix("VMState=")).context("Cannot detect VM state")?;

    Ok(match state.trim_matches('"') {
        "running" => VmState::Running,
        "poweroff" => VmState::Stopped,
        _ => VmState::Other,
    })
}

pub(super) fn resize(id: Uuid, resources: Resources) -> Result<()> {
    ensure!(state(id)? == VmState::Stopped, "VM must be stopped");

    execute(&["modifyvm", &id.to_string(), "--cpus", &resources.vcpus.to_string(), "--memory", &resources.memory_mib.to_string()])?;
    Ok(())
}

pub(super) fn delete(id: Uuid) -> Result<()> {
    ensure!(state(id)? == VmState::Stopped, "VM must be stopped");
    execute(&["unregistervm", &id.to_string(), "--delete"])?;
    Ok(())
}