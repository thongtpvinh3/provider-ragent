use anyhow::{ensure, Context, Result};
use std::net::Ipv4Addr;
use uuid::Uuid;
use xmltree::Element;
use super::command::execute;

const NETWORK_NAME: &str = "default";

pub(super) fn ensure_nat() -> Result<()> {
    eprintln!("[INFO] [Hypervisor/KVM] Checking network {NETWORK_NAME}");

    let networks = execute(&["net-list", "--all", "--name"])?;
    ensure!(networks.lines().any(|name| name.trim() == NETWORK_NAME), "Default network not found");

    let xml = execute(&["net-dumpxml", NETWORK_NAME])?;
    let network = Element::parse(xml.as_bytes())?;
    let forward = network.get_child("forward").context("Missing forwarding configuration")?;

    ensure!(forward.attributes.get("mode").map(String::as_str) == Some("nat"), "Default network is not NAT");

    let active = execute(&["net-list", "--name"])?;

    if !active.lines().any(|name| name.trim() == NETWORK_NAME) {
        eprintln!("[INFO] [Hypervisor/KVM] Starting NAT network {NETWORK_NAME}");
        execute(&["net-start", NETWORK_NAME])?;
        eprintln!("[INFO] [Hypervisor/KVM] NAT network {NETWORK_NAME} started");
    } else {
        eprintln!("[INFO] [Hypervisor/KVM] NAT network {NETWORK_NAME} is already active");
    }
    Ok(())
}

pub(super) fn guest_ipv4(id: Uuid) -> Result<Vec<Ipv4Addr>> {
    let output = execute(&["domifaddr", &id.to_string(), "--source", "lease"])?;
    let mut addresses = Vec::new();

    for line in output.lines() {
        let columns: Vec<&str> = line.split_whitespace().collect();

        if columns.len() >= 4 && columns[2] == "ipv4" {
            if let Some((address, _)) = columns[3].split_once('/') {
                let ip: Ipv4Addr = address.parse()?;

                if !addresses.contains(&ip) {
                    addresses.push(ip);
                }
            }
        }
    }

    Ok(addresses)
}