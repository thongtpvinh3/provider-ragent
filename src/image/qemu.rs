use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{env, path::{Path, PathBuf}, process::Command};

#[derive(Deserialize)]
struct QemuImageInfo {
    format: String,
    #[serde(rename = "virtual-size")]
    virtual_size: u64,
}

#[derive(Deserialize)]
struct QemuMeasure {
    required: u64,
}

/* Xác định vị trí của qemu-img */
pub(super) fn executable() -> PathBuf {
    if let Some(value) = env::var_os("QEMU_IMG_PATH") {
        return PathBuf::from(value);
    }

    if cfg!(windows) {
        PathBuf::from("qemu-img.exe")
    } else {
        PathBuf::from("qemu-img")
    }
}

/* 	Thực thi câu lệnh QEMU */
fn execute(args: &[&str], path: &Path) -> Result<String> {
    let output = Command::new(executable()).args(args).arg(path).output().context("Cannot execute qemu-img")?;
    ensure!(output.status.success(), "qemu-img failed: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/* Lấy thông tin virtual disk theo định dạng */
pub(super) fn inspect_format(path: &Path, format: &str) -> Result<u64> {
    let path = std::path::absolute(path)?;
    let output = execute(&["info", "-f", format, "--output=json"], &path)?;
    let info: QemuImageInfo = serde_json::from_str(&output)?;

    ensure!(info.format == format, "Unexpected image format");
    ensure!(info.virtual_size > 0, "Invalid virtual size");
    Ok(info.virtual_size)
}

pub(super) fn inspect(path: &Path) -> Result<u64> {
    inspect_format(path, "qcow2")
}

/* Kiểm tra tính nhất quán của disk */
pub(super) fn check_format(path: &Path, format: &str) -> Result<()> {
    let path = std::path::absolute(path)?;
    execute(&["check", "-f", format], &path)?;
    Ok(())
}

pub(super) fn check(path: &Path) -> Result<()> {
    check_format(path, "qcow2")
}

/* Ước tính dung lượng cần thiết để chuyển đổi */
pub(super) fn measure(source: &Path, format: &str) -> Result<u64> {
    let source = std::path::absolute(source)?;
    let output = execute(&["measure", "-f", format, "-O", "qcow2", "--output=json"], &source)?;
    let info: QemuMeasure = serde_json::from_str(&output)?;
    Ok(info.required)
}

/* Chuyển đổi Image sang QCOW2 */
pub(super) fn convert(source: &Path, target: &Path, format: &str) -> Result<()> {
    ensure!(source.is_file(), "Source image not found");
    ensure!(!target.exists(), "Target image already exists");

    let source = std::path::absolute(source)?;
    let target = std::path::absolute(target)?;

    let output = Command::new(executable())
        .args(["convert", "-f", format, "-O", "qcow2"])
        .arg(&source).arg(&target).output().context("Cannot convert image")?;

    ensure!(output.status.success(), "Image conversion failed: {}", String::from_utf8_lossy(&output.stderr));
    ensure!(target.is_file(), "Converted image not found");

    Ok(())
}