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
    policy.validate_request(requested)?;

    let available = info(host, allocated, policy)?.available;

    ensure!(requested.vcpus <= available.vcpus, "Insufficient vCPU");
    ensure!(requested.memory_mib <= available.memory_mib, "Insufficient memory");
    ensure!(requested.disk_gib <= available.disk_gib, "Insufficient storage");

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