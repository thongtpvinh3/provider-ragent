$ErrorActionPreference = "Stop"
$Root = (Resolve-Path "$PSScriptRoot\..\..").Path
$Target = "x86_64-pc-windows-msvc"
$Dist = "$Root\dist\windows"

Write-Host "[INFO] Building Provider Agent"

cargo build --release --target $Target --target-dir "$Root\target" --manifest-path "$Root\Cargo.toml"
if ($LASTEXITCODE -ne 0) { exit 1 }

Write-Host "[INFO] Building Windows Installer"

cargo build --release --target $Target --target-dir "$PSScriptRoot\target" --manifest-path "$PSScriptRoot\Cargo.toml"
if ($LASTEXITCODE -ne 0) { exit 1 }

Write-Host "[INFO] Preparing distribution"

New-Item -ItemType Directory -Path $Dist -Force | Out-Null

Copy-Item "$PSScriptRoot\target\$Target\release\provider-ragent-setup.exe" $Dist -Force
Copy-Item "$Root\agent.json" $Dist -Force

Write-Host "[INFO] Windows package created successfully"
Get-ChildItem $Dist