use anyhow::{ensure, Result};
use uuid::Uuid;
use crate::command::validate_name;
use crate::hypervisor::{Hypervisor, HypervisorType, VmState};
use super::model::PortForwardRule;
use super::validation::validate_rule;

/* Lấy danh sách forwarding rule của VM */
pub fn list(driver: &dyn Hypervisor, id: Uuid) -> Result<Vec<PortForwardRule>> {
    ensure!(driver.state(id)? != VmState::Missing, "VM not found");
    driver.port_forwards(id)
}

/* Kiểm tra và tạo forwarding rule */
pub fn add(driver: &dyn Hypervisor, id: Uuid, rule: &PortForwardRule) -> Result<()> {
    validate_rule(rule)?;

    ensure!(driver.kind() == HypervisorType::VirtualBox, "Port forwarding is not supported by this backend");
    ensure!(driver.state(id)? == VmState::Stopped, "VM must be stopped");

    let rules = driver.port_forwards(id)?;

    ensure!(!rules.iter().any(|item| item.name == rule.name), "Forwarding rule already exists");
    ensure!(!rules.iter().any(|item| item.host_ip == rule.host_ip && item.host_port == rule.host_port), "Host port already configured");

    driver.add_port_forward(id, rule)
}

/* Xóa forwarding rule theo tên */
pub fn remove(driver: &dyn Hypervisor, id: Uuid, name: &str) -> Result<()> {
    validate_name(name)?;

    ensure!(driver.kind() == HypervisorType::VirtualBox, "Port forwarding is not supported by this backend");
    ensure!(driver.state(id)? == VmState::Stopped, "VM must be stopped");
    ensure!(driver.port_forwards(id)?.iter().any(|rule| rule.name == name), "Forwarding rule not found");

    driver.remove_port_forward(id, name)
}