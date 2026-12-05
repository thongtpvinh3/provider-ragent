use anyhow::{ensure, Context, Result};
use std::{fs, fs::File, io, path::Path, time::{Instant, SystemTime, UNIX_EPOCH}};
use crate::image::validation::SourceFormat;
use super::{checksum, qemu, validation};
use super::model::{ImageFormat, ImageMetadata, ImportImageRequest};
use super::repository::ImageRepository;

const STORAGE_MARGIN: u64 = 64 * 1024 * 1024;

/* Hàm này điều phối toàn bộ quá trình Import Image */
pub(super) fn import(program: &Path, repository: &ImageRepository, request: ImportImageRequest, source: &Path) -> Result<ImageMetadata> {
    let started = Instant::now();

    validation::validate_request(&request)?;
    ensure!(!repository.exists(&request.id)?, "Image already exists");
    ensure!(source.is_file(), "Source image not found");
    eprintln!("[INFO] [Image] Importing {}", request.id);

    let format = validation::detect_format(source)?;
    eprintln!("[INFO] [Image] Source format: {}", format.as_str());

    if let Some(expected) = &request.expected_sha256 {
        eprintln!("[INFO] [Image] Verifying source SHA-256 checksum");
        checksum::verify_sha256(source, expected)?;
        eprintln!("[INFO] [Image] Source checksum verified");
    }
    eprintln!("[INFO] [Image] Checking source image integrity");

    qemu::check_format(program, source, format.as_str())?;
    let source_virtual_size = qemu::inspect_format(program, source, format.as_str())?;
    eprintln!("[INFO] [Image] Source virtual size: {} bytes", source_virtual_size);

    let required = match format {
        SourceFormat::Qcow2 => fs::metadata(source)?.len(),
        SourceFormat::Vdi => qemu::measure(program, source, format.as_str())?,
    };

    let required = required.checked_add(STORAGE_MARGIN).context("Storage size overflow")?;
    let available = fs2::available_space(repository.root())?;

    eprintln!("[INFO] [Image] Required storage: {} bytes", required);
    eprintln!("[INFO] [Image] Available storage: {} bytes", available);

    ensure!(available >= required, "Insufficient storage: required {required} bytes, available {available} bytes");

    let staging = tempfile::tempdir_in(repository.root())?;
    let directory = staging.path().join("image");
    fs::create_dir(&directory)?;

    let target = directory.join("image.qcow2");

    match format {
        SourceFormat::Qcow2 => {
            eprintln!("[INFO] [Image] Copying QCOW2 image");
            copy_image(source, &target)?;
        }
        SourceFormat::Vdi => {
            eprintln!("[INFO] [Image] Converting VDI to QCOW2");
            qemu::convert(program, source, &target, format.as_str())?;
        }
    }
    eprintln!("[INFO] [Image] Validating imported QCOW2 image");

    validation::validate_qcow2(&target)?;
    qemu::check(program, &target)?;

    let virtual_size = qemu::inspect(program, &target)?;
    ensure!(virtual_size == source_virtual_size, "Virtual disk size mismatch after import");

    let file_size = fs::metadata(&target)?.len();
    eprintln!("[INFO] [Image] Calculating imported image SHA-256 checksum");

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
        capabilities: request.capabilities,
    };

    eprintln!("[INFO] [Image] Capabilities: {:?}", metadata.capabilities);
    
    eprintln!("[INFO] [Image] Saving image metadata");
    repository.save(&directory, &metadata)?;

    eprintln!("[INFO] [Image] Publishing image {}", metadata.id);
    repository.publish(&directory, &metadata.id)?;

    eprintln!("[INFO] [Image] Imported file size: {} bytes", metadata.file_size_bytes);
    eprintln!("[INFO] [Image] Image {} imported successfully in {} ms", metadata.id, started.elapsed().as_millis());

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
