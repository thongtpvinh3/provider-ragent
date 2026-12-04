use anyhow::{ensure, Result};
use std::net::SocketAddrV4;
use uuid::Uuid;
use crate::hypervisor::{Hypervisor, HypervisorType, VmState};
use super::model::{NetworkInfo, NetworkMode};

pub fn prepare(driver: &dyn Hypervisor, mode: NetworkMode) -> Result<()> {
    eprintln!("[INFO] [Network] Preparing {mode:?} network for {:?}", driver.kind());

    match mode {
        NetworkMode::Nat => driver.ensure_nat()?,
    }

    eprintln!("[INFO] [Network] Network preparation completed");

    Ok(())
}

pub fn info(driver: &dyn Hypervisor, id: Uuid) -> Result<NetworkInfo> {
    let state = driver.state(id)?;
    ensure!(state != VmState::Missing, "VM not found");

    let guest_ipv4 = match state {
        VmState::Running => driver.guest_ipv4(id)?,
        _ => Vec::new(),
    };

    Ok(NetworkInfo {
        vm_id: id,
        hypervisor: driver.kind(),
        state,
        mode: NetworkMode::Nat,
        guest_ipv4,
        port_forwarding_supported: driver.kind() == HypervisorType::VirtualBox,
        port_forwards: driver.port_forwards(id)?,
    })
}

pub fn tcp_endpoints(driver: &dyn Hypervisor, id: Uuid, guest_port: u16) -> Result<Vec<SocketAddrV4>> {
    eprintln!("[INFO] [Network] Resolving TCP endpoints for VM {id}, guest port {guest_port}");

    ensure!(guest_port > 0, "Invalid guest port");
    ensure!(driver.state(id)? == VmState::Running, "VM must be running");

    let endpoints: Vec<SocketAddrV4> = match driver.kind() {
        HypervisorType::Kvm => driver.guest_ipv4(id)?.into_iter()
            .map(|ip| SocketAddrV4::new(ip, guest_port))
            .collect(),

        HypervisorType::VirtualBox => driver.port_forwards(id)?.into_iter()
            .filter(|rule| rule.guest_port == guest_port)
            .map(|rule| SocketAddrV4::new(rule.host_ip, rule.host_port))
            .collect(),
    };
    eprintln!("[INFO] [Network] Found {} TCP endpoints", endpoints.len());

    for endpoint in &endpoints {
        eprintln!("[INFO] [Network] Endpoint: {endpoint}");
    }
    if endpoints.is_empty() {
        eprintln!("[WARN] [Network] No TCP endpoints found for VM {id}, guest port {guest_port}");
    }
    Ok(endpoints)
}