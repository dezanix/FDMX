# Building FDMX from source

## Prerequisites

| Tool | Version | Notes |
| --- | --- | --- |
| Windows | 10/11 x64 | Windows SDK + WebView2 |
| Rust | stable, MSVC toolchain | `rustup default stable-x86_64-pc-windows-msvc` |
| Node.js | 20 or newer | npm 10+ |
| Visual Studio Build Tools | 2022 | "Desktop development with C++" and Windows SDK |
| Browser bridge | built from source | `scripts/prepare-sidecar.mjs` builds `fdmx-nmh` and stages it for Tauri |
| Optional media tools | runtime | Install `yt-dlp` and FFmpeg separately for site-video downloads and merging; FDMX detects them from `PATH` and does not bundle them |

Cargo is usually installed at `%USERPROFILE%\.cargo\bin`. If it is not on `PATH`, prefix commands:

```powershell
$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"
```

## Install dependencies

```powershell
npm install
```

## Run in development

```powershell
npm run app:dev
```

This builds `fdmx-nmh` first, then starts Vite on port 1420 and the Tauri window. The debug app uses the same SQLite database as the installed app, so test downloads are real.

## Tests and checks

```powershell
npm run test          # cargo test --workspace
npm run typecheck     # tsc -b
npm run build         # production React bundle
cargo check --workspace
```

## Build installers

```powershell
npm run app:build
```

The `app:build` script:

1. Runs `scripts/prepare-sidecar.mjs`, which builds `fdmx-nmh` in release mode and copies it to `src-tauri/binaries/fdmx-nmh-x86_64-pc-windows-msvc.exe`. FFmpeg and yt-dlp are not bundled; they are detected at runtime.
2. Runs the frontend production build.
3. Invokes Tauri to build the desktop executable and NSIS/MSI bundles.

Bundles are written to:

```
target/release/bundle/nsis/*.exe
target/release/bundle/msi/*.msi
```

Without bundling (just the executable):

```powershell
npm run sidecar
npx tauri build --no-bundle
```

## Build the extension

```powershell
npm run ext:build     # or: node extension/build.mjs
```

Outputs:

- `extension/dist/chrome` — Chromium browsers, load unpacked.
- `extension/dist/firefox` — Firefox temporary add-on.

The Chrome manifest embeds a fixed public key so the extension ID stays `lkedaokdnhegebgmpfedkocejfppiffm`. The Firefox manifest uses `fdmx@fahim.dev`. If you change either identity, update `EXTENSION_ID` / `FIREFOX_ID` in `crates/fdmx-nmh/src/main.rs` and `src-tauri/src/main.rs`.

## Portable build

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-portable.ps1
```

Produces `target/portable/FDMX-portable.zip` containing the executable and the browser bridge (`fdmx-desktop.exe` and `fdmx-nmh.exe`). WebView2 must be installed on the target machine; install FFmpeg and yt-dlp separately for media features.

## Build the all-in-one release ZIP

```powershell
npm run package:release
```

Produces `target/release/FDMX-<version>-Windows.zip` containing the NSIS/MSI installers, extracted Chrome/Firefox extensions, extension ZIPs, install guide, readme, and core license. Add `-IncludePortable` to include `target/portable/FDMX-portable.zip`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1 -IncludePortable
```

## Clean build

```powershell
cargo clean
Remove-Item -Recurse -Force node_modules
npm install
npm run app:build
```

`Cargo.lock` is committed and should not be deleted. The Cargo registry can be slow on first fetch; subsequent builds are incremental.

## Troubleshooting

- **`cargo` not found in Tauri CLI**: add `%USERPROFILE%\.cargo\bin` to `PATH` for the shell that runs `npm`.
- **Linker errors**: install the Visual Studio C++ workload and Windows 10/11 SDK.
- **Blank window in dev**: ensure Vite is listening on `http://localhost:1420` and no other process uses that port.
- **Browser bridge not found**: run `npm run sidecar` (release) or `npm run build:nmh` (debug) and keep `fdmx-nmh.exe` next to the desktop executable.


