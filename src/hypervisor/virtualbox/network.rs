use anyhow::{ensure, Context, Result};
use std::{net::Ipv4Addr, path::Path};
use uuid::Uuid;
use crate::network::PortForwardRule;
use super::command::execute;

const RULE_PREFIX: &str = "cc-";

pub(super) fn ensure_nat(program: &Path) -> Result<()> {
    eprintln!("[INFO] [Hypervisor/VirtualBox] Checking VirtualBox accessibility before NAT configuration");
    execute(program, &["list", "vms"])?;
    Ok(())
}

pub(super) fn configure_nat(program: &Path, id: &str) -> Result<()> {
    eprintln!("[INFO] [Hypervisor/VirtualBox] Configuring NAT adapter for VM {id}");
    execute(program, &["modifyvm", id, "--nic1", "nat", "--nic-type1", "82540EM", "--cable-connected1", "on"])?;
    eprintln!("[INFO] [Hypervisor/VirtualBox] NAT adapter configured for VM {id}");
    Ok(())
}

pub(super) fn guest_ipv4(program: &Path, id: Uuid) -> Result<Vec<Ipv4Addr>> {
    let output = execute(program, &["guestproperty", "get", &id.to_string(), "/VirtualBox/GuestInfo/Net/0/V4/IP"])?;

    match output.strip_prefix("Value:") {
        Some(value) => Ok(vec![value.trim().parse()?]),
        None => Ok(Vec::new()),
    }
}

pub(super) fn port_forwards(program: &Path, id: Uuid) -> Result<Vec<PortForwardRule>> {
    let output = execute(program, &["showvminfo", &id.to_string(), "--machinereadable"])?;
    let mut rules = Vec::new();

    ensure!(output.lines().any(|line| line == "nic1=\"nat\""), "NIC 1 is not configured for NAT");

    for line in output.lines().filter(|line| line.starts_with("Forwarding(")) {
        let (_, value) = line.split_once('=').context("Invalid forwarding rule")?;
        let fields: Vec<&str> = value.trim_matches('"').split(',').collect();

        ensure!(fields.len() == 6, "Invalid forwarding rule format");

        if let Some(name) = fields[0].strip_prefix(RULE_PREFIX) {
            ensure!(fields[1] == "tcp" && fields[4].is_empty(), "Unsupported managed forwarding rule");

            rules.push(PortForwardRule {
                name: name.to_string(),
                host_ip: fields[2].parse()?,
                host_port: fields[3].parse()?,
                guest_port: fields[5].parse()?,
            });
        }
    }

    Ok(rules)
}

pub(super) fn add_port_forward(program: &Path, id: Uuid, rule: &PortForwardRule) -> Result<()> {
    let value = format!("{RULE_PREFIX}{},tcp,{},{},,{}", rule.name, rule.host_ip, rule.host_port, rule.guest_port);
    eprintln!("[INFO] [Hypervisor/VirtualBox] Adding NAT forwarding rule {:?} to VM {id}", rule.name);
    execute(program, &["modifyvm", &id.to_string(), "--nat-pf1", &value])?;
    Ok(())
}

pub(super) fn remove_port_forward(program: &Path, id: Uuid, name: &str) -> Result<()> {
    let name = format!("{RULE_PREFIX}{name}");
    eprintln!("[INFO] [Hypervisor/VirtualBox] Removing NAT forwarding rule {name:?} from VM {id}");
    execute(program, &["modifyvm", &id.to_string(), "--nat-pf1", "delete", &name])?;
    Ok(())
}