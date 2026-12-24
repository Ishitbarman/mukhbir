; Replaces Tauri's check. Tauri asks Windows who has mukhbir.exe open, takes the answer for
; Mukhbir, and tries to close it. Virus scanners keep new programs open for a while, so it would
; try to close the scanner, fail, and refuse to update or uninstall. This only looks for Mukhbir.
!macro CheckIfAppIsRunning executablePath productName
  !define UniqueID ${__LINE__}
  nsis_tauri_utils::FindProcess "${MAINBINARYNAME}.exe"
  Pop $R0
  ${If} $R0 = 0 ; Found.
    nsis_tauri_utils::StrReplace "$(appRunning)" "{{product_name}}" "${productName}"
    Pop $AppRunningMessage
    nsis_tauri_utils::StrReplace "$(appRunningOkKill)" "{{product_name}}" "${productName}"
    Pop $AppRunningPrompt
    nsis_tauri_utils::StrReplace "$(failedToKillApp)" "{{product_name}}" "${productName}"
    Pop $FailedToKillAppMessage
    IfSilent kill_${UniqueID}
    ${IfThen} $PassiveMode != 1 ${|} MessageBox MB_OKCANCEL $AppRunningPrompt IDOK kill_${UniqueID} IDCANCEL cancel_${UniqueID} ${|}
    kill_${UniqueID}:
      nsis_tauri_utils::KillProcess "${MAINBINARYNAME}.exe"
      Pop $R0
      Sleep 1000
      nsis_tauri_utils::FindProcess "${MAINBINARYNAME}.exe"
      Pop $R0
      ${If} $R0 = 0
        Abort $FailedToKillAppMessage
      ${EndIf}
      Goto done_${UniqueID}
    cancel_${UniqueID}:
      Abort $AppRunningMessage
    done_${UniqueID}:
  ${EndIf}
  !undef UniqueID
!macroend
