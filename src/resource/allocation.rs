use anyhow::{Context, Result};
use super::model::Resources;

/* Tính tổng tài nguyên của một tập hợp VM. */
pub fn sum(allocations: impl IntoIterator<Item = Resources>) -> Result<Resources> {
    let mut total = Resources::default();

    for item in allocations {
        total.vcpus = total.vcpus.checked_add(item.vcpus).context("CPU allocation overflow")?;
        total.memory_mib = total.memory_mib.checked_add(item.memory_mib).context("Memory allocation overflow")?;
        total.disk_gib = total.disk_gib.checked_add(item.disk_gib).context("Storage allocation overflow")?;
    }

    Ok(total)
}

/* Tính lượng tài nguyên còn có thể cam kết cấp phát. */
pub fn available(capacity: Resources, allocated: Resources) -> Resources {
    Resources {
        vcpus: capacity.vcpus.saturating_sub(allocated.vcpus),
        memory_mib: capacity.memory_mib.saturating_sub(allocated.memory_mib),
        disk_gib: capacity.disk_gib.saturating_sub(allocated.disk_gib),
    }
}