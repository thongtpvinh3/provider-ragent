use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::resource::Resources;
use crate::network::{NetworkMode, PortForwardRule};
use crate::hypervisor::{VmHardware, VmState};
use crate::cloudinit::GuestTailcatConfig;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuestInit {
    #[default]
    CloudInit,
    None,
}

/* Dữ liệu đầu vào khi yêu cầu tạo VM */
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateVmRequest {
    pub name: String,
    pub image: String,
    pub resources: Resources,
    pub ssh_public_key: String,
    #[serde(default)]
    pub network: NetworkMode,
    #[serde(default)]
    pub packages: Vec<String>, // Danh sách phần mềm cần cài bằng cloud-init
    #[serde(default)]
    pub port_forwards: Vec<PortForwardRule>, // Danh sách forwarding rule khi tạo VM
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest_tailcat: Option<GuestTailcatConfig>,
    #[serde(default)]
    pub guest_init: GuestInit,
    #[serde(default)]
    pub hardware: VmHardware,
}

impl CreateVmRequest {
    pub fn managed(&self) -> bool {
        self.guest_init == GuestInit::CloudInit
    }
}

/* Thông tin cấu hình VM được lưu trên ổ đĩa */
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VmRecord {
    pub id: Uuid,
    pub request: CreateVmRequest,
    #[serde(default)]
    pub provisioning_complete: bool, // Xác nhận quá trình cấp phát trên Host đã hoàn tất
}

/* Thông tin VM kết hợp trạng thái thực tế từ Hypervisor */
#[derive(Debug, Serialize)]
pub struct VirtualMachine {
    #[serde(flatten)]
    pub record: VmRecord,
    pub state: VmState,
}