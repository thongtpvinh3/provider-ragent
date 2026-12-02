use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{env, path::{Path, PathBuf}, process::Command};

#[derive(Deserialize)]
struct QemuImageInfo {
    format: String,
    #[serde(rename = "virtual-size")]
    virtual_size: u64,
}

/* Xác định vị trí của qemu-img */
pub(super) fn executable() -> PathBuf {
    if let Some(value) = env::var_os("QEMU_IMG_PATH") {
        return PathBuf::from(value);
    }

    #[cfg(target_os = "windows")]
    {
        let path = PathBuf::from(r"C:\Program Files\qemu\qemu-img.exe");
        if path.is_file() {
            return path;
        }
        PathBuf::from("qemu-img.exe")
    }

    #[cfg(not(target_os = "windows"))]
    {
        PathBuf::from("qemu-img")
    }
}

/* 	Thực thi câu lệnh QEMU */
fn execute(args: &[&str], path: &Path) -> Result<String> {
    let output = Command::new(executable()).args(args).arg(path).output().context("Cannot execute qemu-img")?;
    ensure!(output.status.success(), "qemu-img failed: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/* 	Kiểm tra định dạng và lấy dung lượng ảo */
pub(super) fn inspect(path: &Path) -> Result<u64> {
    let path = std::path::absolute(path)?;
    let output = execute(&["info", "-f", "qcow2", "--output=json"], &path)?;
    let info: QemuImageInfo = serde_json::from_str(&output)?;

    ensure!(info.format == "qcow2", "Unsupported image format");
    ensure!(info.virtual_size > 0, "Invalid virtual size");
    Ok(info.virtual_size)
}

/* Kiểm tra tính nhất quán của cấu trúc QCOW2 */
pub(super) fn check(path: &Path) -> Result<()> {
    let path = std::path::absolute(path)?;
    execute(&["check", "-f", "qcow2"], &path)?;
    Ok(())
}