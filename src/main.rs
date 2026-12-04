use anyhow::{bail, ensure, Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::{env, fs, net::SocketAddr, time::Duration};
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
    let server = runtime.config.prometheus_url()?.to_owned();
    let token = env::var("COCKPIT_METRICS_TOKEN").ok();
    monitoring::start(runtime, provider_id, &server, token)
}

fn main() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = arguments.iter().map(String::as_str).collect();

    if matches!(args.as_slice(), [] | ["--help"] | ["help"]) {
        println!("doctor | host | hypervisor check | resource");
        println!("image sync | list | get ID | search KEYWORD | update ID DETAILS_JSON | verify ID | delete ID");
        println!("vm create REQUEST_JSON | list | get ID | start ID | stop ID | delete ID | update ID CPU MEMORY_MIB");
        println!("vm network ID | endpoint ID PORT | check ID PORT | forward add ID RULE_JSON | forward remove ID NAME");
        println!("vm recover [--dry-run]");
        println!("register | run | metrics");
        return Ok(());
    }

    if args.as_slice() == ["register"] {
        bail!("Cockpit registration is temporarily disabled");
    }

    let runtime = bootstrap::init()?;

    match args.as_slice() {
        ["doctor"] => return print(runtime.doctor()?),
        ["host"] => return print(host::info(&runtime.data_dir.join("instances"))?),
        ["hypervisor", "check"] => {
            let driver = hypervisor::detect_with_tools(&runtime.tools)?;
            driver.check()?;
            return print(driver.kind());
        }
        ["register"] => {
            let server = runtime.config.control_plane_url()?;
            let token = env::var("COCKPIT_ENROLLMENT_TOKEN").context("Missing COCKPIT_ENROLLMENT_TOKEN")?;
            let agent = Agent::open(&runtime)?;
            let id = remote::register(&agent, server, &token)?;

            return print(serde_json::json!({"registered": true, "provider_id": id}));
        }
        ["run"] => {
            let root = runtime.data_dir.clone();
            let id = remote::provider_id(&root)?;

            let _monitoring = match start_monitoring(runtime, id) {
                Ok(worker) => Some(worker),
                Err(error) => {
                    eprintln!("Cannot start monitoring: {error:#}");
                    None
                }
            };

            return remote::run_heartbeat(&root);
        }
        ["metrics"] => {
            let id = runtime.config.monitoring_provider_id(&runtime.data_dir)?;
            let worker = start_monitoring(runtime, id)?;

            return worker.join().map_err(|_| anyhow::anyhow!("Monitoring thread failed"));
        }
        _ => (),
    }

    let mut agent = Agent::open(&runtime)?;

    match args.as_slice() {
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
            let monitoring = runtime.config.guest_monitoring(&runtime.data_dir, &request.image)?;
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