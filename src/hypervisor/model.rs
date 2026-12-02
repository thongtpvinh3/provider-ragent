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