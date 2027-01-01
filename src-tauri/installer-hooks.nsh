; Glide adds these itself when the user turns on the matching setting.
; Received files, settings and history stay where they are.
!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegKey HKCU "Software\Classes\*\shell\Glide"
  DeleteRegKey HKCU "Software\Classes\Directory\shell\Glide"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Glide"
!macroend
