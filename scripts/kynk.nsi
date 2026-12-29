Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "nsDialogs.nsh"
Var Purge
Var PurgeBox
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kynk"
Name "Kynk ${VERSION}"
OutFile "..\dist\Kynk-${VERSION}-windows-x64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Kynk"
!ifndef NUMERIC_VERSION
  !define NUMERIC_VERSION "${VERSION}"
!endif
VIProductVersion "${NUMERIC_VERSION}.0"
VIAddVersionKey "ProductName" "Kynk"
VIAddVersionKey "FileDescription" "Kynk Setup"
VIAddVersionKey "CompanyName" "xuan_"
VIAddVersionKey "LegalCopyright" "© xuan_"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
!define MUI_ICON "..\apps\windows\icons\kynk.ico"
!define MUI_UNICON "..\apps\windows\icons\kynk.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "$(WelcomeTitle)"
!define MUI_WELCOMEPAGE_TEXT "$(WelcomeBody)"
!insertmacro MUI_PAGE_WELCOME
!define MUI_DIRECTORYPAGE_TEXT_TOP "$(DestinationHint)"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE VerifyDestination
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Kynk.exe"
!insertmacro MUI_PAGE_FINISH
UninstPage custom un.Options un.ReadOptions
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"
LangString WelcomeTitle ${LANG_ENGLISH} "Install Kynk ${VERSION}"
LangString WelcomeTitle ${LANG_SIMPCHINESE} "安装 Kynk ${VERSION}"
LangString WelcomeBody ${LANG_ENGLISH} "Share your keyboard, mouse and copied text between Windows and Android.$\r$\n$\r$\nSetup installs Kynk, ADB and Android Server for this user. No manual installation is needed on Android.$\r$\n$\r$\nExit RustInput before first use to avoid shortcut conflicts."
LangString WelcomeBody ${LANG_SIMPCHINESE} "在 Windows 和 Android 之间共享键盘、鼠标和复制的文字。$\r$\n$\r$\n安装程序将为当前用户安装 Kynk、ADB 和 Android Server。手机端无需手动安装 Server。$\r$\n$\r$\n首次使用前，请退出旧版 RustInput，以免快捷键冲突。"
LangString DestinationHint ${LANG_ENGLISH} "Choose a writable empty folder such as D:\Apps\Kynk or your existing Kynk installation folder."
LangString DestinationHint ${LANG_SIMPCHINESE} "点击「浏览」选择安装位置，例如 D:\Apps\Kynk。请选择当前用户可写的空文件夹，或原 Kynk 安装目录。"
LangString StillRunning ${LANG_ENGLISH} "Right-click Kynk in the system tray, select Exit and try again."
LangString StillRunning ${LANG_SIMPCHINESE} "请先右键单击通知区域中的 Kynk 图标，选择「退出软件」，然后重试。"
LangString BadFolder ${LANG_ENGLISH} "Choose an empty folder or your existing Kynk installation folder."
LangString BadFolder ${LANG_SIMPCHINESE} "请选择单独的空文件夹，例如 D:\Apps\Kynk，或选择原 Kynk 安装目录。"
LangString ReadOnlyFolder ${LANG_ENGLISH} "Choose a writable folder. If you started Setup from the development folder, copy it to Downloads first."
LangString ReadOnlyFolder ${LANG_SIMPCHINESE} "无法写入所选目录。请改选可写的文件夹。如果从开发目录运行，请先把安装包复制到「下载」再打开。"
LangString Need64 ${LANG_ENGLISH} "Kynk requires 64-bit Windows."
LangString Need64 ${LANG_SIMPCHINESE} "此安装包需要 64 位 Windows。"
LangString RemoveTitle ${LANG_ENGLISH} "Uninstall Kynk"
LangString RemoveTitle ${LANG_SIMPCHINESE} "卸载 Kynk"
LangString RemoveHint ${LANG_ENGLISH} "Continuing will close Kynk and stop the bundled ADB service."
LangString RemoveHint ${LANG_SIMPCHINESE} "确认后将自动退出 Kynk 并停止内置 ADB 服务。"
LangString RemoveBody ${LANG_ENGLISH} "Kynk will be removed from $INSTDIR. Device control and clipboard sharing will stop."
LangString RemoveBody ${LANG_SIMPCHINESE} "将从 $INSTDIR 卸载 Kynk。正在进行的设备控制和复制粘贴将停止。"
LangString RemoveData ${LANG_ENGLISH} "Also delete user settings and cache"
LangString RemoveData ${LANG_SIMPCHINESE} "同时删除用户配置和缓存"
LangString RemoveDetails ${LANG_ENGLISH} "This permanently deletes your shortcuts, remembered devices, appearance settings and WebView cache. Reinstalling will restore defaults. System ADB keys and Android data are preserved."
LangString RemoveDetails ${LANG_SIMPCHINESE} "勾选后将永久删除当前用户的快捷键、已记忆设备、外观设置和 WebView 缓存。下次安装使用默认设置。不会删除系统 ADB 密钥或手机数据。"
LangString AdbBusy ${LANG_ENGLISH} "Could not confirm that bundled ADB stopped. Close debugging tools and retry."
LangString AdbBusy ${LANG_SIMPCHINESE} "无法确认内置 ADB 已退出，请关闭相关调试工具后重试。"
LangString FileBusy ${LANG_ENGLISH} "Close programs using files in $INSTDIR and retry."
LangString FileBusy ${LANG_SIMPCHINESE} "无法删除 $INSTDIR，请关闭占用它的程序后重试。"
LangString ExitFailed ${LANG_ENGLISH} "Kynk did not exit. Check that it is responding and try again."
LangString ExitFailed ${LANG_SIMPCHINESE} "未能正常退出 Kynk，请检查程序是否响应后重试。"
LangString CacheBusy ${LANG_ENGLISH} "Settings or cache files are in use. Try again later."
LangString CacheBusy ${LANG_SIMPCHINESE} "用户配置或缓存仍在使用，未能完全清理。请稍后重试。"
LangString FilesLeft ${LANG_ENGLISH} "Other files were preserved in $INSTDIR."
LangString FilesLeft ${LANG_SIMPCHINESE} "安装目录仍有其他文件，已保留。请检查 $INSTDIR。"

