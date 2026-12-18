!macro NSIS_HOOK_POSTINSTALL
  ; FDMX no longer bundles yt-dlp or FFmpeg. Remove copies left by older installs.
  Delete "$INSTDIR\yt-dlp.exe"
  Delete "$INSTDIR\ffmpeg.exe"
!macroend
