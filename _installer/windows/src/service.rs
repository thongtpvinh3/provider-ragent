use anyhow::{bail, Context, Result};
use std::{env, ffi::OsString, fs::OpenOptions, io::Write, process::{Command, Stdio}, sync::mpsc, time::Duration};
use windows_service::{define_windows_service, service_dispatcher, service_control_handler::{self, ServiceControlHandlerResult, ServiceStatusHandle}};
use windows_service::service::{ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType};

pub const SERVICE_NAME: &str = "ProviderRagent";

define_windows_service!(ffi_service_main, service_main);

pub fn run() -> Result<()> {
    service_dispatcher::start(SERVICE_NAME, ffi_service_main)?;
    Ok(())
}

fn service_main(_: Vec<OsString>) {
    let (sender, receiver) = mpsc::channel();

    let handler = service_control_handler::register(SERVICE_NAME, move |control| {
        match control {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                let _ = sender.send(());
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        }
    });

    let Ok(status) = handler else {
        return;
    };

    let result = execute(&status, receiver);
    let _ = report(&status, ServiceState::Stopped, if result.is_ok() { 0 } else { 1 });
}

fn execute(status: &ServiceStatusHandle, receiver: mpsc::Receiver<()>) -> Result<()> {
    report(status, ServiceState::StartPending, 0)?;

    let executable = env::current_exe()?;
    let root = executable.parent().context("Invalid Service directory")?;
    let mut log = OpenOptions::new().create(true).append(true).open(root.join("logs/agent.log"))?;

    writeln!(log, "[INFO] [Service] Starting Provider Agent")?;

    let mut agent = Command::new(root.join("provider-ragent.exe"))
        .arg("run")
        .current_dir(root)
        .env("AGENT_CONFIG", root.join("agent.json"))
        .env("VBOX_USER_HOME", root.join("virtualbox"))
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log.try_clone()?))
        .spawn()?;

    let result = (|| -> Result<()> {
        report(status, ServiceState::Running, 0)?;
        writeln!(log, "[INFO] [Service] Provider Agent started, PID: {}", agent.id())?;

        loop {
            if receiver.recv_timeout(Duration::from_millis(500)).is_ok() {
                report(status, ServiceState::StopPending, 0)?;
                writeln!(log, "[WARN] [Service] Stopping Agent process")?;

                if agent.try_wait()?.is_none() {
                    agent.kill()?;
                }

                agent.wait()?;
                writeln!(log, "[INFO] [Service] Provider Agent stopped")?;
                return Ok(());
            }

            if let Some(code) = agent.try_wait()? {
                bail!("Provider Agent exited: {code}");
            }
        }
    })();

    if let Err(error) = &result {
        let _ = writeln!(log, "[ERROR] [Service] {error:#}");
        let _ = agent.kill();
        let _ = agent.wait();
    }

    result
}

fn report(handle: &ServiceStatusHandle, state: ServiceState, code: u32) -> Result<()> {
    let pending = matches!(state, ServiceState::StartPending | ServiceState::StopPending);

    handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if state == ServiceState::Running { ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN } else { ServiceControlAccept::empty() },
        exit_code: if code == 0 { ServiceExitCode::Win32(0) } else { ServiceExitCode::ServiceSpecific(code) },
        checkpoint: if pending { 1 } else { 0 },
        wait_hint: if pending { Duration::from_secs(30) } else { Duration::ZERO },
        process_id: None,
    })?;

    Ok(())
}