use anyhow::{ensure, Context, Result};
use std::{fs::OpenOptions, thread, time::Duration};
use uuid::Uuid;
use crate::bootstrap::Runtime;
use super::{identity, executor, error, connection};
use super::client::{RemoteClient, REQUEST_TIMEOUT};
use super::model::CommandStatus;
use super::journal::Journal;

const POLL_INTERVAL: u64 = 1;

/* Khởi tạo và duy trì vòng lặp Polling */
pub fn run(runtime: &Runtime) -> Result<()> {
    eprintln!("[INFO] [Remote/Polling] Loading Provider Identity");

    let identity = identity::load(&runtime.data_dir)?;
    let path = runtime.data_dir.join("registration").join("commands.lock");

    eprintln!("[INFO] [Remote/Polling] Acquiring command worker lock");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Command polling is already running")?;
    eprintln!("[INFO] [Remote/Polling] Command worker lock acquired");

    eprintln!("[INFO] [Remote/Journal] Acquiring command journal lock");
    let mut journal = Journal::open(&runtime.data_dir, identity.provider_id)?;
    journal.ensure_ready()?;

    eprintln!("[INFO] [Remote/Journal] Command journal lock acquired");

    let client = RemoteClient::new(&identity.control_plane_url, &identity.access_token, REQUEST_TIMEOUT)?;

    eprintln!("[INFO] [Remote/Polling] Provider ID: {}", identity.provider_id);
    eprintln!("[INFO] [Remote/Polling] Polling interval: {POLL_INTERVAL}s");
    eprintln!("[INFO] [Remote/Polling] Command polling started");

    loop {
        if let Some(command) = retry("Claim command", || client.claim(identity.provider_id))? {
            let id = command.command_id;
            eprintln!("[INFO] [Remote/Polling] Processing command {id}");

            journal.received(&command)?;
            eprintln!("[INFO] [Remote/Polling] Acknowledging command {id}");

            retry("Acknowledge command", || client.ack(id))?;
            journal.executing(id)?;
            let result = executor::execute(runtime, &command);
            journal.completed(id, &result)?;
            eprintln!("[INFO] [Remote/Polling] Reporting result for command {id}");
            retry("Report command result", || client.result(id, &result))?;

            journal.reported(id)?;
            eprintln!("[INFO] [Remote/Polling] Command {id} result delivered: {:?}", result.status);

            ensure!(result.status != CommandStatus::Unknown, "Command {id} requires reconciliation");
        } else {
            thread::sleep(Duration::from_secs(POLL_INTERVAL));
        }
    }
}

/* Gửi lại HTTP Request khi xảy ra lỗi tạm thời */
fn retry<T>(operation: &str, mut request: impl FnMut() -> Result<T>) -> Result<T> {
    let mut failures = 0u32;
    loop {
        match request() {
            Ok(value) => {
                if failures > 0 {
                    eprintln!("[INFO] [Remote/Polling] {operation} recovered after {failures} failures");
                }
                return Ok(value);
            }
            Err(error) if error::is_retryable(&error) => {
                failures = failures.saturating_add(1);
                let delay = connection::retry_delay(failures, error::retry_after(&error), Uuid::new_v4().as_bytes()[0]);

                eprintln!("[WARN] [Remote/Polling] {operation} failed: {error}");
                eprintln!("[WARN] [Remote/Polling] Retry attempt {failures} in {} ms", delay.as_millis());

                thread::sleep(delay);
            }
            Err(error) => return Err(error.context(format!("{operation} failed"))),
        }
    }
}