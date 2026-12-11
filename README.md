# FAHIM DOWNLOAD MANAGER (FDMX)

A real, lightweight Windows download manager — built for speed, privacy and everyday use. FDMX downloads files with multiple connections, finds video and audio streams in your browser, schedules downloads, verifies integrity and stays out of your way.

**Developed by Fahim.** Free, local and private: no accounts, no ads, no telemetry, no cloud.

## Highlights

- Multi-connection, resumable HTTP/HTTPS downloads with segment persistence in SQLite.
- Real speed, ETA, peak and per-download connection reporting.
- Queue with priorities, global and per-download speed limits, pause/resume/cancel/retry.
- HLS (`.m3u8`) and DASH (`.mpd`) detection and download, with clear refusal of encrypted/DRM streams.
- yt-dlp integration for YouTube, Vimeo, Facebook, Instagram, TikTok, X, SoundCloud and other supported video pages; bundled yt-dlp 2026.12.06 keeps real media extensions such as `.mp4`.
- Resolution and audio-only picker for supported video pages; the prompt can be disabled in **Settings → Downloads**.
- Browser integration over Chrome/Firefox native messaging: send links, Alt+click links, collect detected media, and take over normal browser downloads (toggle in the popup).
- Choose a folder for every download. The folder picker is enabled by default and can be turned off in **Settings → Downloads**.
- Open completed files with the default app, reveal them in Explorer, rename both the file on disk and its record, or permanently delete the download and its file from PC.
- Scheduler for start/pause times, daily windows and speed windows.
- Categories, history, checksum verification, disk-space preflight.
- Optional FFmpeg remux/convert/merge — only when FFmpeg is installed; FDMX never pretends it is. For yt-dlp site downloads, FFmpeg enables the best video+audio merge; without it FDMX selects a progressive MP4 when available.
- Dark, responsive React UI with a frameless native window, tray controls and notifications.

## Stack

| Layer | Technology |
| --- | --- |
| Desktop shell | Tauri 2 (Rust) |
| Download engine | Rust, Tokio, reqwest, rusqlite |
| UI | React 18 + TypeScript + Vite + Tailwind |
| State | Zustand |
| Storage | SQLite (WAL), DPAPI-encrypted credentials on Windows |
| Browser bridge | Manifest V3 extension + native messaging host |

## Repository layout

```
crates/fdmx-core      Download engine, database, media probing, scheduler, FFmpeg
crates/fdmx-nmh       Native messaging host + registration command
src-tauri             Tauri shell: commands, tray, events, named-pipe bridge
src                   React application
extension             Chrome/Edge and Firefox extensions + build script
scripts               Sidecar, registration and portable-build helpers
docs                  Install, build, extension and architecture guides
```

## Quick start (development)

Prerequisites: Windows 10/11 x64, Node 20+, Rust stable (MSVC toolchain), WebView2 (included with Windows 11).

```powershell
$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"
npm install
npm run test          # Rust workspace tests
npm run app:dev       # builds fdmx-nmh, starts Vite + Tauri
```

Production installer:

```powershell
npm run app:build     # sidecar + frontend + NSIS/MSI bundles
```

Outputs are under `target/release/bundle/`.

## Browser integration

1. Open FDMX → **Settings → Browser integration → Register**.
2. Load the extension:
   - Chrome/Edge/Brave/Vivaldi: `chrome://extensions` → Developer mode → Load unpacked → `extension/dist/chrome`.
   - Firefox: `about:debugging` → This Firefox → Load Temporary Add-on → `extension/dist/firefox/manifest.json`.
3. The pinned extension ID is `lkedaokdnhegebgmpfedkocejfppiffm`; Firefox add-on ID is `fdmx@fahim.dev`.
4. Keep FDMX running. Normal browser downloads are taken over by default; use the popup toggle to keep the browser downloader instead.

See [docs/EXTENSION_SETUP.md](docs/EXTENSION_SETUP.md) for details and troubleshooting.

## Testing

```powershell
$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"
npm run test          # 51 engine/database/media/site tests
npm run typecheck     # TypeScript project build
npm run build         # production frontend bundle
```

The engine was also verified end-to-end through the app's named pipe: an 8 MB range-capable download completed with a matching SHA-256, a real browser-host `ping` round-trip succeeded, bundled yt-dlp downloaded and merged a YouTube video to a real `.mp4`, and browser download takeover cancelled Chrome only after FDMX accepted the download.

## Data and privacy

- Settings, history and the download database live in the app data directory (`%APPDATA%\dev.fahim.fdmx` or `%LOCALAPPDATA%\dev.fahim.fdmx` depending on Windows).
- Default downloads go to `%USERPROFILE%\Downloads\FDMX`.
- Passwords are encrypted with Windows DPAPI. Nothing is uploaded anywhere.
- Browser integration is optional and communicates only with the local FDMX desktop app over `\\.\pipe\fdmx-ipc`.

## Documentation

- [Install and first run](docs/INSTALL.md)
- [Build from source](docs/BUILD.md)
- [Browser extension setup](docs/EXTENSION_SETUP.md)
- [Architecture and protocols](docs/ARCHITECTURE.md)

## License

MIT — see [LICENSE](LICENSE). Developed by Fahim.

