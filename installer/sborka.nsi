; NSIS 3 installer script for sborka-cli
; Build with: makensis /DVERSION=0.2.0 installer\sborka.nsi

Unicode True
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.0.0"
!endif

!define APP_NAME "sborka-cli"
!define APP_PUBLISHER "Miha876"
!define APP_URL "https://github.com/Miha876/sborka-cli"
!define UNINSTALL_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\sborka-cli"

Name "${APP_NAME} ${VERSION}"
OutFile "..\sborka-cli_${VERSION}_x64-setup.exe"
InstallDir "$LOCALAPPDATA\sborka\bin"
InstallDirRegKey HKCU "${UNINSTALL_REG_KEY}" "InstallLocation"
RequestExecutionLevel user
ShowInstDetails show
ShowUninstDetails show

!include "MUI2.nsh"
!include "WinMessages.nsh"
!include "FileFunc.nsh"

!define MUI_ABORTWARNING
!define MUI_ICON "sborka.ico"
!define MUI_UNICON "sborka.ico"
!define MUI_FINISHPAGE_NOAUTOCLOSE
!define MUI_UNFINISHPAGE_NOAUTOCLOSE

; Installer pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

; Uninstaller pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Languages (must be included after page macros)
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"

Section "Install"
  SetOutPath "$INSTDIR"

  File "..\target\release\sborka.exe"
  File "..\LICENSE"
  File "..\README.md"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Safely add $INSTDIR to HKCU\Environment\Path without truncation or duplicates
  System::Call 'kernel32::SetEnvironmentVariable(t "SBORKA_INSTDIR", t "$INSTDIR")'
  nsExec::ExecToLog `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$dir = $$env:SBORKA_INSTDIR.TrimEnd('\'); $$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $$true); if ($$null -eq $$key) { $$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment') }; $$raw = [string]$$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); $$parts = @($$raw -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($$_) }); $$exists = $$false; foreach ($$p in $$parts) { if ($$p.Trim().TrimEnd('\').Equals($$dir, [System.StringComparison]::OrdinalIgnoreCase)) { $$exists = $$true; break } }; if (-not $$exists) { $$newVal = if ($$parts.Count -gt 0) { ($$parts + $$dir) -join ';' } else { $$dir }; $$key.SetValue('Path', $$newVal, [Microsoft.Win32.RegistryValueKind]::ExpandString) }; $$key.Close()"`
  Pop $0
  SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=5000

  ; Write Add/Remove Programs metadata under HKCU
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayIcon" "$INSTDIR\sborka.exe,0"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "QuietUninstallString" "$\"$INSTDIR\uninstall.exe$\" /S"
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  ; Safely remove $INSTDIR from HKCU\Environment\Path
  System::Call 'kernel32::SetEnvironmentVariable(t "SBORKA_INSTDIR", t "$INSTDIR")'
  nsExec::ExecToLog `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$dir = $$env:SBORKA_INSTDIR.TrimEnd('\'); $$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $$true); if ($$null -ne $$key) { $$raw = [string]$$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); if (-not [string]::IsNullOrWhiteSpace($$raw)) { $$parts = @($$raw -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($$_) -and -not $$_.Trim().TrimEnd('\').Equals($$dir, [System.StringComparison]::OrdinalIgnoreCase) }); $$key.SetValue('Path', ($$parts -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString) }; $$key.Close() }"`
  Pop $0
  SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=5000

  Delete "$INSTDIR\sborka.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\uninstall.exe"

  RMDir "$INSTDIR"
  RMDir "$LOCALAPPDATA\sborka"

  DeleteRegKey HKCU "${UNINSTALL_REG_KEY}"
SectionEnd
