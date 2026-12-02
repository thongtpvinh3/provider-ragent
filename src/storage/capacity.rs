use anyhow::{ensure, Context, Result};
use super::model::DiskFormat;

const GIB: u64 = 1024 * 1024 * 1024;
const DISK_MARGIN: u64 = 64 * 1024 * 1024;

/* Chuyển GiB sang Byte */
pub fn gib_to_bytes(size_gib: u64) -> Result<u64> {
    size_gib.checked_mul(GIB).context("Disk size overflow")
}

/* Ước tính dung lượng cần thiết khi provisioning */
pub fn required_space(size_gib: u64, format: DiskFormat) -> Result<u64> {
    ensure!(size_gib > 0, "Invalid disk capacity");

    let size = gib_to_bytes(size_gib)?;
    let multiplier = match format {
        DiskFormat::Qcow2 => 1,
        DiskFormat::Vdi => 2,
    };

    let required = size.checked_add(DISK_MARGIN).context("Disk size overflow")?;
    required.checked_mul(multiplier).context("Disk size overflow")
}

/* Kiểm tra dung lượng Host có đủ không */
pub fn check_space(available: u64, size_gib: u64, format: DiskFormat) -> Result<()> {
    let required = required_space(size_gib, format)?;
    ensure!(available >= required, "Insufficient storage: required {required} bytes, available {available} bytes");
    Ok(())
}

/* Tính tỷ lệ chiếm dụng vật lý so với dung lượng ảo */
pub fn utilization(actual_size: u64, virtual_size: u64) -> Result<f64> {
    ensure!(virtual_size > 0, "Invalid virtual disk size");
    Ok(actual_size as f64 / virtual_size as f64 * 100.0)
}