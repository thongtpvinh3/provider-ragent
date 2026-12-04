use anyhow::{Context, Result};
use std::{path::Path, time::Instant};
use uuid::Uuid;
use crate::{compute::Agent, host};
use super::{identity, error};
use super::client::{RemoteClient, REGISTER_TIMEOUT};
use super::model::{Identity, RegistrationRequest, PROTOCOL_VERSION};

pub fn register(agent: &Agent, server: &str, token: &str) -> Result<Uuid> {
    let started = Instant::now();

    eprintln!("[INFO] [Remote/Registration] Preparing Provider Identity");
    let path = identity::prepare(agent.root())?;

    eprintln!("[INFO] [Remote/Registration] Checking Hypervisor");
    agent.driver().check()?;

    eprintln!("[INFO] [Remote/Registration] Collecting host information");
    let host = host::info(&agent.root().join("instances"))?;

    eprintln!("[INFO] [Remote/Registration] Collecting resource information");
    let resources = agent.resource_info()?;

    let request = RegistrationRequest {
        agent_version: env!("CARGO_PKG_VERSION").to_string(),
        protocol_version: PROTOCOL_VERSION,
        host,
        resources,
    };

    eprintln!("[INFO] [Remote/Registration] Agent version: {}", request.agent_version);
    eprintln!("[INFO] [Remote/Registration] Protocol version: {}", request.protocol_version);

    let client = RemoteClient::new(server, token, REGISTER_TIMEOUT)?;

    identity::begin(agent.root())?;
    eprintln!("[INFO] [Remote/Registration] Registration attempt recorded");
    eprintln!("[INFO] [Remote/Registration] Registering with Control Plane");

    let response = match client.register(&request) {
        Ok(response) => response,
        Err(error) if error::registration_rejected(&error) => {
            clear_pending(agent.root());
            return Err(error);
        }
        Err(error) => {
            eprintln!("[WARN] [Remote/Registration] Registration outcome is unknown; automatic retry disabled");
            return Err(error.context("Reconcile Provider registration with Control Plane before retrying"));
        }
    };

    let identity = Identity {
        provider_id: response.provider_id,
        access_token: response.access_token,
        control_plane_url: server.to_string(),
    };
    eprintln!("[INFO] [Remote/Registration] Assigned Provider ID: {}", identity.provider_id);
    eprintln!("[INFO] [Remote/Registration] Saving Provider Identity");

    identity::save(&path, &identity).with_context(|| format!("Provider {} registered remotely but identity could not be saved", identity.provider_id))?;
    eprintln!("[INFO] [Remote/Registration] Identity saved: {}", path.display());

    clear_pending(agent.root());
    eprintln!("[INFO] [Remote/Registration] Registration completed in {} ms", started.elapsed().as_millis());

    Ok(identity.provider_id)
}

fn clear_pending(root: &Path) {
    match identity::clear_pending(root) {
        Ok(()) => eprintln!("[INFO] [Remote/Registration] Registration attempt cleared"),
        Err(error) => eprintln!("[WARN] [Remote/Registration] Cannot clear registration attempt: {error}"),
    }
}