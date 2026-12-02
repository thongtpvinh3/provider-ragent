use anyhow::{ensure, Result};
use std::{fs::File, io::Read, path::Path};
use super::model::{ImageDetails, ImportImageRequest};

/* 	Kiểm tra ID hợp lệ trên Linux và Windows */
pub(super) fn validate_id(id: &str) -> Result<()> {
    ensure!(!id.is_empty() && id.len() <= 63, "Invalid image ID");
    ensure!(!id.starts_with('-') && !id.ends_with('-'), "Invalid image ID");
    ensure!(id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'), "Invalid image ID");
    ensure!(!matches!(id, "con" | "prn" | "aux" | "nul"), "Reserved image ID");

    let reserved = (1..=9).any(|n| id == format!("com{n}") || id == format!("lpt{n}"));
    ensure!(!reserved, "Reserved image ID");
    Ok(())
}

/* 	Kiểm tra thông tin mô tả */
pub(super) fn validate_details(details: &ImageDetails) -> Result<()> {
    ensure!(!details.name.trim().is_empty() && details.name.len() <= 128, "Invalid image name");
    ensure!(!details.os.trim().is_empty() && details.os.len() <= 64, "Invalid operating system");
    ensure!(details.architecture == "x86_64", "Unsupported architecture");
    ensure!(details.description.len() <= 2048, "Description is too long");
    Ok(())
}

/* Kiểm tra toàn bộ yêu cầu import */
pub(super) fn validate_request(request: &ImportImageRequest) -> Result<()> {
    validate_id(&request.id)?;
    validate_details(&request.details)?;

    if let Some(value) = &request.expected_sha256 {
        ensure!(value.len() == 64 && value.bytes().all(|c| c.is_ascii_hexdigit()), "Invalid SHA-256 checksum");
    }

    Ok(())
}

/* 	Kiểm tra header của file QCOW2 */
pub(super) fn validate_qcow2(path: &Path) -> Result<()> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 72];
    file.read_exact(&mut header)?;

    ensure!(&header[..4] == b"QFI\xfb", "Invalid QCOW2 magic number");

    let version = u32::from_be_bytes(header[4..8].try_into()?);
    ensure!(matches!(version, 2 | 3), "Unsupported QCOW2 version");

    let backing_offset = u64::from_be_bytes(header[8..16].try_into()?);
    let encryption = u32::from_be_bytes(header[32..36].try_into()?);
    let snapshots = u32::from_be_bytes(header[60..64].try_into()?);

    ensure!(backing_offset == 0, "Backing files are not supported");
    ensure!(encryption == 0, "Encrypted images are not supported");
    ensure!(snapshots == 0, "Images with internal snapshots are not supported");

    if version == 3 {
        let mut features = [0u8; 8];
        file.read_exact(&mut features)?;
        let incompatible = u64::from_be_bytes(features);
        ensure!(incompatible & (1 << 2) == 0, "External data files are not supported");
    }

    Ok(())
}