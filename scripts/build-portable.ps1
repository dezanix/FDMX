param(
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $OutDir) { $OutDir = Join-Path $root "target\portable" }
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

Write-Host "Building FDMX (release)…"
cargo build --release -p fdmx-desktop -p fdmx-nmh
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$stage = Join-Path $OutDir "FDMX"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage | Out-Null

Copy-Item (Join-Path $root "target\release\fdmx-desktop.exe") $stage
Copy-Item (Join-Path $root "target\release\fdmx-nmh.exe") $stage
Copy-Item (Join-Path $root "src-tauri\binaries\yt-dlp-x86_64-pc-windows-msvc.exe") (Join-Path $stage "yt-dlp.exe")
Copy-Item (Join-Path $root "src-tauri\binaries\ffmpeg-x86_64-pc-windows-msvc.exe") (Join-Path $stage "ffmpeg.exe")
Copy-Item (Join-Path $root "README.md") $stage
Copy-Item (Join-Path $root "LICENSE") $stage
$licenses = Join-Path $stage "licenses"
New-Item -ItemType Directory -Force $licenses | Out-Null
Copy-Item (Join-Path $root "src-tauri\binaries\ffmpeg-LICENSE.txt") $licenses
Copy-Item (Join-Path $root "src-tauri\binaries\THIRD_PARTY_NOTICES.md") $licenses

$zip = Join-Path $OutDir "FDMX-portable.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip

Write-Host "Portable build ready: $zip"
Write-Host "Keep fdmx-desktop.exe, fdmx-nmh.exe, yt-dlp.exe and ffmpeg.exe together. WebView2 is required."
