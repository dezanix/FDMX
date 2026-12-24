# Installing FDMX

This guide covers the all-in-one Windows ZIP, the Windows installer, the MSI package, the portable ZIP, and the browser extension. Follow the section that matches what you downloaded.

## Requirements

- Windows 10 64-bit (version 1809 or newer) or Windows 11.
- Microsoft Edge WebView2 Runtime. It is preinstalled on Windows 11 and current Windows 10; if missing, install it from Microsoft.
- Free disk space for your downloads. FDMX checks free space before starting.

FDMX does not bundle yt-dlp or FFmpeg. Site-video downloads and media merging are available when those tools are installed on your PC; FDMX detects them automatically from `PATH` and shows copyable `winget` install commands when they are missing. Browser downloads, HLS/DASH, torrents and scheduler work without them.

```powershell
winget install --id yt-dlp.yt-dlp -e --accept-source-agreements --accept-package-agreements
winget install --id Gyan.FFmpeg -e --accept-source-agreements --accept-package-agreements
```

## Which file should I download?

Open the latest release page: `https://github.com/dezanix/FDMX/releases/latest`

| File | What it is | Use it when |
| --- | --- | --- |
| `FDMX-1.4.1-Windows.zip` | All-in-one ZIP: setup, both browser extensions, install guide, licenses | You want everything in one download |
| `FDMX_1.4.1_x64-setup.exe` | Normal Windows installer (NSIS, per-user) | Recommended for most people |
| `FDMX_1.4.1_x64_en-US.msi` | Windows Installer package | You prefer MSI or deploy with IT tools |
| `FDMX-portable.zip` | Portable build, no installation | You want to run FDMX from a folder or USB drive |
| `FDMX-extension-chrome.zip` | Browser extension for Chromium browsers | Chrome, Edge, Brave, Vivaldi, Opera |
| `FDMX-extension-firefox.zip` | Browser extension for Firefox | Mozilla Firefox |

Only the desktop installer or the portable ZIP installs FDMX itself. The extension ZIPs are optional browser add-ons.

The all-in-one ZIP contains the EXE setup, ready-to-load `extensions\chrome` and `extensions\firefox` folders, the extension ZIPs, and this guide. Extract it, run the setup, then load the extension folder for your browser. The standalone files are still published separately.

## Install from the all-in-one ZIP

1. Download `FDMX-1.4.1-Windows.zip`.
2. Right-click the ZIP, choose **Extract All...**, pick a folder, and click **Extract**.
3. Open the extracted folder and run `FDMX_1.4.1_x64-setup.exe`.
4. Follow the normal installer steps below.
5. To add the browser integration, load `extensions\chrome` or `extensions\firefox` as described in **Install the browser extension**.

## Install with the recommended EXE installer

1. Download `FDMX_1.4.1_x64-setup.exe` from the release page.
2. Open your **Downloads** folder and double-click `FDMX_1.4.1_x64-setup.exe`.
3. If Windows shows **Windows protected your PC**, click **More info**, then click **Run anyway**. FDMX is not code-signed, so this warning can appear.
4. The **FDMX Setup** wizard opens. Click **Next**.
5. Keep the default install location, or click **Browse...** and choose another folder. Click **Next**.
6. Click **Install** and wait for the progress bar to finish.
7. Leave **Run FDMX** checked if you want to open the app immediately, then click **Finish**.
8. If you did not leave it checked, open the Start menu, search for **FAHIM Download Manager**, and click it.
9. In FDMX, open **Settings > About** and confirm the version is **1.4.1**.

The EXE installer is per-user and installs to `%LOCALAPPDATA%\FDMX`, so it normally does not ask for administrator rights.

## Install with the MSI package

1. Download `FDMX_1.4.1_x64_en-US.msi`.
2. Double-click the file.
3. If Windows asks **Do you want to allow this app to make changes to your device?**, click **Yes**. The MSI may require administrator approval.
4. Click **Next** on the welcome screen.
5. Accept the license terms if shown, then click **Next**.
6. Keep the default destination folder or choose another one, then click **Next**.
7. Click **Install**, wait for the progress bar, then click **Finish**.
8. Launch **FAHIM Download Manager** from the Start menu and confirm **1.4.1** in **Settings > About**.

Use either the EXE or the MSI, not both. If FDMX is already installed, the new package upgrades the existing copy.

## Upgrade from an older version

1. Right-click the FDMX tray icon and choose **Quit FDMX**. Do not install while the app is running.
2. Download the new `FDMX_1.4.1_x64-setup.exe`.
3. Run it and follow the same steps as the normal installer.
4. Your settings, download history, and existing files are kept.
5. Confirm **1.4.1** in **Settings > About**, then start FDMX again.

## Portable use (no installation)

1. Download `FDMX-portable.zip`.
2. Right-click the ZIP, choose **Extract All...**, pick a folder, and click **Extract**.
3. Open the extracted folder. Keep these files together:
   - `fdmx-desktop.exe`
   - `fdmx-nmh.exe`
4. Double-click `fdmx-desktop.exe`.

Do not run the EXE directly from inside the ZIP preview, and do not move only `fdmx-desktop.exe` to another folder. The browser bridge needs `fdmx-nmh.exe` beside it. For site-video downloads and merging, install `yt-dlp` and FFmpeg separately. Settings still live in your user profile, and WebView2 must be installed.

## Install the browser extension

The browser extension is optional. It sends links and browser downloads to FDMX.

If you downloaded the all-in-one ZIP, use the `extensions\chrome` or `extensions\firefox` folder instead of extracting a separate extension ZIP.

### Chrome, Edge, Brave, Vivaldi, or Opera

