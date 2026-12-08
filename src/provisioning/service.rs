use anyhow::{ensure, Result};
use std::time::Instant;
use uuid::Uuid;
use crate::{cloudinit, network, storage};
use crate::cloudinit::GuestMonitoringConfig;
use crate::compute::{Agent, CreateVmRequest, VmRecord, VirtualMachine};
use crate::command::{CommandInterrupted, RecoveryRequired};
use crate::hypervisor::VmState;
use super::{validation, rollback};

pub fn create(agent: &mut Agent, request: CreateVmRequest, monitoring: GuestMonitoringConfig) -> Result<VirtualMachine> {
    create_with_id(agent, Uuid::new_v4(), request, monitoring)
}


pub fn create_with_id(agent: &mut Agent, id: Uuid, request: CreateVmRequest, monitoring: GuestMonitoringConfig) -> Result<VirtualMachine> {
    let started = Instant::now();

    eprintln!("[INFO] [Provisioning] Initializing VM provisioning");
    eprintln!("[INFO] [Provisioning] VM ID: {id}");
    eprintln!("[INFO] [Provisioning] VM name: {:?}", request.name);
    eprintln!("[INFO] [Provisioning] Source image: {:?}", request.image);

    ensure!(!id.is_nil(), "Invalid VM ID");

    let qemu = agent.tools().qemu_img()?;
    let iso = agent.tools().iso_generator()?;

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

    eprintln!("[INFO] [Provisioning] Creating VM record");

    let dir = agent.repository().create(&record)?;
    let mut hypervisor_started = false;

    let result = (|| -> Result<VmState> {
        eprintln!("[INFO] [Provisioning] Preparing Cloud-init Seed ISO");
        let seed = cloudinit::prepare(&iso, &dir, &config.cloudinit)?;

        eprintln!("[INFO] [Provisioning] Preparing virtual disk");
        let disk = storage::prepare(&qemu, &config.source, &dir, record.request.resources.disk_gib, config.format)?;

        eprintln!("[INFO] [Provisioning] Defining VM on Hypervisor");
        hypervisor_started = true;

        agent.driver().define(id, record.request.resources, &disk, &seed, &dir)?;

        if config.cloudinit.guest_monitoring.as_ref().is_some_and(|value| value.allow_host_loopback) {
            eprintln!("[INFO] [Provisioning] Enabling host loopback access");
            agent.driver().enable_host_loopback(id)?;
        }

        for rule in &record.request.port_forwards {
            eprintln!("[INFO] [Provisioning] Configuring forwarding {}:{} -> {}", rule.host_ip, rule.host_port, rule.guest_port);
            network::add(agent.driver(), id, rule)?;
        }

        eprintln!("[INFO] [Provisioning] Verifying VM state");

        let state = agent.driver().state(id)?;
        ensure!(state == VmState::Stopped, "Unexpected VM state: {state:?}");

        eprintln!("[INFO] [Provisioning] Committing VM record");

        record.provisioning_complete = true;
        agent.repository().save(&record)?;

        Ok(state)
    })();

    match result {
        Ok(state) => {
            eprintln!("[INFO] [Provisioning] VM {id} created successfully in {} ms", started.elapsed().as_millis());
            Ok(VirtualMachine { record, state })
        }
        Err(error) => {
            eprintln!("[ERROR] [Provisioning] VM {id} provisioning failed: {error:#}");

            if let Some(interrupted) = error.downcast_ref::<CommandInterrupted>() {
                if hypervisor_started || !interrupted.terminated() {
                    eprintln!("[ERROR] [Provisioning] VM {id} requires recovery");
                    return Err(error.context(RecoveryRequired(format!("VM {id} operation interrupted; recovery required"))));
                }
            }

            eprintln!("[INFO] [Provisioning] Rolling back VM {id}");

            let cleanup = if hypervisor_started {
                rollback::execute(agent, id)
            } else {
                agent.repository().delete(id)
            };

            match cleanup {
                Ok(()) => {
                    eprintln!("[INFO] [Provisioning] VM {id} resources released successfully");
                    Err(error.context(format!("VM {id} provisioning failed; rollback completed")))
                }
                Err(cleanup) => {
                    eprintln!("[ERROR] [Provisioning] VM {id} rollback failed: {cleanup:#}");
                    Err(error.context(RecoveryRequired(format!("VM {id} rollback failed: {cleanup:#}"))))
                }
            }
        }
    }
}