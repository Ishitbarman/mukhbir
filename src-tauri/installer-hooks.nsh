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
    ClearErrors
    ExecWait '"$INSTDIR\mukhbir-helper.exe" remove-all' $0
    ${If} ${Errors}
    ${OrIf} $0 <> 0
      MessageBox MB_ICONEXCLAMATION "Mukhbir couldn't remove its firewall rules. To remove them yourself, open PowerShell as an admin and run:$\n$\nGet-NetFirewallRule -Group Mukhbir | Remove-NetFirewallRule" /SD IDOK
    ${EndIf}
  ${EndIf}
!macroend
