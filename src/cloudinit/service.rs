use anyhow::{ensure, Result};
use std::{fs, fs::File, io, path::{Path, PathBuf}};
use uuid::Uuid;
use super::{metadata, userdata, network, validation, iso};
use super::model::{CloudInitConfig, CloudInitFiles};

/* sinh nội dung cấu hình */
pub fn render(config: &CloudInitConfig) -> Result<CloudInitFiles> {
    validation::validate(config)?;

    Ok(CloudInitFiles {
        metadata: metadata::generate(config)?,
        userdata: userdata::generate(config)?,
        network_config: network::generate(&config.network)?,
    })
}

/* Tạo Seed ISO từ một cấu hình tùy chỉnh đầy đủ */
pub fn prepare(program: &Path, dir: &Path, config: &CloudInitConfig) -> Result<PathBuf> {
    ensure!(dir.is_dir(), "Invalid VM directory");

    let dir = std::path::absolute(dir)?;
    let target = dir.join("seed.iso");

    ensure!(!target.exists(), "Seed ISO already exists");

    let files = render(config)?;
    let staging = tempfile::tempdir_in(&dir)?;
    let source = staging.path().join("cloudinit");

    fs::create_dir(&source)?;
    fs::write(source.join("meta-data"), files.metadata)?;
    fs::write(source.join("user-data"), files.userdata)?;

    if let Some(network) = files.network_config {
        fs::write(source.join("network-config"), network)?;
    }

    let seed = staging.path().join("seed.iso");
    iso::generate(program, &source, &seed)?;

    let mut output = tempfile::NamedTempFile::new_in(&dir)?;
    io::copy(&mut File::open(&seed)?, output.as_file_mut())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let sensitive = config.guest_monitoring.as_ref().is_some_and(|value| value.bearer_token.is_some());
        let mode = if sensitive { 0o600 } else { 0o644 };

        output.as_file().set_permissions(fs::Permissions::from_mode(mode))?;
    }

    output.as_file().sync_all()?;
    output.persist_noclobber(&target)?;

    Ok(target)
}

/* Cung cấp một interface đơn giản cho nghiệp vụ cấp phát VM với cấu hình mặc định */
pub fn generate(program: &Path, dir: &Path, id: Uuid, hostname: &str, ssh_public_key: &str) -> Result<PathBuf> {
    let config = CloudInitConfig::new(id, hostname.to_string(), ssh_public_key.to_string());
    prepare(program, dir, &config)
}