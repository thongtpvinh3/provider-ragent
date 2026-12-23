use anyhow::{ensure, Context, Result};
use std::{fs::OpenOptions, sync::Mutex, thread, time::Duration};
use uuid::Uuid;
use crate::bootstrap::Runtime;
use super::{identity, executor, error, connection};
use super::client::{RemoteClient, REQUEST_TIMEOUT};
use super::model::{CommandAction, CommandResult, CommandStatus, ErrorCode};
use super::journal::{Journal, Pending};
use super::recovery;
use super::notify::Notifier;

const POLL_INTERVAL: u64 = 1;
/* Đang có WebSocket của gateway: command mới được báo ngay, chỉ hỏi định kỳ để phòng mất thông báo */
const FALLBACK_POLL_INTERVAL: u64 = 30;
const RECOVERY_INTERVAL: u64 = 5;

pub fn run(runtime: &Runtime) -> Result<()> {
    run_with_state(runtime, &Mutex::new(None), || true, &Notifier::new())
}

pub(super) fn run_with_state(runtime: &Runtime, current_command: &Mutex<Option<Uuid>>, can_claim: impl Fn() -> bool, notifier: &Notifier) -> Result<()> {
    let identity = identity::load(&runtime.data_dir)?;
    let path = runtime.data_dir.join("registration/commands.lock");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Command polling is already running")?;

    let mut journal = Journal::open(&runtime.data_dir, identity.provider_id)?;
    let client = RemoteClient::new(&identity.control_plane_url, &identity.access_token, REQUEST_TIMEOUT)?;

    eprintln!("[INFO] [Remote/Polling] Command Worker initialized");

    loop {
        match journal.pending()? {
            Pending::Ready => {
                set_state(current_command, None);
                if !can_claim() {
                    thread::sleep(Duration::from_secs(POLL_INTERVAL));
                    continue;
                }
                let command = retry("Claim command", || {
                    if can_claim() {
                        client.claim(identity.provider_id)
                    } else {
                        Ok(None)
                    }
                });
                match command {
                    Some(command) => {
                        eprintln!("[INFO] [Remote/Polling] Received command {}", command.command_id);
                        journal.received(&command)?;
                    }
                    None => {
                        notifier.wait(Duration::from_secs(POLL_INTERVAL), Duration::from_secs(FALLBACK_POLL_INTERVAL));
                    }
                }
            }
            Pending::Received(command) => {
                let id = command.command_id;
                set_state(current_command, Some(id));
                eprintln!("[INFO] [Remote/Polling] Processing command {id}");
                retry("Acknowledge command", || client.ack(id));
                journal.executing(id)?;
                let result = executor::execute(runtime, &command);
                journal.completed(id, &result)?;
            }
            Pending::Executing(command) => {
                let id = command.command_id;
                set_state(current_command, Some(id));
                eprintln!("[WARN] [Remote/Polling] Recovering interrupted command {id}");
                let mutating = matches!(command.action(), Ok(CommandAction::CreateVm | CommandAction::StartVm | CommandAction::StopVm | CommandAction::DeleteVm));
                let result = if mutating {
                    CommandResult::unknown(ErrorCode::RecoveryRequired, "Previous execution interrupted; inspect VM state".into(), 0)
                } else {
                    CommandResult::failed(ErrorCode::InternalError, "Previous execution interrupted".into(), 0)
                };
                journal.completed(id, &result)?;
            }
            Pending::Completed(id, result) => {
                set_state(current_command, Some(id));
                eprintln!("[INFO] [Remote/Polling] Reporting command {id}");
                retry("Report command result", || client.result(id, &result));
                journal.reported(id)?;
                eprintln!("[INFO] [Remote/Polling] Command {id} delivered: {:?}", result.status);
            }
            Pending::Blocked(id) => {
                set_state(current_command, Some(id));
                let (command, duration) = journal.blocked_command()?;
                match recovery::inspect(runtime, &command, duration) {
                    Ok(Some(result)) => {
                        eprintln!("[INFO] [Remote/Recovery] Command {id} resolved: {:?}", result.status);
                        journal.reconciling(id, &result)?;
                    }
                    Ok(None) => {
                        thread::sleep(Duration::from_secs(RECOVERY_INTERVAL));
                    }
                    Err(error) => {
                        eprintln!("[ERROR] [Remote/Recovery] Command {id} recovery failed: {error:#}");
                        thread::sleep(Duration::from_secs(RECOVERY_INTERVAL));
                    }
                }
            }
            Pending::Reconciling(id, result) => {
                set_state(current_command, Some(id));
                eprintln!("[INFO] [Remote/Recovery] Reporting recovered command {id}");
                retry("Report recovered result", || client.result(id, &result));
                journal.reconciled(id, &result)?;
                eprintln!("[INFO] [Remote/Recovery] Command {id} reconciled successfully");
                set_state(current_command, None);
            }
        }
    }
}

fn set_state(current_command: &Mutex<Option<Uuid>>, value: Option<Uuid>) {
    let mut state = current_command.lock().unwrap_or_else(|error| error.into_inner());
    if *state != value {
        *state = value;
        match value {
            Some(id) => eprintln!("[INFO] [Remote/Polling] Worker state: BUSY, command: {id}"),
            None => eprintln!("[INFO] [Remote/Polling] Worker state: IDLE"),
        }
    }
}

fn retry<T>(operation: &str, mut request: impl FnMut() -> Result<T>) -> T {
    let mut failures = 0u32;
    loop {
        match request() {
            Ok(value) => return value,
            Err(error) => {
                failures = failures.saturating_add(1);
                let delay = connection::retry_delay(failures, error::retry_after(&error), Uuid::new_v4().as_bytes()[0]);
                if error::is_retryable(&error) {
                    eprintln!("[WARN] [Remote/Polling] {operation} failed: {error:#}");
                } else {
                    eprintln!("[ERROR] [Remote/Polling] {operation} rejected: {error:#}");
                }
                eprintln!("[WARN] [Remote/Polling] Retry attempt {failures} in {} ms", delay.as_millis());
                thread::sleep(delay);
            }
        }
    }
}

pub fn reconcile(runtime: &Runtime, id: Uuid, result: &CommandResult) -> Result<()> {
    result.validate()?;
    ensure!(matches!(result.status, CommandStatus::Succeeded | CommandStatus::Failed), "Invalid reconciliation result");

    let runtime_lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(runtime.data_dir.join("runtime.lock"))?;
    fs2::FileExt::try_lock_exclusive(&runtime_lock).context("Stop Agent Runtime before reconciliation")?;

    let identity = identity::load(&runtime.data_dir)?;

    let command_lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(runtime.data_dir.join("registration/commands.lock"))?;
    fs2::FileExt::try_lock_exclusive(&command_lock).context("Command Worker is still running")?;

    let mut journal = Journal::open(&runtime.data_dir, identity.provider_id)?;
    let client = RemoteClient::new(&identity.control_plane_url, &identity.access_token, REQUEST_TIMEOUT)?;

    match journal.pending()? {
        Pending::Blocked(command_id) if command_id == id => {
            journal.reconciling(id, result)?;
        }
        Pending::Reconciling(command_id, saved) if command_id == id => {
            ensure!(serde_json::to_value(&saved)? == serde_json::to_value(result)?, "Recovery result differs from saved result");
        }
        _ => anyhow::bail!("Command does not require reconciliation"),
    }

    client.result(id, result)?;
    journal.reconciled(id, result)?;
    eprintln!("[INFO] [Remote/Recovery] Command {id} reconciled successfully");
    Ok(())
}