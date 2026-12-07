Stop-ScheduledTask -TaskName "ProviderRagent"
Get-Process provider-ragent -ErrorAction SilentlyContinue
Stop-Process -Name provider-ragent -Force
Unregister-ScheduledTask -TaskName "ProviderRagent" -Confirm:$false
Get-ScheduledTask -TaskName "ProviderRagent" -ErrorAction SilentlyContinue
Remove-Item "$env:ProgramFiles\ProviderRagent" -Recurse -Force
Remove-Item "E:\CloudCockpit\test-install" -Recurse -Force
Stop-Service ProviderRagent
sc.exe delete ProviderRagent


Get-ScheduledTask -TaskName ProviderRagent -ErrorAction SilentlyContinue
Get-Service ProviderRagent -ErrorAction SilentlyContinue
Get-Process provider-ragent -ErrorAction SilentlyContinue
Test-Path "$env:ProgramFiles\ProviderRagent"
Test-Path "E:\CloudCockpit\test-install"