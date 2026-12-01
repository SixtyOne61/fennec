; Fennec NSIS hooks: Explorer "Open with Fennec" entry (spec, "Opening a project").
; Per-user keys under HKCU, so no admin rights are needed. Fennec's settings
; can add or remove the entry later.

!macro NSIS_HOOK_POSTINSTALL
  MessageBox MB_YESNO|MB_ICONQUESTION "Add $\"Open with Fennec$\" to the Explorer folder context menu?" /SD IDYES IDNO fennec_skip_menu
    WriteRegStr HKCU "Software\Classes\Directory\shell\Fennec" "" "Open with Fennec"
    WriteRegStr HKCU "Software\Classes\Directory\shell\Fennec" "Icon" '"$INSTDIR\fennec.exe"'
    WriteRegStr HKCU "Software\Classes\Directory\shell\Fennec\command" "" '"$INSTDIR\fennec.exe" "%1"'
    WriteRegStr HKCU "Software\Classes\Directory\Background\shell\Fennec" "" "Open with Fennec"
    WriteRegStr HKCU "Software\Classes\Directory\Background\shell\Fennec" "Icon" '"$INSTDIR\fennec.exe"'
    WriteRegStr HKCU "Software\Classes\Directory\Background\shell\Fennec\command" "" '"$INSTDIR\fennec.exe" "%V"'
  fennec_skip_menu:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegKey HKCU "Software\Classes\Directory\shell\Fennec"
  DeleteRegKey HKCU "Software\Classes\Directory\Background\shell\Fennec"
!macroend
