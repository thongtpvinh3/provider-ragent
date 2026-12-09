/***
   Chịu trách nhiệm ánh xạ các Command từ Cloud Cockpit sang các API Rust hiện có.
*/
use anyhow::Result;
use serde::{de::DeserializeOwned, Serialize};
use std::time::Instant;
use uuid::Uuid;
use crate::{host, provisioning};
use crate::bootstrap::Runtime;
use crate::compute::Agent;
use crate::hypervisor::VmState;
use crate::command::RecoveryRequired;
use super::model::*;
use crate::image::UnsupportedImageCapabilities;

pub(super) fn execute(runtime: &Runtime, command: &RemoteCommand) -> CommandResult {
    let started = Instant::now();
    let id = command.command_id;

    eprintln!("[INFO] [Remote/Executor] Executing command {id}: {:?}", command.action);

    let result = match command.action() {
        Ok(action) => dispatch(runtime, command, action),
        Err(_) => CommandResult::failed(ErrorCode::UnsupportedCommand, "Unsupported command action".into(), 0),
    };

    let mut result = result;
    result.duration_ms = started.elapsed().as_millis().min(i64::MAX as u128) as u64;

    match result.status {
        CommandStatus::Succeeded => eprintln!("[INFO] [Remote/Executor] Command {id} succeeded in {} ms", result.duration_ms),
        CommandStatus::Failed => eprintln!("[WARN] [Remote/Executor] Command {id} failed in {} ms", result.duration_ms),
        CommandStatus::Unknown => eprintln!("[WARN] [Remote/Executor] Command {id} outcome is unknown"),
        _ => (),
    }

    if let Some(error) = &result.error {
        eprintln!("[WARN] [Remote/Executor] Command {id}: {:?}: {}", error.code, error.message);
    }

    result
}

fn dispatch(runtime: &Runtime, command: &RemoteCommand, action: CommandAction) -> CommandResult {
    if matches!(action, CommandAction::CreateVm | CommandAction::GetVm | CommandAction::StartVm | CommandAction::StopVm | CommandAction::DeleteVm) {
        let id = command.payload.get("vm_id").and_then(|value| value.as_str()).and_then(|value| Uuid::parse_str(value).ok());

        if !id.is_some_and(|id| !id.is_nil()) {
            return CommandResult::failed(ErrorCode::InvalidRequest, "Invalid VM ID".into(), 0);
        }
    }

    match action {
        CommandAction::GetHostInfo => handle(command, false, |_: EmptyPayload| {
            host::info(&runtime.data_dir.join("instances"))
        }),
        CommandAction::GetResourceInfo => handle(command, false, |_: EmptyPayload| {
            Agent::open(runtime)?.resource_info()
        }),
        CommandAction::ListVms => handle(command, false, |_: EmptyPayload| {
            Agent::open(runtime)?.list()
        }),
        CommandAction::GetVm => handle(command, false, |payload: VmPayload| {
            Agent::open(runtime)?.get(payload.vm_id)
        }),
        CommandAction::StartVm => handle(command, true, |payload: VmPayload| {
            let mut agent = Agent::open(runtime)?;
            agent.start(payload.vm_id)?;
            Ok(VmStateResult { vm_id: payload.vm_id, state: VmState::Running })
        }),
        CommandAction::StopVm => handle(command, true, |payload: VmPayload| {
            let mut agent = Agent::open(runtime)?;
            agent.stop(payload.vm_id)?;
            Ok(VmStateResult { vm_id: payload.vm_id, state: VmState::Stopped })
        }),
        CommandAction::DeleteVm => handle(command, true, |payload: VmPayload| {
            let mut agent = Agent::open(runtime)?;
            agent.delete(payload.vm_id)?;
            Ok(DeleteVmResult { vm_id: payload.vm_id, deleted: true })
        }),
        CommandAction::CreateVm => handle(command, true, |payload: CreateVmPayload| {
            let mut agent = Agent::open(runtime)?;
            let monitoring = if payload.request.managed() {
                Some(runtime.config.guest_monitoring(&runtime.data_dir)?)
            } else {
                None
            };
            provisioning::create_with_id(&mut agent, payload.vm_id, payload.request, monitoring)
        }),
    }
}

fn handle<T: DeserializeOwned, R: Serialize>(command: &RemoteCommand, mutating: bool, operation: impl FnOnce(T) -> Result<R>) -> CommandResult {
    let payload: T = match serde_json::from_value(command.payload.clone()) {
        Ok(payload) => payload,
        Err(error) => {
            eprintln!("[ERROR] [Remote/Executor] Invalid command payload: {error}");
            return CommandResult::failed(ErrorCode::InvalidRequest, "Invalid command payload".into(), 0);
        }
    };
    let output = match operation(payload) {
        Ok(output) => output,
        Err(error) => {
            eprintln!("[ERROR] [Remote/Executor] Command {} failed: {error:#}", command.command_id);
            if error.is::<RecoveryRequired>() {
                return CommandResult::unknown(ErrorCode::RecoveryRequired, "Operation requires reconciliation".into(), 0);
            }
            if error.is::<UnsupportedImageCapabilities>() {
                return CommandResult::failed(ErrorCode::InvalidRequest, error.to_string(), 0);
            }
            return CommandResult::failed(ErrorCode::InternalError, "Operation failed; inspect Provider log".into(), 0);
        }
    };

    match CommandResult::succeeded(output, 0) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("[ERROR] [Remote/Executor] Cannot serialize command result: {error:#}");
            if mutating {
                CommandResult::unknown(ErrorCode::RecoveryRequired, "Operation completed but result is unavailable".into(), 0)
            } else {
                CommandResult::failed(ErrorCode::InternalError, "Cannot serialize command result".into(), 0)
            }
        }
    }
}
