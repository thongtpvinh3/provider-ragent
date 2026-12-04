use anyhow::{ensure, Result};
use super::model::{HostCapacity, ResourceStatus, Resources};
use super::policy::ResourcePolicy;
use super::{allocation, capacity};

/* Tổng hợp toàn bộ trạng thái tài nguyên từ capacity, allocation và policy */
pub fn info(host: HostCapacity, allocated: Resources, policy: &ResourcePolicy) -> Result<ResourceStatus> {
    let allocatable = capacity::allocatable(host, policy)?;

    Ok(ResourceStatus {
        capacity: host,
        allocatable,
        allocated,
        available: allocation::available(allocatable, allocated),
        overallocated: allocation::available(allocated, allocatable),
    })
}

/* Admission Control là cơ chế quyết định một yêu cầu cấp phát VM có được chấp nhận hay không */
pub fn check(host: HostCapacity, allocated: Resources, requested: Resources, policy: &ResourcePolicy) -> Result<()> {
    eprintln!("[INFO] [Resource] Checking resource admission");
    eprintln!("[INFO] [Resource] Requested: {} vCPUs, {} MiB RAM, {} GiB Disk", requested.vcpus, requested.memory_mib, requested.disk_gib);
    eprintln!("[INFO] [Resource] CPU overcommit: {}x, minimum memory: {} MiB", policy.cpu_overcommit, policy.min_memory_mib);

    policy.validate_request(requested)?;
    let status = info(host, allocated, policy)?;
    let available = status.available;

    eprintln!("[INFO] [Resource] Host capacity: {} logical CPUs, {} MiB RAM, {} GiB Storage Pool", host.logical_cpus, host.memory_mib, host.disk_gib);
    eprintln!("[INFO] [Resource] Reserved by policy: {} logical CPUs, {} MiB RAM, {} GiB Disk", policy.reserved_logical_cpus, policy.reserved_memory_mib, policy.reserved_disk_gib);
    eprintln!("[INFO] [Resource] Allocatable: {} vCPUs, {} MiB RAM, {} GiB Disk", status.allocatable.vcpus, status.allocatable.memory_mib, status.allocatable.disk_gib);
    eprintln!("[INFO] [Resource] Allocated: {} vCPUs, {} MiB RAM, {} GiB Disk", allocated.vcpus, allocated.memory_mib, allocated.disk_gib);
    eprintln!("[INFO] [Resource] Available: {} vCPUs, {} MiB RAM, {} GiB Disk", available.vcpus, available.memory_mib, available.disk_gib);

    if status.overallocated != Resources::default() {
        eprintln!("[WARN] [Resource] Overallocated: {} vCPUs, {} MiB RAM, {} GiB Disk", status.overallocated.vcpus, status.overallocated.memory_mib, status.overallocated.disk_gib);
    }

    ensure!(requested.vcpus <= available.vcpus, "Insufficient vCPU");
    ensure!(requested.memory_mib <= available.memory_mib, "Insufficient memory");
    ensure!(requested.disk_gib <= available.disk_gib, "Insufficient storage");
    eprintln!("[INFO] [Resource] Resource admission accepted");
    Ok(())
}

/* Tính số lượng VM tối đa cùng cấu hình mà Host có thể cấp phát thêm */
pub fn max_instances(host: HostCapacity, allocated: Resources, requested: Resources, policy: &ResourcePolicy) -> Result<u64> {
    policy.validate_request(requested)?;

    let available = info(host, allocated, policy)?.available;
    let cpu = available.vcpus as u64 / requested.vcpus as u64;
    let memory = available.memory_mib / requested.memory_mib;
    let disk = available.disk_gib / requested.disk_gib;

    Ok(cpu.min(memory).min(disk))
}