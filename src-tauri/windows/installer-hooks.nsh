; Extra steps for the Wisp installer (bundle.windows.nsis.installerHooks).
;
; Wisp was called Kit before 0.2.0. Kit installed per machine to
; "C:\Program Files\Kit" and registered an uninstaller under
; HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Kit. Before Wisp is
; installed, a Kit that is still there is stopped and uninstalled silently, so
; the two never sit side by side (and never both start at sign-in). Kit's data
; (%APPDATA%\app.kit.launcher) is left alone: Wisp copies it on first run.

Var WispKitAutostart

!macro WISP_REMOVE_KIT VIEW
  SetRegView ${VIEW}
  ReadRegStr $R0 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kit" "UninstallString"
  ${If} $R0 != ""
    ; The value is quoted: "C:\Program Files\Kit\uninstall.exe"
    StrCpy $R1 $R0 1
    ${If} $R1 == '"'
      StrLen $R2 $R0
      IntOp $R2 $R2 - 2
      StrCpy $R0 $R0 $R2 1
    ${EndIf}
    ; Only an uninstall.exe that is really there, named as Tauri names it.
    StrLen $R2 $R0
    IntOp $R2 $R2 - 13
    StrCpy $R3 $R0 "" $R2
    ${If} $R3 == "\uninstall.exe"
    ${AndIf} ${FileExists} "$R0"
      StrCpy $R4 $R0 $R2
      DetailPrint "Removing Kit (now Wisp) from $R4"
      ; Kit's uninstaller deletes its "start when I sign in" entry. Note it was
      ; on, so Wisp's can be switched on after the install.
      ReadRegStr $R6 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Kit"
      StrCpy $R7 $R6 "" -8
      ${If} $R7 == 'kit.exe"'
        StrCpy $WispKitAutostart "1"
      ${EndIf}
      nsExec::Exec 'taskkill /F /T /IM kit.exe'
      Pop $R5
      Sleep 800
      ; _?= runs the uninstaller in place, so ExecWait really waits for it.
      ExecWait '"$R0" /S _?=$R4' $R5
      Delete "$R0"
      RMDir "$R4"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro WISP_REMOVE_KIT 64
  !insertmacro WISP_REMOVE_KIT 32
  ; Back to the view the rest of the installer was using.
  SetRegView 64
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $WispKitAutostart == "1"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Wisp" '"$INSTDIR\wisp.exe"'
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Kit"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend
