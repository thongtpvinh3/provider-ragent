use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;
use crate::host::HostInfo;
use crate::resource::ResourceStatus;
use crate::compute::{CreateVmRequest, VirtualMachine};
use crate::image::ImageMetadata;
use crate::hypervisor::VmState;

pub const PROTOCOL_VERSION: u32 = 1;

/* Dữ liệu đăng kí */
#[derive(Serialize, Deserialize)]
pub struct RegistrationRequest {
    pub agent_version: String,
    pub protocol_version: u32,
    pub host: HostInfo,
    pub resources: ResourceStatus,
}

/* Provider ID và Access Token */
#[derive(Deserialize)]
pub struct RegistrationResponse {
    pub provider_id: Uuid,
    pub access_token: String,
}

/* JWT ngắn hạn cấp ở POST /session khi đi qua Agent Gateway */
#[derive(Deserialize)]
pub struct SessionResponse {
    pub access_token: String,
    pub expires_in: u64,
}

/* Danh tính Provider */
#[derive(Serialize, Deserialize)]
pub(super) struct Identity {
    pub provider_id: Uuid,
    pub access_token: String,
    pub control_plane_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WorkerState {
    Idle,
    Busy,
}

/* Trạng thái hoạt động */
#[derive(Serialize, Deserialize)]
pub struct HeartbeatRequest {
    pub provider_id: Uuid,
    pub agent_version: String,
    pub worker_state: WorkerState,
    pub current_command_id: Option<Uuid>,
    pub hypervisor_up: Option<bool>,
}

impl HeartbeatRequest {
    pub fn idle(provider_id: Uuid) -> Self {
        Self {
            provider_id,
            agent_version: env!("CARGO_PKG_VERSION").into(),
            worker_state: WorkerState::Idle,
            current_command_id: None,
            hypervisor_up: None,
        }
    }
}

/* Các loại Command khả dụng */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommandAction {
    GetHostInfo,
    GetResourceInfo,
    CreateVm,
    StartVm,
    StopVm,
    DeleteVm,
    GetVm,
    ListVms,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommandStatus {
    Pending,
    Dispatched,
    Running,
    Succeeded,
    Failed,
    Unknown,
    Cancelled,
    Expired,
}

#[derive(Serialize, Deserialize)]
pub struct RemoteCommand {
    pub command_id: Uuid,
    pub provider_id: Uuid,
    pub action: String,
    pub payload: Value,
    pub created_at: String,
    pub expires_at: String,
}

impl RemoteCommand {
    pub fn action(&self) -> anyhow::Result<CommandAction> {
        serde_json::from_value(Value::String(self.action.clone()))
            .map_err(|_| anyhow::anyhow!("Unsupported command action"))
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmptyPayload {}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VmPayload {
    pub vm_id: Uuid,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateVmPayload {
    pub vm_id: Uuid,
    pub request: CreateVmRequest,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct VmStateResult {
    pub vm_id: Uuid,
    pub state: VmState,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeleteVmResult {
    pub vm_id: Uuid,
    pub deleted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidRequest,
    UnsupportedCommand,
    InsufficientResources,
    ImageNotFound,
    VmNotFound,
    InvalidVmState,
    AgentBusy,
    HypervisorError,
    CommandTimeout,
    RecoveryRequired,
    InternalError,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CommandError {
    pub code: ErrorCode,
    pub message: String,
}

#[derive(Serialize, Deserialize)]
pub struct CommandResult {
    pub status: CommandStatus,
    pub result: Option<Value>,
    pub error: Option<CommandError>,
    pub duration_ms: u64,
}

impl CommandResult {
    pub fn succeeded(result: impl Serialize, duration_ms: u64) -> anyhow::Result<Self> {
        let result = serde_json::to_value(result)?;
        anyhow::ensure!(result.is_object() || result.is_array(), "Invalid command result");

        Ok(Self {
            status: CommandStatus::Succeeded,
            result: Some(result),
            error: None,
            duration_ms,
        })
    }

    pub fn failed(code: ErrorCode, message: String, duration_ms: u64) -> Self {
        Self {
            status: CommandStatus::Failed,
            result: None,
            error: Some(CommandError { code, message }),
            duration_ms,
        }
    }

    pub fn unknown(code: ErrorCode, message: String, duration_ms: u64) -> Self {
        Self {
            status: CommandStatus::Unknown,
            result: None,
            error: Some(CommandError { code, message }),
            duration_ms,
        }
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        let valid = match self.status {
            CommandStatus::Succeeded => self.error.is_none() && self.result.as_ref().is_some_and(|value| value.is_object() || value.is_array()),
            CommandStatus::Failed | CommandStatus::Unknown => self.result.is_none() && self.error.is_some(),
            _ => false,
        };

        anyhow::ensure!(valid, "Invalid command result");
        anyhow::ensure!(self.duration_ms <= i64::MAX as u64, "Invalid command duration");
        Ok(())
    }
}

#[derive(Serialize)]
pub struct InventorySnapshot {
    pub observed_at: String,
    pub host: HostInfo,
    pub resources: ResourceStatus,
    pub instances: Vec<VirtualMachine>,
    pub images: Vec<ImageMetadata>,
}

#[derive(Deserialize)]
pub struct ErrorResponse {
    pub code: String,
    pub message: String,
}