!macro DetectDisplayLanguage
  System::Call 'kernel32::GetUserDefaultUILanguage() i .r0'
  IntOp $0 $0 & 0x3ff
  StrCpy $LANGUAGE ${LANG_ENGLISH}
  ${If} $0 == 4
    StrCpy $LANGUAGE ${LANG_SIMPCHINESE}
  ${EndIf}
!macroend

!macro CheckRunning
  FindWindow $0 "Kynk.Tray"
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(StillRunning)" /SD IDOK
    Abort
  ${EndIf}
!macroend
Function VerifyDestination
  ${GetRoot} "$INSTDIR" $0
  StrCmp "$INSTDIR" "$0" unsafeDir
  StrCmp "$INSTDIR" "$0\" unsafeDir
  IfFileExists "$INSTDIR\Kynk.exe" existing
  IfFileExists "$INSTDIR\*.*" inspect checkWrite
  existing:
    IfFileExists "$INSTDIR\Uninstall.exe" checkWrite unsafeDir
  inspect:
    FindFirst $1 $2 "$INSTDIR\*.*"
    loop:
      StrCmp $2 "" empty
      StrCmp $2 "." next
      StrCmp $2 ".." next
      FindClose $1
      Goto unsafeDir
    next:
      FindNext $1 $2
      IfErrors empty loop
    empty:
      FindClose $1
  checkWrite:
    ClearErrors
    CreateDirectory "$INSTDIR"
    IfErrors denied
    GetTempFileName $1 "$INSTDIR"
    IfErrors denied
    Delete "$1"
    Return
  unsafeDir:
    MessageBox MB_ICONEXCLAMATION|MB_OK "$(BadFolder)"
    Abort
  denied:
    MessageBox MB_ICONEXCLAMATION|MB_OK "$(ReadOnlyFolder)"
    Abort
FunctionEnd
Function .onInit
  !insertmacro DetectDisplayLanguage
  ${IfNot} ${RunningX64}
    MessageBox MB_OK "$(Need64)" /SD IDOK
    Abort
  ${EndIf}
  ; When launched from About, allow the existing client to finish its
  ; normal shutdown. Never terminate the process or skip the tray check.
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATEPID=" $1
  ${IfNot} ${Errors}
    System::Call 'kernel32::OpenProcess(i 0x100000, i 0, i r1) p.r2'
    ${If} $2 != 0
      System::Call 'kernel32::WaitForSingleObject(p r2, i 12000)'
      System::Call 'kernel32::CloseHandle(p r2)'
    ${EndIf}
  ${EndIf}
  ClearErrors
  !insertmacro CheckRunning
  ReadRegStr $0 HKCU "${UNKEY}" "InstallLocation"
  ${If} $0 != ""
  ${AndIf} ${FileExists} "$0\Kynk.exe"
    StrCpy $INSTDIR "$0"
  ${EndIf}
FunctionEnd
Function un.onInit
  !insertmacro DetectDisplayLanguage
  StrCpy $Purge 0
FunctionEnd
Function un.Options
  !insertmacro MUI_HEADER_TEXT "$(RemoveTitle)" "$(RemoveHint)"
  nsDialogs::Create 1018
  Pop $0
  StrCmp $0 error 0 +2
    Abort
  ${NSD_CreateLabel} 0 0 100% 28u "$(RemoveBody)"
  Pop $0
  ${NSD_CreateCheckbox} 0 40u 100% 16u "$(RemoveData)"
  Pop $PurgeBox
  ${NSD_SetState} $PurgeBox $Purge
  ${NSD_CreateLabel} 10u 60u 94% 55u "$(RemoveDetails)"
  Pop $0
  nsDialogs::Show
