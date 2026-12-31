; MediaGrab installer. Per-user. No admin rights.
; Run from the repo root: makensis installer/mediagrab.nsi
; Code signing: see scripts\build-installer.ps1 and docs\legal\code-signing.md
Unicode true
!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!insertmacro GetParameters
!insertmacro GetOptions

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
!ifdef UPDATE
  ; App only: in-app updates skip yt-dlp, ffmpeg and deno.
  ; Versions up to 0.8.11 look for MediaGrab-Update.exe. They find none, take the full installer and so get deno.
  OutFile "..\dist\MediaGrab-App-Update.exe"
!else
  OutFile "..\dist\MediaGrab-Setup.exe"
!endif
InstallDir "$LOCALAPPDATA\Programs\${APPNAME}"
InstallDirRegKey HKCU "Software\${APPNAME}" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "${APPNAME} ${VERSION}"
; VIProductVersion needs digits only: strip any -suffix (0.3.0-rc1 -> 0.3.0).
!searchparse /noerrors "${VERSION}" "" VER_NUM "-"
!ifndef VER_NUM
  !define VER_NUM "${VERSION}"
!endif
VIProductVersion "${VER_NUM}.0"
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
!ifndef UPDATE
!if /FileExists "${BIN_DIR}\yt-dlp.exe"
!else
  !error "dist\bin\yt-dlp.exe is missing. Run scripts/build-installer.sh (or .ps1) first."
!endif
!if /FileExists "${BIN_DIR}\ffmpeg.exe"
!else
  !error "dist\bin\ffmpeg.exe is missing. Run scripts/build-installer.sh (or .ps1) first."
!endif
!if /FileExists "${BIN_DIR}\deno.exe"
!else
  !error "dist\bin\deno.exe is missing. Run scripts/build-installer.sh (or .ps1) first."
!endif
!endif

Var Fresh

; Ask the app to close, then end it and its children. Same code for install and uninstall.
!macro StopAppFn UN
Function ${UN}StopApp
  ; Only processes whose file is inside $INSTDIR: a dev copy or another yt-dlp stays alive.
  ; The folder goes in an env var, so quotes, [ ] and wildcards in the path do no harm.
  ; No taskkill /T: the installer can be a child of the app and must not die with it.
  System::Call 'Kernel32::SetEnvironmentVariable(t "MG_DIR", t "$INSTDIR")'
  nsExec::Exec `powershell -NoProfile -Command "if (Get-Process mediagrab -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and $$_.Path.StartsWith($$env:MG_DIR + '\', 'OrdinalIgnoreCase') }) { exit 0 } else { exit 1 }"`
  Pop $0
  ${If} $0 == 0
    ${IfNot} ${Silent}
      MessageBox MB_YESNO|MB_ICONQUESTION "${APPNAME} is running. Close it and continue?" IDYES stop_ok
      Abort
      stop_ok:
    ${EndIf}
    ; Close the window first, so the app can save. Force only what is still alive after 3 s.
    nsExec::Exec `powershell -NoProfile -Command "$$p=@(Get-Process mediagrab -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and $$_.Path.StartsWith($$env:MG_DIR + '\', 'OrdinalIgnoreCase') }); $$p | ForEach-Object { [void]$$_.CloseMainWindow() }; $$p | Wait-Process -Timeout 3 -ErrorAction SilentlyContinue; $$p | Where-Object { -not $$_.HasExited } | Stop-Process -Force"`
    Pop $0
  ${EndIf}
  ; Children (also orphans) from this install folder only.
  nsExec::Exec `powershell -NoProfile -Command "Get-Process yt-dlp,ffmpeg,deno -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and $$_.Path.StartsWith($$env:MG_DIR + '\', 'OrdinalIgnoreCase') } | Stop-Process -Force"`
  Pop $0
  Sleep 500
FunctionEnd
!macroend
!insertmacro StopAppFn ""
!insertmacro StopAppFn "un."

