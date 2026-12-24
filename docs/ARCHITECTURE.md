# Architecture

## Components

```
┌────────────────────────────┐        ┌──────────────────────────┐
│ React UI (src/)            │◀──────▶│ Tauri shell (src-tauri)  │
│ Zustand, events, commands  │  IPC   │ commands, tray, events   │
└────────────────────────────┘        └────────────┬─────────────┘
                                                   │ calls
                                      ┌────────────▼─────────────┐
                                      │ fdmx-core                │
                                      │ engine · db · media      │
                                      └────────────┬─────────────┘
                                                   │ reqwest / SQLite
                                      ┌────────────▼─────────────┐
                                      │ Network + filesystem     │
                                      └──────────────────────────┘

Browser extension ──native messaging──▶ fdmx-nmh ──named pipe──▶ Tauri shell ──▶ engine
```

### Crates

- **`crates/fdmx-core`** — all real work:
  - `db.rs`: SQLite schema (WAL), downloads, segments, settings, history, categories, scheduler, browser integrations.
  - `engine/http.rs`: per-download clients, range probes, header/cookie/auth handling.
  - `engine/segmented.rs`: range planning, parallel segment transfer with `pwrite`, resume, retry/backoff, single-stream fallback.
  - `engine/manager.rs`: queue dispatch, concurrency limits, pause/resume/cancel/retry, progress ticker, scheduler loop, notifications, detected media.
  - `engine/media_dl.rs`: HLS/DASH part download, resume signature, concatenation, optional remux.
  - `engine/site.rs`: supported video-page detection, yt-dlp process control, progress/title/file parsing, final real-extension naming.
  - `engine/tools.rs`: shared runtime detection for FFmpeg and yt-dlp (`PATH` plus Windows App Paths/registry fallback), install commands, and tool-status reporting.
  - `engine/torrent.rs`: librqbit session/options, magnet and `.torrent` sources, metadata/file selection, peer/seed stats, destination resolution and seed-ratio helpers.
  - `engine/ffmpeg.rs`: explicit convert/merge operations using the runtime-detected FFmpeg.
  - `media/hls.rs`, `media/dash.rs`: hand-written playlist/manifest parsing (variants, audio renditions, segment templates/lists, encryption detection).
  - `speed.rs`: rolling speed meter and token-bucket rate limiter.
  - `secret.rs`: Windows DPAPI credential encryption.
- **`crates/fdmx-nmh`** — stdio native-messaging host with 4-byte little-endian framing; also `--register`, `--unregister`, `--print-manifest`. The desktop shell runs `--register` automatically on first launch.
- **`src-tauri`** — Tauri commands matching `src/lib/api.ts`, event forwarding, tray, single-instance, autostart with `--autostart`, notifications, directory dialog, named-pipe server. Autostart launches start hidden in the tray; manual launches follow the `startup_behavior` setting.
- **`src`** — React application. `lib/store.ts` holds downloads/progress/settings; `App.tsx` wires the `fdmx://*` event contract.
- **`extension`** — MV3 extension (service worker on Chromium, background scripts on Firefox).

## Download lifecycle

1. `add_download` validates the URL, resolves filename/directory/category, applies duplicate rules and persists a `queued` row.
2. The dispatch loop starts tasks up to `simultaneous_downloads`; priority DESC, then queue position.
3. The engine probes the resource (Range/HEAD), stores `totalBytes`, ETag/Last-Modified and resumability, then plans segments (minimum 128 KiB per segment, capped by `max_connections`).
4. Each segment writes at an offset into `<file>.fdmxpart`; progress and segments are persisted periodically.
5. On success the file is verified (optional checksum), renamed into place, and history is written.
6. On failure the task is retried up to `max_retries`; `NotResumable` falls back to a single stream. Pause/cancel use a cancellation token plus an intent flag.

Progress reaches the UI as `fdmx://progress` batches (500 ms) and `fdmx://changed` events for row-level updates.

## Media pipeline

- **Probe**: fetch and parse playlists/manifests, list variants, detect encryption (`EXT-X-KEY`/`ContentProtection`). Encrypted or DRM-protected streams are reported and refused.
- **Download**: resolve the chosen variant, download init + segments into a resumable parts directory keyed by a SHA-256 signature of the plan, then concatenate. A partial plan change invalidates the old parts.
- **Runtime FFmpeg**: FFmpeg is detected from `PATH` (with registry fallback) for remux/convert/merge when `auto_remux` is enabled; failures are surfaced, never hidden. If the tool is missing, FDMX reports that explicitly and offers copyable `winget` install commands.
- **Video pages**: page-like URLs are handled by runtime-detected yt-dlp when direct probing returns HTML. `probe_media` inspects the page and returns height/width/format choices, capped at 4K, plus an audio-only option. FFmpeg lets yt-dlp merge video+audio to MP4 when available. Partial files live in `<filename>.fdmxsite/`, and output is renamed using the real extracted extension and title.

