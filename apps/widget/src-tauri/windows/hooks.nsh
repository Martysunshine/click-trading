; Click Widget installer hooks (bundle.windows.nsis.installerHooks in tauri.conf.json).

!macro NSIS_HOOK_POSTUNINSTALL
  ; The plug-in helper's startup entry ("Open when the clicker is plugged in").
  ; Click Widget adds it back on its next start, so an update loses nothing.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Click Widget helper"
!macroend
