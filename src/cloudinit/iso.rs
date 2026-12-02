/***
    Chịu trách nhiệm tạo Seed ISO trên Linux hoặc Windows
 */
use anyhow::{ensure, Context, Result};
use std::{env, fs, path::{Path, PathBuf}, process::Command};

fn executable() -> PathBuf {
    if let Some(value) = env::var_os("CLOUDINIT_ISO_TOOL") {
        return PathBuf::from(value);
    }

    #[cfg(target_os = "linux")]
    {
        PathBuf::from("genisoimage")
    }

    #[cfg(target_os = "windows")]
    {
        PathBuf::from("oscdimg.exe")
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        PathBuf::new()
    }
}

pub(super) fn generate(source: &Path, target: &Path) -> Result<()> {
    ensure!(source.is_dir(), "Invalid cloud-init source directory");
    ensure!(!target.exists(), "Seed ISO already exists");

    let source = std::path::absolute(source)?;
    let target = std::path::absolute(target)?;

    let mut command = Command::new(executable());

    match std::env::consts::OS {
        "linux" => {
            command.args(["-volid", "CIDATA", "-joliet", "-rock", "-output"]).arg(&target).arg(&source);
        }
        "windows" => {
            command.args(["-j1", "-lCIDATA"]).arg(&source).arg(&target);
        }
        _ => anyhow::bail!("Unsupported operating system"),
    }

    let output = command.output().context("Cannot execute ISO generator")?;

    ensure!(output.status.success(), "ISO generation failed: {}", String::from_utf8_lossy(&output.stderr));
    ensure!(fs::metadata(&target)?.len() > 0, "Empty seed ISO");
    Ok(())
}