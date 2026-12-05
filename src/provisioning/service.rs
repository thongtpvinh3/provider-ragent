use anyhow::Result;
use std::time::Instant;
use uuid::Uuid;
use crate::{cloudinit, network, storage};
use crate::cloudinit::GuestMonitoringConfig;
use crate::compute::{Agent, CreateVmRequest, VmRecord, VirtualMachine};
use super::{validation, rollback};
use crate::command::CommandInterrupted;

pub fn create(agent: &mut Agent, request: CreateVmRequest, monitoring: GuestMonitoringConfig) -> Result<VirtualMachine> {
    create_with_id(agent, Uuid::new_v4(), request, monitoring)
}


pub fn create_with_id(agent: &mut Agent, id: Uuid, request: CreateVmRequest, monitoring: GuestMonitoringConfig) -> Result<VirtualMachine> {let started = Instant::now();
    eprintln!("[INFO] [Provisioning] Initializing VM provisioning");
    anyhow::ensure!(!id.is_nil(), "Invalid VM ID");
    let qemu = agent.tools().qemu_img()?;
    let iso = agent.tools().iso_generator()?;

    eprintln!("[INFO] [Provisioning] VM ID: {id}");
    eprintln!("[INFO] [Provisioning] VM name: {:?}", request.name);
    eprintln!("[INFO] [Provisioning] Source image: {:?}", request.image);
    eprintln!("[INFO] [Provisioning] Validating provisioning request");

    let config = validation::validate(agent, id, &request, monitoring)?;
    eprintln!("[INFO] [Provisioning] Provisioning request validated");

    eprintln!("[INFO] [Provisioning] Preparing virtual network");
    network::prepare(agent.driver(), request.network)?;

    let mut record = VmRecord {
        id,
        request,
        provisioning_complete: false,
    };

    eprintln!("[INFO] [Provisioning] Creating incomplete VM record");
    let dir = agent.repository().create(&record)?;

    let result = (|| -> Result<()> {
        eprintln!("[INFO] [Provisioning] Preparing Cloud-init Seed ISO for VM {id}");
        let seed = cloudinit::prepare(&iso, &dir, &config.cloudinit)?;

        eprintln!("[INFO] [Provisioning] Preparing {} GiB virtual disk", record.request.resources.disk_gib);
        let disk = storage::prepare(&qemu, &config.source, &dir, record.request.resources.disk_gib, config.format)?;

        eprintln!("[INFO] [Provisioning] Defining VM {id} on Hypervisor");
        agent.driver().define(id, record.request.resources, &disk, &seed, &dir)?;
        eprintln!("[INFO] [Provisioning] VM {id} defined successfully");

        if config.cloudinit.guest_monitoring.as_ref().is_some_and(|value| value.allow_host_loopback) {
            eprintln!("[INFO] [Provisioning] Enabling host loopback access");
            agent.driver().enable_host_loopback(id)?;
        }

        if !record.request.port_forwards.is_empty() {
            eprintln!("[INFO] [Provisioning] Configuring {} port forwarding rules", record.request.port_forwards.len());
        }

        for rule in &record.request.port_forwards {
            network::add(agent.driver(), id, rule)?;
        }

        eprintln!("[INFO] [Provisioning] Saving completed VM record");
        record.provisioning_complete = true;
        agent.repository().save(&record)
    })();

    if let Err(error) = result {
        if error.is::<CommandInterrupted>() {
            eprintln!("[WARN] [Provisioning] Provisioning interrupted for VM {id}");
            eprintln!("[WARN] [Provisioning] Automatic rollback skipped; manual inspection required");
            return Err(error.context(format!("Provisioning interrupted for VM {id}; inspect Hypervisor before running vm recover")));
        }
        eprintln!("[WARN] [Provisioning] Provisioning failed for VM {id}; initiating rollback");
        return match rollback::execute(agent, id) {
            Ok(()) => Err(error.context(format!("Provisioning failed for VM {id}; rollback completed"))),
            Err(rollback) => Err(error.context(format!("Provisioning failed for VM {id}; rollback failed: {rollback:#}; use vm recover"))),
        };
    }
    eprintln!("[INFO] [Provisioning] VM {id} provisioning committed in {} ms", started.elapsed().as_millis());
    let vm = agent.get(id).map_err(|error| error.context(format!("VM {id} created; state query failed")))?;
    eprintln!("[INFO] [Provisioning] VM {id} created successfully");
    Ok(vm)
}