use serde::{Deserialize, Serialize};
use uuid::Uuid;

/* Xác định hệ điều hành bên trong VM */
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuestOs {
    #[default]
    Ubuntu,
    Debian,
}

/* Chính sách cấu hình network trong Guest */
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum NetworkConfig {
    #[default]
    Auto,
    Dhcp {
        mac_address: String,
    },
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GuestMonitoringConfig {
    pub provider_id: Uuid,
    pub prometheus_url: String,
    #[serde(default, skip_serializing)]
    pub bearer_token: Option<String>,
    #[serde(default)]
    pub allow_host_loopback: bool,
}

/* Toàn bộ yêu cầu khởi tạo Guest OS */
#[derive(Clone, Serialize, Deserialize)]
pub struct CloudInitConfig {
    pub instance_id: Uuid,
    pub hostname: String,
    pub ssh_public_keys: Vec<String>,
    #[serde(default)]
    pub guest_os: GuestOs,
    #[serde(default)]
    pub packages: Vec<String>,
    #[serde(default)]
    pub network: NetworkConfig,
    #[serde(default)]
    pub guest_monitoring: Option<GuestMonitoringConfig>,
    #[serde(default = "enabled")]
    pub grow_root: bool,
    #[serde(default)]
    pub guest_tailcat: Option<GuestTailcatConfig>,
}

/* Nội dung các file được sinh ra */
#[derive(Clone, Serialize)]
pub struct CloudInitFiles {
    pub metadata: String,
    pub userdata: String,
    pub network_config: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuestTailcatConfig {
    pub client_public_key: String,
    pub registration_url: String,
    pub registration_token: String,
}

fn enabled() -> bool {
    true
}

impl CloudInitConfig {
    pub fn new(instance_id: Uuid, hostname: String, ssh_public_key: String) -> Self {
        Self {
            instance_id, // UUID định danh VM
            hostname, // Hostname bên trong Guest
            ssh_public_keys: vec![ssh_public_key], // Danh sách SSH Public Key được cấp quyền
            guest_os: GuestOs::Ubuntu, // Loại hệ điều hành Guest
            packages: Vec::new(), // Danh sách phần mềm cần cài đặt thêm
            network: NetworkConfig::Auto, // Cấu hình mạng Guest
            // install_monitoring: true, // Có cài Node Exporter hay không
            guest_monitoring: None,
            grow_root: true, // Có tự động mở rộng root filesystem hay không
            guest_tailcat: None,
        }
    }
}