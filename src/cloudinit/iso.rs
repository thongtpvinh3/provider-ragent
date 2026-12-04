/***
    Chịu trách nhiệm tạo Seed ISO trên Linux hoặc Windows
 */
use anyhow::{ensure, Context, Result};
use std::{fs, path::Path, process::Command, time::Instant};
use crate::command::{execute, ISO_TIMEOUT};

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

    eprintln!("[INFO] [CloudInit] Executing ISO generator: {}", program.display());

    let started = Instant::now();
    execute(&mut command, ISO_TIMEOUT).context("Seed ISO generation failed")?;

    let size = fs::metadata(&target)?.len();
    ensure!(size > 0, "Empty seed ISO");

    eprintln!("[INFO] [CloudInit] Seed ISO generated: {} bytes in {} ms", size, started.elapsed().as_millis());

    Ok(())
}