1. Download `FDMX-extension-chrome.zip`.
2. Right-click the ZIP, choose **Extract All...**, and click **Extract**.
3. Open the extracted folder. You should see `manifest.json`, `background.js`, and `popup.html` directly inside it. If you only see another folder, open that folder until `manifest.json` is visible.
4. Start FDMX. The native messaging host is registered automatically on first launch, so no manual registration step is required. Use **Settings > Browser integration** if you need to re-register later.
5. In Chrome or Edge, open the extensions page:
   - Chrome: type `chrome://extensions` in the address bar.
   - Edge: type `edge://extensions` in the address bar.
   - Brave: type `brave://extensions` in the address bar.
6. Turn on **Developer mode**.
   - In Chrome/Brave, the switch is in the top-right corner.
   - In Edge, the switch is in the left sidebar.
7. Click **Load unpacked**.
8. Select the extracted folder that contains `manifest.json`, then click **Select Folder**.
9. Optional: click the puzzle-piece icon in the toolbar, then click the pin icon beside **FDMX** so its icon stays visible.
10. Click the FDMX toolbar icon. The popup should show **FDMX running**.

### Firefox

1. Download `FDMX-extension-firefox.zip`.
2. Right-click the ZIP, choose **Extract All...**, and click **Extract**.
3. Open the extracted folder so that `manifest.json` is directly inside it.
4. Start FDMX. The native messaging host is registered automatically on first launch; use **Settings > Browser integration** if you need to re-register.
5. In Firefox, type `about:debugging#/runtime/this-firefox` in the address bar.
6. Click **Load Temporary Add-on...**.
7. Select the `manifest.json` file inside the extracted folder, then click **Open**.
8. Click the FDMX toolbar icon and confirm it shows **FDMX running**.

Firefox temporary add-ons are removed when Firefox restarts. Load the add-on again after a restart, or use a signed permanent build when one is available.

### Use the extension

- Click the toolbar icon, paste a URL, and click the download button.
- Right-click a link, image, or video and choose **Download with FDMX**.
- Hold **Alt** and click a link to send it to FDMX.
- Browser downloads are taken over automatically; there is no takeover toggle. If FDMX is closed, it is launched in the background automatically.
- If FDMX cannot start or rejects the download, the download continues in the browser so nothing is lost.
- The file is saved directly to your default download folder. No folder or rename prompt is shown; if a name already exists, FDMX saves the new file as `name (1).ext`.
- For supported video pages, FDMX opens the quality picker. Choose a resolution or audio only, then click the download button.

## First run

- The default download folder is `%USERPROFILE%\Downloads\FDMX`. Change it in **Settings > Downloads**.
- Downloads always use the default folder. Duplicate names are saved as `name (1).ext`.
- **Ask for video quality** is on by default for single supported video-page URLs. Pick a resolution or audio-only before the download starts; the picker also has a file-name field and saves to the default folder. Disable it in **Settings > Downloads** to use the best available quality.
- Add a download with **New download** (`Ctrl+N`), paste one or more URLs, or drag data from the browser.
- Active downloads appear on the Overview and Downloads pages. Completed files can be opened with the default app, revealed in Explorer, renamed, or permanently deleted from PC with confirmation. Rename updates both the file on disk and its history record; delete removes both. File names are sanitized, and the original extension is kept when omitted.
- FDMX starts with Windows by default, minimized to the system tray without showing the main window. Toggle **Launch on startup** or change **On manual launch** in **Settings > Startup & behaviour**.
- Closing the window keeps FDMX in the tray by default. Use the tray menu to reopen or quit. You can change this in **Settings > Startup & behaviour**.

## Where FDMX stores things

- Program files: `%LOCALAPPDATA%\FDMX`
- Browser bridge manifest: `%LOCALAPPDATA%\FDMX\native`
- Settings, history, and database: `%APPDATA%\dev.fahim.fdmx`
- Default downloads: `%USERPROFILE%\Downloads\FDMX`

## Troubleshooting

- **Installer says FDMX is running**: right-click the tray icon, choose **Quit FDMX**, then run the installer again.
- **SmartScreen blocks the installer**: click **More info**, then **Run anyway**.
- **The app opens a blank window**: install Microsoft Edge WebView2 Runtime.
- **The extension does not show "FDMX running"**: start FDMX or use any send/download action (the native host launches it in the background), click **Register browser integration** again if needed, then reload the extension.
- **Browser downloads still open in Chrome**: reload the extension after updating it and confirm the native host is registered. If FDMX is unavailable the browser download is intentionally kept as a fallback.
- **Load unpacked says the manifest is missing**: select the folder that directly contains `manifest.json`, not its parent folder.
- **Video downloads or merging fail**: install `yt-dlp` and FFmpeg with the commands above, restart FDMX or click **Re-detect tools** in the missing-tools popup or **Settings > Downloads**, then retry. For the portable build, keep `fdmx-desktop.exe` and `fdmx-nmh.exe` together.

## Uninstall

1. Right-click the FDMX tray icon and choose **Quit FDMX**.
2. In FDMX, open **Settings > Browser integration** and click **Unregister browser integration**.
3. Open **Settings > Apps > Installed apps**.
4. Search for **FAHIM Download Manager**.
5. Click the three-dot menu, choose **Uninstall**, and confirm.
6. Remove the browser extension from the browser's extensions page if you no longer need it.

Downloaded files are never deleted by the uninstaller. Remove `%USERPROFILE%\Downloads\FDMX` yourself if you no longer need them. To remove settings and history too, delete `%APPDATA%\dev.fahim.fdmx` after uninstalling.
