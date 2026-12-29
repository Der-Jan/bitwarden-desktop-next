Unicode true
RequestExecutionLevel user
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "Sections.nsh"
!define APP "Bitwarden Desktop Next"
!define MAIN "bitwarden-desktop-next.exe"
!define PROXY "bitwarden-browser-proxy.exe"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\BitwardenDesktopNext"
Name "${APP} ${VERSION}"
OutFile "${STAGE}\setup.exe"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
Icon "..\..\assets\icon.ico"
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Bitwarden Desktop Next contributors"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_LINK "Get the Bitwarden browser extension"
!define MUI_FINISHPAGE_LINK_LOCATION "https://get.bitwarden.com/"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ShowFinishPage
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!macro Registration OP
  InitPluginsDir
  File /oname=$PLUGINSDIR\browser-setup.exe "${STAGE}\bitwarden-browser-setup.exe"
  ClearErrors
  ExecWait '"$PLUGINSDIR\browser-setup.exe" --${OP}' $0
  IfErrors failed
  StrCmp $0 0 done
  failed:
    MessageBox MB_ICONSTOP|MB_OK "Browser setup failed. Close all browsers and Bitwarden, then retry. Check your Windows policy if the problem persists." /SD IDOK
    SetErrorLevel 1
    Abort
  done:
!macroend

Section "Bitwarden Desktop Next" SecApp
  SectionIn RO
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${STAGE}\${MAIN}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${MAIN}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\${MAIN}"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Browser integration (Chromium-based browsers and Firefox)" SecBrowser
  SetOutPath "$INSTDIR"
  File "${STAGE}\${PROXY}"
  WriteRegDWORD HKCU "${UNINSTALL}" "BrowserIntegration" 1
  !insertmacro Registration install
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "Install for the current Windows user. Close Bitwarden before updating."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecBrowser} "Connect the Bitwarden extension for supported browsers. Replaces previous native host registrations until uninstall. Close your browsers before updating."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function ShowFinishPage
  ${If} ${SectionIsSelected} ${SecBrowser}
    ${NSD_SetText} $mui.FinishPage.Text "${APP} is installed.$\r$\n$\r$\nBrowser unlock requires the official Bitwarden extension in each browser you use. If you already have it, you're all set.$\r$\n$\r$\nThe link below opens in your default browser."
  ${Else}
    ShowWindow $mui.FinishPage.Link ${SW_HIDE}
  ${EndIf}
FunctionEnd

Function .onInit
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${APP}"
  ${IfNot} ${RunningX64}
    Abort
  ${EndIf}
  ; Existing installations must keep their relay in sync with the desktop.
  ReadRegDWORD $0 HKCU "${UNINSTALL}" "BrowserIntegration"
  ${If} $0 == 1
    !insertmacro SetSectionFlag ${SecBrowser} ${SF_RO}
  ${ElseIf} ${FileExists} "$INSTDIR\Uninstall.exe"
    ; Preserve an earlier choice to install without the relay.
    !insertmacro UnselectSection ${SecBrowser}
  ${EndIf}
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  ReadRegDWORD $0 HKCU "${UNINSTALL}" "BrowserIntegration"
  ${If} $0 == 1
    !insertmacro Registration restore
    Delete "$INSTDIR\${PROXY}"
    Delete "$INSTDIR\bitwarden-browser-proxy.json"
    Delete "$INSTDIR\windows-registrations.json"
    Delete "$INSTDIR\chromium.json"
    Delete "$INSTDIR\com.8bit.bitwarden.json"
  ${EndIf}
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$INSTDIR\${MAIN}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
