use anyhow::{bail, ensure, Context, Result};
use std::{thread, time::{Duration, Instant}};
use uuid::Uuid;
use crate::hypervisor::VmState;
use super::service::Agent;

const START_TIMEOUT: Duration = Duration::from_secs(30);
const STOP_TIMEOUT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

impl Agent {

    pub fn start(&mut self, id: Uuid) -> Result<()> {
        eprintln!("[INFO] [Compute] Starting VM {id}");
        let record = self.repository.find(id)?;
        ensure!(record.provisioning_complete, "VM provisioning incomplete");

        match self.driver.state(id)? {
            VmState::Running => {
                eprintln!("[INFO] [Compute] VM {id} is already running");
                return Ok(());
            }
            VmState::Stopped => (),
            _ => bail!("VM must be stopped"),
        }

        self.driver.start(id).context("Cannot start VM")?;
        wait_for_state(id, VmState::Running, START_TIMEOUT, || self.driver.state(id))?;
        eprintln!("[INFO] [Compute] VM {id} started successfully");
        Ok(())
    }

    pub fn stop(&mut self, id: Uuid) -> Result<()> {
        eprintln!("[INFO] [Compute] Stopping VM {id}");
        self.repository.find(id)?;

        match self.driver.state(id)? {
            VmState::Stopped => {
                eprintln!("[INFO] [Compute] VM {id} is already stopped");
                return Ok(());
            }
            VmState::Running => (),
            _ => bail!("VM must be running"),
        }

        self.driver.stop(id).context("Cannot stop VM")?;
        wait_for_state(id, VmState::Stopped, STOP_TIMEOUT, || self.driver.state(id))?;
        eprintln!("[INFO] [Compute] VM {id} stopped successfully");
        Ok(())
    }
}

pub(super) fn wait_for_state(id: Uuid, expected: VmState, timeout: Duration, mut query: impl FnMut() -> Result<VmState>) -> Result<()> {
    let started = Instant::now();
    eprintln!("[INFO] [Compute] Waiting for VM {id} to reach {expected:?}, timeout: {}s", timeout.as_secs());
    loop {
        let state = query().with_context(|| format!("Cannot query state of VM {id}"))?;
        if state == expected {
            eprintln!("[INFO] [Compute] VM {id} reached {expected:?} in {} ms", started.elapsed().as_millis());
            return Ok(());
        }
        ensure!(state != VmState::Missing, "VM {id} is missing from Hypervisor");
        let remaining = timeout.saturating_sub(started.elapsed());
        ensure!(!remaining.is_zero(), "Timeout waiting for VM {id}: expected {expected:?}, current {state:?}");
        thread::sleep(POLL_INTERVAL.min(remaining));
    }
}