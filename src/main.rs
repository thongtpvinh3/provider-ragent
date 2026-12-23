use anyhow::{bail, ensure, Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::{env, fs, net::SocketAddr, process::ExitCode, time::{Duration, Instant}};
use uuid::Uuid;
use provider_ragent::{bootstrap::{self, Runtime}, compute::{Agent, CreateVmRequest}, host,
                      hypervisor, remote, provisioning, monitoring};
use provider_ragent::image::ImageDetails;
use provider_ragent::network::{self, PortForwardRule};

fn print(value: impl Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

fn read_json<T: DeserializeOwned>(file: &str) -> Result<T> {
    let bytes = fs::read(file).with_context(|| format!("Cannot read {file}"))?;
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    serde_json::from_slice(bytes).with_context(|| format!("Invalid JSON in {file}"))
}

fn start_monitoring(runtime: Runtime, provider_id: Uuid) -> Result<std::thread::JoinHandle<()>> {
    eprintln!("[INFO] Initializing Monitoring Worker");

    let server = runtime.config.prometheus_url()?.to_owned();
    let token = runtime.config.metrics_token();
    let worker = monitoring::start(runtime, provider_id, &server, token)?;

    eprintln!("[INFO] Monitoring Worker created");
    Ok(worker)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let started = Instant::now();

    let count = if args.starts_with(&["vm", "forward"]) { 3 } else { 2 };
    let command = args.iter().take(count).copied().collect::<Vec<_>>().join(" ");

    eprintln!("[INFO] Provider Ragent v{}", env!("CARGO_PKG_VERSION"));
    eprintln!("[INFO] Executing command: {}", if command.is_empty() { "help" } else { &command });

    match execute(&args) {
        Ok(_) => {
            eprintln!("[INFO] Command completed in {} ms", started.elapsed().as_millis());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("[ERROR] {error:#}");
            eprintln!("[ERROR] Command failed after {} ms", started.elapsed().as_millis());
            ExitCode::FAILURE
        }
    }
}

fn execute(args: &[&str]) -> Result<()> {
    if matches!(args, [] | ["--help"] | ["help"]) {
        println!("doctor | host | hypervisor check | resource");
        println!("image sync | list | get ID | search KEYWORD | update ID DETAILS_JSON | verify ID | delete ID");
        println!("vm create REQUEST_JSON | list | get ID | start ID | stop ID | delete ID | update ID CPU MEMORY_MIB");
        println!("vm network ID | endpoint ID PORT | check ID PORT | forward add ID RULE_JSON | forward remove ID NAME");
        println!("vm recover [--dry-run]");
        println!("register | registration status | run | metrics | commands");
        println!("commands reconcile COMMAND_ID RESULT_JSON");
        return Ok(());
    }

    if let ["prepare-install", source, target, data] = args {
        let path = bootstrap::prepare_install(std::path::Path::new(source), std::path::Path::new(target), std::path::Path::new(data))?;
        println!("{}", path.display());
        return Ok(());
    }

    if matches!(args, ["--version"]) {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    eprintln!("[INFO] Initializing Runtime");
    let runtime = bootstrap::init()?;
    eprintln!("[INFO] Runtime initialized");
    eprintln!("[INFO] Data directory: {}", runtime.data_dir.display());

    match args {
        ["doctor"] => {
            eprintln!("[INFO] Checking system dependencies");
            return print(runtime.doctor()?);
        }

        ["commands"] => {
            eprintln!("[INFO] Starting Command Polling Worker");
            return remote::run_polling(&runtime);
        }

        ["commands", "reconcile", id, path] => {
            let id = Uuid::parse_str(id)?;
            let result: remote::model::CommandResult = read_json(path)?;
            return remote::reconcile(&runtime, id, &result);
        }

        ["registration", "status"] => {
            eprintln!("[INFO] Checking Provider registration status");
            return print(remote::registration_status(&runtime.data_dir)?);
        }

        ["host"] => {
            eprintln!("[INFO] Collecting host information");
            return print(host::info(&runtime.data_dir.join("instances"))?);
        }

        ["hypervisor", "check"] => {
            eprintln!("[INFO] Detecting Hypervisor");
            let driver = hypervisor::detect_with_tools(&runtime.tools)?;
            eprintln!("[INFO] Checking Hypervisor");
            driver.check()?;
            return print(driver.kind());
        }

        ["register"] => {
            eprintln!("[INFO] Initializing Provider registration");

            let server = runtime.config.control_plane_url()?;
            let token = runtime.config.enrollment_token()?;

            eprintln!("[INFO] Initializing local Agent");
            let agent = Agent::open(&runtime)?;
            eprintln!("[INFO] Local Agent initialized");

            let id = remote::register(&agent, server, &token)?;
            eprintln!("[INFO] Provider registered successfully");
            eprintln!("[INFO] Provider ID: {id}");

            return print(serde_json::json!({"registered": true, "provider_id": id}));
        }

        ["run"] => {
            return remote::run_agent(&runtime);
        }

        ["metrics"] => {
            eprintln!("[INFO] Starting standalone monitoring");

            let id = runtime.config.monitoring_provider_id(&runtime.data_dir)?;
            eprintln!("[INFO] Provider ID: {id}");

            let worker = start_monitoring(runtime, id)?;
            return worker.join().map_err(|_| anyhow::anyhow!("Monitoring thread failed"));
        }

        _ => (),
    }

    eprintln!("[INFO] Initializing local Agent");
    let mut agent = Agent::open(&runtime)?;
    eprintln!("[INFO] Local Agent initialized");

    match args {
        ["resource"] => print(agent.resource_info()?),

        ["image", "sync"] => {
            let server = runtime.config.image_server.as_deref().context("Image server is not configured")?;
            let report = agent.sync_images(server)?;
            let success = report.errors.is_empty();
            print(report)?;
            ensure!(success, "Image synchronization completed with errors");
            Ok(())
        }

        ["image", "list"] => print(agent.list_images()?),
        ["image", "get", id] => print(agent.get_image(id)?),
        ["image", "search", keyword] => print(agent.search_images(keyword)?),

        ["image", "update", id, file] => {
            let details: ImageDetails = read_json(file)?;
            print(agent.update_image(id, details)?)
        }

        ["image", "verify", id] => agent.verify_image(id),
        ["image", "delete", id] => agent.delete_image(id),

        ["vm", "create", file] => {
            let request: CreateVmRequest = read_json(file)?;
            let monitoring = if request.managed() {
                Some(runtime.config.guest_monitoring(&runtime.data_dir)?)
            } else {
                None
            };
            print(provisioning::create(&mut agent, request, monitoring)?)
        }

        ["vm", "list"] => print(agent.list()?),
        ["vm", "get", id] => print(agent.get(Uuid::parse_str(id)?)?),
        ["vm", "start", id] => agent.start(Uuid::parse_str(id)?),
        ["vm", "stop", id] => agent.stop(Uuid::parse_str(id)?),
        ["vm", "delete", id] => agent.delete(Uuid::parse_str(id)?),

        ["vm", "update", id, cpu, memory] => {
            print(agent.update(Uuid::parse_str(id)?, cpu.parse()?, memory.parse()?)?)
        }

        ["vm", "network", id] => print(agent.network_info(Uuid::parse_str(id)?)?),

        ["vm", "endpoint", id, port] => {
            print(agent.tcp_endpoints(Uuid::parse_str(id)?, port.parse()?)?)
        }

        ["vm", "check", id, port] => {
            let endpoints = agent.tcp_endpoints(Uuid::parse_str(id)?, port.parse()?)?;

            for endpoint in endpoints {
                if network::check_tcp(SocketAddr::V4(endpoint), Duration::from_secs(3)).is_ok() {
                    return print(endpoint);
                }
            }

            bail!("No reachable TCP endpoint")
        }

        ["vm", "forward", "add", id, file] => {
            let rule: PortForwardRule = read_json(file)?;
            agent.add_port_forward(Uuid::parse_str(id)?, &rule)
        }

        ["vm", "forward", "remove", id, name] => {
            agent.remove_port_forward(Uuid::parse_str(id)?, name)
        }

        ["vm", "recover"] | ["vm", "recover", "--dry-run"] => {
            let dry_run = args.contains(&"--dry-run");
            let report = provisioning::recover(&mut agent, dry_run)?;
            let success = !report.has_issues();

            print(report)?;
            ensure!(success, "Recovery requires manual inspection");
            Ok(())
        }

        _ => bail!("Invalid command. Use --help"),
    }
}