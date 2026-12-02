use anyhow::{ensure, Result};
use std::path::Path;
use sysinfo::{System, RefreshKind, CpuRefreshKind, MemoryRefreshKind};
use super::{cpu, memory, disk, system};
use super::model::HostInfo;

pub fn info(data_dir: &Path) -> Result<HostInfo> {
    ensure!(data_dir.is_dir(), "Invalid Agent data directory");

    let refresh = RefreshKind::nothing()
        .with_cpu(CpuRefreshKind::everything())
        .with_memory(MemoryRefreshKind::everything());

    let snapshot = System::new_with_specifics(refresh);
    let system = system::info();
    let cpu = cpu::info(&snapshot);
    let memory = memory::info(&snapshot);
    let disk = disk::info(data_dir);

    ensure!(cpu.logical_cores > 0, "Cannot detect Host CPU");
    ensure!(memory.total_mib > 0, "Cannot detect Host memory");

    let disk = disk?;

    Ok(HostInfo {
        hostname: system.hostname,
        os: system.os,
        kernel_version: system.kernel_version,
        architecture: system.architecture,
        uptime_seconds: system.uptime_seconds,
        hypervisor: system.hypervisor,
        cpu_model: cpu.model,
        cpu_cores: cpu.logical_cores,
        physical_cpu_cores: cpu.physical_cores,
        memory_total_mib: memory.total_mib,
        memory_used_mib: memory.used_mib,
        memory_available_mib: memory.available_mib,
        disk_total_bytes: disk.total_bytes,
        disk_available_bytes: disk.available_bytes,
    })
}