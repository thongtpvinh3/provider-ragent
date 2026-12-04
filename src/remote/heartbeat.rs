use anyhow::{bail, Context, Result};
use std::{fs::OpenOptions, path::Path, thread, time::{Duration, Instant}};
use uuid::Uuid;
use super::{client, identity, error};
use super::client::{RemoteClient, REQUEST_TIMEOUT};
use super::connection::{Connection, ConnectionState};
use super::error::HttpError;
use super::model::HeartbeatRequest;

const HEARTBEAT_INTERVAL: u64 = 10;

pub fn run(root: &Path) -> Result<()> {
    eprintln!("[INFO] [Remote/Heartbeat] Loading Provider Identity");

    let identity = identity::load(root)?;
    let path = root.join("registration").join("heartbeat.lock");

    eprintln!("[INFO] [Remote/Heartbeat] Acquiring heartbeat lock");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Heartbeat is already running")?;

    eprintln!("[INFO] [Remote/Heartbeat] Heartbeat lock acquired");

    let url = client::endpoint(&identity.control_plane_url, "heartbeat")?;
    let client = RemoteClient::new(&identity.control_plane_url, &identity.access_token, REQUEST_TIMEOUT)?;
    let request = HeartbeatRequest::idle(identity.provider_id);
    let mut connection = Connection::new();

    eprintln!("[INFO] [Remote/Heartbeat] Provider ID: {}", identity.provider_id);
    eprintln!("[INFO] [Remote/Heartbeat] Endpoint: {url}");
    eprintln!("[INFO] [Remote/Heartbeat] Interval: {HEARTBEAT_INTERVAL}s");
    eprintln!("[INFO] [Remote/Heartbeat] Timeout: {REQUEST_TIMEOUT}s");
    eprintln!("[INFO] [Remote/Heartbeat] Heartbeat service started");
    eprintln!("[INFO] [Remote/Connection] State: {:?}", connection.state());

    loop {
        let started = Instant::now();

        let delay = match client.heartbeat(&request) {
            Ok(()) => {
                if connection.state() != ConnectionState::Online {
                    eprintln!("[INFO] [Remote/Heartbeat] Control Plane reachable, response time: {} ms", started.elapsed().as_millis());
                }
                if connection.state() == ConnectionState::Reconnecting {
                    eprintln!("[INFO] [Remote/Heartbeat] Connection recovered after {} consecutive failures", connection.failures());
                }
                connection.connected();
                Duration::from_secs(HEARTBEAT_INTERVAL)
            }
            Err(error) if error::is_authentication_error(&error) => {
                connection.transition(ConnectionState::AuthenticationRejected);
                bail!("Provider authentication rejected");
            }
            Err(error) if error::is_retryable(&error) => {
                if let Some(http) = error.downcast_ref::<HttpError>() {
                    eprintln!("[WARN] [Remote/Heartbeat] Heartbeat failed: HTTP {}", http.status);
                } else {
                    eprintln!("[WARN] [Remote/Heartbeat] Heartbeat failed after {} ms: {error}", started.elapsed().as_millis());
                }

                let retry_after = error::retry_after(&error);
                let jitter = Uuid::new_v4().as_bytes()[0];
                let delay = connection.disconnected(retry_after, jitter);

                if let Some(seconds) = retry_after {
                    eprintln!("[INFO] [Remote/Heartbeat] Control Plane requested retry after {seconds}s");
                }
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