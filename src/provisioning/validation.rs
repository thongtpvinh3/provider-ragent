use anyhow::{ensure, Result};
use std::path::PathBuf;
use uuid::Uuid;
use crate::{cloudinit, network, storage};
use crate::cloudinit::{CloudInitConfig, GuestOs, GuestMonitoringConfig};
use crate::compute::{Agent, CreateVmRequest};
use crate::hypervisor::{HypervisorType, VmState};
use crate::storage::DiskFormat;


pub(super) struct PreparedConfig {
    pub cloudinit: CloudInitConfig,
    pub source: PathBuf,
    pub format: DiskFormat,
}

pub(super) fn validate(agent: &Agent, id: Uuid, request: &CreateVmRequest, monitoring: GuestMonitoringConfig) -> Result<PreparedConfig> {
    eprintln!("[INFO] [Provisioning] Loading image metadata for {}", request.image);
    let image = agent.get_image(&request.image)?;

    eprintln!("[INFO] [Provisioning] Validating image capabilities");
    image.ensure_monitoring()?;

    eprintln!("[INFO] [Provisioning] Image capabilities: {:?}", image.capabilities);
    eprintln!("[INFO] [Provisioning] Image supports guest monitoring");

    let driver = agent.driver();
    let mut config = CloudInitConfig::new(id, request.name.clone(), request.ssh_public_key.clone());

    config.guest_os = match image.details.os.to_ascii_lowercase().as_str() {
        "ubuntu" => GuestOs::Ubuntu,
        "debian" => GuestOs::Debian,
        _ => anyhow::bail!("Unsupported Guest OS: {}", image.details.os),
    };

    config.packages = request.packages.clone();
    ensure!(!monitoring.allow_host_loopback || driver.kind() == HypervisorType::VirtualBox, "Host loopback access requires VirtualBox");

    config.guest_monitoring = Some(monitoring);

    if let Some(tailcat) = &request.guest_tailcat {
        eprintln!("[INFO] [Provisioning] Checking Tailcat image capability");
        ensure!(image.capabilities.tailcat, "Image does not support Tailcat");
        eprintln!("[INFO] [Provisioning] Preparing Tailcat configuration for VM {id}");
        config.guest_tailcat = Some(tailcat.clone());
    }
    cloudinit::validate(&config)?;
    eprintln!("[INFO] [Provisioning] Cloud-init configuration validated");

    ensure!(image.details.architecture == "x86_64", "Unsupported image architecture");
    ensure!(storage::gib_to_bytes(request.resources.disk_gib)? >= image.virtual_size_bytes, "Requested disk is smaller than image");

    agent.check_resources(request.resources, None)?;
    eprintln!("[INFO] [Provisioning] Checking physical disk space");

    let format = driver.disk_format();
    let available = fs2::available_space(&agent.root().join("instances"))?;
    let required = storage::required_space(request.resources.disk_gib, format)?;

    eprintln!("[INFO] [Provisioning] Required disk space: {:.2} GiB", required as f64 / 1073741824.0);
    eprintln!("[INFO] [Provisioning] Available disk space: {:.2} GiB", available as f64 / 1073741824.0);

    storage::check_space(available, request.resources.disk_gib, format)?;

    eprintln!("[INFO] [Provisioning] Physical disk space validated");

    eprintln!("[INFO] [Provisioning] Checking Hypervisor");
    driver.check()?;
    eprintln!("[INFO] [Provisioning] Hypervisor validated");

    eprintln!("[INFO] [Provisioning] Validating virtual network");
    validate_network(agent, request)?;
    eprintln!("[INFO] [Provisioning] Virtual network validated");

    eprintln!("[INFO] [Provisioning] Verifying source image");
    agent.verify_image(&request.image)?;

    eprintln!("[INFO] [Provisioning] Checking VM UUID");
    ensure!(driver.state(id)? == VmState::Missing, "VM UUID collision");

    Ok(PreparedConfig {
        cloudinit: config,
        source: agent.resolve_image(&request.image)?,
        format,
    })
}

fn validate_network(agent: &Agent, request: &CreateVmRequest) -> Result<()> {
    if request.port_forwards.is_empty() {
        return Ok(());
    }

    ensure!(agent.driver().kind() == HypervisorType::VirtualBox, "Port forwarding is supported only on VirtualBox");

    for (index, rule) in request.port_forwards.iter().enumerate() {
        network::validate_rule(rule)?;

        ensure!(!request.port_forwards[..index].iter().any(|other| {
            other.name == rule.name || (other.host_ip == rule.host_ip && other.host_port == rule.host_port)
        }), "Duplicate forwarding rule");

        agent.check_forward_port(None, rule)?;
    }

    Ok(())
}