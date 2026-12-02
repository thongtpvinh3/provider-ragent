use anyhow::{ensure, Result};
use std::{fs, fs::File, io, path::Path, time::{SystemTime, UNIX_EPOCH}};
use super::{checksum, qemu, validation};
use super::model::{ImageFormat, ImageMetadata, ImportImageRequest};
use super::repository::ImageRepository;

/* Hàm này điều phối toàn bộ quá trình Import Image */
pub(super) fn import(repository: &ImageRepository, request: ImportImageRequest, source: &Path) -> Result<ImageMetadata> {
    validation::validate_request(&request)?;
    ensure!(!repository.exists(&request.id)?, "Image already exists");
    ensure!(source.is_file(), "Source image not found");

    validation::validate_qcow2(source)?;

    let file_size = fs::metadata(source)?.len();
    ensure!(fs2::available_space(repository.root())? >= file_size, "Insufficient storage");

    let staging = tempfile::tempdir_in(repository.root())?;
    let directory = staging.path().join("image");
    fs::create_dir(&directory)?;

    let target = directory.join("image.qcow2");
    let file_size = copy_image(source, &target)?;

    validation::validate_qcow2(&target)?;
    qemu::check(&target)?;

    let virtual_size = qemu::inspect(&target)?;
    let sha256 = checksum::calculate_sha256(&target)?;

    if let Some(expected) = &request.expected_sha256 {
        ensure!(sha256.eq_ignore_ascii_case(expected), "Image checksum mismatch");
    }

    let metadata = ImageMetadata {
        id: request.id,
        details: request.details,
        format: ImageFormat::Qcow2,
        file_size_bytes: file_size,
        virtual_size_bytes: virtual_size,
        sha256,
        created_at: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
    };

    repository.save(&directory, &metadata)?;
    repository.publish(&directory, &metadata.id)?;
    Ok(metadata)
}

/* Sao chép nội dung file và đồng bộ dữ liệu xuống filesystem */
fn copy_image(source: &Path, target: &Path) -> Result<u64> {
    let mut source = File::open(source)?;
    let mut target = File::create_new(target)?;
    let size = io::copy(&mut source, &mut target)?;
    target.sync_all()?;
    Ok(size)
}