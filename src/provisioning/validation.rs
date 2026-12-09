use anyhow::{ensure, Context, Result};
use std::path::PathBuf;
use uuid::Uuid;
use crate::{cloudinit, network, storage};
use crate::cloudinit::{CloudInitConfig, GuestMonitoringConfig};
use crate::compute::{Agent, CreateVmRequest};
use crate::hypervisor::{HypervisorType, VmState};
use crate::storage::DiskFormat;


pub(super) struct PreparedConfig {
    pub cloudinit: Option<CloudInitConfig>,
    pub source: PathBuf,
    pub format: DiskFormat,
}

pub(super) fn validate(agent: &Agent, id: Uuid, request: &CreateVmRequest, monitoring: Option<GuestMonitoringConfig>) -> Result<PreparedConfig> {
    eprintln!("[INFO] [Provisioning] Step 02: Loading image metadata");
    let image = agent.get_image(&request.image)?;

    eprintln!("[INFO] [Provisioning] Image ID: {}", image.id);
    eprintln!("[INFO] [Provisioning] Guest OS: {:?}", image.details.os);
    eprintln!("[INFO] [Provisioning] Architecture: {}", image.details.architecture);
    eprintln!("[INFO] [Provisioning] Image capabilities: {:?}", image.capabilities);

    eprintln!("[INFO] [Provisioning] Step 03: Resolving guest initialization mode");
    eprintln!("[INFO] [Provisioning] Guest initialization: {:?}", request.guest_init);

    let driver = agent.driver();

    eprintln!("[INFO] [Provisioning] Step 04: Validating provisioning request");

    ensure!(image.details.architecture == "x86_64", "Unsupported image architecture");
    ensure!(!image.details.os.trim().is_empty(), "Invalid Guest OS");
    ensure!(!request.name.trim().is_empty() && request.name.len() <= 63, "Invalid VM name");
    ensure!(!request.name.chars().any(char::is_control), "Invalid VM name");

    if let Some(os_type) = &request.hardware.virtualbox_os_type {
        ensure!(!os_type.is_empty() && os_type.len() <= 64, "Invalid VirtualBox OS type");
        ensure!(os_type.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'), "Invalid VirtualBox OS type");
    }

    eprintln!("[INFO] [Provisioning] Firmware: {:?}", request.hardware.firmware);
    eprintln!("[INFO] [Provisioning] Hardware compatibility: {}", request.hardware.compatible);

    let config = if request.managed() {
        eprintln!("[INFO] [Provisioning] Validating managed image capabilities");
        image.ensure_monitoring()?;

        let monitoring = monitoring.context("Missing guest monitoring configuration")?;
        ensure!(!monitoring.allow_host_loopback || driver.kind() == HypervisorType::VirtualBox, "Host loopback access requires VirtualBox");

        let mut config = CloudInitConfig::new(id, request.name.clone(), request.ssh_public_key.clone());
        config.guest_os = image.details.os.trim().to_ascii_lowercase();
        config.packages = request.packages.clone();
        config.guest_monitoring = Some(monitoring);

        eprintln!("[INFO] [Provisioning] Guest monitoring enabled");

        if let Some(tailcat) = &request.guest_tailcat {
            eprintln!("[INFO] [Provisioning] Checking Tailcat capability");
            ensure!(image.capabilities.tailcat, "Image does not support Tailcat");
            config.guest_tailcat = Some(tailcat.clone());
            eprintln!("[INFO] [Provisioning] Guest Tailcat enabled");
        } else {
            eprintln!("[INFO] [Provisioning] Guest Tailcat disabled");
        }

        cloudinit::validate(&config)?;
        eprintln!("[INFO] [Provisioning] Cloud-init configuration validated");

        Some(config)
    } else {
        ensure!(request.ssh_public_key.is_empty(), "SSH key injection requires Cloud-init");
        ensure!(request.packages.is_empty(), "Package installation requires Cloud-init");
        ensure!(request.guest_tailcat.is_none(), "Tailcat initialization requires Cloud-init");

        eprintln!("[INFO] [Provisioning] Direct boot mode enabled");
        eprintln!("[WARN] [Provisioning] Automatic guest monitoring disabled");
        eprintln!("[INFO] [Provisioning] Guest Tailcat disabled");

        None
    };

    eprintln!("[INFO] [Provisioning] Validating requested resources");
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

    eprintln!("[INFO] [Provisioning] Provisioning request validated successfully");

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