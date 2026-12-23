use super::{client, identity, polling, registration, heartbeat, notify};
use crate::{bootstrap::Runtime, compute::Agent, monitoring};
use anyhow::{ensure, Context, Result};
use std::{fs::OpenOptions, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, thread::{self, JoinHandle}, time::Duration};
use uuid::Uuid;

/* Điều phối toàn bộ vòng đời Agent */
pub fn run(runtime: &Runtime) -> Result<()> {
    eprintln!("[INFO] [Runtime] Starting Provider Agent");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(runtime.data_dir.join("runtime.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Agent Runtime is already running")?;

    eprintln!("[INFO] [Runtime] Runtime lock acquired");

    let provider_id = loop {
        match ensure_registration(runtime) {
            Ok(id) => break id,
            Err(error) => {
                eprintln!("[ERROR] [Runtime] Registration unavailable: {error:#}");
                eprintln!("[WARN] [Runtime] Retrying registration initialization in 15 seconds");

                thread::sleep(Duration::from_secs(15));
            }
        }
    };

    if let Err(error) = initialize_environment(runtime) {
        eprintln!("[ERROR] [Runtime] Environment initialization failed: {error:#}");
        eprintln!("[WARN] [Runtime] Continuing in degraded mode");
    }

    let current_command = Arc::new(Mutex::new(None));
    let ready = Arc::new(AtomicBool::new(false));
    let notifier = notify::Notifier::new();

    let mut monitoring_worker = None;
    let mut heartbeat_worker = None;
    let mut command_worker = None;
    let mut notify_worker = None;

    eprintln!("[INFO] [Runtime] Starting Worker Supervisor");

    loop {
        supervise("Monitoring", &mut monitoring_worker, || {
            start_monitoring(runtime, provider_id)
        });

        if heartbeat_worker.as_ref().is_none_or(|worker: &JoinHandle<Result<()>>| worker.is_finished()) {
            ready.store(false, Ordering::Release);
        }

        supervise("Heartbeat", &mut heartbeat_worker, || {
            heartbeat::start(runtime, current_command.clone(), ready.clone())
        });

        // WebSocket tới Agent Gateway: báo command mới để Command Worker claim ngay
        supervise("Notify", &mut notify_worker, || {
            notify::start(runtime, notifier.clone())
        });

        supervise("Command", &mut command_worker, || {
            let runtime = runtime.clone();
            let current_command = current_command.clone();
            let ready = ready.clone();
            let notifier = notifier.clone();
            Ok(thread::Builder::new().name("commands".into()).spawn(move || {
                let result = polling::run_with_state(&runtime, &current_command, || ready.load(Ordering::Acquire), &notifier);
                if let Err(error) = &result {
                    eprintln!("[ERROR] [Remote/Polling] Worker failed: {error:#}");
                }
                result
            })?)
        });
        thread::sleep(Duration::from_secs(5));
    }
}

fn supervise<T>(name: &str, worker: &mut Option<JoinHandle<T>>, start: impl FnOnce() -> Result<JoinHandle<T>>) {
    if worker.as_ref().is_some_and(|worker| worker.is_finished()) {
        if let Some(previous) = worker.take() {
            match previous.join() {
                Ok(_) => eprintln!("[WARN] [Runtime] {name} Worker stopped"),
                Err(_) => eprintln!("[ERROR] [Runtime] {name} Worker panicked"),
            }
        }
    }
    if worker.is_none() {
        eprintln!("[INFO] [Runtime] Starting {name} Worker");
        match start() {
            Ok(handle) => {
                *worker = Some(handle);
                eprintln!("[INFO] [Runtime] {name} Worker started");
            }
            Err(error) => {
                eprintln!("[ERROR] [Runtime] Cannot start {name} Worker: {error:#}");
            }
        }
    }
}

/* Đăng ký hoặc tái sử dụng Identity */
fn ensure_registration(runtime: &Runtime) -> Result<Uuid> {
    eprintln!("[INFO] [Runtime] Checking Provider registration");

    let server = runtime.config.control_plane_url()?;

    if identity::registered(&runtime.data_dir)? {
        let identity = identity::load(&runtime.data_dir)?;
        ensure!(client::endpoint(server, "heartbeat")? == client::endpoint(&identity.control_plane_url, "heartbeat")?, "Control Plane URL differs from registered identity");

        eprintln!("[INFO] [Runtime] Provider is already registered");
        eprintln!("[INFO] [Runtime] Provider ID: {}", identity.provider_id);

        return Ok(identity.provider_id);
    }

    ensure!(!identity::pending(&runtime.data_dir)?, "Provider registration requires reconciliation");

    eprintln!("[INFO] [Runtime] Provider is not registered");
    eprintln!("[INFO] [Runtime] Preparing Provider registration");

    let token = runtime.config.enrollment_token()?;
    let agent = Agent::open(runtime)?;
    let id = registration::register(&agent, server, &token)?;

    eprintln!("[INFO] [Runtime] Provider registered successfully");
    eprintln!("[INFO] [Runtime] Provider ID: {id}");

    Ok(id)
}

/* Chuẩn bị môi trường cấp phát tài nguyên */
fn initialize_environment(runtime: &Runtime) -> Result<()> {
    eprintln!("[INFO] [Runtime] Initializing Provider environment");
    eprintln!("[INFO] [Runtime] Checking system dependencies");
    for (name, path) in runtime.doctor()? {
        eprintln!("[INFO] [Runtime] {name}: {}", path.display());
    }
    let mut agent = Agent::open(runtime)?;

    eprintln!("[INFO] [Runtime] Checking Hypervisor");
    agent.driver().check()?;
    eprintln!("[INFO] [Runtime] Hypervisor is available");

    eprintln!("[INFO] [Runtime] Initializing virtual network");
    agent.driver().ensure_nat()?;
    eprintln!("[INFO] [Runtime] Virtual network initialized");

    eprintln!("[INFO] [Runtime] Validating resource configuration");
    agent.resource_info()?;
    eprintln!("[INFO] [Runtime] Resource configuration validated");

    if let Some(server) = runtime.config.image_server.as_deref() {
        eprintln!("[INFO] [Runtime] Synchronizing images");
        let report = agent.sync_images(server)?;
        if !report.errors.is_empty() {
            eprintln!("[WARN] [Runtime] Image synchronization completed with {} errors", report.errors.len());
        }
        eprintln!("[INFO] [Runtime] Image synchronization completed");
    }
    eprintln!("[INFO] [Runtime] Checking available images");
    let images = agent.list_images()?;
    let mut managed = 0;
    let mut direct_only = 0;
    let mut tailcat = 0;
    for image in images {
        eprintln!("[INFO] [Runtime] Image: {}, Guest OS: {:?}", image.id, image.details.os);
        if image.capabilities.supports_monitoring() {
            eprintln!("[INFO] [Runtime] Managed provisioning supported");
            managed += 1;

            if image.capabilities.tailcat {
                eprintln!("[INFO] [Runtime] Tailcat supported");
                tailcat += 1;
            }
        } else {
            eprintln!("[INFO] [Runtime] Direct boot only");
            direct_only += 1;
        }
    }

    eprintln!("[INFO] [Runtime] Managed image candidates: {managed}");
    eprintln!("[INFO] [Runtime] Direct boot only candidates: {direct_only}");
    eprintln!("[INFO] [Runtime] Tailcat image candidates: {tailcat}");
    eprintln!("[INFO] [Runtime] Total available images: {}", managed + direct_only);
    if managed == 0 {
        eprintln!("[WARN] [Runtime] No Golden Images with guest monitoring available");
    }

    eprintln!("[INFO] [Runtime] Checking guest monitoring configuration");
    runtime.config.guest_monitoring(&runtime.data_dir)?;

    eprintln!("[INFO] [Runtime] Guest monitoring configuration loaded");
    eprintln!("[INFO] [Runtime] Provider environment initialized");
    Ok(())
}

/* Khởi động Monitoring Worker */
fn start_monitoring(runtime: &Runtime, provider_id: Uuid) -> Result<JoinHandle<()>> {
    eprintln!("[INFO] [Runtime] Starting Monitoring Worker");
    let server = runtime.config.prometheus_url()?;
    let token = runtime.config.metrics_token();
    let worker = monitoring::start(runtime.clone(), provider_id, server, token)?;
    eprintln!("[INFO] [Runtime] Monitoring Worker created");
    Ok(worker)
}