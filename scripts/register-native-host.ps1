param(
    [string]$HostExe = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$candidates = @()

if ($HostExe) { $candidates += $HostExe }
$candidates += @(
    (Join-Path $root "target\release\fdmx-nmh.exe"),
    (Join-Path $root "target\debug\fdmx-nmh.exe"),
    (Join-Path $root "fdmx-nmh.exe")
)

$installed = Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA "Programs") -Filter "fdmx-nmh.exe" -Recurse -ErrorAction SilentlyContinue |
    Select-Object -ExpandProperty FullName
$candidates += $installed

$hostPath = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $hostPath) {
    Write-Error "fdmx-nmh.exe was not found. Build it first: cargo build -p fdmx-nmh --release"
}

Write-Host "Registering FDMX browser bridge: $hostPath"
& $hostPath --register
if ($LASTEXITCODE -ne 0) {
    Write-Error "Browser integration registration failed."
}
Write-Host "Done. Restart your browser and load the extension from extension\dist\chrome (or firefox)."

