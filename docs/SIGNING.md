# Windows code signing (Authenticode)

FDMX release builds are currently **unsigned**, so Windows SmartScreen may show “Windows protected your PC” or an unknown-publisher warning. That warning cannot be removed by code alone: it requires a trusted **Authenticode code-signing certificate** and, for new publishers, reputation with Microsoft.

## What actually removes the warning

| Option | Removes SmartScreen warning? | Notes |
| --- | --- | --- |
| Self-signed certificate | No | Only trusted after every user manually installs your root; not suitable for public releases |
| Standard OV certificate | Eventually | Reputation grows with download volume; early downloads can still warn |
| EV certificate | Effectively immediately | Higher cost; private-key hardware/token usually required |
| Azure Trusted Signing | Yes, with a trusted identity | Subscription service; signs in CI with an Azure identity |
| SignPath / similar OSS programs | Yes, if approved | Free for eligible open-source projects after application |

Tauri’s `TAURI_SIGNING_PRIVATE_KEY` is for the **Tauri updater** format, not Authenticode. FDMX uses its own GitHub release checker today, so only Authenticode signing is needed for the installer/executables.

## Sign after a build

Set either a certificate thumbprint (certificate installed in `Cert:\CurrentUser\My` or `Cert:\LocalMachine\My`) or a PFX file, then sign the built artifacts:

```powershell
$env:FDMX_SIGN_THUMBPRINT = "0123456789ABCDEF0123456789ABCDEF01234567"

powershell -ExecutionPolicy Bypass -File scripts/sign-windows.ps1 `
  target/release/bundle/nsis/FDMX_1.1.1_x64-setup.exe `
  target/release/bundle/msi/FDMX_1.1.1_x64_en-US.msi `
  target/release/fdmx-desktop.exe
```

PFX alternative:

```powershell
$env:FDMX_SIGN_PFX = "C:\secure\fdmx-codesign.pfx"
$env:FDMX_SIGN_PFX_PASSWORD = "..."

powershell -ExecutionPolicy Bypass -File scripts/sign-windows.ps1 target/release/bundle/nsis/FDMX_1.1.1_x64-setup.exe
```

The script uses the Windows SDK `signtool.exe`, SHA-256 file digest, and a public timestamp server. It verifies each signature with `/pa /v` after signing.

## Verify manually

```powershell
& "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.0.26100.0\x64\signtool.exe" verify /pa /v `
  target/release/bundle/nsis/FDMX_1.1.1_x64-setup.exe

Get-AuthenticodeSignature target/release/bundle/nsis/FDMX_1.1.1_x64-setup.exe |
  Format-List Status, StatusMessage, SignerCertificate
```

## Release checklist

1. Build with `npm run app:build` and `scripts/build-portable.ps1`.
2. Sign the installer, MSI, desktop executable and portable executable.
3. Re-generate `SHA256SUMS.txt` **after** signing; signing changes file hashes.
4. Upload the signed assets and the new checksums to the GitHub release.
5. Never commit the PFX, password, certificate private key or signing token.

## CI signing

For GitHub Actions, store the certificate as an encrypted secret (`base64` PFX) or use Azure Trusted Signing / SignPath. Example PFX restore:

```powershell
$pfx = "$env:RUNNER_TEMP\codesign.pfx"
[IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERT_PFX_BASE64))
$env:FDMX_SIGN_PFX = $pfx
$env:FDMX_SIGN_PFX_PASSWORD = $env:WINDOWS_CERT_PASSWORD
powershell -ExecutionPolicy Bypass -File scripts/sign-windows.ps1 target/release/bundle/nsis/*.exe
```

Do not put certificates or passwords in the repository, workflow YAML or release notes.

## Current status

FDMX is preparing an application to the [SignPath Foundation](https://signpath.org/) free code-signing program. Until that application is approved and the signed GitHub Actions release workflow is enabled, public releases are unsigned. No signing private key is stored on the build machine. The project's roles, signing scope and rules are published in [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md).

