use anyhow::{bail, ensure, Context, Result};
use uuid::Uuid;
use crate::compute::Agent;
use crate::hypervisor::VmState;

pub(super) fn execute(agent: &Agent, id: Uuid) -> Result<()> {
    let record = agent.repository().find(id)?;
    ensure!(!record.provisioning_complete, "Cannot roll back a completed VM");

    let driver = agent.driver();

    match driver.state(id)? {
        VmState::Missing => (),
        VmState::Stopped => {
            driver.delete(id).context("Cannot remove VM from Hypervisor")?;
            ensure!(driver.state(id)? == VmState::Missing, "VM still exists after deletion");
        }
        VmState::Running => bail!("Cannot roll back a running VM"),
        VmState::Other => bail!("Cannot roll back an unknown VM state"),
    }

    agent.repository().delete(id).context("Cannot remove local VM data")
}