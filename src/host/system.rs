use sysinfo::System;

pub(super) struct SystemInfo {
    pub hostname: String,
    pub os: String,
    pub kernel_version: String,
    pub architecture: String,
    pub uptime_seconds: u64,
    pub hypervisor: String,
}

pub(super) fn info() -> SystemInfo {
    SystemInfo {
        hostname: System::host_name().unwrap_or_default(),
        os: System::long_os_version().or_else(System::name).unwrap_or_default(),
        kernel_version: System::kernel_version().unwrap_or_default(),
        architecture: std::env::consts::ARCH.to_string(),
        uptime_seconds: System::uptime(),
        hypervisor: hypervisor(),
    }
}

/* Chỉ hỗ trợ 2 Hypervisor này thôi */
/* 	Xác định loại Hypervisor được lựa chọn theo OS */
fn hypervisor() -> String {
    match crate::hypervisor::detect().map(|driver| driver.kind()) {
        Ok(crate::hypervisor::HypervisorType::Kvm) => "KVM".to_string(),
        Ok(crate::hypervisor::HypervisorType::VirtualBox) => "VirtualBox".to_string(),
        Err(_) => "Unsupported".to_string(),
    }
}