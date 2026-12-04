use anyhow::{ensure, Result};
use std::{fs, path::{Path, PathBuf}};
use super::{capacity, disk};
use super::model::DiskFormat;

pub fn prepare(program: &Path, source: &Path, dir: &Path, size_gib: u64, format: DiskFormat) -> Result<PathBuf> {
    ensure!(source.is_file(), "Base image not found");
    ensure!(dir.is_dir(), "Invalid VM directory");

    let source = std::path::absolute(source)?;
    let dir = std::path::absolute(dir)?;
    let target = dir.join(format.file_name());
    let requested = capacity::gib_to_bytes(size_gib)?;

    ensure!(!target.exists(), "Virtual disk already exists");
    ensure!(requested >= disk::virtual_size(program, &source)?, "Requested disk is smaller than base image");

    capacity::check_space(fs2::available_space(&dir)?, size_gib, format)?;

    let staging = tempfile::tempdir_in(&dir)?;
    let qcow2 = staging.path().join("disk.qcow2");

    disk::copy(program, &source, &qcow2)?;
    disk::expand(program, &qcow2, requested)?;

    let prepared = match format {
        DiskFormat::Qcow2 => qcow2,
        DiskFormat::Vdi => {
            let vdi = staging.path().join("disk.vdi");
            disk::convert(program, &qcow2, &vdi, DiskFormat::Qcow2, DiskFormat::Vdi)?;
            vdi
        }
    };

    let info = disk::inspect(program, &prepared, format)?;
    ensure!(info.virtual_size_bytes == requested, "Invalid provisioned disk size");
    ensure!(!target.exists(), "Virtual disk already exists");

    fs::rename(prepared, &target)?;
    Ok(target)
}