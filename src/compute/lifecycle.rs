use anyhow::{bail, ensure, Context, Result};
use std::{thread, time::{Duration, Instant}};
use uuid::Uuid;
use crate::hypervisor::VmState;
use crate::command::RecoveryRequired;
use super::service::Agent;

const START_TIMEOUT: Duration = Duration::from_secs(60);
const STOP_TIMEOUT: Duration = Duration::from_secs(120);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

impl Agent {

    pub fn start(&mut self, id: Uuid) -> Result<()> {
        eprintln!("[INFO] [Compute] Starting VM {id}");
        let record = self.repository.find(id)?;
        ensure!(record.provisioning_complete, "VM provisioning incomplete");

        match self.driver.state(id)? {
            VmState::Running => return Ok(()),
            VmState::Stopped => (),
            _ => bail!("VM must be stopped"),
        }

        let result = self.driver.start(id)
            .context("Cannot start VM")
            .and_then(|_| wait_for_state(id, VmState::Running, START_TIMEOUT, || self.driver.state(id)));

        self.finish_transition(id, VmState::Running, result)?;

        eprintln!("[INFO] [Compute] VM {id} started successfully");
        Ok(())
    }

    pub fn stop(&mut self, id: Uuid) -> Result<()> {
        eprintln!("[INFO] [Compute] Stopping VM {id}");
        self.repository.find(id)?;

        match self.driver.state(id)? {
            VmState::Stopped => return Ok(()),
            VmState::Running => (),
            _ => bail!("VM must be running"),
        }

        let result = self.driver.stop(id)
            .context("Cannot stop VM")
            .and_then(|_| wait_for_state(id, VmState::Stopped, STOP_TIMEOUT, || self.driver.state(id)));

        self.finish_transition(id, VmState::Stopped, result)?;

        eprintln!("[INFO] [Compute] VM {id} stopped successfully");
        Ok(())
    }

    fn finish_transition(&self, id: Uuid, expected: VmState, result: Result<()>) -> Result<()> {
        let Err(error) = result else {
            return Ok(());
        };

        eprintln!("[ERROR] [Compute] VM {id} transition failed: {error:#}");
        eprintln!("[INFO] [Compute] Checking actual VM state");

        match self.driver.state(id) {
            Ok(state) if state == expected => {
                eprintln!("[INFO] [Compute] VM {id} reached expected state: {state:?}");
                Ok(())
            }
            Ok(state @ (VmState::Running | VmState::Stopped)) => {
                eprintln!("[WARN] [Compute] VM {id} did not reach {expected:?}, current state: {state:?}");
                eprintln!("[INFO] [Compute] VM resources preserved");
                Err(error.context(format!("VM {id} failed to reach {expected:?}, current state: {state:?}")))
            }
            Ok(state) => {
                eprintln!("[ERROR] [Compute] VM {id} requires recovery: {state:?}");
                Err(error.context(RecoveryRequired(format!("VM {id} has unexpected state: {state:?}"))))
            }
            Err(check) => {
                eprintln!("[ERROR] [Compute] Cannot determine VM {id} state: {check:#}");
                Err(error.context(RecoveryRequired(format!("Cannot determine VM {id} state: {check:#}"))))
            }
        }
    }
}

pub(super) fn wait_for_state(id: Uuid, expected: VmState, timeout: Duration, mut query: impl FnMut() -> Result<VmState>) -> Result<()> {
    let started = Instant::now();

    loop {
        let state = query().with_context(|| format!("Cannot query state of VM {id}"))?;
        if state == expected {
            return Ok(());
        }
        ensure!(state != VmState::Missing, "VM {id} is missing from Hypervisor");
        let remaining = timeout.saturating_sub(started.elapsed());
        ensure!(!remaining.is_zero(), "Timeout waiting for VM {id}: expected {expected:?}, current {state:?}");
        thread::sleep(POLL_INTERVAL.min(remaining));
    }
}