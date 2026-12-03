use anyhow::{Context, Result};
use uuid::Uuid;
use crate::{compute::Agent, host};
use super::{client, identity};
use super::model::{Identity, RegistrationRequest};

pub fn register(agent: &Agent, server: &str, token: &str) -> Result<Uuid> {
    let path = identity::prepare(agent.root())?;

    eprintln!("Checking Hypervisor");
    agent.driver().check()?;

    eprintln!("Collecting host information");
    let host = host::info(&agent.root().join("instances"))?;

    eprintln!("Collecting resource information");
    let resources = agent.resource_info()?;

    let request = RegistrationRequest {
        agent_version: env!("CARGO_PKG_VERSION").to_string(),
        protocol_version: 1,
        host,
        resources,
    };

    eprintln!("Registering with Control Plane");
    let response = client::register(server, token, &request)?;

    let identity = Identity {
        provider_id: response.provider_id,
        access_token: response.access_token,
        control_plane_url: server.to_string(),
    };

    eprintln!("Saving Provider Identity");
    identity::save(&path, &identity)
        .with_context(|| format!("Provider {} registered remotely but identity could not be saved", identity.provider_id))?;

    Ok(identity.provider_id)
}