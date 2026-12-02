mod bootstrap;

use anyhow::{bail, Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::{env, fs, net::SocketAddr, path::{Path, PathBuf}, time::Duration};
use uuid::Uuid;
use provider_ragent::{compute::{Agent, CreateVmRequest}, host, hypervisor};
use provider_ragent::image::{ImageDetails, ImportImageRequest};
use provider_ragent::network::{self, PortForwardRule};
use provider_ragent::provisioning;

fn print(value: impl Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

fn read_json<T: DeserializeOwned>(file: &str) -> Result<T> {
    let bytes = fs::read(file).with_context(|| format!("Cannot read {file}"))?;
    serde_json::from_slice(&bytes).with_context(|| format!("Invalid JSON in {file}"))
}

fn main() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = arguments.iter().map(String::as_str).collect();

    if matches!(args.as_slice(), [] | ["--help"] | ["help"]) {
        println!("host | hypervisor check | resource");
        println!("image list | get ID | search KEYWORD | import REQUEST_JSON SOURCE | update ID DETAILS_JSON | verify ID | delete ID");
        println!("vm create REQUEST_JSON | list | get ID | start ID | stop ID | delete ID | update ID CPU MEMORY_MIB");
        println!("vm network ID | endpoint ID PORT | check ID PORT | forward add ID RULE_JSON | forward remove ID NAME");
        return Ok(());
    }

    let dependencies = unsafe { bootstrap::init()? };

    if args.as_slice() == ["doctor"] {
        return print(dependencies);
    }

    let root = env::var_os("AGENT_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("data"));
    let mut agent = Agent::open(&root)?;

    match args.as_slice() {
        ["host"] => print(host::info(&agent.root().join("instances"))?),

        ["hypervisor", "check"] => {
            let driver = hypervisor::detect()?;
            driver.check()?;
            print(driver.kind())
        }

        ["resource"] => print(agent.resource_info()?),

        ["image", "list"] => print(agent.list_images()?),

        ["image", "get", id] => print(agent.get_image(id)?),

        ["image", "search", keyword] => print(agent.search_images(keyword)?),

        ["image", "import", file, source] => {
            let request: ImportImageRequest = read_json(file)?;
            print(agent.import_image(request, Path::new(source))?)
        }

        ["image", "update", id, file] => {
            let details: ImageDetails = read_json(file)?;
            print(agent.update_image(id, details)?)
        }

        ["image", "verify", id] => agent.verify_image(id),

        ["image", "delete", id] => agent.delete_image(id),

        ["vm", "create", file] => {
            let request: CreateVmRequest = read_json(file)?;
            print(provisioning::create(&mut agent, request)?)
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

        _ => bail!("Invalid command. Use --help"),
    }
}