FunctionEnd
Function un.ReadOptions
  ${NSD_GetState} $PurgeBox $Purge
FunctionEnd

; Never kill adb.exe by name. The helper verifies the local server image path.
!macro ReleaseAdb
  ${If} ${FileExists} "$INSTDIR\platform-tools\adb.exe"
    InitPluginsDir
    File "/oname=$PLUGINSDIR\kynk-maintenance.exe" "..\target\release\kynk-maintenance.exe"
    retryStop:
    ClearErrors
    ExecWait '"$PLUGINSDIR\kynk-maintenance.exe" "$INSTDIR"' $0
    IfErrors stopFailed
    StrCmp $0 0 released
    stopFailed:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(AdbBusy)" /SD IDCANCEL IDRETRY retryStop
    Abort
    released:
  ${EndIf}
!macroend

!macro DeleteOwned NAME
  !define /redef DELETE_ID ${__LINE__}
  retry${DELETE_ID}:
  ClearErrors
  Delete "$INSTDIR\${NAME}"
  IfErrors 0 done${DELETE_ID}
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(FileBusy)" /SD IDCANCEL IDRETRY retry${DELETE_ID}
  Abort
  done${DELETE_ID}:
!macroend

Section "Kynk"
  SetShellVarContext current
  !insertmacro ReleaseAdb
  SetOutPath "$INSTDIR"
  File "/oname=Kynk.exe" "..\target\release\kynk-windows.exe"
  File "/oname=kynk-server.apk" "..\apps\android\server\build\outputs\apk\release\server-release-unsigned.apk"
  File "..\target\release\scrcpy-server-v4.0"
  File "..\target\release\scrcpy-LICENSE.txt"
  File "..\README.md"
  SetOutPath "$INSTDIR\platform-tools"
  File "${PLATFORM}\adb.exe"
  File "${PLATFORM}\AdbWinApi.dll"
  File "${PLATFORM}\AdbWinUsbApi.dll"
  File "${PLATFORM}\NOTICE.txt"
  File "${PLATFORM}\source.properties"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Kynk.lnk" "$INSTDIR\Kynk.exe"
  CreateShortcut "$DESKTOP\Kynk.lnk" "$INSTDIR\Kynk.exe"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "Kynk"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "xuan_"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\Kynk.exe"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  SetOutPath "$TEMP"
  InitPluginsDir
  File "/oname=$PLUGINSDIR\kynk-maintenance.exe" "..\target\release\kynk-maintenance.exe"
  retryExit:
  ClearErrors
  ExecWait '"$PLUGINSDIR\kynk-maintenance.exe" "$INSTDIR" close' $0
  IfErrors exitFailed
  StrCmp $0 0 exited
  exitFailed:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(ExitFailed)" /SD IDCANCEL IDRETRY retryExit
    Abort
  exited:
  !insertmacro ReleaseAdb
  ${If} $Purge == 1
    retryPurge:
    ClearErrors
    ExecWait '"$PLUGINSDIR\kynk-maintenance.exe" "$INSTDIR" purge' $0
    IfErrors purgeFailed
    StrCmp $0 0 purged
    purgeFailed:
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(CacheBusy)" /SD IDCANCEL IDRETRY retryPurge
      Abort
    purged:
  ${EndIf}
  !insertmacro DeleteOwned "platform-tools\adb.exe"
  !insertmacro DeleteOwned "platform-tools\AdbWinApi.dll"
  !insertmacro DeleteOwned "platform-tools\AdbWinUsbApi.dll"
  !insertmacro DeleteOwned "platform-tools\NOTICE.txt"
  !insertmacro DeleteOwned "platform-tools\source.properties"
  RMDir "$INSTDIR\platform-tools"
  !insertmacro DeleteOwned "Kynk.exe"
  !insertmacro DeleteOwned "kynk-server.apk"
  !insertmacro DeleteOwned "scrcpy-server-v4.0"
  !insertmacro DeleteOwned "scrcpy-LICENSE.txt"
  !insertmacro DeleteOwned "README.md"
  SetRegView 64
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Kynk"
  ${If} $0 == '"$INSTDIR\Kynk.exe" --autostart'
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Kynk"
  ${EndIf}
  SetRegView 32
  Delete "$SMPROGRAMS\Kynk.lnk"
  Delete "$DESKTOP\Kynk.lnk"
  !insertmacro DeleteOwned "Uninstall.exe"
  RMDir "$INSTDIR"
  IfFileExists "$INSTDIR\*.*" 0 +2
    MessageBox MB_OK|MB_ICONINFORMATION "$(FilesLeft)" /SD IDOK
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
