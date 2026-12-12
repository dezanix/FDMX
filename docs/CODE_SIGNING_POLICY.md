# Code Signing Policy

FDMX is an open-source Windows download manager. Signed Windows releases will be
produced through the [SignPath Foundation](https://signpath.org/) program and
[SignPath.io](https://signpath.io/) once the project's application is approved.

## Project

- Project: FAHIM Download Manager (FDMX)
- Repository: https://github.com/dezanix/FDMX
- License: MIT, an OSI-approved license, for all project code
- Download page: https://github.com/dezanix/FDMX/releases/latest
- Maintainer: Md. Fahim (`@dezanix`) <contact.dezanix@gmail.com>

## Signing provider

- Provider: SignPath Foundation, operated by SignPath GmbH
- Service: SignPath.io
- Certificate publisher shown to users: **SignPath Foundation**
- Private key custody: SignPath Foundation's hardware security module (HSM)
- SignPath receives only the artifacts submitted for signing and the associated
  build metadata. See the [SignPath privacy policy](https://about.signpath.io/privacy-policy).

FDMX does not possess or store the signing private key.

## Team roles

FDMX currently has one maintainer. Every external contribution is reviewed before
it is merged, and every signing request is approved manually.

| Role | Member | Responsibilities |
| --- | --- | --- |
| Author / maintainer | Md. Fahim (`@dezanix`) | Writes and maintains FDMX, prepares releases |
| Reviewer | Md. Fahim (`@dezanix`) | Reviews changes, including all outside contributions |
| Approver | Md. Fahim (`@dezanix`) | Manually approves each signing request |

Multi-factor authentication is enabled for the GitHub and SignPath accounts used
for this project. If the team changes, this policy will be updated before the next
signed release.

## What is signed

Only Windows release artifacts built from this repository by a GitHub Actions
workflow on GitHub-hosted runners are eligible for signing. The release artifacts
are:

- NSIS installer (`FDMX_<version>_x64-setup.exe`)
- MSI installer (`FDMX_<version>_x64_en-US.msi`)
- Portable application executable and archive
- SHA-256 checksums for the published files

Builds made on a maintainer's PC, manually modified binaries, and artifacts from
untrusted pull requests are not signed.

## Signing rules

FDMX will not request a signature for:

- malware, potentially unwanted programs, or code that bypasses security controls
- proprietary components or commercially dual-licensed components
- binaries that were not built from the public repository by the approved workflow
- artifacts whose contents differ from the reviewed source and build inputs

The project is free to use and is not distributed as commercial software. If the
project's licensing or distribution model changes, signing will be paused and this
policy updated.

## Verification

Users can verify a signed release on Windows:

```powershell
Get-AuthenticodeSignature .\FDMX_<version>_x64-setup.exe |
  Format-List Status, StatusMessage, SignerCertificate
```

A valid signature reports `Status: Valid` and a signer certificate issued to
SignPath Foundation. Users should also compare the SHA-256 hash with the release's
`SHA256SUMS.txt`.

## Privacy

FDMX's privacy practices are documented in [PRIVACY.md](PRIVACY.md). FDMX has no
accounts, telemetry, ads, or cloud storage.

## Reporting a problem

Report a security or signing concern through the repository's issue tracker:
https://github.com/dezanix/FDMX/issues
