[CmdletBinding()]
param(
    [string[]]$DataDir = @(),
    [string]$VBoxManage = 'D:\VirtualBox\VBoxManage.exe',
    [switch]$Force,
    [switch]$ForcePowerOff
)

$ErrorActionPreference = 'Stop'
$Name = 'ProviderRagent'
$Root = Join-Path $env:ProgramFiles $Name
$ConfigPath = Join-Path $Root 'agent.json'
$TaskPath = '\'
$CurrentUser = [Security.Principal.WindowsIdentity]::GetCurrent()
$Principal = New-Object Security.Principal.WindowsPrincipal($CurrentUser)

function Log($Message) {
    Write-Host "[INFO] [Uninstall] $Message"
}

function Normalize-Path([string]$Path) {
    if ($Path -notmatch '^[A-Za-z]:[\\/]') { throw "Absolute local path required: $Path" }
    $Full = [IO.Path]::GetFullPath($Path).TrimEnd('\')
    if ($Full -match '^[A-Za-z]:$' -or $Full.IndexOf(':', 2) -ge 0) { throw "Unsafe path: $Path" }
    return $Full
}

function Is-Inside([string]$Path, [string]$Parent) {
    return $Path.Equals($Parent, [StringComparison]::OrdinalIgnoreCase) -or $Path.StartsWith("$Parent\", [StringComparison]::OrdinalIgnoreCase)
}

function Check-Path([string]$Path) {
    $Item = $Path
    while ($Item) {
        if (Test-Path -LiteralPath $Item) {
            $Entry = Get-Item -LiteralPath $Item -Force
            if ($Entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Reparse point refused: $Item" }
            if (-not $Entry.PSIsContainer) { throw "Not a directory: $Item" }
        }
        $Item = Split-Path -Path $Item -Parent
    }
}

function Check-Tree([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return }
    Check-Path $Path
    $Pending = New-Object 'System.Collections.Generic.Stack[string]'
    $Pending.Push($Path)
    while ($Pending.Count -gt 0) {
        foreach ($Entry in Get-ChildItem -LiteralPath ($Pending.Pop()) -Force) {
            if ($Entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Reparse point refused: $($Entry.FullName)" }
            if ($Entry.PSIsContainer) { $Pending.Push($Entry.FullName) }
        }
    }
}

function Check-Lock([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return }
    $File = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::ReadWrite)
    try {
        $File.Lock(0, 1)
        $File.Unlock(0, 1)
    } finally {
        $File.Dispose()
    }
}

function Invoke-VBox([string[]]$Arguments) {
    $Output = & $VBoxManage @Arguments
    if ($LASTEXITCODE -ne 0) { throw "VBoxManage failed ($LASTEXITCODE): $($Arguments -join ' ')" }
    return $Output
}

function Get-VBoxField($Info, [string]$Key) {
    $Line = $Info | Where-Object { $_ -match ('^' + [regex]::Escape($Key) + '=') } | Select-Object -First 1
    if (-not $Line) { throw "Missing VirtualBox field: $Key" }
    return (($Line -split '=', 2)[1]).Trim('"')
}

try {
    if (-not $Principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run PowerShell as Administrator using the original Agent user.' }
    $Root = Normalize-Path $Root
    Check-Path $Root
    $Targets = @($DataDir)
    if (Test-Path -LiteralPath $ConfigPath) {
        $Config = Get-Content -LiteralPath $ConfigPath -Raw | ConvertFrom-Json
        if ($Config.data_dir) { $Targets += [string]$Config.data_dir } else { $Targets += (Join-Path $Root 'data') }
        if ($Config.vbox_manage -and -not $PSBoundParameters.ContainsKey('VBoxManage')) { $VBoxManage = [string]$Config.vbox_manage }
    } else {
        $Targets += (Join-Path $Root 'data')
        if ($DataDir.Count -eq 0) { Write-Warning 'agent.json not found. Pass -DataDir for external data directories.' }
    }
    $Targets = @($Targets | ForEach-Object { Normalize-Path $_ } | Sort-Object -Unique)
    $Protected = @($env:windir, $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:ProgramData, "$env:SystemDrive\Users", $env:USERPROFILE) | Where-Object { $_ }
    foreach ($Path in $Targets) {
        foreach ($Base in $Protected) {
            $Base = Normalize-Path $Base
            if (Is-Inside $Base $Path) { throw "Protected path: $Path" }
            if ((Is-Inside $Path $Base) -and -not (Is-Inside $Path $Root)) { throw "Protected location: $Path" }
        }
        if ((Is-Inside $Root $Path) -or ((Is-Inside $Path $Root) -and $Path -ne (Join-Path $Root 'data'))) { throw "Unsafe data directory: $Path" }
        Check-Path $Path
        if ((Test-Path -LiteralPath $Path) -and (-not (Test-Path -LiteralPath (Join-Path $Path 'images') -PathType Container) -or -not (Test-Path -LiteralPath (Join-Path $Path 'instances') -PathType Container))) { throw "Agent data markers missing: $Path" }
    }
    foreach ($Path in $Targets) {
        foreach ($Other in $Targets) {
            if ($Path -ne $Other -and (Is-Inside $Path $Other)) { throw "Overlapping data directories: $Path and $Other" }
        }
    }
    $Task = Get-ScheduledTask -TaskName $Name -TaskPath $TaskPath -ErrorAction SilentlyContinue
    if ($Task) {
        $User = $Task.Principal.UserId
        $Sid = if ($User -match '^S-1-') { $User } else { (New-Object Security.Principal.NTAccount($User)).Translate([Security.Principal.SecurityIdentifier]).Value }
        if ($Sid -ne $CurrentUser.User.Value) { throw "Run as the Scheduled Task user ($User), elevated through UAC." }
    }
    Log "Installation: $Root"
    foreach ($Path in $Targets) { Log "Data directory: $Path" }
    Write-Warning 'All Agent data, VM disks, images, identity, journal and logs in these directories will be permanently deleted.'
    if ($ForcePowerOff) { Write-Warning 'Running managed VMs may be forcibly powered off.' }
    if (-not $Force -and (Read-Host 'Type DELETE to continue') -cne 'DELETE') { Log 'Cancelled'; exit 0 }

    if ($Task) {
        Log 'Disabling and stopping Scheduled Task'
        Disable-ScheduledTask -TaskName $Name -TaskPath $TaskPath | Out-Null
        Stop-ScheduledTask -TaskName $Name -TaskPath $TaskPath
    }
    $Service = Get-Service -Name $Name -ErrorAction SilentlyContinue
    if ($Service) {
        Log 'Disabling and stopping Windows Service'
        Set-Service -Name $Name -StartupType Disabled
        if ($Service.Status -ne 'Stopped') { Stop-Service -Name $Name }
        $Service.WaitForStatus([System.ServiceProcess.ServiceControllerStatus]::Stopped, [TimeSpan]::FromSeconds(30))
        $Service.Dispose()
    }
    Log 'Checking remaining Agent processes'
    $Binaries = @((Join-Path $Root 'provider-ragent.exe'), (Join-Path $Root 'provider-ragent-service.exe'))
    $Processes = @(Get-CimInstance Win32_Process -Filter "Name = 'provider-ragent.exe' OR Name = 'provider-ragent-service.exe'")
    foreach ($Process in $Processes) {
        if ($Process.ExecutablePath -and $Binaries -contains $Process.ExecutablePath) {
            Log "Stopping process $($Process.ProcessId)"
            Stop-Process -Id $Process.ProcessId -Force
            Wait-Process -Id $Process.ProcessId -Timeout 30 -ErrorAction SilentlyContinue
        } else { throw "Another Agent process exists (PID $($Process.ProcessId)). Stop it before uninstalling." }
    }
    if (@(Get-CimInstance Win32_Process -Filter "Name = 'provider-ragent.exe' OR Name = 'provider-ragent-service.exe'").Count -gt 0) { throw 'Agent processes are still running.' }
    foreach ($Path in $Targets) {
        Check-Lock (Join-Path $Path 'runtime.lock')
        Check-Lock (Join-Path $Path 'agent.lock')
        Check-Lock (Join-Path $Path 'registration\commands.lock')
        Check-Lock (Join-Path $Path 'registration\heartbeat.lock')
        Check-Tree $Path
    }
    Check-Tree $Root
    $PrivateRegistry = Join-Path $Root 'virtualbox\VirtualBox.xml'
    if (Test-Path -LiteralPath $PrivateRegistry) {
        [xml]$Registry = Get-Content -LiteralPath $PrivateRegistry -Raw
        if ($Registry.SelectNodes("//*[local-name()='MachineEntry']").Count -gt 0) { throw 'Legacy service VirtualBox registry contains VMs. Remove those VMs using the original service profile before retrying.' }
    }
    $ExistingTargets = @($Targets | Where-Object { Test-Path -LiteralPath $_ })
    if ($ExistingTargets.Count -gt 0) {
        if (-not (Test-Path -LiteralPath $VBoxManage -PathType Leaf)) { throw "VBoxManage not found: $VBoxManage. Use -VBoxManage to specify its path." }
        Log 'Checking VirtualBox VM registrations'
        $Managed = @()
        $VmList = @(Invoke-VBox @('list', 'vms'))
        foreach ($Line in $VmList) {
            if ($Line -notmatch '\{([0-9a-fA-F-]{36})\}\s*$') { throw "Cannot parse VirtualBox VM entry: $Line" }
            $Id = $Matches[1]
            $Info = @(Invoke-VBox @('showvminfo', $Id, '--machinereadable'))
            $Cfg = Normalize-Path ((Get-VBoxField $Info 'CfgFile').Replace('\\', '\'))
            $VmName = Get-VBoxField $Info 'name'
            $Data = $ExistingTargets | Where-Object { Is-Inside $Cfg $_ } | Select-Object -First 1
            if (-not $Data) {
                if (Is-Inside $Cfg $Root) { throw "Unexpected VM in installation directory: $Id" }
                continue
            }
            $Expected = Join-Path (Join-Path $Data 'instances') $Id
            if ($VmName -ne "cc-$Id" -or -not (Is-Inside $Cfg $Expected)) { throw "Unrecognized VM in target data directory: $Id" }
            $State = Get-VBoxField $Info 'VMState'
            if ($State -ne 'poweroff' -and (-not $ForcePowerOff -or $State -notin @('running', 'paused'))) { throw "VM $Id is $State. Shut it down first, then run uninstall again." }
            $Managed += [PSCustomObject]@{ Id = $Id; State = $State }
        }
        foreach ($Vm in $Managed) {
            if ($Vm.State -ne 'poweroff') {
                Log "Forcing power off: $($Vm.Id)"
                Invoke-VBox @('controlvm', $Vm.Id, 'poweroff') | Out-Null
            }
            $Info = @(Invoke-VBox @('showvminfo', $Vm.Id, '--machinereadable'))
            if ((Get-VBoxField $Info 'VMState') -ne 'poweroff') { throw "VM is not powered off: $($Vm.Id)" }
            Log "Unregistering managed VM $($Vm.Id)"
            Invoke-VBox @('unregistervm', $Vm.Id) | Out-Null
        }
    }
    if ($Task) {
        Log 'Removing Scheduled Task'
        Unregister-ScheduledTask -TaskName $Name -TaskPath $TaskPath -Confirm:$false
    }
    if (Get-Service -Name $Name -ErrorAction SilentlyContinue) {
        Log 'Removing Windows Service'
        & "$env:SystemRoot\System32\sc.exe" delete $Name
        if ($LASTEXITCODE -ne 0) { throw "Service deletion failed: $LASTEXITCODE" }
        for ($i = 0; $i -lt 30; $i++) {
            if (-not (Get-Service -Name $Name -ErrorAction SilentlyContinue)) { break }
            Start-Sleep -Seconds 1
        }
        if (Get-Service -Name $Name -ErrorAction SilentlyContinue) { throw 'Service still exists or is marked for deletion. Close Services MMC and retry.' }
    }
    foreach ($Path in $Targets) {
        if (Test-Path -LiteralPath $Path) {
            Log "Removing data directory: $Path"
            Check-Tree $Path
            Remove-Item -LiteralPath $Path -Recurse -Force
        }
    }
    if (Test-Path -LiteralPath $Root) {
        Log "Removing installation directory: $Root"
        Check-Tree $Root
        Remove-Item -LiteralPath $Root -Recurse -Force
    }
    foreach ($Path in @($Targets) + @($Root)) {
        if (Test-Path -LiteralPath $Path) { throw "Directory still exists: $Path" }
    }
    if (Get-ScheduledTask -TaskName $Name -TaskPath $TaskPath -ErrorAction SilentlyContinue) { throw 'Scheduled Task still exists.' }
    Log 'Uninstallation completed successfully'
    Log 'Control Plane state was not reset.'
    exit 0
} catch {
    Write-Host "[ERROR] [Uninstall] $($_.Exception.Message)" -ForegroundColor Red
    Write-Host '[WARN] [Uninstall] Uninstallation may be partial. Resolve the error and rerun.' -ForegroundColor Yellow
    exit 1
}
