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
  StrCpy $R9 "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kit"
  ReadRegStr $R0 HKLM $R9 "DisplayName"
  ReadRegStr $R1 HKLM $R9 "Publisher"
  ReadRegStr $R4 HKLM $R9 "InstallLocation"
  ; Only Kit's own entry, exactly as Kit's Tauri installer wrote it (Publisher
  ; defaults to the middle part of Kit's identifier, app.kit.launcher).
  ${If} $R0 S== "Kit"
  ${AndIf} $R1 S== "kit"
    ; The location is quoted: "C:\Program Files\Kit"
    StrCpy $R2 $R4 1
    ${If} $R2 == '"'
      StrLen $R2 $R4
      IntOp $R2 $R2 - 2
      StrCpy $R4 $R4 $R2 1
    ${EndIf}
    StrCpy $R2 $R4 "" -1
    ${If} $R2 == "\"
      StrCpy $R4 $R4 -1
    ${EndIf}
    ; Only a folder inside 64-bit Program Files, with no quotes, forward
    ; slashes or ".." in it (so it is safe to put in the commands below).
    StrCpy $R7 "0"
    StrLen $R3 "$PROGRAMFILES64\"
    StrCpy $R2 $R4 $R3
    StrLen $R6 $R4
    ${If} $R2 == "$PROGRAMFILES64\"
    ${AndIf} $R6 > $R3
      StrCpy $R7 "1"
      StrCpy $R6 0
      ${Do}
        StrCpy $R8 $R4 1 $R6
        ${If} $R8 == ""
          ${ExitDo}
        ${EndIf}
        ${If} $R8 == '"'
        ${OrIf} $R8 == "'"
        ${OrIf} $R8 == "/"
          StrCpy $R7 "0"
        ${EndIf}
        StrCpy $R8 $R4 2 $R6
        ${If} $R8 == ".."
          StrCpy $R7 "0"
        ${EndIf}
        IntOp $R6 $R6 + 1
      ${Loop}
    ${EndIf}
    ${If} $R7 == "1"
    ${AndIf} ${FileExists} "$R4\kit.exe"
    ${AndIf} ${FileExists} "$R4\uninstall.exe"
      DetailPrint "Removing Kit (now Wisp) from $R4"
      ; Kit's uninstaller deletes its "start when I sign in" entry. Note it was
      ; on (it must start exactly this kit.exe), so Wisp's can be switched on
      ; after the install.
      ; HKCU here is the hive of the account that approved UAC. If that was a
      ; different admin account, the signed-in user's Kit entry is not seen
      ; here; Wisp moves it over itself on first run (win/autostart.rs).
      ReadRegStr $R6 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Kit"
      ${If} $R6 == '"$R4\kit.exe"'
      ${OrIf} $R6 == "$R4\kit.exe"
        StrCpy $WispKitAutostart "1"
      ${EndIf}
      ; Stop only a kit.exe running from this exact path (not any kit.exe).
      ; WMI gives the path of 64-bit processes to this 32-bit installer too.
      nsExec::Exec `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "Get-CimInstance Win32_Process -Filter 'Name=''kit.exe''' | Where-Object { $$_.ExecutablePath -eq '$R4\kit.exe' } | ForEach-Object { Stop-Process -Id $$_.ProcessId -Force }"`
      Pop $R5
      Sleep 800
      ; _?= runs the uninstaller in place, so ExecWait really waits for it.
      ExecWait '"$R4\uninstall.exe" /S _?=$R4' $R5
      Delete "$R4\uninstall.exe"
      RMDir "$R4"
    ${EndIf}
  ${EndIf}
!macroend

; Wisp Setup (setup/) runs this installer silently and follows it through a
; status file it names with /WISPSTATUS="<path>": one line per milestone
; ("copy" before the files go in, "done" after the shortcuts). It passes
; /WISPNODESKTOP when the desktop shortcut is off (Tauri's /NS would also drop
; the Start menu entry). Run by hand, neither switch is there and nothing changes.
Var WispStatus

!macro WISP_STATUS LINE
  ${If} $WispStatus != ""
    ClearErrors
    FileOpen $R0 $WispStatus a
    ${IfNot} ${Errors}
      FileSeek $R0 0 END
      FileWrite $R0 "${LINE}$\r$\n"
      FileClose $R0
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ClearErrors
  ${GetOptions} $CMDLINE "/WISPSTATUS=" $WispStatus
  ${If} ${Errors}
    StrCpy $WispStatus ""
  ${EndIf}
  !insertmacro WISP_REMOVE_KIT 64
  !insertmacro WISP_REMOVE_KIT 32
  ; Back to the view the rest of the installer was using.
  SetRegView 64
  !insertmacro WISP_STATUS "copy"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $WispKitAutostart == "1"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Wisp" '"$INSTDIR\wisp.exe"'
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Kit"
  ${EndIf}
  ClearErrors
  ${GetOptions} $CMDLINE "/WISPNODESKTOP" $R0
  ${IfNot} ${Errors}
    ; Per machine, so this is the shared desktop the shortcut went to.
    Delete "$DESKTOP\${PRODUCTNAME}.lnk"
  ${EndIf}
  ; Outside Program Files the folder inherits its parent's permissions, which
  ; on a drive root or user folder let standard users change files that later
  ; run elevated (uninstall.exe). Lock it down like Program Files: admins and
  ; SYSTEM full control, users read and run only.
  StrLen $R1 "$PROGRAMFILES64\"
  StrCpy $R2 "$INSTDIR\" $R1
  ${If} $R2 != "$PROGRAMFILES64\"
    nsExec::Exec '"$SYSDIR\icacls.exe" "$INSTDIR" /inheritance:r /grant:r *S-1-5-32-544:(OI)(CI)F *S-1-5-18:(OI)(CI)F *S-1-5-32-545:(OI)(CI)RX /T /C /Q'
    Pop $R0
  ${EndIf}
  !insertmacro WISP_STATUS "done"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend
