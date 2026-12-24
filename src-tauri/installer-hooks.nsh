; Removes Mukhbir's firewall rules when it's uninstalled, but not when it's updated.
;
; A newer installer can first run the old uninstaller, without telling it about the update. So the
; installer leaves a mark in its own environment, which every program it starts can see.

!define MUI_CUSTOMFUNCTION_GUIINIT MarkInstaller

Function MarkInstaller
  ; When you open the installer of the version you already have, it offers to uninstall. That is a
  ; real uninstall, so it gets no mark. Without questions (/P), it always installs again.
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/P" $1
  ${If} ${Errors}
    ClearErrors
    GetDLLVersion "$EXEPATH" $0 $1
    GetDLLVersion "$INSTDIR\mukhbir.exe" $2 $3
    ${IfNot} ${Errors}
    ${AndIf} "$0.$1" == "$2.$3"
      Return
    ${EndIf}
  ${EndIf}
  System::Call 'kernel32::SetEnvironmentVariable(t "MUKHBIR_INSTALLER", t "1")'
FunctionEnd

!define HOOKS_FOLDER "${__FILEDIR__}"

; A file that another program has open can't be replaced, but it can be renamed. Windows deletes it
; when that program is done with it.
!macro MoveAsideIfOpen file
  ${If} ${FileExists} "${file}"
    ClearErrors
    FileOpen $R1 "${file}" a
    ${If} ${Errors}
      GetTempFileName $R2 "$INSTDIR"
      Delete $R2
      Rename "${file}" $R2
      Delete /REBOOTOK $R2
    ${Else}
      FileClose $R1
    ${EndIf}
    ClearErrors
  ${EndIf}
!macroend

; This comes before Tauri's own check, in both the installer and the uninstaller.
!macro NSIS_HOOK_PREINSTALL
  !macroundef CheckIfAppIsRunning
  !include "${HOOKS_FOLDER}\installer-running.nsh"
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro MoveAsideIfOpen "$INSTDIR\${MAINBINARYNAME}.exe"
  !insertmacro MoveAsideIfOpen "$INSTDIR\mukhbir-helper.exe"
  !insertmacro MoveAsideIfOpen "$INSTDIR\uninstall.exe"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ReadEnvStr $0 "MUKHBIR_INSTALLER"
  ${If} $UpdateMode <> 1
  ${AndIf} $0 != "1"
    ; You can still cancel here, so it comes before anything is removed.
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    ; Whoever starts the uninstaller can choose $INSTDIR, and we are about to run a program from it
    ; as admin. So it has to be the folder that the installer wrote down, which only admins can
    ; change, and it has to be in Program Files, where only admins can replace the helper.
    StrCpy $1 "failed"
    ReadRegStr $0 HKLM "${UNINSTKEY}" "InstallLocation"
    ${If} $0 == '"$INSTDIR"'
      StrLen $0 "$PROGRAMFILES64\"
      StrCpy $0 $INSTDIR $0
      ${If} $0 == "$PROGRAMFILES64\"
        ClearErrors
        ExecWait '"$INSTDIR\mukhbir-helper.exe" remove-all' $1
        ${If} ${Errors}
          StrCpy $1 "failed"
        ${EndIf}
      ${EndIf}
    ${EndIf}
    ${If} $1 != "0"
      MessageBox MB_ICONEXCLAMATION "Mukhbir couldn't check for its firewall rules. To remove any that are left, open PowerShell as an admin and run:$\n$\nGet-NetFirewallRule -Group Mukhbir | Remove-NetFirewallRule" /SD IDOK
    ${EndIf}
  ${EndIf}
!macroend
