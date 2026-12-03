use anyhow::{ensure, Context, Result};
use std::{fs, path::{Path, PathBuf}};
use tempfile::NamedTempFile;
use super::model::Identity;

pub(super) fn prepare(root: &Path) -> Result<PathBuf> {
    let directory = root.join("registration");
    fs::create_dir_all(&directory)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    }

    let path = directory.join("identity.json");
    ensure!(!path.try_exists()?, "Agent is already registered");

    Ok(path)
}

pub(super) fn save(path: &Path, identity: &Identity) -> Result<()> {
    let directory = path.parent().context("Invalid identity directory")?;
    let mut file = NamedTempFile::new_in(directory)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file().set_permissions(fs::Permissions::from_mode(0o600))?;
    }

    serde_json::to_writer_pretty(file.as_file_mut(), identity)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path)?;

    Ok(())
}

pub(super) fn load(root: &Path) -> Result<Identity> {
    let path = root.join("registration").join("identity.json");
    ensure!(path.try_exists()?, "Agent is not registered. Run register first");

    let data = fs::read(&path).context("Cannot read Provider Identity")?;
    let identity: Identity = serde_json::from_slice(&data)
        .map_err(|_| anyhow::anyhow!("Invalid Provider Identity"))?;

    ensure!(!identity.provider_id.is_nil(), "Invalid Provider ID");
    ensure!(identity.access_token.len() >= 32 && identity.access_token.len() <= 4096 && identity.access_token.bytes().all(|b| b.is_ascii_graphic()), "Invalid access token");
    ensure!(!identity.control_plane_url.trim().is_empty(), "Invalid Control Plane URL");

    Ok(identity)
}