param(
    [Parameter(Mandatory = $true, ValueFromRemainingArguments = $true)]
    [string[]]$Path,
    [string]$Thumbprint = $env:FDMX_SIGN_THUMBPRINT,
    [string]$PfxPath = $env:FDMX_SIGN_PFX,
    [string]$PfxPassword = $env:FDMX_SIGN_PFX_PASSWORD,
    [string]$TimestampUrl = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"

$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match '\\x64\\signtool\.exe$' } |
    Sort-Object FullName -Descending |
    Select-Object -First 1

if (-not $signtool) {
    throw "signtool.exe not found. Install the Windows 10/11 SDK signing tools."
}

if (-not $Thumbprint -and -not $PfxPath) {
    throw "No certificate configured. Set FDMX_SIGN_THUMBPRINT or FDMX_SIGN_PFX/FDMX_SIGN_PFX_PASSWORD."
}

foreach ($file in $Path) {
    if (-not (Test-Path -LiteralPath $file)) {
        throw "File not found: $file"
    }

    Write-Host "[sign] $file"
    if ($Thumbprint) {
        & $signtool.FullName sign /sha1 $Thumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $file
    } else {
        & $signtool.FullName sign /f $PfxPath /p $PfxPassword /fd SHA256 /tr $TimestampUrl /td SHA256 $file
    }
    if ($LASTEXITCODE -ne 0) {
        throw "signtool failed for $file (exit $LASTEXITCODE)"
    }

    & $signtool.FullName verify /pa /v $file
    if ($LASTEXITCODE -ne 0) {
        throw "signature verification failed for $file"
    }
}

Write-Host "[sign] complete"
