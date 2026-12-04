use anyhow::{Context, Result};
use std::{fs::OpenOptions, thread::{self, JoinHandle}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use sysinfo::{Networks, System, MINIMUM_CPU_UPDATE_INTERVAL};
use uuid::Uuid;
use crate::bootstrap::Runtime;
use super::{collector, client::RemoteWriter, model::WriteRequest};

const INTERVAL: u64 = 15;

pub fn start(runtime: Runtime, provider_id: Uuid, server: &str, token: Option<String>) -> Result<JoinHandle<()>> {
    eprintln!("[INFO] [Monitoring] Initializing Prometheus Remote Writer");

    let writer = RemoteWriter::new(server, token)?;
    let path = runtime.data_dir.join("monitoring.lock");

    eprintln!("[INFO] [Monitoring] Acquiring monitoring lock");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Monitoring is already running")?;

    eprintln!("[INFO] [Monitoring] Monitoring lock acquired");

    Ok(thread::Builder::new().name("monitoring".into()).spawn(move || {
        let _lock = lock;
        run(runtime, provider_id, writer);
    })?)
}

fn timestamp() -> Result<i64> {
    Ok(i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?)
}

fn run(runtime: Runtime, provider_id: Uuid, writer: RemoteWriter) {
    let mut system = System::new();
    let mut networks = Networks::new_with_refreshed_list();
    let mut previous_timestamp = 0;
    let mut inventory_up = None;
    let mut collection_failed = false;
    let mut write_up = None;

    eprintln!("[INFO] [Monitoring] Initializing system collectors");

    system.refresh_cpu_usage();
    thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);

    eprintln!("[INFO] [Monitoring] Provider ID: {provider_id}");
    eprintln!("[INFO] [Monitoring] Collection interval: {INTERVAL}s");
    eprintln!("[INFO] [Monitoring] Monitoring service started");

    loop {
        let result = (|| -> Result<WriteRequest> {
            let current = timestamp()?;
            anyhow::ensure!(current > previous_timestamp, "System clock moved backwards");

            let request = collector::collect(&runtime, provider_id, current, &mut system, &mut networks, &mut inventory_up)?;
            previous_timestamp = current;

            Ok(request)
        })();

        match result {
            Ok(request) => {
                if collection_failed {
                    eprintln!("[INFO] [Monitoring/Collector] Metrics collection recovered");
                }

                collection_failed = false;
                let started = Instant::now();

                match writer.send(&request) {
                    Ok(()) => {
                        match write_up {
                            None => eprintln!("[INFO] [Monitoring/RemoteWrite] First batch accepted: {} metric series in {} ms", request.timeseries.len(), started.elapsed().as_millis()),
                            Some(false) => eprintln!("[INFO] [Monitoring/RemoteWrite] Metrics delivery recovered in {} ms", started.elapsed().as_millis()),
                            Some(true) => (),
                        }

                        write_up = Some(true);
                    }
                    Err(error) => {
                        write_up = Some(false);
                        eprintln!("[WARN] [Monitoring/RemoteWrite] Metrics delivery failed: {error}");
                    }
                }
            }
            Err(error) => {
                collection_failed = true;
                eprintln!("[WARN] [Monitoring/Collector] Metrics collection failed: {error:#}");
            }
        }

        thread::sleep(Duration::from_secs(INTERVAL));
    }
}