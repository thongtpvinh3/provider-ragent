use anyhow::{bail, ensure, Context, Result};
use std::{fs::OpenOptions, path::Path, sync::{Arc, Mutex, mpsc::{self, Sender}}, thread::{self, JoinHandle}, time::{Duration, Instant}};
use uuid::Uuid;
use crate::{bootstrap::Runtime, hypervisor, tools::Tools};
use super::{client, identity, error};
use super::client::{RemoteClient, REQUEST_TIMEOUT};
use super::connection::{Connection, ConnectionState};
use super::error::HttpError;
use super::model::{HeartbeatRequest, WorkerState};

const HEARTBEAT_INTERVAL: u64 = 10;

pub fn run(root: &Path) -> Result<()> {
    run_worker(root, &Mutex::new(None), None, None)
}

pub(super) fn start_ready(runtime: &Runtime, current_command: Arc<Mutex<Option<Uuid>>>) -> Result<JoinHandle<Result<()>>> {
    let root = runtime.data_dir.clone();
    let tools = runtime.tools.clone();
    let (sender, receiver) = mpsc::channel();
    let worker = thread::Builder::new().name("heartbeat".into()).spawn(move || {
        let result = run_worker(&root, &current_command, Some(&tools), Some(sender));
        if let Err(error) = &result {
            eprintln!("[ERROR] [Remote/Heartbeat] Worker stopped: {error:#}");
        }
        result
    })?;
    eprintln!("[INFO] [Remote/Heartbeat] Waiting for first heartbeat acknowledgement");
    if receiver.recv().is_err() {
        match worker.join() {
            Ok(Err(error)) => return Err(error.context("Heartbeat initialization failed")),
            Ok(Ok(())) => bail!("Heartbeat stopped before readiness confirmation"),
            Err(_) => bail!("Heartbeat Worker panicked during initialization"),
        }
    }
    Ok(worker)
}

fn run_worker(root: &Path, current_command: &Mutex<Option<Uuid>>, tools: Option<&Tools>, mut ready: Option<Sender<()>>) -> Result<()> {
    eprintln!("[INFO] [Remote/Heartbeat] Loading Provider Identity");

    let identity = identity::load(root)?;
    let path = root.join("registration").join("heartbeat.lock");

    eprintln!("[INFO] [Remote/Heartbeat] Acquiring heartbeat lock");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Heartbeat is already running")?;

    eprintln!("[INFO] [Remote/Heartbeat] Heartbeat lock acquired");

    let url = client::endpoint(&identity.control_plane_url, "heartbeat")?;
    let client = RemoteClient::new(&identity.control_plane_url, &identity.access_token, REQUEST_TIMEOUT)?;
    let mut connection = Connection::new();

    eprintln!("[INFO] [Remote/Heartbeat] Provider ID: {}", identity.provider_id);
    eprintln!("[INFO] [Remote/Heartbeat] Endpoint: {url}");
    eprintln!("[INFO] [Remote/Heartbeat] Interval: {HEARTBEAT_INTERVAL}s");
    eprintln!("[INFO] [Remote/Heartbeat] Heartbeat service started");

    loop {
        let mut request = HeartbeatRequest::idle(identity.provider_id);
        let command_id = *current_command.lock().map_err(|_| anyhow::anyhow!("Cannot read command state"))?;
        if let Some(id) = command_id {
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
        if ready.is_some() {
            ensure!(request.hypervisor_up == Some(true), "Hypervisor is not ready");
        }
        let started = Instant::now();
        let delay = match client.heartbeat(&request) {
            Ok(()) => {
                if connection.state() != ConnectionState::Online {
                    eprintln!("[INFO] [Remote/Heartbeat] Control Plane reachable in {} ms", started.elapsed().as_millis());
                }
                if connection.state() == ConnectionState::Reconnecting {
                    eprintln!("[INFO] [Remote/Heartbeat] Connection recovered after {} failures", connection.failures());
                }
                connection.connected();
                if let Some(sender) = ready.take() {
                    eprintln!("[INFO] [Remote/Heartbeat] Provider readiness acknowledged");
                    sender.send(()).context("Agent Runtime stopped")?;
                }
                Duration::from_secs(HEARTBEAT_INTERVAL)
            }
            Err(error) if error::is_authentication_error(&error) => {
                connection.transition(ConnectionState::AuthenticationRejected);
                bail!("Provider authentication rejected");
            }
            Err(error) if error::is_retryable(&error) => {
                let retry_after = error::retry_after(&error);
                let jitter = Uuid::new_v4().as_bytes()[0];
                let delay = connection.disconnected(retry_after, jitter);

                eprintln!("[WARN] [Remote/Heartbeat] Heartbeat failed: {error}");
                eprintln!("[WARN] [Remote/Heartbeat] Retry attempt {} in {} ms", connection.failures(), delay.as_millis());
                delay
            }
            Err(error) => {
                connection.transition(ConnectionState::Failed);
                if let Some(http) = error.downcast_ref::<HttpError>() {
                    bail!("Unexpected heartbeat response: HTTP {}", http.status);
                }
                return Err(error);
            }
        };
        thread::sleep(delay);
    }
}