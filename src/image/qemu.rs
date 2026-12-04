use anyhow::{ensure, Result};
use serde::Deserialize;
use std::{path::Path, process::Command};
use crate::command;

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

/* 	Thực thi câu lệnh QEMU */
fn execute(program: &Path, args: &[&str], path: &Path) -> Result<String> {
    command::execute(Command::new(program).args(args).arg(path), command::qemu_timeout(args))
}

/* Lấy thông tin virtual disk theo định dạng */
pub(super) fn inspect_format(program: &Path, path: &Path, format: &str) -> Result<u64> {
    let path = std::path::absolute(path)?;
    let output = execute(program, &["info", "-f", format, "--output=json"], &path)?;
    let info: QemuImageInfo = serde_json::from_str(&output)?;

    ensure!(info.format == format, "Unexpected image format");
    ensure!(info.virtual_size > 0, "Invalid virtual size");

    Ok(info.virtual_size)
}

pub(super) fn inspect(program: &Path, path: &Path) -> Result<u64> {
    inspect_format(program, path, "qcow2")
}

/* Kiểm tra tính nhất quán của disk */
pub(super) fn check_format(program: &Path, path: &Path, format: &str) -> Result<()> {
    let path = std::path::absolute(path)?;
    execute(program, &["check", "-f", format], &path)?;
    Ok(())
}

pub(super) fn check(program: &Path, path: &Path) -> Result<()> {
    check_format(program, path, "qcow2")
}

/* Ước tính dung lượng cần thiết để chuyển đổi */
pub(super) fn measure(program: &Path, source: &Path, format: &str) -> Result<u64> {
    let source = std::path::absolute(source)?;
    let output = execute(program, &["measure", "-f", format, "-O", "qcow2", "--output=json"], &source)?;
    let info: QemuMeasure = serde_json::from_str(&output)?;
    Ok(info.required)
}

/* Chuyển đổi Image sang QCOW2 */
pub(super) fn convert(program: &Path, source: &Path, target: &Path, format: &str) -> Result<()> {
    ensure!(source.is_file(), "Source image not found");
    ensure!(!target.exists(), "Target image already exists");

    let source = std::path::absolute(source)?;
    let target = std::path::absolute(target)?;

    let mut process = Command::new(program);
    process.args(["convert", "-f", format, "-O", "qcow2"]).arg(&source).arg(&target);
    command::execute(&mut process, command::DISK_TIMEOUT)?;
    ensure!(target.is_file(), "Converted image not found");

    Ok(())
}