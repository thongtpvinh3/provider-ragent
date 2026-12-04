use anyhow::{ensure, Context, Result};
use std::{fs, fs::OpenOptions, io::ErrorKind, path::{Path, PathBuf}};
use tempfile::NamedTempFile;
use super::client;
use super::model::Identity;

fn exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn registered(root: &Path) -> Result<bool> {
    exists(&root.join("registration/identity.json"))
}

pub(super) fn pending(root: &Path) -> Result<bool> {
    exists(&root.join("registration/registration.pending"))
}

pub(super) fn prepare(root: &Path) -> Result<PathBuf> {
    let directory = root.join("registration");
    fs::create_dir_all(&directory)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    }

    ensure!(!registered(root)?, "Agent is already registered");
    ensure!(!pending(root)?, "Previous registration outcome is unknown; reconciliation required");

    Ok(directory.join("identity.json"))
}

pub(super) fn begin(root: &Path) -> Result<()> {
    let path = root.join("registration/registration.pending");
    let file = OpenOptions::new().write(true).create_new(true).open(path)?;

    file.sync_all()?;

    Ok(())
}

pub(super) fn clear_pending(root: &Path) -> Result<()> {
    let path = root.join("registration/registration.pending");

    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn validate(identity: &Identity) -> Result<()> {
    ensure!(!identity.provider_id.is_nil(), "Invalid Provider ID");
    client::validate_access_token(&identity.access_token)?;
    client::endpoint(&identity.control_plane_url, "heartbeat")?;

    Ok(())
}

pub(super) fn save(path: &Path, identity: &Identity) -> Result<()> {
    validate(identity)?;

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
    let path = root.join("registration/identity.json");

    ensure!(registered(root)?, "Agent is not registered. Run register first");
    ensure!(fs::symlink_metadata(&path)?.is_file(), "Invalid Provider Identity file");

    let data = fs::read(&path).context("Cannot read Provider Identity")?;
    let identity: Identity = serde_json::from_slice(&data)
        .map_err(|_| anyhow::anyhow!("Invalid Provider Identity"))?;

    validate(&identity)?;

    Ok(identity)
}