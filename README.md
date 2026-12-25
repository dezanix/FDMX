# FAHIM DOWNLOAD MANAGER (FDMX)

**A lightweight, local-first Windows download manager with a native Rust core, built-in HLS/DASH and social-video downloads, and real browser cookie handoff — no Electron shell, no account, no telemetry.**

[![Release](https://img.shields.io/github/v/release/dezanix/FDMX?label=release)](https://github.com/dezanix/FDMX/releases/latest)
[![License](https://img.shields.io/github/license/dezanix/FDMX)](LICENSE)

FDMX downloads files with multiple connections, captures video and audio streams, hands login-protected pages the browser's cookies and headers, schedules transfers, verifies integrity and stays out of your way. **Developed by MH Fahim.** Free, local and private: no accounts, no ads, no telemetry, no cloud.

## Screenshots

![FDMX overview](docs/screenshots/overview.png)

| Active and recent downloads | Settings |
| --- | --- |
| ![Active and recent downloads](docs/screenshots/activity.png) | ![Settings](docs/screenshots/settings.png) |

| Browser integration | History |
| --- | --- |
| ![Browser integration](docs/screenshots/browser-integration.png) | ![History](docs/screenshots/history.png) |

## Why FDMX?

The usual comparison is **Internet Download Manager (IDM)**. Open-source alternatives include **AB Download Manager**, **Motrix** and **Free Download Manager (FDM)**. FDMX is aimed at a narrower job: fast file downloads **plus built-in torrent, stream and social-video capture**, with browser authentication passed through instead of leaving protected pages to fail.

| | FDMX | IDM | AB Download Manager | FDM |
| --- | --- | --- | --- | --- |
| License | MIT | Proprietary (trial) | Apache-2.0 | Proprietary (legacy 3.9 is open source) |
| Core / shell | Rust + Tauri (WebView2) | Native Win32 / C++ | Kotlin / Compose | Qt / C++ |
| Platforms | Windows x64 | Windows | Windows, Linux, macOS, Android | Windows, macOS, Linux, Android |
| Multi-connection HTTP | Yes | Yes | Yes | Yes |
| Built-in HLS/DASH | Yes | No (browser capture only) | No | Add-on |
| Built-in site video + stories | Yes (yt-dlp) | Browser capture only; no Stories | No | Video add-on |
| Browser cookies/headers for protected pages | Yes | Browser integration | URL handoff | URL handoff |
| Proxy | Yes (HTTP/SOCKS) | Yes | Yes | Yes |
| BitTorrent / magnet | Yes | No | No | Yes |
| Account required | No | No | No | No |

**The trade-off is deliberate:** FDMX is Windows-only and its browser integration is newer than IDM's. If you need a long-established proprietary downloader with the widest site compatibility, IDM is the mainstream pick; if you need macOS/Linux, AB Download Manager or Motrix are better fits. If you want a small Windows-first downloader that also handles torrents, browser media and login walls, FDMX is built for that.

## Highlights

- Multi-connection, resumable HTTP/HTTPS downloads with segment persistence in SQLite.
- Native BitTorrent and magnet downloads through librqbit, including file selection, peer/seed reporting, optional seeding and ratio targets.
- Real speed, ETA, peak and per-download connection reporting.
- Queue with priorities, global and per-download speed limits, pause/resume/cancel/retry.
- HLS (`.m3u8`) and DASH (`.mpd`) detection and download, with clear refusal of encrypted/DRM streams.
- yt-dlp integration for YouTube, Vimeo, Facebook, Instagram, TikTok, X, SoundCloud and other supported pages. FDMX detects `yt-dlp` and `ffmpeg` from `PATH` at runtime, keeps real media extensions such as `.mp4`, and merges separate video and audio streams. If either tool is missing, a popup shows copyable one-line `winget` install commands and lets you re-detect after installing.
- **Instagram Stories, Instagram highlights, Facebook Stories and Facebook `story.php` links** are recognised as site pages. Login-protected stories need the browser extension (automatic cookies) or the manual Cookies field.
- Resolution and audio-only picker for supported video pages; the prompt can be disabled in **Settings → Downloads**.
- **Browser cookie, referer, user-agent and custom header forwarding** for login-protected downloads. The extension attaches cookies automatically; the New Download dialog also accepts manual cookies and headers.
- **Proxy support** for HTTP and SOCKS proxies, applied to the download engine and yt-dlp site downloads.
- **Optional clipboard monitoring**: when enabled, copying an `http(s)` link while FDMX is focused shows a one-click “Add” prompt.
- **Built-in update checker** against GitHub Releases. Downloads are verified with the release SHA-256 checksum before the installer opens.
- Browser integration over Chrome/Firefox native messaging: send links, Alt+click links, collect detected media, and automatically take over normal browser downloads, including POST forms and page-generated blob/data files, with no takeover toggle. If FDMX is closed the native host launches it in the background; if FDMX cannot start or rejects a request, the browser download resumes instead of being lost. The native messaging host is registered automatically on first launch; **Settings → Browser integration** can re-register or unregister it.
- Starts with Windows by default and stays minimized in the system tray on startup launches without showing the main window. Manual launches use the **On manual launch** preference.
- Downloads always go to the default folder without folder prompts. Filenames come from the server's `Content-Disposition` name, the browser download name, or the final URL, corrected from the response MIME type where needed. Duplicate names are saved as `name (1).ext` automatically.
- Open completed files with the default app, reveal them in Explorer, rename both the file on disk and its record, or permanently delete the download and its file from PC.
- Scheduler for start/pause times, daily windows and speed windows.
- Categories, history, checksum verification, disk-space preflight.
- Runtime-detected FFmpeg remux/convert/merge for supported media and yt-dlp site downloads. When `ffmpeg` or `yt-dlp` is unavailable, FDMX shows install commands and never pretends a merge succeeded.
- Dark, responsive React UI with a frameless native window, tray controls and notifications.

## Feature status

| Capability | Status |
| --- | --- |
| Browser cookie/header forwarding | **Yes** — extension cookies + referer/UA plus manual Cookies/Headers fields |
| Proxy | **Yes** — `http://` or `socks5://` in Settings → Network |
| Clipboard monitoring | **Optional** — Settings → Downloads; off by default for privacy |
| Auto-update | **Update check + verified installer** — silent install is not enabled |
| BitTorrent / magnet | **Yes** — magnet links, `.torrent` files, file selection and optional seeding |
| Cross-platform desktop | **Windows x64 only** |

## Stack

| Layer | Technology |
| --- | --- |
| Desktop shell | Tauri 2 (Rust) |
| Download engine | Rust, Tokio, reqwest, rusqlite, librqbit |
| UI | React 18 + TypeScript + Vite + Tailwind |
| State | Zustand |
| Storage | SQLite (WAL), DPAPI-encrypted credentials on Windows |
| Browser bridge | Manifest V3 extension + native messaging host |
| Site downloads | yt-dlp + FFmpeg (detected from `PATH` at runtime) |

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

Prerequisites: Windows 10/11 x64, Node 20+, Rust stable (MSVC toolchain), WebView2 (included with Windows 11). For site-video downloads and media merging, install `yt-dlp` and FFmpeg (for example `winget install --id yt-dlp.yt-dlp -e` and `winget install --id Gyan.FFmpeg -e`); FDMX detects them at runtime.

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

1. Start FDMX. The native messaging host is registered automatically on first launch. If needed, use **Settings → Browser integration → Register** to re-register it.
2. Load the extension:
   - Chrome/Edge/Brave/Vivaldi: `chrome://extensions` → Developer mode → Load unpacked → `extension/dist/chrome`.
   - Firefox: `about:debugging` → This Firefox → Load Temporary Add-on → `extension/dist/firefox/manifest.json`.
3. The pinned extension ID is `lkedaokdnhegebgmpfedkocejfppiffm`; Firefox add-on ID is `fdmx@fahim.dev`.
4. Keep FDMX running. Normal browser downloads are taken over by default; use the popup toggle to keep the browser downloader instead.

The extension forwards cookies for the target URL, plus the page referer, user agent and relevant request headers. This is what makes Instagram/Facebook Stories, private videos and other login-protected pages work when yt-dlp can access them with your browser session.

## Login-protected downloads and Stories

- **Browser route (recommended):** keep the extension installed and registered; open the Story/reel/video in the browser, then use the FDMX toolbar button or Alt+click. FDMX receives the cookies automatically.
- **Manual route:** New Download → Authentication, headers & cookies → paste a `name=value; name2=value2` cookie string and optional headers.
- Instagram Stories and highlights use yt-dlp's Instagram extractor; Facebook Stories use the Facebook extractor. Availability depends on yt-dlp support and whether the story is still live and accessible to your logged-in account.
- FDMX does not bypass logins, private accounts or DRM. If the browser cannot view the media, FDMX cannot download it.

See [docs/EXTENSION_SETUP.md](docs/EXTENSION_SETUP.md) for details and troubleshooting.

## Testing

```powershell
$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"
npm run test          # Rust workspace tests
npm run typecheck     # TypeScript project build
npm run build         # production frontend bundle
```

End-to-end checks also cover the real browser path: a closed-app normal link auto-launches FDMX, page-generated blob and data downloads relay over the loopback upload endpoint, POST form downloads replay with the body intact, and a missing native host leaves the download in the browser. Browser downloads are cancelled or removed only after FDMX accepts them.

## Data and privacy

- Settings, history and the download database live in the app data directory (`%APPDATA%\dev.fahim.fdmx` or `%LOCALAPPDATA%\dev.fahim.fdmx` depending on Windows).
- Default downloads go to `%USERPROFILE%\Downloads\FDMX`.
- Passwords are encrypted with Windows DPAPI. Nothing is uploaded anywhere.
- Browser integration is optional and communicates only with the local FDMX desktop app over `\\.\pipe\fdmx-ipc`.
- The update checker reads the public `github.com/dezanix/FDMX/releases/latest` page; it does not send download history or identifiers. See [docs/PRIVACY.md](docs/PRIVACY.md).

## Documentation

- [Install and first run](docs/INSTALL.md)
- [Build from source](docs/BUILD.md)
- [Privacy policy](docs/PRIVACY.md)
- [Browser extension setup](docs/EXTENSION_SETUP.md)
- [Architecture and protocols](docs/ARCHITECTURE.md)

## License

MIT — see [LICENSE](LICENSE). Developed by MH Fahim.
