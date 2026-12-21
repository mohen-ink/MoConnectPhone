; Stop bundled runtime processes (adb.exe / scrcpy.exe) inside $INSTDIR\runtime\scrcpy
; before NSIS overwrites or removes files, so locked DLLs such as AdbWinApi.dll do not
; abort installation or uninstallation. Unrelated adb.exe instances outside $INSTDIR are untouched.

!macro StopMoConnectRuntime
  ${If} ${FileExists} "$INSTDIR\runtime\scrcpy\*.*"
    System::Call 'kernel32::SetEnvironmentVariable(t "MOCONNECT_RUNTIME_DIR", t "$INSTDIR\runtime\scrcpy") i .r0'

    ${If} ${RunningX64}
      ${DisableX64FSRedirection}
    ${EndIf}
    nsExec::Exec '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -Command "$$d=[System.IO.Path]::GetFullPath($$env:MOCONNECT_RUNTIME_DIR).TrimEnd([char]92)+[char]92; @(Get-Process -Name adb,scrcpy -ErrorAction SilentlyContinue | Where-Object { try { $$_.Path -and [System.IO.Path]::GetFullPath($$_.Path).StartsWith($$d,[System.StringComparison]::OrdinalIgnoreCase) } catch { $$false } }) | ForEach-Object { try { $$_.Kill() } catch {}; try { [void]$$_.WaitForExit(3000) } catch {} }"'
    Pop $0
    ${If} ${RunningX64}
      ${EnableX64FSRedirection}
    ${EndIf}

    !insertmacro RestartManager_StartSession $R0
    ${If} $R0 != ""
      ${If} ${FileExists} "$INSTDIR\runtime\scrcpy\adb.exe"
        !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\runtime\scrcpy\adb.exe"
      ${EndIf}
      ${If} ${FileExists} "$INSTDIR\runtime\scrcpy\AdbWinApi.dll"
        !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\runtime\scrcpy\AdbWinApi.dll"
      ${EndIf}
      ${If} ${FileExists} "$INSTDIR\runtime\scrcpy\AdbWinUsbApi.dll"
        !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\runtime\scrcpy\AdbWinUsbApi.dll"
      ${EndIf}
      ${If} ${FileExists} "$INSTDIR\runtime\scrcpy\scrcpy.exe"
        !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\runtime\scrcpy\scrcpy.exe"
      ${EndIf}
      ${If} ${FileExists} "$INSTDIR\runtime\scrcpy\SDL3.dll"
        !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\runtime\scrcpy\SDL3.dll"
      ${EndIf}
      System::Call 'RSTRTMGR::RmGetList(p R0, *i .r1, *i .r2, p 0, *i .r3) i .r0'
      ${If} $0 = ${ERROR_MORE_DATA}
        System::Call 'RSTRTMGR::RmShutdown(p R0, i ${RmForceShutdown}, p 0) i .r0'
      ${EndIf}
      !insertmacro RestartManager_EndSession $R0
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro StopMoConnectRuntime
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro StopMoConnectRuntime
!macroend
