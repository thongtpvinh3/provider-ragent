use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use super::model::Resources;

/* Overcommit cho phép tổng tài nguyên logic đã cấp phát lớn hơn năng lực tài nguyên vật lý */
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourcePolicy {
    pub cpu_overcommit: u32,
    pub reserved_logical_cpus: u32,
    pub reserved_memory_mib: u64,
    pub reserved_disk_gib: u64,
    pub min_memory_mib: u64,
}

impl Default for ResourcePolicy {
    fn default() -> Self {
        Self {
            cpu_overcommit: 1,
            reserved_logical_cpus: 0,
            reserved_memory_mib: 1024,
            reserved_disk_gib: 0,
            min_memory_mib: 512,
        }
    }
}

impl ResourcePolicy {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.cpu_overcommit >= 1, "Invalid CPU overcommit ratio");
        ensure!(self.min_memory_mib > 0, "Invalid minimum memory");
        Ok(())
    }

    pub fn validate_request(&self, requested: Resources) -> Result<()> {
        self.validate()?;
        ensure!(requested.vcpus > 0, "Invalid vCPU count");
        ensure!(requested.memory_mib >= self.min_memory_mib, "Insufficient requested memory");
        ensure!(requested.disk_gib > 0, "Invalid disk capacity");
        Ok(())
    }
}