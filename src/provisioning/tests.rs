use std::fs;
use uuid::Uuid;
use crate::compute::tests::setup;
use crate::hypervisor::VmState;
use crate::resource::Resources;
use super::{rollback, recover, RecoveryAction};

#[test]
fn test_rollback_missing_vm() {
    let (_temp, agent, id) = setup(VmState::Missing, false);

    rollback::execute(&agent, id).unwrap();

    assert!(agent.list().unwrap().is_empty());
    assert_eq!(agent.reserved(None).unwrap(), Resources::default());
}

#[test]
fn test_rollback_stopped_vm() {
    let (_temp, agent, id) = setup(VmState::Stopped, false);

    rollback::execute(&agent, id).unwrap();

    assert_eq!(agent.driver().state(id).unwrap(), VmState::Missing);
    assert!(agent.list().unwrap().is_empty());
    assert_eq!(agent.reserved(None).unwrap(), Resources::default());
}

#[test]
fn test_rollback_running_vm() {
    let (_temp, agent, id) = setup(VmState::Running, false);

    assert!(rollback::execute(&agent, id).is_err());
    assert!(agent.get(id).is_ok());
}

#[test]
fn test_rollback_unknown_vm() {
    let (_temp, agent, id) = setup(VmState::Other, false);

    assert!(rollback::execute(&agent, id).is_err());
    assert!(agent.get(id).is_ok());
}

#[test]
fn test_rollback_completed_vm() {
    let (_temp, agent, id) = setup(VmState::Stopped, true);

    assert!(rollback::execute(&agent, id).is_err());
    assert!(agent.get(id).is_ok());
}

#[test]
fn test_recover_missing_vm() {
    let (_temp, mut agent, id) = setup(VmState::Missing, false);

    let report = recover(&mut agent, false).unwrap();

    assert_eq!(report.scanned, 1);
    assert_eq!(report.entries.len(), 1);
    assert_eq!(report.entries[0].id, id);
    assert_eq!(report.entries[0].action, RecoveryAction::RolledBack);
    assert!(!report.has_issues());
    assert!(agent.list().unwrap().is_empty());
    assert_eq!(agent.reserved(None).unwrap(), Resources::default());
}

#[test]
fn test_recover_stopped_vm() {
    let (_temp, mut agent, id) = setup(VmState::Stopped, false);

    let report = recover(&mut agent, false).unwrap();

    assert_eq!(report.entries[0].action, RecoveryAction::RolledBack);
    assert_eq!(agent.driver().state(id).unwrap(), VmState::Missing);
    assert!(agent.get(id).is_err());
}

#[test]
fn test_recover_running_vm() {
    let (_temp, mut agent, id) = setup(VmState::Running, false);

    let report = recover(&mut agent, false).unwrap();

    assert_eq!(report.entries[0].action, RecoveryAction::Warning);
    assert!(report.has_issues());
    assert_eq!(agent.get(id).unwrap().state, VmState::Running);
}

#[test]
fn test_recover_unknown_vm() {
    let (_temp, mut agent, id) = setup(VmState::Other, false);

    let report = recover(&mut agent, false).unwrap();

    assert_eq!(report.entries[0].action, RecoveryAction::Warning);
    assert!(report.has_issues());
    assert!(agent.get(id).is_ok());
}

#[test]
fn test_recover_completed_missing_vm() {
    let (_temp, mut agent, id) = setup(VmState::Missing, true);

    let report = recover(&mut agent, false).unwrap();

    assert_eq!(report.entries[0].action, RecoveryAction::Warning);
    assert!(report.has_issues());
    assert!(agent.repository().find(id).is_ok());
}

#[test]
fn test_recover_completed_vm() {
    for state in [VmState::Running, VmState::Stopped] {
        let (_temp, mut agent, id) = setup(state, true);

        let report = recover(&mut agent, false).unwrap();

        assert_eq!(report.scanned, 1);
        assert!(report.entries.is_empty());
        assert!(!report.has_issues());
        assert_eq!(agent.get(id).unwrap().state, state);
    }
}

#[test]
fn test_recover_dry_run() {
    for state in [VmState::Missing, VmState::Stopped] {
        let (_temp, mut agent, id) = setup(state, false);

        let report = recover(&mut agent, true).unwrap();

        assert!(report.dry_run);
        assert_eq!(report.entries[0].action, RecoveryAction::WouldRollback);
        assert!(!report.has_issues());
        assert_eq!(agent.get(id).unwrap().state, state);
        assert_eq!(agent.reserved(None).unwrap().vcpus, 2);
    }
}

#[test]
fn test_recover_missing_metadata() {
    let (_temp, mut agent, id) = setup(VmState::Missing, false);
    let dir = agent.repository().directory(id);

    fs::remove_file(dir.join("record.json")).unwrap();

    let report = recover(&mut agent, false).unwrap();

    assert_eq!(report.entries[0].action, RecoveryAction::Warning);
    assert!(report.entries[0].provisioning_complete.is_none());
    assert!(report.has_issues());
    assert!(dir.is_dir());
}

#[test]
fn test_recover_invalid_metadata() {
    let (_temp, mut agent, id) = setup(VmState::Missing, false);
    let dir = agent.repository().directory(id);

    fs::write(dir.join("record.json"), "invalid json").unwrap();

    let report = recover(&mut agent, false).unwrap();

    assert_eq!(report.entries[0].action, RecoveryAction::Warning);
    assert!(report.has_issues());
    assert!(dir.is_dir());
}

#[test]
fn test_recover_multiple_entries() {
    let (_temp, mut agent, id) = setup(VmState::Missing, false);
    let invalid_id = Uuid::new_v4();
    let dir = agent.repository().directory(invalid_id);

    fs::create_dir(&dir).unwrap();

    let report = recover(&mut agent, false).unwrap();

    assert_eq!(report.scanned, 2);
    assert_eq!(report.entries.len(), 2);
    assert!(report.entries.iter().any(|entry| entry.id == id && entry.action == RecoveryAction::RolledBack));
    assert!(report.entries.iter().any(|entry| entry.id == invalid_id && entry.action == RecoveryAction::Warning));
    assert!(report.has_issues());
    assert!(dir.is_dir());
    assert!(!agent.repository().directory(id).exists());
}

#[test]
fn test_recover_idempotent() {
    let (_temp, mut agent, _) = setup(VmState::Missing, false);

    let first = recover(&mut agent, false).unwrap();
    let second = recover(&mut agent, false).unwrap();

    assert_eq!(first.entries[0].action, RecoveryAction::RolledBack);
    assert_eq!(second.scanned, 0);
    assert!(second.entries.is_empty());
    assert!(!second.has_issues());
}