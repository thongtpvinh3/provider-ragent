use anyhow::{bail, Result};
use uuid::Uuid;
use crate::compute::Agent;
use crate::hypervisor::VmState;

pub(super) fn execute(agent: &Agent, id: Uuid, define_attempted: bool) -> Result<()> {
    if define_attempted {
        match agent.driver().state(id)? {
            VmState::Missing => (),
            VmState::Stopped => agent.driver().delete(id)?,
            _ => bail!("Cannot safely roll back active or unknown VM state"),
        }
    }

    agent.repository().delete(id)
}