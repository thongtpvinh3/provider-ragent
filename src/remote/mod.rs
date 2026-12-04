mod model;
mod client;
mod identity;
mod registration;
mod heartbeat;

#[cfg(test)]
mod tests;

use anyhow::Result;
use std::{fs, io::ErrorKind, path::Path};
use uuid::Uuid;

pub use registration::register;
pub use heartbeat::run as run_heartbeat;

pub fn provider_id(root: &Path) -> Result<Uuid> {
    Ok(identity::load(root)?.provider_id)
}

pub(crate) fn provider_id_if_registered(root: &Path) -> Result<Option<Uuid>> {
    match fs::symlink_metadata(root.join("registration/identity.json")) {
        Ok(_) => provider_id(root).map(Some),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}