use anyhow::{ensure, Context, Result};
use std::{fs, fs::File, io, path::{Path, PathBuf}};
use std::time::Instant;
use uuid::Uuid;
use super::{metadata, userdata, network, validation, iso};
use super::model::{CloudInitConfig, CloudInitFiles};

/* sinh nội dung cấu hình */
pub fn render(config: &CloudInitConfig) -> Result<CloudInitFiles> {
    eprintln!("[INFO] [CloudInit] Validating configuration for VM {}", config.instance_id);
    eprintln!("[INFO] [CloudInit] Guest OS: {:?}", config.guest_os);

    validation::validate(config)?;

    eprintln!("[INFO] [CloudInit] Generating Guest configuration");

    let files = CloudInitFiles {
        metadata: metadata::generate(config).context("Cannot generate meta-data")?,
        userdata: userdata::generate(config).context("Cannot generate user-data")?,
        network_config: network::generate(&config.network).context("Cannot generate network-config")?,
    };

    eprintln!("[INFO] [CloudInit] Guest monitoring: {}", if config.guest_monitoring.is_some() { "enabled" } else { "disabled" });
    eprintln!("[INFO] [CloudInit] Guest Tailcat: {}", if config.guest_tailcat.is_some() { "enabled" } else { "disabled" });
    eprintln!("[INFO] [CloudInit] Custom network configuration: {}", if files.network_config.is_some() { "enabled" } else { "disabled" });
    eprintln!("[INFO] [CloudInit] Configuration generated successfully");

    Ok(files)
}

/* Tạo Seed ISO từ một cấu hình tùy chỉnh đầy đủ */
pub fn prepare(program: &Path, dir: &Path, config: &CloudInitConfig) -> Result<PathBuf> {
    let started = Instant::now();
    eprintln!("[INFO] [CloudInit] Preparing Seed ISO for VM {}", config.instance_id);

    ensure!(dir.is_dir(), "Invalid VM directory");

    let dir = std::path::absolute(dir)?;
    let target = dir.join("seed.iso");

    ensure!(!target.exists(), "Seed ISO already exists");

    let files = render(config)?;
    let staging = tempfile::tempdir_in(&dir)?;
    let source = staging.path().join("cloudinit");

    fs::create_dir(&source).context("Cannot create Cloud-init staging directory")?;
    fs::write(source.join("meta-data"), files.metadata).context("Cannot write meta-data")?;
    fs::write(source.join("user-data"), files.userdata).context("Cannot write user-data")?;

    if let Some(network) = files.network_config {
        fs::write(source.join("network-config"), network).context("Cannot write network-config")?;
    }

    eprintln!("[INFO] [CloudInit] Configuration files written");

    let seed = staging.path().join("seed.iso");
    iso::generate(program, &source, &seed)?;

    eprintln!("[INFO] [CloudInit] Saving Seed ISO");

    let mut output = tempfile::NamedTempFile::new_in(&dir)?;
    io::copy(&mut File::open(&seed)?, output.as_file_mut())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let sensitive = config.guest_monitoring.as_ref().is_some_and(|value| value.bearer_token.is_some()) || config.guest_tailcat.is_some();
        let mode = if sensitive { 0o600 } else { 0o644 };

        output.as_file().set_permissions(fs::Permissions::from_mode(mode))?;
    }

    output.as_file().sync_all()?;
    output.persist_noclobber(&target).context("Cannot save Seed ISO")?;

    eprintln!("[INFO] [CloudInit] Seed ISO saved: {}", target.display());
    eprintln!("[INFO] [CloudInit] Completed in {} ms", started.elapsed().as_millis());

    Ok(target)
}

/* Cung cấp một interface đơn giản cho nghiệp vụ cấp phát VM với cấu hình mặc định */
pub fn generate(program: &Path, dir: &Path, id: Uuid, hostname: &str, ssh_public_key: &str) -> Result<PathBuf> {
    let config = CloudInitConfig::new(id, hostname.to_string(), ssh_public_key.to_string());
    prepare(program, dir, &config)
}