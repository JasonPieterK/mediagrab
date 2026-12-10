; MediaGrab installer. Per-user. No admin rights.
; Run from the repo root: makensis installer/mediagrab.nsi
; Code signing: see scripts\build-installer.ps1 and docs\legal\code-signing.md
Unicode true
!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "LogicLib.nsh"

!define APPNAME   "MediaGrab"
!define PUBLISHER "Jason Pieter Kusumajaya"
!define APPGUID   "{62397F65-C888-4E29-A317-C1ABAEE9D5A7}"
!ifndef VERSION
  !define VERSION "0.0.0" ; build scripts pass /DVERSION from Cargo.toml
!endif
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPGUID}"

; Paths are relative to this script (installer/).
!define EXE_SRC   "..\target\release\mediagrab.exe"
!define EXE_SRC2  "..\target\x86_64-pc-windows-gnu\release\mediagrab.exe"
!define BIN_DIR   "..\dist\bin"

Name "${APPNAME}"
OutFile "..\dist\MediaGrab-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\${APPNAME}"
InstallDirRegKey HKCU "Software\${APPNAME}" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "${APPNAME} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} Setup"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 Jason Pieter Kusumajaya, MIT License"

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEFINISHPAGE_BITMAP "wizard.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "wizard.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "header.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "header.bmp"

!insertmacro MUI_PAGE_LICENSE "licenses\combined.txt"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\mediagrab.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Run ${APPNAME}"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
UninstPage custom un.DataPage un.DataPageLeave
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Build-time checks with clear messages.
!if /FileExists "${EXE_SRC}"
  !define EXE_USE "${EXE_SRC}"
!else if /FileExists "${EXE_SRC2}"
  !define EXE_USE "${EXE_SRC2}"
!else
  !error "mediagrab.exe not found. Run: cargo build --release -p mediagrab (or scripts/build-installer.sh)."
!endif
!if /FileExists "${BIN_DIR}\yt-dlp.exe"
!else
  !error "dist\bin\yt-dlp.exe is missing. Run scripts/build-installer.sh (or .ps1) first."
!endif
!if /FileExists "${BIN_DIR}\ffmpeg.exe"
!else
  !error "dist\bin\ffmpeg.exe is missing. Run scripts/build-installer.sh (or .ps1) first."
!endif

Section "Install"
  ; Close a running copy so the self-update (/S) can replace the exe.
  nsExec::Exec 'taskkill /IM mediagrab.exe /F'
  Pop $0
  Sleep 500
  SetOutPath "$INSTDIR"
  ; find_exe() looks for yt-dlp.exe next to mediagrab.exe. yt-dlp finds ffmpeg.exe in its own folder.
  ; So all three files go in the same folder.
  File "${EXE_USE}"
  File "${BIN_DIR}\yt-dlp.exe"
  File "${BIN_DIR}\ffmpeg.exe"
  File "..\assets\icon.ico"
  SetOutPath "$INSTDIR\licenses"
  File "licenses\MIT.txt"
  File "licenses\THIRD_PARTY_NOTICES.txt"
  File "licenses\ffmpeg-LGPL-3.0.txt"
  File "licenses\ffmpeg-GPL-3.0.txt"
  File "licenses\yt-dlp-Unlicense.txt"
  SetOutPath "$INSTDIR"

  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortcut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\mediagrab.exe" "" "$INSTDIR\icon.ico"
  CreateShortcut "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\mediagrab.exe" "" "$INSTDIR\icon.ico"

  WriteRegStr HKCU "Software\${APPNAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ; Silent runs come from the in-app updater: start the new version again.
  ${If} ${Silent}
    Exec '"$INSTDIR\mediagrab.exe"'
  ${EndIf}
SectionEnd

; Custom uninstall page: option to delete user data.
Var DelData
Var DelDataBox

Function un.DataPage
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 24u "Your settings and history are in %APPDATA%\yt_grab. They stay by default."
  Pop $0
  ${NSD_CreateCheckbox} 0 30u 100% 12u "Also delete my settings and history"
  Pop $DelDataBox
  nsDialogs::Show
FunctionEnd
Function un.DataPageLeave
  ${NSD_GetState} $DelDataBox $DelData
FunctionEnd

Section "Uninstall"
  Delete "$INSTDIR\mediagrab.exe"
  Delete "$INSTDIR\yt-dlp.exe"
  Delete "$INSTDIR\ffmpeg.exe"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\licenses\MIT.txt"
  Delete "$INSTDIR\licenses\THIRD_PARTY_NOTICES.txt"
  Delete "$INSTDIR\licenses\ffmpeg-LGPL-3.0.txt"
  Delete "$INSTDIR\licenses\ffmpeg-GPL-3.0.txt"
  Delete "$INSTDIR\licenses\yt-dlp-Unlicense.txt"
  RMDir "$INSTDIR\licenses"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
  Delete "$DESKTOP\${APPNAME}.lnk"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "Software\${APPNAME}"
  ${If} $DelData == ${BST_CHECKED}
    RMDir /r "$APPDATA\yt_grab"
  ${EndIf}
SectionEnd
