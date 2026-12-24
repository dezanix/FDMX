# Browser extension setup

FDMX ships a Manifest V3 extension for Chromium browsers and Firefox. It talks to the desktop app through the native-messaging host `com.fdmx.host`, which forwards requests over the local named pipe `\\.\pipe\fdmx-ipc`. Browser-generated blob/data files are uploaded only to a token-protected `127.0.0.1` relay started by the desktop app; no remote service is exposed.

## 1. Native host registration

FDMX registers the native host automatically on first launch. You can also use **Settings → Browser integration** → **Register browser integration** to run it again after moving the app or troubleshooting.

Registration runs `fdmx-nmh.exe --register`, which:

- writes `%LOCALAPPDATA%\FDMX\native\com.fdmx.host.json` (Chromium) and `com.fdmx.host.firefox.json`;
- registers `HKCU\Software\<browser>\NativeMessagingHosts\com.fdmx.host` for Chrome, Edge, Brave, Vivaldi, Opera, Chrome Beta and Edge Beta;
- registers the Firefox manifest under `HKCU\Software\Mozilla\NativeMessagingHosts` and copies it to the Firefox/LibreWolf profile folders.

The title bar turns green when the host registration is detected.

## 2. Load the extension

### Chrome, Edge, Brave, Vivaldi, Opera

1. Open `chrome://extensions` (or `edge://extensions`).
2. Enable **Developer mode**.
3. Choose **Load unpacked** and select `extension/dist/chrome`.
4. Confirm the ID is `lkedaokdnhegebgmpfedkocejfppiffm`. The manifest embeds the matching public key, so the ID is stable even when loaded unpacked.

### Firefox

1. Open `about:debugging#/runtime/this-firefox`.
2. Choose **Load Temporary Add-on** and select `extension/dist/firefox/manifest.json`.
3. Temporary add-ons are removed when Firefox closes. For permanent installation, package and sign the extension through addons.mozilla.org with the ID `fdmx@fahim.dev`, or set `xpinstall.signatures.required=false` in a development profile (`about:config`).

## 3. Use it

- **Toolbar popup**: shows whether FDMX is running, sends the current URL, scans the page for media, opens the app, and toggles media detection. Browser-download takeover is always on.
- **Right-click**: Download with FDMX (link/image/video/audio), Download this page, Find media on this page.
- **Alt+click** any link to send it straight to FDMX.
- **Take over browser downloads**: always on. When a normal browser download starts, the extension pauses it and asks FDMX to accept the URL, POST form, or page-generated blob/data file. If FDMX is closed, the native host launches it in the background and waits for the pipe. Only after FDMX accepts does the extension cancel/remove its browser copy; if FDMX cannot start or rejects the request, the browser download resumes so nothing is lost. Takeovers of supported video pages open the quality picker.
- **Browser filenames**: the file goes straight to the default folder with the server/browser filename when available; no folder or rename prompt is shown. Duplicate names become `name (1).ext`.
- **POST, blob and data downloads**: text, URL-encoded, JSON and XML POST bodies are replayed by FDMX. Multipart POST forms and pages that block loopback access safely fall back to the browser copy.
- **Video pages**: page-like URLs are routed to the `yt-dlp` installed on your PC when direct probing returns HTML instead of downloading the page. Pick a resolution or audio-only, then FDMX downloads with the video's real title and media extension. If yt-dlp is missing, FDMX shows copyable install commands.
- **Choose quality from the browser**: when a video page is taken over or sent, FDMX surfaces its quality picker; selecting a format or audio-only starts the download. Canceling the picker drops the request.
- **Media detection**: while enabled, the extension watches media URLs and `Content-Type` response headers, then sends detected HLS/DASH/video/audio URLs to FDMX. This catches extensionless streams such as `videoplayback` and `/stream?id=...`. They appear under **Videos** with quality options.
- **Protected media**: for cookie/referer-protected direct files and HLS/DASH playlists, use the popup's **Download with FDMX** button or right-click **Download with FDMX**. The extension forwards the site cookies, page referer and browser user-agent to the desktop app.

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| Popup says "App closed" | Start FDMX or use any send/download action; action requests launch FDMX automatically, while the popup's status check is passive. |
| "Specified native messaging host not found" | Click Register again in Settings, then fully restart the browser. If FDMX cannot be launched, downloads intentionally stay in the browser. |
| Extension ID is different | You loaded a build without the pinned `key`; use `extension/dist/chrome`, not a hand-edited manifest. |
| Downloads fail immediately | Check FDMX history for the error; the site may require a login/cookie, a different referer, or block non-browser clients. Use the popup or right-click action so cookies and the browser user-agent are forwarded. |
| File saved as `.bin` or HTML | The server sent no useful filename or `Content-Type`. Start playback, then use the extension's Send action so FDMX can inspect the response. Rename the file if the site provides no media metadata. |
| Media not detected | Start playback first, then scan. Some sites use encrypted/DRM streams, which FDMX will honestly refuse. |
| Video page saved as HTML | Install `yt-dlp` from the missing-tools popup and re-detect, then use the popup/right-click action so the URL is routed to yt-dlp. If it still fails, update yt-dlp or check FDMX history for the extractor error. |
| Browser download did not move to FDMX | Reload the extension after updating it and check the native host registration. If FDMX is unavailable, or the page blocks loopback/blob capture, the browser download is intentionally kept. Check **Settings → About** / FDMX history for errors. |
| Browser fallback is used for some POST/blob downloads | Multipart POST bodies are not replayed; pages with strict CSP/loopback restrictions can also fail capture. Reload the updated extension (v1.4.1+) and retry. |
| Host path wrong after moving the app | Click Register again in Settings so manifests point at the current `fdmx-nmh.exe`. |

## Security notes

- Native messaging only accepts the pinned extension ID / Firefox add-on ID.
- The pipe accepts local JSON-line requests, returns one response per connection and never listens on TCP. The upload relay listens only on `127.0.0.1` with a random port and per-upload UUID token, and is used only for browser-generated blob/data streams.
- Passwords/cookies stored by FDMX are encrypted with Windows DPAPI.
- The extension requests broad host access only to detect media and send downloads; it does not upload data anywhere.
- The `cookies` permission is used only to copy the current site's cookies into the download request for streams/files that require the logged-in session. Cookies are sent to the local desktop app over the native-messaging pipe, never to a remote FDMX server.
- The `downloads` permission is used for takeover: the extension pauses new browser downloads, cancels/removes the browser copy only after FDMX accepts, and resumes or keeps it on failure. Blob/data contents are streamed only to FDMX's loopback relay; nothing is sent to a remote server.
