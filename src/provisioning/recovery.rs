use anyhow::Result;
use serde::Serialize;
use uuid::Uuid;
use crate::compute::Agent;
use crate::hypervisor::VmState;
use super::rollback;
use std::time::Instant;

/* 	Kết quả xử lý một VM */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryAction {
    WouldRollback,
    RolledBack,
    Warning,
    Failed,
}

/* Thông tin chi tiết của một VM cần Recovery */
#[derive(Debug, Serialize)]
pub struct RecoveryEntry {
    pub id: Uuid,
    pub provisioning_complete: Option<bool>,
    pub state: Option<VmState>,
    pub action: RecoveryAction,
    pub message: String,
}

/* 	Tổng hợp kết quả Recovery */
#[derive(Debug, Serialize)]
pub struct RecoveryReport {
    pub dry_run: bool,
    pub scanned: usize,
    pub entries: Vec<RecoveryEntry>,
}

impl RecoveryReport {

    /* Phát hiện các VM cần can thiệp thủ công */
    pub fn has_issues(&self) -> bool {
        self.entries.iter().any(|entry| matches!(entry.action, RecoveryAction::Warning | RecoveryAction::Failed))
    }
}

/* Quét toàn bộ VM */
pub fn recover(agent: &mut Agent, dry_run: bool) -> Result<RecoveryReport> {
    let started = Instant::now();
    eprintln!("[INFO] [Provisioning] Starting VM recovery");
    eprintln!("[INFO] [Provisioning] Recovery mode: {}", if dry_run { "dry-run" } else { "execute" });

    agent.driver().check()?;
    let ids = agent.repository().ids()?;
    let scanned = ids.len();
    eprintln!("[INFO] [Provisioning] Found {scanned} VM records");

    let entries: Vec<RecoveryEntry> = ids.into_iter().filter_map(|id| recover_vm(agent, id, dry_run)).collect();

    for entry in &entries {
        match entry.action {
            RecoveryAction::WouldRollback => eprintln!("[INFO] [Provisioning] VM {} can be rolled back", entry.id),
            RecoveryAction::RolledBack => eprintln!("[INFO] [Provisioning] VM {} recovered successfully", entry.id),
            RecoveryAction::Warning => eprintln!("[WARN] [Provisioning] VM {} requires manual inspection", entry.id),
            RecoveryAction::Failed => eprintln!("[ERROR] [Provisioning] Recovery failed for VM {}", entry.id),
        }
    }
    let report = RecoveryReport { dry_run, scanned, entries };
    eprintln!("[INFO] [Provisioning] Scanned {} VM records, {} recovery entries", report.scanned, report.entries.len());
    if report.has_issues() {
        eprintln!("[WARN] [Provisioning] Recovery requires manual inspection");
    }
    eprintln!("[INFO] [Provisioning] Recovery scan completed in {} ms", started.elapsed().as_millis());
    Ok(report)
}

/* Kiểm tra và xử lý một VM */
fn recover_vm(agent: &Agent, id: Uuid, dry_run: bool) -> Option<RecoveryEntry> {
    let mut entry = RecoveryEntry {
        id,
        provisioning_complete: None,
        state: None,
        action: RecoveryAction::Warning,
        message: String::new(),
    };

    let record = match agent.repository().find(id) {
        Ok(record) => record,
        Err(error) => {
            entry.message = format!("Cannot read VM metadata: {error:#}");
            return Some(entry);
        }
    };

    entry.provisioning_complete = Some(record.provisioning_complete);

    let state = match agent.driver().state(id) {
        Ok(state) => state,
        Err(error) => {
            entry.action = RecoveryAction::Failed;
            entry.message = format!("Cannot query VM state: {error:#}");
            return Some(entry);
        }
    };

    entry.state = Some(state);

    match (record.provisioning_complete, state) {
        (true, VmState::Running | VmState::Stopped) => return None,
        (true, VmState::Missing) => {
            entry.message = "Completed VM is missing from Hypervisor".into();
        }
        (true, VmState::Other) => {
            entry.message = "Completed VM has an unknown state".into();
        }
        (false, VmState::Running) => {
            entry.message = "Incomplete VM is running; manual inspection required".into();
        }
        (false, VmState::Other) => {
            entry.message = "Incomplete VM has an unknown state".into();
        }
        (false, VmState::Missing | VmState::Stopped) if dry_run => {
            entry.action = RecoveryAction::WouldRollback;
            entry.message = "Incomplete VM can be rolled back".into();
        }
        (false, VmState::Missing | VmState::Stopped) => {
            match rollback::execute(agent, id) {
                Ok(()) => {
                    entry.action = RecoveryAction::RolledBack;
                    entry.message = "Incomplete VM rolled back successfully".into();
                }
                Err(error) => {
                    entry.action = RecoveryAction::Failed;
                    entry.message = format!("Rollback failed: {error:#}");
                }
            }
        }
    }

    Some(entry)
}