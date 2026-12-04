use anyhow::Result;
use uuid::Uuid;
use crate::{cloudinit, network, storage};
use crate::cloudinit::GuestMonitoringConfig;
use crate::compute::{Agent, CreateVmRequest, VmRecord, VirtualMachine};
use super::{validation, rollback};
use crate::command::CommandInterrupted;

pub fn create(agent: &mut Agent, request: CreateVmRequest, monitoring: GuestMonitoringConfig) -> Result<VirtualMachine> {
    let qemu = agent.tools().qemu_img()?;
    let iso = agent.tools().iso_generator()?;
    let id = Uuid::new_v4();
    let config = validation::validate(agent, id, &request, monitoring)?;

    network::prepare(agent.driver(), request.network)?;

    let mut record = VmRecord {
        id,
        request,
        provisioning_complete: false,
    };

    let dir = agent.repository().create(&record)?;

    let result = (|| -> Result<()> {
        let seed = cloudinit::prepare(&iso, &dir, &config.cloudinit)?;
        let disk = storage::prepare(&qemu, &config.source, &dir, record.request.resources.disk_gib, config.format)?;

        agent.driver().define(id, record.request.resources, &disk, &seed, &dir)?;

        if config.cloudinit.guest_monitoring.as_ref().is_some_and(|value| value.allow_host_loopback) {
            agent.driver().enable_host_loopback(id)?;
        }

        for rule in &record.request.port_forwards {
            network::add(agent.driver(), id, rule)?;
        }

        record.provisioning_complete = true;
        agent.repository().save(&record)
    })();

    if let Err(error) = result {
        if error.is::<CommandInterrupted>() {
            return Err(error.context(format!("Provisioning interrupted for VM {id}; inspect Hypervisor before running vm recover")));
        }
        return match rollback::execute(agent, id) {
            Ok(()) => Err(error.context(format!("Provisioning failed for VM {id}; rollback completed"))),
            Err(rollback) => Err(error.context(format!("Provisioning failed for VM {id}; rollback failed: {rollback:#}; use vm recover"))),
        };
    }

    agent.get(id).map_err(|error| error.context(format!("VM {id} created; state query failed")))
}