use anyhow::{bail, Context, Result};
use reqwest::StatusCode;
use std::{fs::OpenOptions, path::Path, thread, time::Duration};
use super::{client, identity};

const HEARTBEAT_INTERVAL: u64 = 10;
const HEARTBEAT_TIMEOUT: u64 = 15;

pub fn run(root: &Path) -> Result<()> {
    let identity = identity::load(root)?;
    let path = root.join("registration").join("heartbeat.lock");
    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;

    fs2::FileExt::try_lock_exclusive(&lock).context("Heartbeat is already running")?;

    let url = client::endpoint(&identity.control_plane_url, "heartbeat")?;
    let client = client::create_client(HEARTBEAT_TIMEOUT)?;

    println!("Provider ID: {}", identity.provider_id);
    println!("Heartbeat service started");

    loop {
        match client::heartbeat(&client, &url, &identity) {
            Ok(StatusCode::NO_CONTENT) => println!("Heartbeat sent successfully"),
            Ok(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => bail!("Provider authentication rejected"),
            Ok(status) if status.is_server_error() || status == StatusCode::REQUEST_TIMEOUT || status == StatusCode::TOO_MANY_REQUESTS => eprintln!("Heartbeat failed: HTTP {status}"),
            Ok(status) => bail!("Unexpected heartbeat response: HTTP {status}"),
            Err(error) => eprintln!("Heartbeat failed: {error}"),
        }

        thread::sleep(Duration::from_secs(HEARTBEAT_INTERVAL));
    }
}