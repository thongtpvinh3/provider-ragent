use anyhow::{ensure, Result};
use std::net::Ipv4Addr;
use crate::command::validate_name;
use super::model::PortForwardRule;

pub fn validate_rule(rule: &PortForwardRule) -> Result<()> {
    validate_name(&rule.name)?;

    ensure!(rule.host_port > 0, "Invalid host port");
    ensure!(rule.guest_port > 0, "Invalid guest port");
    ensure!(!rule.host_ip.is_unspecified(), "Wildcard host IP is not allowed");
    ensure!(!rule.host_ip.is_multicast(), "Multicast host IP is not allowed");
    ensure!(rule.host_ip != Ipv4Addr::BROADCAST, "Broadcast host IP is not allowed");

    Ok(())
}