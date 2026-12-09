mod command;
mod machine;
mod lifecycle;
mod network;
mod domain;

use anyhow::Result;
use std::{net::Ipv4Addr, path::Path};
use uuid::Uuid;
use crate::resource::Resources;
use crate::storage::DiskFormat;
use super::{Hypervisor, HypervisorType, VmState, VmHardware};

pub struct Kvm;

impl Hypervisor for Kvm {
    fn kind(&self) -> HypervisorType {
        HypervisorType::Kvm
    }

    fn check(&self) -> Result<()> {
        command::execute(&["domcapabilities", "--virttype", "kvm", "--arch", "x86_64", "--machine", "q35"])?;
        Ok(())
    }

    fn disk_format(&self) -> DiskFormat {
        DiskFormat::Qcow2
    }

    fn ensure_nat(&self) -> Result<()> {
        network::ensure_nat()
    }

    fn define(&self, id: Uuid, resources: Resources, disk: &Path, seed: Option<&Path>, dir: &Path, hardware: &VmHardware) -> Result<()> {
        machine::define(id, resources, disk, seed, dir, hardware)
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
}