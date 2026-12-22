; Removes Mukhbir's firewall rules when it's uninstalled, but not when it's updated.
;
; A newer installer can first run the old uninstaller, without telling it about the update. So the
; installer leaves a mark in its own environment, which every program it starts can see.

!define MUI_CUSTOMFUNCTION_GUIINIT MarkInstaller

Function MarkInstaller
  System::Call 'kernel32::SetEnvironmentVariable(t "MUKHBIR_INSTALLER", t "1")'
FunctionEnd

!macro NSIS_HOOK_PREUNINSTALL
  ReadEnvStr $0 "MUKHBIR_INSTALLER"
  ${If} $UpdateMode <> 1
  ${AndIf} $0 != "1"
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
