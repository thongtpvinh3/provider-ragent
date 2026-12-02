use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{fs, path::Path};
use crate::host::HostInfo;
use crate::resource::{HostCapacity, ResourcePolicy};
use crate::storage;

#[derive(Debug, Deserialize)]
pub(super) struct ResourceConfig {
    pub storage_pool_gib: u64,
    #[serde(default)]
    pub policy: ResourcePolicy,
}

impl ResourceConfig {
    pub fn load(root: &Path) -> Result<Self> {
        let path = root.join("resource-policy.json");
        let config: Self = serde_json::from_slice(&fs::read(&path).with_context(|| format!("Cannot read {}", path.display()))?)?;

        ensure!(config.storage_pool_gib > 0, "Invalid storage pool");
        config.policy.validate()?;
        Ok(config)
    }

    pub fn capacity(&self, host: &HostInfo) -> Result<HostCapacity> {
        let requested = storage::gib_to_bytes(self.storage_pool_gib)?;
        let total_gib = host.disk_total_bytes as f64 / 1024f64.powi(3);

        ensure!(
            requested <= host.disk_total_bytes,
            "Storage pool exceeds filesystem capacity: configured {} GiB, total {:.2} GiB",
            self.storage_pool_gib,
            total_gib
        );

        Ok(HostCapacity {
            logical_cpus: host.cpu_cores,
            memory_mib: host.memory_total_mib,
            disk_gib: self.storage_pool_gib,
        })
    }
}