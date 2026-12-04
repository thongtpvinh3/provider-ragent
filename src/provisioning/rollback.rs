use anyhow::{bail, ensure, Context, Result};
use std::time::Instant;
use uuid::Uuid;
use crate::compute::Agent;
use crate::hypervisor::VmState;

pub(super) fn execute(agent: &Agent, id: Uuid) -> Result<()> {
    let started = Instant::now();
    eprintln!("[INFO] [Provisioning] Starting rollback for VM {id}");

    let record = agent.repository().find(id)?;
    ensure!(!record.provisioning_complete, "Cannot roll back a completed VM");

    let driver = agent.driver();
    let state = driver.state(id)?;

    eprintln!("[INFO] [Provisioning] VM {id} state: {state:?}");

    match state {
        VmState::Missing => {
            eprintln!("[INFO] [Provisioning] VM {id} is absent from Hypervisor");
        }
        VmState::Stopped => {
            eprintln!("[INFO] [Provisioning] Removing incomplete VM {id} from Hypervisor");
            driver.delete(id).context("Cannot remove VM from Hypervisor")?;
            ensure!(driver.state(id)? == VmState::Missing, "VM still exists after deletion");
            eprintln!("[INFO] [Provisioning] VM {id} removed from Hypervisor");
        }
        VmState::Running => bail!("Cannot roll back a running VM"),
        VmState::Other => bail!("Cannot roll back an unknown VM state"),
    }
    eprintln!("[INFO] [Provisioning] Removing local data for VM {id}");
    agent.repository().delete(id).context("Cannot remove local VM data")?;
    eprintln!("[INFO] [Provisioning] Rollback completed for VM {id} in {} ms", started.elapsed().as_millis());
    Ok(())
}