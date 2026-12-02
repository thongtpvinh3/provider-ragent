use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostInfo {
    pub hostname: String, // Tên máy
    pub os: String, // 	Tên và phiên bản OS
    pub kernel_version: String, // Phiên bản kernel
    pub architecture: String, // Kiến trúc CPU
    pub uptime_seconds: u64, // Thời gian Host hoạt động
    pub hypervisor: String, // Hypervisor được lựa chọn
    pub cpu_model: Option<String>, // Tên bộ xử lý
    pub cpu_cores: u32, // Số logical CPU
    pub physical_cpu_cores: Option<u32>, // Số nhân CPU vật lý
    pub memory_total_mib: u64, // Tổng RAM
    pub memory_used_mib: u64, // RAM đã sử dụng
    pub memory_available_mib: u64, // RAM khả dụng
    pub disk_total_bytes: u64, // Tổng dung lượng filesystem
    pub disk_available_bytes: u64, // Tổng dung lượng filesystem khả dụng
}