Section "Install"
  ; Close a running copy and its yt-dlp/ffmpeg/deno children so files can be replaced.
  Call StopApp
  ; Desktop shortcut only on a fresh install, so updates keep a shortcut the user removed.
  StrCpy $Fresh 1
  IfFileExists "$INSTDIR\mediagrab.exe" 0 +2
    StrCpy $Fresh 0
  SetOutPath "$INSTDIR"
  ; find_exe() looks for yt-dlp.exe next to mediagrab.exe. yt-dlp finds ffmpeg.exe and deno.exe in its own folder.
  ; So all four files go in the same folder.
  ; A running exe cannot be overwritten but can be renamed. So an update works even while the old app is still closing.
  Delete /REBOOTOK "$INSTDIR\mediagrab.old"
  Rename "$INSTDIR\mediagrab.exe" "$INSTDIR\mediagrab.old"
  File "${EXE_USE}"
  Delete /REBOOTOK "$INSTDIR\mediagrab.old"
  !ifndef UPDATE
    File "${BIN_DIR}\yt-dlp.exe"
    File "${BIN_DIR}\ffmpeg.exe"
    File "${BIN_DIR}\deno.exe"
  !endif
  File "..\assets\icon.ico"
  SetOutPath "$INSTDIR\licenses"
  File "licenses\MIT.txt"
  File "licenses\THIRD_PARTY_NOTICES.txt"
  File "licenses\ffmpeg-LGPL-3.0.txt"
  File "licenses\ffmpeg-GPL-3.0.txt"
  File "licenses\yt-dlp-Unlicense.txt"
  File "licenses\deno-MIT.txt"
  SetOutPath "$INSTDIR"

  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortcut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\mediagrab.exe" "" "$INSTDIR\icon.ico"
  CreateShortcut "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk" "$INSTDIR\Uninstall.exe"
  ${If} $Fresh == 1
    CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\mediagrab.exe" "" "$INSTDIR\icon.ico"
  ${EndIf}

  WriteRegStr HKCU "Software\${APPNAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ; A silent install is an in-app update (older versions pass only /S): start the app again.
  ${If} ${Silent}
    Exec '"$INSTDIR\mediagrab.exe"'
  ${EndIf}
SectionEnd

; Custom uninstall page: option to delete user data.
Var DelData
Var DelDataBox

Function un.DataPage
  !insertmacro MUI_HEADER_TEXT "Your data" "Choose whether to keep your settings and history."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 24u "Your settings and history are in %APPDATA%\yt_grab. The box below removes them, so nothing stays on this PC."
  Pop $0
  ${NSD_CreateCheckbox} 0 30u 100% 12u "Also delete my settings and history (recommended)"
  Pop $DelDataBox
  ${NSD_Check} $DelDataBox
  nsDialogs::Show
FunctionEnd
Function un.DataPageLeave
  ${NSD_GetState} $DelDataBox $DelData
FunctionEnd

Section "Uninstall"
  Call un.StopApp
  Delete /REBOOTOK "$INSTDIR\mediagrab.exe"
  Delete /REBOOTOK "$INSTDIR\yt-dlp.exe"
  Delete /REBOOTOK "$INSTDIR\ffmpeg.exe"
  Delete /REBOOTOK "$INSTDIR\deno.exe"
  Delete /REBOOTOK "$INSTDIR\icon.ico"
  Delete /REBOOTOK "$INSTDIR\licenses\MIT.txt"
  Delete /REBOOTOK "$INSTDIR\licenses\THIRD_PARTY_NOTICES.txt"
  Delete /REBOOTOK "$INSTDIR\licenses\ffmpeg-LGPL-3.0.txt"
  Delete /REBOOTOK "$INSTDIR\licenses\ffmpeg-GPL-3.0.txt"
  Delete /REBOOTOK "$INSTDIR\licenses\yt-dlp-Unlicense.txt"
  Delete /REBOOTOK "$INSTDIR\licenses\deno-MIT.txt"
  RMDir /REBOOTOK "$INSTDIR\licenses"
  Delete /REBOOTOK "$INSTDIR\Uninstall.exe"
  ; Never RMDir /r: the user may have picked a folder that holds their own files. This removes it only when empty.
  RMDir /REBOOTOK "$INSTDIR"
  Delete /REBOOTOK "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  Delete /REBOOTOK "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk"
  RMDir /REBOOTOK "$SMPROGRAMS\${APPNAME}"
  Delete /REBOOTOK "$DESKTOP\${APPNAME}.lnk"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "Software\${APPNAME}"
  ${If} $DelData == ${BST_CHECKED}
    RMDir /r "$APPDATA\yt_grab"
  ${EndIf}
  ; Temp leftovers: downloaded updates. The app makes no other temp files.
  Delete "$TEMP\MediaGrab-Setup-*.exe"
  Delete "$TEMP\MediaGrab-Setup-*.part"
SectionEnd