## Event contract

| Event | Payload |
| --- | --- |
| `fdmx://progress` | `ProgressBatch { active[], totalSpeed, totalDownloaded, timestamp }` |
| `fdmx://changed` | full `Download` |
| `fdmx://removed` | `{ id }` |
| `fdmx://media` | `DetectedMedia` |
| `fdmx://media-removed` | `{ url }` |
| `fdmx://notification` | `{ kind, title, body }` |
| `fdmx://open-add` | `{ url }` |
| `fdmx://choose-quality` | `{ url, title, ...request options }` |
| `fdmx://tray-open` | none |

## Named-pipe protocol

- Path: `\\.\pipe\fdmx-ipc`.
- One JSON object per line request, one JSON line response, connection then closed.
- Request `type` values: `ping`, `add_download`, `add_urls`, `add_site`, `add_page`, `get_status`, `probe_media`, `add_media`, `pause`, `resume`, `cancel`, `pause_all`, `resume_all`, `detected_media`, `remove_detected`, `begin_upload`, `cancel_upload`, `open_app` (plus legacy `set-takeover` no-op).
- Responses always include `ok`; failure includes `error`, and `appRunning: false` indicates FDMX is closed.
- Browser takeover pauses the new browser download, sends `add_download` (including optional `method`, `body`, `contentType` for replayed POST requests) or `begin_upload` for blob/data files, and cancels/removes the browser copy only after FDMX accepts. On refusal, timeout, or unavailable app it resumes or keeps the browser download.
- If the pipe is unavailable for an action request, `fdmx-nmh` launches sibling `fdmx-desktop.exe --autostart` (or without it for `open_app`) behind a short launch lock and retries the pipe for up to 12s. `ping` does not launch the app; an unreachable app returns `appRunning: false`.
- `begin_upload` reserves a unique final filename and `.fdmxpart` temp path and returns a token-protected loopback `uploadUrl`; the extension streams the blob/data with `PUT`, then `finish_upload` atomically renames it and marks the row completed. `cancel_upload` removes the reservation and temp file. The relay binds only `127.0.0.1` on a random port with CORS and Private Network Access headers.
- `add_download`/`add_site`/`add_page` requests add immediately to the configured default folder and return `{ ok: true, rename: false, pending: false, id, filename }`; no rename or folder prompt is shown. Duplicate paths are uniquified as `name (1).ext`. POST replays use one request with the stored body and content type; multipart bodies and oversized bodies are not replayed and fall back in the browser.
- When **Ask for video quality** is enabled, a single `add_site` request for a supported page without a `format` returns `{ chooseQuality: true, pending: true, title }` and emits `fdmx://choose-quality`; the selected format is sent back as a normal `add_site`/`add_download` request. Batch URLs skip the prompt.
- Permanent deletion removes the final file and `<filename>.fdmxsite`/part directory first, then deletes the database row; file errors abort the row deletion.

## Storage layout

- App data: `fdmx.db` (SQLite, WAL), settings JSON row, history, scheduler, browser registrations.
- Credentials: `passwordEnc` / `cookiesEnc` in each download's metadata, prefixed `dpapi:` on Windows.
- Temporaries: `<filename>.fdmxpart` next to the destination; media parts in `<filename>.fdmxpart.parts/`; yt-dlp working files in `<filename>.fdmxsite/`.
- Native host manifests: `%LOCALAPPDATA%\FDMX\native`.
- Default downloads: `%USERPROFILE%\Downloads\FDMX`.

## Security and honesty

- No telemetry, ads or remote accounts.
- Local-only IPC; native messaging restricted to the pinned extension IDs.
- Credentials encrypted at rest with DPAPI; secrets are never logged.
- Encrypted HLS/DASH and DRM are explicitly rejected instead of producing broken files.
- yt-dlp runs locally with a hidden console; FDMX passes only the requested URL, optional cookies/referer/user-agent, proxy and output directory.
- UI buttons perform real actions; unavailable capabilities (for example FFmpeg or yt-dlp) are reported as unavailable with copyable install commands.
