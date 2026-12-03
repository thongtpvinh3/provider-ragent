use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::host::HostInfo;
use crate::resource::ResourceStatus;

#[derive(Serialize)]
pub(super) struct RegistrationRequest {
    pub agent_version: String,
    pub protocol_version: u32,
    pub host: HostInfo,
    pub resources: ResourceStatus,
}

#[derive(Deserialize)]
pub(super) struct RegistrationResponse {
    pub provider_id: Uuid,
    pub access_token: String,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Identity {
    pub provider_id: Uuid,
    pub access_token: String,
    pub control_plane_url: String,
}

#[derive(Serialize)]
pub(super) struct HeartbeatRequest {
    pub provider_id: Uuid,
}