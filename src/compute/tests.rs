use anyhow::{bail, Result};
use std::{net::Ipv4Addr, path::Path, sync::Mutex};
use uuid::Uuid;
use crate::hypervisor::{Hypervisor, HypervisorType, VmState};
use crate::resource::Resources;
use crate::storage::DiskFormat;
use super::{Agent, CreateVmRequest, VmRecord};
use std::time::Duration;
use super::lifecycle::wait_for_state;

struct MockDriver(Mutex<VmState>);

impl Hypervisor for MockDriver {
    fn kind(&self) -> HypervisorType {
        HypervisorType::Kvm
    }

    fn check(&self) -> Result<()> {
        Ok(())
    }

    fn disk_format(&self) -> DiskFormat {
        DiskFormat::Qcow2
    }

    fn ensure_nat(&self) -> Result<()> {
        Ok(())
    }

    fn define(&self, _: Uuid, _: Resources, _: &Path, _: &Path, _: &Path) -> Result<()> {
        bail!("Not implemented in mock")
    }

    fn state(&self, _: Uuid) -> Result<VmState> {
        Ok(*self.0.lock().unwrap())
    }

    fn resize(&self, _: Uuid, _: Resources) -> Result<()> {
        Ok(())
    }

    fn delete(&self, _: Uuid) -> Result<()> {
        *self.0.lock().unwrap() = VmState::Missing;
        Ok(())
    }

    fn start(&self, _: Uuid) -> Result<()> {
        *self.0.lock().unwrap() = VmState::Running;
        Ok(())
    }

    fn stop(&self, _: Uuid) -> Result<()> {
        *self.0.lock().unwrap() = VmState::Stopped;
        Ok(())
    }

    fn guest_ipv4(&self, _: Uuid) -> Result<Vec<Ipv4Addr>> {
        Ok(vec![Ipv4Addr::new(192, 168, 122, 10)])
    }
}

pub(crate) fn setup(state: VmState, complete: bool) -> (tempfile::TempDir, Agent, Uuid) {
    let temp = tempfile::tempdir().unwrap();
    let agent = Agent::open_with_driver(temp.path(), Box::new(MockDriver(Mutex::new(state))), Default::default(), Default::default()).unwrap();

    let request = CreateVmRequest {
        name: "worker".into(),
        image: "ubuntu-24".into(),
        resources: Resources { vcpus: 2, memory_mib: 1024, disk_gib: 10 },
        ssh_public_key: "test".into(),
        network: Default::default(),
        packages: Vec::new(),
        port_forwards: Vec::new(),
    };

    let id = Uuid::new_v4();
    agent.repository.create(&VmRecord { id, request, provisioning_complete: complete }).unwrap();

    (temp, agent, id)
}

#[test]
fn test_lifecycle() {
    let (_temp, mut agent, id) = setup(VmState::Stopped, true);

    agent.start(id).unwrap();
    assert_eq!(agent.get(id).unwrap().state, VmState::Running);

    agent.stop(id).unwrap();
    assert_eq!(agent.get(id).unwrap().state, VmState::Stopped);

    agent.delete(id).unwrap();
    assert!(agent.list().unwrap().is_empty());
}

#[test]
fn test_reserved_resources() {
    let (_temp, agent, id) = setup(VmState::Stopped, true);

    assert_eq!(agent.reserved(None).unwrap().vcpus, 2);
    assert_eq!(agent.reserved(None).unwrap().memory_mib, 1024);
    assert_eq!(agent.reserved(Some(id)).unwrap(), Resources::default());
}

#[test]
fn test_incomplete_vm() {
    let (_temp, mut agent, id) = setup(VmState::Stopped, false);
    assert!(agent.start(id).is_err());
}

#[test]
fn test_delete_running_vm() {
    let (_temp, mut agent, id) = setup(VmState::Running, true);
    assert!(agent.delete(id).is_err());
}

#[test]
fn test_network_endpoint() {
    let (_temp, agent, id) = setup(VmState::Running, true);
    let endpoints = agent.tcp_endpoints(id, 9100).unwrap();

    assert_eq!(endpoints[0].to_string(), "192.168.122.10:9100");
}

#[test]
fn test_referenced_image() {
    let (_temp, mut agent, _) = setup(VmState::Stopped, true);
    let error = agent.delete_image("ubuntu-24").unwrap_err();

    assert!(error.to_string().contains("Image is referenced"));
}

#[test]
fn test_start_idempotent() {
    let (_temp, mut agent, id) = setup(VmState::Stopped, true);
    agent.start(id).unwrap();
    agent.start(id).unwrap();
    assert_eq!(agent.get(id).unwrap().state, VmState::Running);
}

#[test]
fn test_stop_idempotent() {
    let (_temp, mut agent, id) = setup(VmState::Running, true);
    agent.stop(id).unwrap();
    agent.stop(id).unwrap();
    assert_eq!(agent.get(id).unwrap().state, VmState::Stopped);
}

#[test]
fn test_wait_for_state_immediate() {
    let result = wait_for_state(Uuid::new_v4(), VmState::Running, Duration::ZERO, || Ok(VmState::Running));
    assert!(result.is_ok());
}

#[test]
fn test_wait_for_state_transition() {
    let mut states = [VmState::Running, VmState::Other, VmState::Stopped].into_iter();

    let result = wait_for_state(Uuid::new_v4(), VmState::Stopped, Duration::from_secs(5), || Ok(states.next().unwrap_or(VmState::Stopped)));

    assert!(result.is_ok());
    assert_eq!(states.next(), None);
}

#[test]
fn test_wait_for_state_timeout() {
    let result = wait_for_state(Uuid::new_v4(), VmState::Stopped, Duration::ZERO, || Ok(VmState::Running));

    assert!(result.unwrap_err().to_string().contains("Timeout"));
}

#[test]
fn test_wait_for_state_missing() {
    let result = wait_for_state(Uuid::new_v4(), VmState::Running, Duration::from_secs(30), || Ok(VmState::Missing));

    assert!(result.unwrap_err().to_string().contains("missing"));
}

#[test]
fn test_wait_for_state_query_error() {
    let result = wait_for_state(Uuid::new_v4(), VmState::Running, Duration::from_secs(30), || bail!("Hypervisor unavailable"));

    assert!(result.unwrap_err().to_string().contains("Cannot query state"));
}

#[test]
fn test_delete_stopped_vm() {
    let (_temp, mut agent, id) = setup(VmState::Stopped, true);

    agent.delete(id).unwrap();

    assert_eq!(agent.driver().state(id).unwrap(), VmState::Missing);
    assert!(agent.repository().find(id).is_err());
    assert_eq!(agent.reserved(None).unwrap(), Resources::default());
}

#[test]
fn test_delete_missing_vm() {
    let (_temp, mut agent, id) = setup(VmState::Missing, true);

    agent.delete(id).unwrap();

    assert!(agent.repository().find(id).is_err());
    assert_eq!(agent.reserved(None).unwrap(), Resources::default());
}

#[test]
fn test_delete_unknown_vm() {
    let (_temp, mut agent, id) = setup(VmState::Other, true);

    assert!(agent.delete(id).is_err());
    assert!(agent.repository().find(id).is_ok());
}