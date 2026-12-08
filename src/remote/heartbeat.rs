use anyhow::{Context, Result};
use std::{fs::OpenOptions, path::Path, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, thread::{self, JoinHandle}, time::Duration};
use uuid::Uuid;
use crate::{bootstrap::Runtime, hypervisor, tools::Tools};
use super::{identity, error};
use super::client::{RemoteClient, REQUEST_TIMEOUT};
use super::connection::{Connection, ConnectionState};
use super::model::{HeartbeatRequest, WorkerState};

const HEARTBEAT_INTERVAL: u64 = 10;

pub fn run(root: &Path) -> Result<()> {
    run_worker(root, &Mutex::new(None), None, None)
}

pub(super) fn start(runtime: &Runtime, current_command: Arc<Mutex<Option<Uuid>>>, ready: Arc<AtomicBool>) -> Result<JoinHandle<Result<()>>> {
    let root = runtime.data_dir.clone();
    let tools = runtime.tools.clone();

    Ok(thread::Builder::new().name("heartbeat".into()).spawn(move || {
        let result = run_worker(&root, &current_command, Some(&tools), Some(ready.as_ref()));

        ready.store(false, Ordering::Release);

        if let Err(error) = &result {
            eprintln!("[ERROR] [Remote/Heartbeat] Worker failed: {error:#}");
        }

        result
    })?)
}

fn run_worker(root: &Path, current_command: &Mutex<Option<Uuid>>, tools: Option<&Tools>, ready: Option<&AtomicBool>) -> Result<()> {
    let identity = identity::load(root)?;
    let path = root.join("registration/heartbeat.lock");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Heartbeat is already running")?;

    let client = RemoteClient::new(&identity.control_plane_url, &identity.access_token, REQUEST_TIMEOUT)?;
    let mut connection = Connection::new();

    eprintln!("[INFO] [Remote/Heartbeat] Heartbeat Worker started");
    eprintln!("[INFO] [Remote/Heartbeat] Interval: {HEARTBEAT_INTERVAL}s");

    loop {
        let mut request = HeartbeatRequest::idle(identity.provider_id);

        let command = *current_command.lock().unwrap_or_else(|error| error.into_inner());

        if let Some(id) = command {
            request.worker_state = WorkerState::Busy;
            request.current_command_id = Some(id);
        }
        if let Some(tools) = tools {
            let status = hypervisor::detect_with_tools(tools).and_then(|driver| driver.check());
            if let Err(error) = &status {
                eprintln!("[WARN] [Remote/Heartbeat] Hypervisor unavailable: {error:#}");
            }
            request.hypervisor_up = Some(status.is_ok());
        }

        let delay = match client.heartbeat(&request) {
            Ok(()) => {
                if connection.state() != ConnectionState::Online {
                    eprintln!("[INFO] [Remote/Heartbeat] Control Plane connected");
                }

                connection.connected();

                if let Some(ready) = ready {
                    ready.store(true, Ordering::Release);
                }

                Duration::from_secs(HEARTBEAT_INTERVAL)
            }
            Err(error) => {
                if let Some(ready) = ready {
                    ready.store(false, Ordering::Release);
                }

                if error::is_authentication_error(&error) {
                    eprintln!("[ERROR] [Remote/Heartbeat] Authentication rejected");
                }

                eprintln!("[WARN] [Remote/Heartbeat] Heartbeat failed: {error:#}");

                let delay = connection.disconnected(error::retry_after(&error), Uuid::new_v4().as_bytes()[0]);

                eprintln!("[WARN] [Remote/Heartbeat] Retry attempt {} in {} ms", connection.failures(), delay.as_millis());
                delay
            }
        };
        thread::sleep(delay);
    }
}