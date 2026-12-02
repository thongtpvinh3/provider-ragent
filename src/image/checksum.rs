/***
    Chịu trách nhiệm tính toán và xác minh tính toàn vẹn của Image bằng thuật toán SHA-256
 */

use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};

const BUFFER_SIZE: usize = 64 * 1024;

/* Tính SHA-256 của toàn bộ file */
pub fn calculate_sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; BUFFER_SIZE];

    loop {
        let size = file.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        hasher.update(&buffer[..size]);
    }

    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/* So sánh checksum thực tế với checksum mong muốn */
pub fn verify_sha256(path: &Path, expected: &str) -> Result<()> {
    ensure!(expected.len() == 64 && expected.bytes().all(|c| c.is_ascii_hexdigit()), "Invalid SHA-256 checksum");

    let actual = calculate_sha256(path)?;
    ensure!(actual.eq_ignore_ascii_case(expected), "Image checksum mismatch");
    Ok(())
}
