; AwayZip Windows 安裝檔（NSIS 3）
;   makensis /DVERSION=1.0.0 /DSRC=<放 AwayZip.exe 的資料夾> /DOUT=<輸出檔> installer\windows\AwayZip.nsi
;
; 安裝給目前使用者（%LOCALAPPDATA%\Programs\AwayZip），不需要系統管理員權限。
; 右鍵選單寫在 HKCU，和安裝範圍一致；解除安裝時一併移除。

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!ifndef VERSION
  !error "需要 /DVERSION=x.y.z"
!endif
!ifndef SRC
  !error "需要 /DSRC=<資料夾>"
!endif
!ifndef OUT
  !define OUT "AwayZip-Setup-${VERSION}.exe"
!endif

!define APP "AwayZip"
!define PUBLISHER "Awaysu"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\AwayZip"

Name "${APP} ${VERSION}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "Software\${APP}" "InstallDir"
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=0 "ProductName" "${APP}"
VIAddVersionKey /LANG=0 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "FileDescription" "${APP} Setup"
VIAddVersionKey /LANG=0 "CompanyName" "${PUBLISHER}"
VIAddVersionKey /LANG=0 "LegalCopyright" "Copyright (c) 2026 Chih-Wei Su (Awaysu)"

!include "MUI2.nsh"
!include "FileFunc.nsh"

!define MUI_ICON "${__FILEDIR__}\..\..\assets\awayzip.ico"
!define MUI_UNICON "${__FILEDIR__}\..\..\assets\awayzip.ico"
!define MUI_ABORTWARNING
!define MUI_LANGDLL_ALLLANGUAGES
!define MUI_LANGDLL_REGISTRY_ROOT HKCU
!define MUI_LANGDLL_REGISTRY_KEY "Software\${APP}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "InstallerLanguage"
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\AwayZip.exe"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${__FILEDIR__}\..\..\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "TradChinese"
!insertmacro MUI_LANGUAGE "English"

LangString SecMain ${LANG_TRADCHINESE} "AwayZip（必要）"
LangString SecMain ${LANG_ENGLISH} "AwayZip (required)"
LangString SecMenu ${LANG_TRADCHINESE} "加入檔案總管右鍵選單"
LangString SecMenu ${LANG_ENGLISH} "Add to the Explorer context menu"
LangString SecDesktop ${LANG_TRADCHINESE} "桌面捷徑"
LangString SecDesktop ${LANG_ENGLISH} "Desktop shortcut"
LangString DescMain ${LANG_TRADCHINESE} "主程式與右鍵選單元件。"
LangString DescMain ${LANG_ENGLISH} "The program and its context menu component."
LangString DescMenu ${LANG_TRADCHINESE} "在檔案和資料夾的右鍵選單加入「用AwayZip壓縮」等項目（之後也可以在程式的「設定」裡變更）。"
LangString DescMenu ${LANG_ENGLISH} "Adds 'Compress with AwayZip' and related items to the right-click menu (can be changed later in Settings)."
LangString DescDesktop ${LANG_TRADCHINESE} "在桌面建立 AwayZip 捷徑。"
LangString DescDesktop ${LANG_ENGLISH} "Creates an AwayZip shortcut on the desktop."

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

Function un.onInit
  !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

Section "!$(SecMain)" SEC_MAIN
  SectionIn RO
  SetOutPath "$INSTDIR"

  ; 舊的右鍵選單 DLL 可能被檔案總管載入中而無法覆寫：先改名，再排程刪除
  IfFileExists "$INSTDIR\AwayZipShell.dll" 0 +4
    Delete "$INSTDIR\AwayZipShell.dll.old"
    Rename "$INSTDIR\AwayZipShell.dll" "$INSTDIR\AwayZipShell.dll.old"
    Delete /REBOOTOK "$INSTDIR\AwayZipShell.dll.old"

  File "${SRC}\AwayZip.exe"
  File "${SRC}\AwayZipShell.dll"
  File "${SRC}\THIRD-PARTY-NOTICES.txt"
  File /oname=LICENSE.txt "${__FILEDIR__}\..\..\LICENSE"

  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\${APP}" "InstallDir" "$INSTDIR"

  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\AwayZip.exe"

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\AwayZip.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "https://www.awaysu.cc/software/awayzip"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "$(SecMenu)" SEC_MENU
  ExecWait '"$INSTDIR\AwayZip.exe" --register'
SectionEnd

Section /o "$(SecDesktop)" SEC_DESKTOP
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\AwayZip.exe"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_MAIN} $(DescMain)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_MENU} $(DescMenu)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_DESKTOP} $(DescDesktop)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  ExecWait '"$INSTDIR\AwayZip.exe" --unregister'
  ExecWait '"$INSTDIR\AwayZip.exe" --unregister-types'
  Delete "$INSTDIR\AwayZip.exe"
  Delete /REBOOTOK "$INSTDIR\AwayZipShell.dll"
  Delete /REBOOTOK "$INSTDIR\AwayZipShell.dll.old"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir /REBOOTOK "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\${APP}"
SectionEnd
