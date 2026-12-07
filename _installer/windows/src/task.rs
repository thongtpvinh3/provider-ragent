use anyhow::{ensure, Context, Result};
use std::{env, path::Path, path::PathBuf, process::Command, thread, time::Duration};

pub const TASK_NAME: &str = "ProviderRagent";

fn powershell() -> Result<Command> {
    let system = PathBuf::from(env::var_os("SystemRoot").context("Missing SystemRoot")?);
    let mut command = Command::new(system.join("System32/WindowsPowerShell/v1.0/powershell.exe"));
    command.args(["-NoProfile", "-NonInteractive", "-Command"]);
    Ok(command)
}

pub fn current_sid() -> Result<String> {
    let output = powershell()?.arg("[Security.Principal.WindowsIdentity]::GetCurrent().User.Value").output()?;
    ensure!(output.status.success(), "Cannot detect current user SID");

    let sid = String::from_utf8(output.stdout)?.trim().to_string();
    validate_sid(&sid)?;

    Ok(sid)
}

pub fn validate_sid(sid: &str) -> Result<()> {
    ensure!(sid.strip_prefix("S-1-").is_some_and(|value| !value.is_empty() && value.split('-').all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))), "Invalid user SID");
    Ok(())
}

pub fn check_existing() -> Result<()> {
    let script = r#"
$ErrorActionPreference = 'Stop'
if (Get-Service -Name 'ProviderRagent' -ErrorAction SilentlyContinue) { throw 'Legacy Windows Service already exists' }
if (Get-ScheduledTask -TaskName 'ProviderRagent' -TaskPath '\' -ErrorAction SilentlyContinue) { throw 'Provider Agent task already exists' }
"#;

    let status = powershell()?.arg(script).status()?;
    ensure!(status.success(), "Existing installation detected");
    Ok(())
}

pub fn register(root: &Path, sid: &str) -> Result<()> {
    let script = r#"
$ErrorActionPreference = 'Stop'
$Root = $env:INSTALLER_ROOT
$User = $env:INSTALLER_USER
$Executable = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$Command = @'
$env:AGENT_CONFIG = "agent.json"
& .\provider-ragent.exe run 2>&1 | Out-File -FilePath "logs\agent.log" -Append -Encoding utf8
exit $LASTEXITCODE
'@
$Encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Command))
$Arguments = "-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand $Encoded"
$Action = New-ScheduledTaskAction -Execute $Executable -Argument $Arguments -WorkingDirectory $Root
$Trigger = New-ScheduledTaskTrigger -AtLogOn -User $User
$Principal = New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Limited
$Settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
Register-ScheduledTask -TaskName 'ProviderRagent' -TaskPath '\' -Action $Action -Trigger $Trigger -Principal $Principal -Settings $Settings | Out-Null
"#;

    let status = powershell()?.arg(script).env("INSTALLER_ROOT", root).env("INSTALLER_USER", sid).status()?;
    ensure!(status.success(), "Cannot register Provider Agent task");

    Ok(())
}

pub fn start() -> Result<()> {
    let status = powershell()?.arg("$ErrorActionPreference = 'Stop'; Start-ScheduledTask -TaskName 'ProviderRagent' -TaskPath '\\'").status()?;
    ensure!(status.success(), "Cannot start Provider Agent");
    Ok(())
}

pub fn verify() -> Result<()> {
    for _ in 0..15 {
        let output = powershell()?.arg("(Get-ScheduledTask -TaskName 'ProviderRagent' -TaskPath '\\').State.ToString()").output()?;
        ensure!(output.status.success(), "Cannot query Provider Agent task");

        if String::from_utf8_lossy(&output.stdout).trim() == "Running" {
            thread::sleep(Duration::from_secs(2));

            let output = powershell()?.arg("(Get-ScheduledTask -TaskName 'ProviderRagent' -TaskPath '\\').State.ToString()").output()?;

            ensure!(output.status.success(), "Cannot query Provider Agent task");
            ensure!(String::from_utf8_lossy(&output.stdout).trim() == "Running", "Provider Agent stopped after startup");
            return Ok(());
        }

        thread::sleep(Duration::from_secs(1));
    }

    anyhow::bail!("Provider Agent startup timed out")
}