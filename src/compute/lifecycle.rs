use anyhow::{ensure, Result};
use uuid::Uuid;
use crate::hypervisor::VmState;
use super::service::Agent;

impl Agent {
    
    pub fn start(&mut self, id: Uuid) -> Result<()> {
        let record = self.repository.find(id)?;

        ensure!(record.provisioning_complete, "VM provisioning incomplete");
        ensure!(self.driver.state(id)? == VmState::Stopped, "VM must be stopped");

        self.driver.start(id)
    }

    pub fn stop(&mut self, id: Uuid) -> Result<()> {
        self.repository.find(id)?;
        ensure!(self.driver.state(id)? == VmState::Running, "VM must be running");

        self.driver.stop(id)
    }
}