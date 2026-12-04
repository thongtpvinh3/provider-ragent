use anyhow::{ensure, Context, Result};
use std::path::Path;
use uuid::Uuid;
use crate::command::path;
use crate::resource::Resources;
use crate::hypervisor::VmState;
use super::{command::execute, network};

pub(super) fn define(program: &Path, id: Uuid, resources: Resources, disk: &Path, seed: &Path, dir: &Path) -> Result<()> {
    ensure!(state(program, id)? == VmState::Missing, "VM already exists");

    let name = format!("cc-{id}");
    let id = id.to_string();
    eprintln!("[INFO] [Hypervisor/VirtualBox] Registering VM {id}");

    execute(program, &["createvm", "--name", &name, "--uuid", &id, "--platform-architecture", "x86", "--ostype", "Ubuntu_64", "--basefolder", path(dir)?, "--register"])?;
    eprintln!("[INFO] [Hypervisor/VirtualBox] Configuring virtual hardware");
    eprintln!("[INFO] [Hypervisor/VirtualBox] CPU: {} vCPUs, RAM: {} MiB", resources.vcpus, resources.memory_mib);

    execute(program, &[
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
    eprintln!("[INFO] [Hypervisor/VirtualBox] Creating SATA controller");

    execute(program, &["storagectl", &id, "--name", "SATA", "--add", "sata", "--controller", "IntelAhci", "--portcount", "2", "--bootable", "on"])?;
    eprintln!("[INFO] [Hypervisor/VirtualBox] Attaching virtual disk");

    attach(program, &id, "0", "hdd", disk)?;
    eprintln!("[INFO] [Hypervisor/VirtualBox] Attaching Cloud-init Seed ISO");

    attach(program, &id, "1", "dvddrive", seed)?;
    network::configure_nat(program, &id)?;
    eprintln!("[INFO] [Hypervisor/VirtualBox] VM {id} definition completed");

    Ok(())
}

fn attach(program: &Path, id: &str, port: &str, media_type: &str, medium: &Path) -> Result<()> {
    execute(program, &["storageattach", id, "--storagectl", "SATA", "--port", port, "--device", "0", "--type", media_type, "--medium", path(medium)?])?;
    Ok(())
}

pub(super) fn state(program: &Path, id: Uuid) -> Result<VmState> {
    let id = id.to_string();
    let suffix = format!("{{{id}}}");
    let machines = execute(program, &["list", "vms"])?;

    if !machines.lines().any(|line| line.trim().ends_with(suffix.as_str())) {
        return Ok(VmState::Missing);
    }

    let info = execute(program, &["showvminfo", &id, "--machinereadable"])?;
    let state = info.lines().find_map(|line| line.strip_prefix("VMState=")).context("Cannot detect VM state")?;

    Ok(match state.trim_matches('"') {
        "running" => VmState::Running,
        "poweroff" => VmState::Stopped,
        _ => VmState::Other,
    })
}

pub(super) fn resize(program: &Path, id: Uuid, resources: Resources) -> Result<()> {
    ensure!(state(program, id)? == VmState::Stopped, "VM must be stopped");
    eprintln!("[INFO] [Hypervisor/VirtualBox] Modifying CPU and memory of VM {id}");
    execute(program, &["modifyvm", &id.to_string(), "--cpus", &resources.vcpus.to_string(), "--memory", &resources.memory_mib.to_string()])?;
    Ok(())
}

pub(super) fn delete(program: &Path, id: Uuid) -> Result<()> {
    ensure!(state(program, id)? == VmState::Stopped, "VM must be stopped");
    eprintln!("[INFO] [Hypervisor/VirtualBox] Unregistering VM {id} and deleting associated files");
    execute(program, &["unregistervm", &id.to_string(), "--delete"])?;
    Ok(())
}