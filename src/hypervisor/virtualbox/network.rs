use anyhow::{ensure, Context, Result};
use std::net::Ipv4Addr;
use uuid::Uuid;
use crate::network::PortForwardRule;
use super::command::execute;

const RULE_PREFIX: &str = "cc-";

/* Tương ứng lệnh: list vms */
pub(super) fn ensure_nat() -> Result<()> {
    execute(&["list", "vms"])?;
    Ok(())
}

/* Tương ứng lệnh: modifyvm --nic1 nat */
pub(super) fn configure_nat(id: &str) -> Result<()> {
    execute(&["modifyvm", id, "--nic1", "nat", "--nic-type1", "82540EM", "--cable-connected1", "on"])?;
    Ok(())
}

/* Tương ứng lệnh: guestproperty get */
pub(super) fn guest_ipv4(id: Uuid) -> Result<Vec<Ipv4Addr>> {
    let output = execute(&["guestproperty", "get", &id.to_string(), "/VirtualBox/GuestInfo/Net/0/V4/IP"])?;

    match output.strip_prefix("Value:") {
        Some(value) => Ok(vec![value.trim().parse()?]),
        None => Ok(Vec::new()),
    }
}

/* Tương ứng lệnh: showvminfo --machinereadable */
pub(super) fn port_forwards(id: Uuid) -> Result<Vec<PortForwardRule>> {
    let output = execute(&["showvminfo", &id.to_string(), "--machinereadable"])?;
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

/* Tương ứng lệnh: modifyvm --nat-pf1 */
pub(super) fn add_port_forward(id: Uuid, rule: &PortForwardRule) -> Result<()> {
    let value = format!("{RULE_PREFIX}{},tcp,{},{},,{}", rule.name, rule.host_ip, rule.host_port, rule.guest_port);
    execute(&["modifyvm", &id.to_string(), "--nat-pf1", &value])?;
    Ok(())
}

/* Tương ứng lệnh: modifyvm --nat-pf1 delete */
pub(super) fn remove_port_forward(id: Uuid, name: &str) -> Result<()> {
    let name = format!("{RULE_PREFIX}{name}");
    execute(&["modifyvm", &id.to_string(), "--nat-pf1", "delete", &name])?;
    Ok(())
}