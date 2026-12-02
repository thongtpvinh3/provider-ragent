use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use uuid::Uuid;
use crate::hypervisor::{HypervisorType, VmState};

/* Chế độ mạng của VM */
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkMode {
    #[default]
    Nat,
}

/* Quy tắc chuyển tiếp cổng TCP */
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortForwardRule {
    pub name: String,
    #[serde(default = "default_host_ip")]
    pub host_ip: Ipv4Addr,
    pub host_port: u16,
    pub guest_port: u16,
}

fn default_host_ip() -> Ipv4Addr {
    Ipv4Addr::LOCALHOST
}

/* Thông tin kết nối mạng của VM */
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkInfo {
    pub vm_id: Uuid,
    pub hypervisor: HypervisorType,
    pub state: VmState,
    pub mode: NetworkMode,
    pub guest_ipv4: Vec<Ipv4Addr>,
    pub port_forwarding_supported: bool,
    pub port_forwards: Vec<PortForwardRule>,
}

/* Bộ đếm số Byte đã truyền và nhận */
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct NetworkCounters {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/* Tốc độ truyền và nhận dữ liệu */
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct NetworkRate {
    pub rx_bytes_per_second: f64,
    pub tx_bytes_per_second: f64,
    pub rx_mbps: f64,
    pub tx_mbps: f64,
}