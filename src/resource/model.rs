use serde::{Deserialize, Serialize};

/* Biểu diễn một tập hợp tài nguyên có thể được yêu cầu hoặc cấp phát */
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resources {
    pub vcpus: u32,
    pub memory_mib: u64,
    pub disk_gib: u64,
}

/* Biểu diễn năng lực tài nguyên làm cơ sở cấp phát của Host. */
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct HostCapacity {
    pub logical_cpus: u32,
    pub memory_mib: u64,
    pub disk_gib: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ResourceStatus {
    pub capacity: HostCapacity, // Năng lực tài nguyên ban đầu
    pub allocatable: Resources, // Năng lực cấp phát theo policy
    pub allocated: Resources, // Tài nguyên đã cấp phát
    pub available: Resources, // Tài nguyên còn có thể cấp phát
    pub overallocated: Resources, // Tài nguyên đã cấp phát vượt giới hạn
}