use std::net::Ipv4Addr;
use anyhow::{bail, Result};
use std::path::Path;
use uuid::Uuid;
use crate::network::PortForwardRule;
use crate::resource::Resources;
use crate::storage::DiskFormat;
use super::model::{HypervisorType, VmState, VmHardware};

pub trait Hypervisor: Send + Sync {

    /* 	Trả về loại Hypervisor thực tế mà Agent lựa chọn */
    fn kind(&self) -> HypervisorType;

    /* Kiểm tra khả năng truy cập backend Hypervisor */
    fn check(&self) -> Result<()>;

    fn disk_format(&self) -> DiskFormat;

    fn ensure_nat(&self) -> Result<()>;

    fn define(&self, id: Uuid, resources: Resources, disk: &Path, seed: Option<&Path>, dir: &Path, hardware: &VmHardware) -> Result<()>;

    fn state(&self, id: Uuid) -> Result<VmState>;

    fn resize(&self, id: Uuid, resources: Resources) -> Result<()>;

    fn delete(&self, id: Uuid) -> Result<()>;

    fn start(&self, id: Uuid) -> Result<()>;

    fn stop(&self, id: Uuid) -> Result<()>;

    fn guest_ipv4(&self, id: Uuid) -> Result<Vec<Ipv4Addr>>;

    fn port_forwards(&self, _id: Uuid) -> Result<Vec<PortForwardRule>> {
        Ok(Vec::new())
    }

    fn add_port_forward(&self, _id: Uuid, _rule: &PortForwardRule) -> Result<()> {
        bail!("Port forwarding is not supported")
    }

    fn remove_port_forward(&self, _id: Uuid, _name: &str) -> Result<()> {
        bail!("Port forwarding is not supported")
    }

    fn enable_host_loopback(&self, _id: Uuid) -> Result<()> {
        bail!("Host loopback access is not supported")
    }
}