mod command;
mod machine;
mod lifecycle;
mod network;

use anyhow::Result;
use std::path::Path;
use uuid::Uuid;
use crate::resource::Resources;
use crate::storage::DiskFormat;
use super::{Hypervisor, HypervisorType, VmState};
use std::net::Ipv4Addr;
use crate::network::PortForwardRule;

pub struct VirtualBox;

impl Hypervisor for VirtualBox {

    fn kind(&self) -> HypervisorType {
        HypervisorType::VirtualBox
    }

    fn check(&self) -> Result<()> {
        command::execute(&["list", "vms"])?;
        Ok(())
    }

    fn disk_format(&self) -> DiskFormat {
        DiskFormat::Vdi
    }

    fn ensure_nat(&self) -> Result<()> {
        network::ensure_nat()
    }

    fn define(&self, id: Uuid, resources: Resources, disk: &Path, seed: &Path, dir: &Path) -> Result<()> {
        machine::define(id, resources, disk, seed, dir)
    }

    fn state(&self, id: Uuid) -> Result<VmState> {
        machine::state(id)
    }

    fn resize(&self, id: Uuid, resources: Resources) -> Result<()> {
        machine::resize(id, resources)
    }

    fn delete(&self, id: Uuid) -> Result<()> {
        machine::delete(id)
    }

    fn start(&self, id: Uuid) -> Result<()> {
        lifecycle::start(id)
    }

    fn stop(&self, id: Uuid) -> Result<()> {
        lifecycle::stop(id)
    }

    fn guest_ipv4(&self, id: Uuid) -> Result<Vec<Ipv4Addr>> {
        network::guest_ipv4(id)
    }

    fn port_forwards(&self, id: Uuid) -> Result<Vec<PortForwardRule>> {
        network::port_forwards(id)
    }

    fn add_port_forward(&self, id: Uuid, rule: &PortForwardRule) -> Result<()> {
        network::add_port_forward(id, rule)
    }

    fn remove_port_forward(&self, id: Uuid, name: &str) -> Result<()> {
        network::remove_port_forward(id, name)
    }

    fn enable_host_loopback(&self, id: Uuid) -> Result<()> {
        anyhow::ensure!(self.state(id)? == VmState::Stopped, "VM must be stopped");
        command::execute(&["modifyvm", &id.to_string(), "--nat-localhostreachable1", "on"])?;
        Ok(())
    }
}