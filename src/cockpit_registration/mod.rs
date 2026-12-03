mod model;
mod client;
mod identity;
mod service;
mod heartbeat;

use anyhow::Result;
use std::path::Path;
use uuid::Uuid;

pub use service::register;
pub use heartbeat::run as run_heartbeat;

pub fn provider_id(root: &Path) -> Result<Uuid> {
    Ok(identity::load(root)?.provider_id)
}