use super::{client, identity, polling, registration};
use crate::{bootstrap::Runtime, compute::Agent, monitoring};
use anyhow::{bail, ensure, Context, Result};
use std::{env, fs::OpenOptions, sync::{Arc, Mutex}, thread::JoinHandle};
use uuid::Uuid;

/* Điều phối toàn bộ vòng đời Agent */
pub fn run(runtime: &Runtime) -> Result<()> {
    eprintln!("[INFO] [Runtime] Starting Provider Agent");

    let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(runtime.data_dir.join("runtime.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Agent Runtime is already running")?;

    eprintln!("[INFO] [Runtime] Runtime lock acquired");

    let provider_id = ensure_registration(runtime)?;
    initialize_environment(runtime)?;

    let monitoring = start_monitoring(runtime, provider_id)?;
    let current_command = Arc::new(Mutex::new(None));
    let mut heartbeat = None;

    eprintln!("[INFO] [Runtime] Starting Command Worker");

    polling::run_with_state(runtime, &current_command, || {
        ensure!(!monitoring.is_finished(), "Monitoring Worker stopped unexpectedly");

        if heartbeat.is_none() {
            eprintln!("[INFO] [Runtime] Command Worker initialized");
            eprintln!("[INFO] [Runtime] Starting Heartbeat Worker");

            heartbeat = Some(super::heartbeat::start_ready(runtime, current_command.clone())?);

            eprintln!("[INFO] [Runtime] First heartbeat accepted");
            eprintln!("[INFO] [Runtime] Provider {provider_id} is ready");
        }

        check_heartbeat(&mut heartbeat)
    }).context("Agent Runtime stopped")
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

    let token = env::var("COCKPIT_ENROLLMENT_TOKEN").context("Missing COCKPIT_ENROLLMENT_TOKEN")?;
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
        ensure!(report.errors.is_empty(), "Image synchronization completed with errors");
        eprintln!("[INFO] [Runtime] Image synchronization completed");
    }
    eprintln!("[INFO] [Runtime] Checking available Golden Images");
    let images = agent.list_images()?;
    let mut available = 0;
    for image in images {
        if image.capabilities.supports_monitoring() {
            eprintln!("[INFO] [Runtime] Golden Image {} is available", image.id);
            available += 1;
        } else {
            eprintln!("[WARN] [Runtime] Image {} does not support required guest monitoring", image.id);
        }
    }
    ensure!(available > 0, "No supported Golden Images available");

    eprintln!("[INFO] [Runtime] Available Golden Images: {available}");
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
    let token = env::var("COCKPIT_METRICS_TOKEN").ok();
    let worker = monitoring::start(runtime.clone(), provider_id, server, token)?;
    eprintln!("[INFO] [Runtime] Monitoring Worker created");
    Ok(worker)
}

/*	Giám sát Heartbeat Worker */
fn check_heartbeat(worker: &mut Option<JoinHandle<Result<()>>>) -> Result<()> {
    if worker.as_ref().is_some_and(|worker| worker.is_finished()) {
        let worker = worker.take().context("Missing Heartbeat Worker")?;
        match worker.join() {
            Ok(Ok(())) => bail!("Heartbeat Worker stopped unexpectedly"),
            Ok(Err(error)) => bail!("Heartbeat Worker failed: {error:#}"),
            Err(_) => bail!("Heartbeat Worker panicked"),
        }
    }
    Ok(())
}