mod command;
mod machine;
mod lifecycle;
mod network;

use anyhow::Result;
use std::{net::Ipv4Addr, path::Path};
use uuid::Uuid;
use crate::resource::Resources;
use crate::storage::DiskFormat;
use crate::network::PortForwardRule;
use crate::tools::Tools;
use super::{Hypervisor, HypervisorType, VmState, VmHardware};

pub struct VirtualBox {
    tools: Tools,
}

impl VirtualBox {
    pub fn new(tools: Tools) -> Self {
        Self { tools }
    }
}

impl Hypervisor for VirtualBox {
    fn kind(&self) -> HypervisorType {
        HypervisorType::VirtualBox
    }

    fn check(&self) -> Result<()> {
        command::execute(&self.tools.vbox_manage()?, &["list", "vms"])?;
        Ok(())
    }

    fn disk_format(&self) -> DiskFormat {
        DiskFormat::Vdi
    }

    fn ensure_nat(&self) -> Result<()> {
        network::ensure_nat(&self.tools.vbox_manage()?)
    }

    fn define(&self, id: Uuid, resources: Resources, disk: &Path, seed: Option<&Path>, dir: &Path, hardware: &VmHardware) -> Result<()> {
        machine::define(&self.tools.vbox_manage()?, id, resources, disk, seed, dir, hardware)
    }

    fn state(&self, id: Uuid) -> Result<VmState> {
        machine::state(&self.tools.vbox_manage()?, id)
    }

    fn resize(&self, id: Uuid, resources: Resources) -> Result<()> {
        machine::resize(&self.tools.vbox_manage()?, id, resources)
    }

    fn delete(&self, id: Uuid) -> Result<()> {
        machine::delete(&self.tools.vbox_manage()?, id)
    }

    fn start(&self, id: Uuid) -> Result<()> {
        lifecycle::start(&self.tools.vbox_manage()?, id)
    }

    fn stop(&self, id: Uuid) -> Result<()> {
        lifecycle::stop(&self.tools.vbox_manage()?, id)
    }

    fn guest_ipv4(&self, id: Uuid) -> Result<Vec<Ipv4Addr>> {
        network::guest_ipv4(&self.tools.vbox_manage()?, id)
    }

    fn port_forwards(&self, id: Uuid) -> Result<Vec<PortForwardRule>> {
        network::port_forwards(&self.tools.vbox_manage()?, id)
    }

    fn add_port_forward(&self, id: Uuid, rule: &PortForwardRule) -> Result<()> {
        network::add_port_forward(&self.tools.vbox_manage()?, id, rule)
    }

    fn remove_port_forward(&self, id: Uuid, name: &str) -> Result<()> {
        network::remove_port_forward(&self.tools.vbox_manage()?, id, name)
    }

    fn enable_host_loopback(&self, id: Uuid) -> Result<()> {
        anyhow::ensure!(self.state(id)? == VmState::Stopped, "VM must be stopped");
        eprintln!("[INFO] [Hypervisor/VirtualBox] Enabling host loopback access for VM {id}");
        command::execute(&self.tools.vbox_manage()?, &["modifyvm", &id.to_string(), "--nat-localhostreachable1", "on"])?;
        eprintln!("[INFO] [Hypervisor/VirtualBox] Host loopback access enabled for VM {id}");
        Ok(())
    }
}