use anyhow::{Context, Result};
use std::path::Path;

pub(super) struct DiskInfo {
    pub total_bytes: u64,
    pub available_bytes: u64,
}

pub(super) fn info(path: &Path) -> Result<DiskInfo> {
    Ok(DiskInfo {
        total_bytes: fs2::total_space(path).context("Cannot get total disk space")?,
        available_bytes: fs2::available_space(path).context("Cannot get available disk space")?,
    })
}