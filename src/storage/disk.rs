use anyhow::{ensure, Result};
use serde::Deserialize;
use std::path::Path;
use crate::command::path;
use super::{model::{DiskFormat, DiskInfo}, qemu};

#[derive(Deserialize)]
struct QemuDiskInfo {
    format: String,
    #[serde(rename = "virtual-size")]
    virtual_size: u64,
    #[serde(rename = "actual-size")]
    actual_size: Option<u64>,
}

/* Truy vấn thông tin disk */
pub fn inspect(source: &Path, format: DiskFormat) -> Result<DiskInfo> {
    ensure!(source.is_file(), "Disk image not found");

    let source = std::path::absolute(source)?;
    let output = qemu::execute(&["info", "-f", format.as_str(), "--output=json", path(&source)?])?;
    let info: QemuDiskInfo = serde_json::from_str(&output)?;

    ensure!(info.format == format.as_str(), "Invalid disk format");

    Ok(DiskInfo {
        format,
        virtual_size_bytes: info.virtual_size,
        actual_size_bytes: info.actual_size,
    })
}

/* 	Lấy dung lượng ảo của QCOW2 */
pub fn virtual_size(source: &Path) -> Result<u64> {
    Ok(inspect(source, DiskFormat::Qcow2)?.virtual_size_bytes)
}

/* 	Chuyển đổi disk */
pub(super) fn convert(source: &Path, target: &Path, input: DiskFormat, output: DiskFormat) -> Result<()> {
    ensure!(source.is_file(), "Source disk not found");
    ensure!(!target.exists(), "Target disk already exists");

    qemu::execute(&["convert", "-f", input.as_str(), "-O", output.as_str(), path(source)?, path(target)?])?;
    Ok(())
}

/* Tạo bản sao QCOW2 độc lập */
pub(super) fn copy(source: &Path, target: &Path) -> Result<()> {
    convert(source, target, DiskFormat::Qcow2, DiskFormat::Qcow2)
}

/* Mở rộng dung lượng QCOW2 */
pub(super) fn expand(source: &Path, requested_bytes: u64) -> Result<()> {
    let current = virtual_size(source)?;
    ensure!(requested_bytes >= current, "Cannot shrink virtual disk");

    if requested_bytes > current {
        qemu::execute(&["resize", "-f", "qcow2", path(source)?, &requested_bytes.to_string()])?;
    }

    Ok(())
}