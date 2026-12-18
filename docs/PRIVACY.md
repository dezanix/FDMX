# Privacy Policy

FDMX is local-first. It does not require an account, does not contain telemetry or
advertising, and does not upload download history, settings, or personal files to
the project maintainer or any cloud service.

## Data stored on your PC

- Settings, download history, scheduler entries, and the SQLite database are stored
  in the FDMX app-data directory (`%APPDATA%\dev.fahim.fdmx` or
  `%LOCALAPPDATA%\dev.fahim.fdmx`, depending on the Windows installation).
- Downloaded files are saved to the folder you choose, by default
  `%USERPROFILE%\Downloads\FDMX`.
- Saved credentials and cookies are encrypted with Windows DPAPI where applicable.
- Clipboard monitoring is optional and off by default. When enabled, FDMX reads a
  copied `http(s)` link only while the app is focused, so it can offer to add it.

## Network requests

FDMX connects only as needed to perform the actions you request:

- Download servers and stream hosts you choose, using the URL, headers, cookies,
  proxy, and connection settings you provide.
- The browser extension and the FDMX desktop app communicate locally over the
  named pipe `\\.\pipe\fdmx-ipc`; this traffic does not leave your PC.
- The optional update checker requests the public
  `https://github.com/dezanix/FDMX/releases/latest` page to read the latest release
  tag. It does not send download history or a persistent identifier. The request's
  user agent contains only the FDMX version.
- Torrent downloads connect to trackers, the DHT and peers. If you enable seeding,
  FDMX uploads torrent pieces to other peers until the configured ratio is reached.
- Site downloads use the yt-dlp installed on your PC and contact the supported
  site. Those sites have their own privacy policies.

Outside the torrent transfers you request, FDMX never uploads your downloaded files,
cookies, credentials, or download history to the maintainer.

## Third-party components

FDMX uses yt-dlp and FFmpeg when installed separately on your PC, uses librqbit
for BitTorrent transfers, and uses other open-source libraries and fonts. Their
licenses and privacy practices apply to their respective functionality.

## Changes and contact

This policy may be updated with the project. The current version is always in the
repository at `docs/PRIVACY.md`. For privacy questions, open an issue at
https://github.com/dezanix/FDMX/issues.
