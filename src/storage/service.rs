use anyhow::{ensure, Result};
use std::{fs, path::{Path, PathBuf}, time::Instant};
use super::{capacity, disk};
use super::model::DiskFormat;

pub fn prepare(program: &Path, source: &Path, dir: &Path, size_gib: u64, format: DiskFormat) -> Result<PathBuf> {
    let started = Instant::now();

    eprintln!("[INFO] [Storage] Preparing virtual disk");
    eprintln!("[INFO] [Storage] Requested capacity: {size_gib} GiB");
    eprintln!("[INFO] [Storage] Target format: {}", format.as_str());

    ensure!(source.is_file(), "Base image not found");
    ensure!(dir.is_dir(), "Invalid VM directory");

    let source = std::path::absolute(source)?;
    let dir = std::path::absolute(dir)?;
    let target = dir.join(format.file_name());
    let requested = capacity::gib_to_bytes(size_gib)?;

    ensure!(!target.exists(), "Virtual disk already exists");
    eprintln!("[INFO] [Storage] Inspecting base image");

    let base_size = disk::virtual_size(program, &source)?;
    eprintln!("[INFO] [Storage] Base image virtual size: {base_size} bytes");

    ensure!(requested >= base_size, "Requested disk is smaller than base image");

    let available = fs2::available_space(&dir)?;
    let required = capacity::required_space(size_gib, format)?;

    eprintln!("[INFO] [Storage] Required storage: {required} bytes");
    eprintln!("[INFO] [Storage] Available storage: {available} bytes");

    capacity::check_space(available, size_gib, format)?;
    eprintln!("[INFO] [Storage] Storage capacity validation passed");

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
    eprintln!("[INFO] [Storage] Verifying prepared virtual disk");

    let info = disk::inspect(program, &prepared, format)?;
    ensure!(info.virtual_size_bytes == requested, "Invalid provisioned disk size");
    ensure!(!target.exists(), "Virtual disk already exists");
    eprintln!("[INFO] [Storage] Virtual disk size: {} bytes", info.virtual_size_bytes);

    if let Some(actual) = info.actual_size_bytes {
        eprintln!("[INFO] [Storage] Physical storage usage: {actual} bytes");
    }
    eprintln!("[INFO] [Storage] Publishing virtual disk");

    fs::rename(prepared, &target)?;
    eprintln!("[INFO] [Storage] Virtual disk saved: {}", target.display());
    eprintln!("[INFO] [Storage] Disk provisioning completed in {} ms", started.elapsed().as_millis());

    Ok(target)
}