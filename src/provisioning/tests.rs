use crate::compute::tests::setup;
use crate::hypervisor::VmState;
use crate::resource::Resources;
use super::rollback;

#[test]
fn test_rollback_before_define() {
    let (_temp, agent, id) = setup(VmState::Missing, false);

    rollback::execute(&agent, id, false).unwrap();

    assert!(agent.list().unwrap().is_empty());
    assert_eq!(agent.reserved(None).unwrap(), Resources::default());
}

#[test]
fn test_rollback_missing_vm() {
    let (_temp, agent, id) = setup(VmState::Missing, false);

    rollback::execute(&agent, id, true).unwrap();

    assert!(agent.list().unwrap().is_empty());
}

#[test]
fn test_rollback_stopped_vm() {
    let (_temp, agent, id) = setup(VmState::Stopped, false);

    rollback::execute(&agent, id, true).unwrap();

    assert!(agent.list().unwrap().is_empty());
    assert_eq!(agent.reserved(None).unwrap(), Resources::default());
}

#[test]
fn test_rollback_running_vm() {
    let (_temp, agent, id) = setup(VmState::Running, false);

    assert!(rollback::execute(&agent, id, true).is_err());
    assert!(agent.get(id).is_ok());
}

#[test]
fn test_rollback_unknown_vm() {
    let (_temp, agent, id) = setup(VmState::Other, false);

    assert!(rollback::execute(&agent, id, true).is_err());
    assert!(agent.get(id).is_ok());
}