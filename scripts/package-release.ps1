param(
    [string]$Version = "",
    [switch]$IncludePortable
)

$ErrorActionPreference = "Stop"

function Get-Sha256([string]$Path) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        -join ($sha.ComputeHash($stream) | ForEach-Object { $_.ToString("x2") })
    } finally {
        $stream.Dispose()
        $sha.Dispose()
    }
}

$root = Split-Path -Parent $PSScriptRoot
if (-not $Version) {
    $Version = (Get-Content -LiteralPath (Join-Path $root "package.json") -Raw | ConvertFrom-Json).version
}

$release = Join-Path $root "target\release"
$bundle = Join-Path $release "bundle"
$stage = Join-Path $bundle "FDMX-$Version-Windows"
$zip = Join-Path $release "FDMX-$Version-Windows.zip"

if (-not (Test-Path -LiteralPath $bundle)) {
    throw "Run 'npm run app:build' before packaging the release."
}

Write-Host "Building browser extensions."
node (Join-Path $root "extension\build.mjs")
if ($LASTEXITCODE -ne 0) { throw "extension build failed" }

$chromeDir = Join-Path $root "extension\dist\chrome"
$firefoxDir = Join-Path $root "extension\dist\firefox"
$chromeZip = Join-Path $release "FDMX-extension-chrome.zip"
$firefoxZip = Join-Path $release "FDMX-extension-firefox.zip"
foreach ($path in @($chromeZip, $firefoxZip)) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}
Compress-Archive -Path (Join-Path $chromeDir "*") -DestinationPath $chromeZip
Compress-Archive -Path (Join-Path $firefoxDir "*") -DestinationPath $firefoxZip

if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null

$nsis = @(Get-ChildItem -LiteralPath (Join-Path $bundle "nsis") -Filter "FDMX_${Version}_x64-setup.exe" -File -ErrorAction SilentlyContinue)
$msi = @(Get-ChildItem -LiteralPath (Join-Path $bundle "msi") -Filter "FDMX_${Version}_x64_*.msi" -File -ErrorAction SilentlyContinue)
if ($nsis.Count -eq 0 -and $msi.Count -eq 0) {
    throw "No installer for version $Version found in target\release\bundle. Run 'npm run app:build' first."
}

if ($nsis.Count -gt 0) { Copy-Item -LiteralPath $nsis[0].FullName -Destination $stage }
if ($msi.Count -gt 0) { Copy-Item -LiteralPath $msi[0].FullName -Destination $stage }

$extensions = Join-Path $stage "extensions"
New-Item -ItemType Directory -Force -Path $extensions | Out-Null
Copy-Item -LiteralPath $chromeDir -Destination (Join-Path $extensions "chrome") -Recurse
Copy-Item -LiteralPath $firefoxDir -Destination (Join-Path $extensions "firefox") -Recurse
Copy-Item -LiteralPath $chromeZip -Destination $stage
Copy-Item -LiteralPath $firefoxZip -Destination $stage

Copy-Item -LiteralPath (Join-Path $root "README.md") -Destination $stage
Copy-Item -LiteralPath (Join-Path $root "docs\INSTALL.md") -Destination $stage
Copy-Item -LiteralPath (Join-Path $root "LICENSE") -Destination $stage

$licenses = Join-Path $stage "licenses"
New-Item -ItemType Directory -Force -Path $licenses | Out-Null
Copy-Item -LiteralPath (Join-Path $root "src-tauri\binaries\ffmpeg-LICENSE.txt") -Destination $licenses
Copy-Item -LiteralPath (Join-Path $root "src-tauri\binaries\THIRD_PARTY_NOTICES.md") -Destination $licenses

if ($IncludePortable) {
    $portable = Join-Path $root "target\portable\FDMX-portable.zip"
    if (-not (Test-Path -LiteralPath $portable)) {
        throw "Portable ZIP not found. Run 'scripts\build-portable.ps1' first or omit -IncludePortable."
    }
    Copy-Item -LiteralPath $portable -Destination $stage
}

$hashes = Get-ChildItem -LiteralPath $stage -File | Where-Object { $_.Extension -in ".exe", ".msi" } | ForEach-Object {
    "$(Get-Sha256 -Path $_.FullName)  $($_.Name)"
}
$hashes | Set-Content -LiteralPath (Join-Path $stage "SHA256SUMS.txt") -Encoding ascii

if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip

Write-Host "Release package ready: $zip"
Write-Host "Contents: installer, Chrome/Firefox extensions, install guide, licenses."
