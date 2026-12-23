pub mod model;
pub mod client;
pub mod error;

mod identity;
mod registration;
mod heartbeat;
mod connection;
mod polling;
mod executor;
mod journal;
mod runtime;
mod notify;

#[cfg(test)]
mod tests;
mod recovery;

use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::path::Path;
use uuid::Uuid;

pub use registration::register;
pub use heartbeat::run as run_heartbeat;
pub use polling::{run as run_polling, reconcile};
pub use runtime::run as run_agent;

pub fn provider_id(root: &Path) -> Result<Uuid> {
    Ok(identity::load(root)?.provider_id)
}

pub(crate) fn provider_id_if_registered(root: &Path) -> Result<Option<Uuid>> {
    if identity::registered(root)? {
        return provider_id(root).map(Some);
    }

    ensure!(!identity::pending(root)?, "Provider registration requires reconciliation");

    Ok(None)
}

pub fn registration_status(root: &Path) -> Result<Value> {
    let pending = identity::pending(root)?;
    if identity::registered(root)? {
        let identity = identity::load(root)?;
        return Ok(json!({
            "status": "REGISTERED",
            "provider_id": identity.provider_id,
            "control_plane_url": identity.control_plane_url,
            "registration_pending": pending
        }));
    }
    Ok(json!({
        "status": if pending { "RECONCILIATION_REQUIRED" } else { "UNREGISTERED" },
        "provider_id": null,
        "control_plane_url": null,
        "registration_pending": pending
    }))
}