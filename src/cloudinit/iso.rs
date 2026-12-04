/***
    Chịu trách nhiệm tạo Seed ISO trên Linux hoặc Windows
 */
use anyhow::{ensure, Context, Result};
use std::{fs, path::Path, process::Command};

pub(super) fn generate(program: &Path, source: &Path, target: &Path) -> Result<()> {
    ensure!(source.is_dir(), "Invalid cloud-init source directory");
    ensure!(!target.exists(), "Seed ISO already exists");

    let source = std::path::absolute(source)?;
    let target = std::path::absolute(target)?;
    let mut command = Command::new(program);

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