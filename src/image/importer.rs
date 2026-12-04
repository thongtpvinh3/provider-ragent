use anyhow::{ensure, Context, Result};
use std::{fs, fs::File, io, path::Path, time::{SystemTime, UNIX_EPOCH}};
use crate::image::validation::SourceFormat;
use super::{checksum, qemu, validation};
use super::model::{ImageFormat, ImageMetadata, ImportImageRequest};
use super::repository::ImageRepository;

const STORAGE_MARGIN: u64 = 64 * 1024 * 1024;

/* Hàm này điều phối toàn bộ quá trình Import Image */
pub(super) fn import(program: &Path, repository: &ImageRepository, request: ImportImageRequest, source: &Path) -> Result<ImageMetadata> {
    validation::validate_request(&request)?;
    ensure!(!repository.exists(&request.id)?, "Image already exists");
    ensure!(source.is_file(), "Source image not found");

    let format = validation::detect_format(source)?;

    if let Some(expected) = &request.expected_sha256 {
        checksum::verify_sha256(source, expected)?;
    }

    qemu::check_format(program, source, format.as_str())?;
    let source_virtual_size = qemu::inspect_format(program, source, format.as_str())?;

    let required = match format {
        SourceFormat::Qcow2 => fs::metadata(source)?.len(),
        SourceFormat::Vdi => qemu::measure(program, source, format.as_str())?,
    };

    let required = required.checked_add(STORAGE_MARGIN).context("Storage size overflow")?;
    let available = fs2::available_space(repository.root())?;

    ensure!(available >= required, "Insufficient storage: required {required} bytes, available {available} bytes");

    let staging = tempfile::tempdir_in(repository.root())?;
    let directory = staging.path().join("image");
    fs::create_dir(&directory)?;

    let target = directory.join("image.qcow2");

    match format {
        SourceFormat::Qcow2 => copy_image(source, &target)?,
        SourceFormat::Vdi => qemu::convert(program, source, &target, format.as_str())?,
    }

    validation::validate_qcow2(&target)?;
    qemu::check(program, &target)?;

    let virtual_size = qemu::inspect(program, &target)?;
    ensure!(virtual_size == source_virtual_size, "Virtual disk size mismatch after import");

    let file_size = fs::metadata(&target)?.len();
    let sha256 = checksum::calculate_sha256(&target)?;

    if format == SourceFormat::Qcow2 {
        if let Some(expected) = &request.expected_sha256 {
            ensure!(sha256.eq_ignore_ascii_case(expected), "Image checksum mismatch");
        }
    }

    File::options().write(true).open(&target)?.sync_all()?;

    let metadata = ImageMetadata {
        id: request.id,
        details: request.details,
        format: ImageFormat::Qcow2,
        virtual_size_bytes: virtual_size,
        file_size_bytes: file_size,
        sha256,
        created_at: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
    };

    repository.save(&directory, &metadata)?;
    repository.publish(&directory, &metadata.id)?;

    Ok(metadata)
}

/* Sao chép nội dung file và đồng bộ dữ liệu xuống filesystem */
fn copy_image(source: &Path, target: &Path) -> Result<()> {
    let mut source = File::open(source)?;
    let mut target = File::create_new(target)?;
    io::copy(&mut source, &mut target)?;
    target.sync_all()?;
    Ok(())
}
