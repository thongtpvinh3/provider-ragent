use anyhow::{ensure, Context, Result};
use super::model::{HostCapacity, Resources};
use super::policy::ResourcePolicy;

pub fn allocatable(capacity: HostCapacity, policy: &ResourcePolicy) -> Result<Resources> {
    policy.validate()?;

    ensure!(capacity.logical_cpus > 0, "Invalid host CPU capacity");
    ensure!(capacity.memory_mib > 0, "Invalid host memory capacity");
    ensure!(capacity.logical_cpus >= policy.reserved_logical_cpus, "Invalid reserved CPU");
    ensure!(capacity.memory_mib >= policy.reserved_memory_mib, "Invalid reserved memory");
    ensure!(capacity.disk_gib >= policy.reserved_disk_gib, "Invalid reserved storage");

    let cpu = capacity.logical_cpus - policy.reserved_logical_cpus;
    let vcpus = cpu.checked_mul(policy.cpu_overcommit).context("CPU capacity overflow")?;

    Ok(Resources {
        vcpus,
        memory_mib: capacity.memory_mib - policy.reserved_memory_mib,
        disk_gib: capacity.disk_gib - policy.reserved_disk_gib,
    })
}