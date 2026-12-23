use anyhow::{ensure, Result};
use std::{fs, io::ErrorKind};
use crate::bootstrap::Runtime;
use crate::compute::Agent;
use crate::hypervisor::VmState;
use super::model::*;

pub(super) fn inspect(runtime: &Runtime, command: &RemoteCommand, duration: u64) -> Result<Option<CommandResult>> {
    let action = command.action()?;

    if matches!(action, CommandAction::GetHostInfo | CommandAction::GetResourceInfo | CommandAction::GetVm | CommandAction::ListVms) {
        return Ok(Some(CommandResult::failed(ErrorCode::InternalError, "Previous read operation interrupted".into(), duration)));
    }

    let payload: VmPayload = serde_json::from_value(serde_json::json!({
        "vm_id": command.payload.get("vm_id")
    }))?;

    let id = payload.vm_id;

    ensure!(!id.is_nil(), "Invalid recovery VM ID");

    eprintln!("[INFO] [Remote/Recovery] Inspecting command {}", command.command_id);
    eprintln!("[INFO] [Remote/Recovery] Action: {action:?}, VM: {id}");

    let agent = Agent::open(runtime)?;
    agent.driver().check()?;

    let state = agent.driver().state(id)?;
    let directory = agent.repository().directory(id);

    eprintln!("[INFO] [Remote/Recovery] VM state: {state:?}");

    match action {
        CommandAction::StartVm | CommandAction::StopVm => {
            let record = agent.repository().find(id)?;

            ensure!(record.provisioning_complete, "VM provisioning incomplete");

            let expected = if action == CommandAction::StartVm {
                VmState::Running
            } else {
                VmState::Stopped
            };

            if state == expected {
                return Ok(Some(CommandResult::succeeded(VmStateResult { vm_id: id, state }, duration)?));
            }
        }
        CommandAction::CreateVm => {
            if matches!(state, VmState::Running | VmState::Stopped) {
                let payload: CreateVmPayload = serde_json::from_value(command.payload.clone())?;
                let vm = agent.get(id)?;

                let same_request = serde_json::to_value(&vm.record.request)? == serde_json::to_value(&payload.request)?;
                let disk = directory.join(agent.driver().disk_format().file_name());
                let seed = directory.join("seed.iso");
                let seed_valid = !vm.record.request.managed() || seed.is_file();

                eprintln!("[INFO] [Remote/Recovery] Guest initialization: {:?}", vm.record.request.guest_init);
                eprintln!("[INFO] [Remote/Recovery] Request matches: {same_request}");
                eprintln!("[INFO] [Remote/Recovery] Disk available: {}", disk.is_file());
                eprintln!("[INFO] [Remote/Recovery] Guest configuration valid: {seed_valid}");

                if vm.record.provisioning_complete && same_request && disk.is_file() && seed_valid && matches!(vm.state, VmState::Running | VmState::Stopped) {
                    eprintln!("[INFO] [Remote/Recovery] VM {id} provisioning verified");
                    return Ok(Some(CommandResult::succeeded(vm, duration)?));
                }
            }
        }
        CommandAction::DeleteVm => {
            let absent = match fs::symlink_metadata(&directory) {
                Ok(_) => false,
                Err(error) if error.kind() == ErrorKind::NotFound => true,
                Err(error) => return Err(error.into()),
            };

            if state == VmState::Missing && absent {
                return Ok(Some(CommandResult::succeeded(DeleteVmResult { vm_id: id, deleted: true }, duration)?));
            }
        }
        _ => ()
    }

    eprintln!("[WARN] [Remote/Recovery] Command {} remains unresolved", command.command_id);

    Ok(None)
}