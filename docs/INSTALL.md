# Installing FDMX

## Requirements

- Windows 10 64-bit (version 1809 or newer) or Windows 11.
- Microsoft Edge WebView2 Runtime. It is preinstalled on Windows 11 and current Windows 10; if missing, install it from Microsoft.
- Free disk space for your downloads. FDMX checks free space before starting.

## Installer

1. Run `FDMX_1.1.1_x64-setup.exe` (NSIS) or the `.msi` package from `target/release/bundle/`.
2. The installer is per-user by default, so it does not require administrator rights.
3. Launch **FAHIM Download Manager** from the Start menu.

The installer includes the browser bridge executable (`fdmx-nmh.exe`) and the bundled `yt-dlp.exe` used for supported video pages. Nothing else is downloaded during installation.

## First run

- The default download folder is `%USERPROFILE%\Downloads\FDMX`. Change it in **Settings → Downloads**.
- **Ask where to save each download** is on by default. FDMX shows a folder picker for every new download, including browser takeovers and **New download**; cancel the picker to use the default folder. Turn it off in **Settings → Downloads**.
- **Ask for video quality** is on by default for single supported video-page URLs. Pick a resolution or audio-only before the download starts; the same picker includes a Save-to folder field. Disable it in **Settings → Downloads** to use the best available quality.
- Add a download with **New download** (`Ctrl+N`), paste one or more URLs, or drag data from the browser.
- Active downloads appear on the Overview and Downloads pages. Completed files can be opened with the default app, revealed in Explorer, renamed, or permanently deleted from PC with confirmation. Rename updates both the file on disk and its history record; delete removes both. File names are sanitized, and the original extension is kept when omitted.
- Closing the window keeps FDMX in the tray by default. Use the tray menu to reopen or quit. You can change this in **Settings → Startup & behaviour**.

## Browser integration (optional)

1. In FDMX, open **Settings → Browser integration** and choose **Register browser integration**.
2. Load the extension in your browser:
   - Chrome, Edge, Brave, Vivaldi, Opera: open `chrome://extensions`, enable **Developer mode**, choose **Load unpacked**, and select `extension/dist/chrome`.
   - Firefox: open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on**, and select `extension/dist/firefox/manifest.json`.
3. Keep FDMX running. The extension shows **FDMX running** when the local bridge answers.
4. Use the toolbar popup, right-click a link/image/video and choose **Download with FDMX**, or Alt+click a link.
5. Normal browser downloads are taken over by default when FDMX is running. Use the popup's **Take over browser downloads** toggle to keep Chrome's downloader instead.

Registering writes the native-messaging manifest to `%LOCALAPPDATA%\FDMX\native` and registers it for the browsers you have installed. Choosing **Unregister** removes those registrations.

## Portable use

A release executable can run without installation. Build it with `scripts/build-portable.ps1`; the ZIP contains `fdmx-desktop.exe`, `fdmx-nmh.exe` and `yt-dlp.exe`. Keep the files in the same folder. Settings still live in your user profile, and WebView2 must be present.

## Uninstall

- Use **Settings → Apps → Installed apps → FAHIM Download Manager → Uninstall**.
- If you used browser integration, choose **Unregister browser integration** first, or remove the native-messaging registry keys manually.
- Downloaded files are never deleted by the uninstaller. Remove `%USERPROFILE%\Downloads\FDMX` yourself if you no longer need them.
- Optional cleanup: delete the app data folder shown in **Settings → About** to remove the database, history and settings.

