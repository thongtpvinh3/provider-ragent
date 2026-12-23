use serde::{Deserialize, Serialize};

/* Định danh nền tảng ảo hóa */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HypervisorType {
    Kvm,
    VirtualBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VmState {
    Running, // VM đang hoạt động
    Stopped, // VM đã tắt
    Missing, // VM không tồn tại trong Hypervisor
    Other, // Khác
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Firmware {
    #[default]
    Bios,
    Uefi,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VmHardware {
    #[serde(default)]
    pub firmware: Firmware,
    #[serde(default)]
    pub compatible: bool,
    #[serde(default)]
    pub virtualbox_os_type: Option<String>,
}