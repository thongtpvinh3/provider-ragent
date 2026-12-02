use anyhow::{ensure, Context, Result};
use std::{path::Path, process::Command};

pub fn run(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program).args(args).env("LC_ALL", "C").output()
        .with_context(|| format!("Cannot execute {program}"))?;
    ensure!(output.status.success(), "{}: {}", program, String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn path(value: &Path) -> Result<&str> {
    value.to_str().context("Invalid path")
}

pub fn validate_name(name: &str) -> Result<()> {
    ensure!(!name.is_empty() && name.len() <= 63, "Invalid name length");
    ensure!(!name.starts_with('-') && !name.ends_with('-'), "Invalid name");
    ensure!(name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'), "Invalid name");
    Ok(())
}