use anyhow::{ensure, Context, Result};
use std::path::Path;
use uuid::Uuid;
use crate::command::path;
use crate::resource::Resources;
use super::{command::execute, network};
use crate::hypervisor::{VmState, VmHardware, Firmware};

pub(super) fn define(program: &Path, id: Uuid, resources: Resources, disk: &Path, seed: Option<&Path>, dir: &Path, hardware: &VmHardware) -> Result<()> {
    ensure!(state(program, id)? == VmState::Missing, "VM already exists");

    let name = format!("cc-{id}");
    let id = id.to_string();
    let os_type = hardware.virtualbox_os_type.as_deref().unwrap_or(if seed.is_some() { "Linux_64" } else { "Other_64" });
    let firmware = match hardware.firmware {
        Firmware::Bios => "bios",
        Firmware::Uefi => "efi64",
    };
    let graphics = if hardware.compatible { "vboxsvga" } else { "vmsvga" };

    eprintln!("[INFO] [Hypervisor/VirtualBox] Registering VM {id}");
    eprintln!("[INFO] [Hypervisor/VirtualBox] OS type: {os_type}");
    eprintln!("[INFO] [Hypervisor/VirtualBox] Firmware: {firmware}");

    execute(program, &["createvm", "--name", &name, "--uuid", &id, "--platform-architecture", "x86", "--ostype", os_type, "--basefolder", path(dir)?, "--register"])?;

    eprintln!("[INFO] [Hypervisor/VirtualBox] Configuring virtual hardware");
    eprintln!("[INFO] [Hypervisor/VirtualBox] CPU: {} vCPUs, RAM: {} MiB", resources.vcpus, resources.memory_mib);

    execute(program, &[
        "modifyvm", &id,
        "--cpus", &resources.vcpus.to_string(),
        "--memory", &resources.memory_mib.to_string(),
        "--firmware", firmware,
        "--acpi", "on",
        "--ioapic", "on",
        "--long-mode", "on",
        "--boot1", "disk",
        "--boot2", "none",
        "--boot3", "none",
        "--boot4", "none",
        "--graphicscontroller", graphics,
    ])?;

    eprintln!("[INFO] [Hypervisor/VirtualBox] Creating SATA controller");

    execute(program, &["storagectl", &id, "--name", "SATA", "--add", "sata", "--controller", "IntelAhci", "--portcount", "2", "--bootable", "on"])?;

    eprintln!("[INFO] [Hypervisor/VirtualBox] Attaching virtual disk");

    attach(program, &id, "0", "hdd", disk)?;

    if let Some(seed) = seed {
        eprintln!("[INFO] [Hypervisor/VirtualBox] Attaching Cloud-init Seed ISO");
        attach(program, &id, "1", "dvddrive", seed)?;
    } else {
        eprintln!("[INFO] [Hypervisor/VirtualBox] Seed ISO skipped");
    }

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