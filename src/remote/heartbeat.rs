use anyhow::{bail, Context, Result};
use reqwest::StatusCode;
use std::{fs::OpenOptions, path::Path, thread, time::{Duration, Instant}};
use super::{client, identity};

const HEARTBEAT_INTERVAL: u64 = 10;
const HEARTBEAT_TIMEOUT: u64 = 15;

pub fn run(root: &Path) -> Result<()> {
    eprintln!("[INFO] [Remote/Heartbeat] Loading Provider Identity");

    let identity = identity::load(root)?;
    let path = root.join("registration").join("heartbeat.lock");

    eprintln!("[INFO] [Remote/Heartbeat] Acquiring heartbeat lock");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Heartbeat is already running")?;

    eprintln!("[INFO] [Remote/Heartbeat] Heartbeat lock acquired");

    let url = client::endpoint(&identity.control_plane_url, "heartbeat")?;
    let client = client::create_client(HEARTBEAT_TIMEOUT)?;

    eprintln!("[INFO] [Remote/Heartbeat] Provider ID: {}", identity.provider_id);
    eprintln!("[INFO] [Remote/Heartbeat] Endpoint: {url}");
    eprintln!("[INFO] [Remote/Heartbeat] Interval: {HEARTBEAT_INTERVAL}s");
    eprintln!("[INFO] [Remote/Heartbeat] Timeout: {HEARTBEAT_TIMEOUT}s");
    eprintln!("[INFO] [Remote/Heartbeat] Heartbeat service started");

    let mut connected = false;

    loop {
        let started = Instant::now();

        match client::heartbeat(&client, &url, &identity) {
            Ok(StatusCode::NO_CONTENT) => {
                if !connected {
                    eprintln!("[INFO] [Remote/Heartbeat] Control Plane reachable, response time: {} ms", started.elapsed().as_millis());
                }

                connected = true;
            }
            Ok(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => {
                bail!("Provider authentication rejected");
            }
            Ok(status) if status.is_server_error() || status == StatusCode::REQUEST_TIMEOUT || status == StatusCode::TOO_MANY_REQUESTS => {
                connected = false;
                eprintln!("[WARN] [Remote/Heartbeat] Heartbeat failed: HTTP {status}");
            }
            Ok(status) => bail!("Unexpected heartbeat response: HTTP {status}"),
            Err(error) => {
                connected = false;
                eprintln!("[WARN] [Remote/Heartbeat] Heartbeat failed after {} ms: {error}", started.elapsed().as_millis());
            }
        }

        thread::sleep(Duration::from_secs(HEARTBEAT_INTERVAL));
    }
}