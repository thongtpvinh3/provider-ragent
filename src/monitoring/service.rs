use anyhow::{Context, Result};
use std::{fs::OpenOptions, path::{Path, PathBuf}, thread::{self, JoinHandle}, time::{Duration, SystemTime, UNIX_EPOCH}};
use sysinfo::{Networks, System, MINIMUM_CPU_UPDATE_INTERVAL};
use uuid::Uuid;
// use crate::cockpit_registration;
use super::{collector, client::RemoteWriter};

const INTERVAL: u64 = 15;

// pub fn start(root: &Path, server: &str, token: Option<String>) -> Result<JoinHandle<()>> {
//     let provider_id = cockpit_registration::provider_id(root)?;
//     let writer = RemoteWriter::new(server, token)?;
//     let root = std::path::absolute(root)?;
//     let path = root.join("registration").join("monitoring.lock");
//
//     let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
//     fs2::FileExt::try_lock_exclusive(&lock).context("Monitoring is already running")?;
//
//     Ok(thread::Builder::new().name("monitoring".into()).spawn(move || {
//         let _lock = lock;
//         run(root, provider_id, writer);
//     })?)
// }

pub fn start(root: &Path, provider_id: Uuid, server: &str, token: Option<String>) -> Result<JoinHandle<()>> {
    let writer = RemoteWriter::new(server, token)?;
    let root = std::path::absolute(root)?;
    let path = root.join("monitoring.lock");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Monitoring is already running")?;

    Ok(thread::Builder::new().name("monitoring".into()).spawn(move || {
        let _lock = lock;
        run(root, provider_id, writer);
    })?)
}

fn timestamp() -> Result<i64> {
    Ok(i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?)
}

fn run(root: PathBuf, provider_id: Uuid, writer: RemoteWriter) {
    let mut system = System::new();
    let mut networks = Networks::new_with_refreshed_list();
    let mut previous_timestamp = 0;

    system.refresh_cpu_usage();
    thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);

    println!("Monitoring service started");

    loop {
        let result = (|| -> Result<()> {
            let current = timestamp()?;
            anyhow::ensure!(current > previous_timestamp, "System clock moved backwards");
            let request = collector::collect(&root, provider_id, current, &mut system, &mut networks)?;
            previous_timestamp = current;
            writer.send(&request)?;
            println!("Sent {} metric series to Prometheus", request.timeseries.len());
            Ok(())
        })();

        if let Err(error) = result {
            eprintln!("Monitoring failed: {error}");
        }
        thread::sleep(Duration::from_secs(INTERVAL));
    }
}