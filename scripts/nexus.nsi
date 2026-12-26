; Modern UI 2 NSIS installer for Inex Link (Pure Rust Win32 + Direct2D/DirectWrite)
Unicode true

!include "MUI2.nsh"

!define APPNAME "Inex Link"
!define APPVERSION "2.2.0"
!define COMPANY "Inexorion"
!define EXENAME "inex-link.exe"
!define INSTALLDIR "$LOCALAPPDATA\InexLink"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\InexLink"

!ifndef OUTFILE
  !define OUTFILE "C:\Users\inrwx\Downloads\InexLink-${APPVERSION}-Setup.exe"
!endif

Name "${APPNAME} ${APPVERSION}"
OutFile "${OUTFILE}"
InstallDir "${INSTALLDIR}"
InstallDirRegKey HKCU "${UNINSTKEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "${COMPANY} · ${APPNAME} ${APPVERSION}"

; Modern UI 2 appearance
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_WELCOME_TITLE "Welcome to ${APPNAME} Setup"
!define MUI_WELCOME_TEXT "This wizard will install ${APPNAME} ${APPVERSION} on your computer.$\r$\n$\r$\nClick Next to continue."
!define MUI_FINISHPAGE_TITLE "${APPNAME} Installed"
!define MUI_FINISHPAGE_TEXT "${APPNAME} ${APPVERSION} has been installed on your computer.$\r$\n$\r$\nClick Finish to close Setup."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXENAME}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APPNAME}"

; Installer pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

; Uninstaller pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "${APPNAME} (Required)" SecMain
  SectionIn RO

  nsExec::Exec 'taskkill /F /T /IM inex-link.exe'
  nsExec::Exec 'taskkill /F /T /IM nexus.exe'
  nsExec::Exec 'taskkill /F /T /IM adb.exe'
  Sleep 800
  Delete "$LOCALAPPDATA\InexLink\brightness_mode.txt"

  SetOutPath "$INSTDIR"
  File "..\src-tauri\target\release\inex-link.exe"
  File "..\vocab.json"
  File "..\aliases.json"

  SetOutPath "$INSTDIR\assets"
  File /r /x "screenshots" "..\assets\*.*"

  CreateDirectory "$SMPROGRAMS\Inex Link"
  CreateShortcut "$SMPROGRAMS\Inex Link\Inex Link.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${APPVERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "${COMPANY}"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${EXENAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
SectionEnd

Section "Desktop Shortcut" SecDesktop
  CreateShortcut "$DESKTOP\Inex Link.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /F /T /IM inex-link.exe'
  nsExec::Exec 'taskkill /F /T /IM adb.exe'
  Sleep 800

  Delete "$DESKTOP\Inex Link.lnk"
  Delete "$SMPROGRAMS\Inex Link\Inex Link.lnk"
  RMDir "$SMPROGRAMS\Inex Link"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Inex Link"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "Inex Link"

  RMDir /r "$INSTDIR\assets"
  Delete "$INSTDIR\inex-link.exe"
  Delete "$INSTDIR\vocab.json"
  Delete "$INSTDIR\aliases.json"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$LOCALAPPDATA\InexLink\brightness_mode.txt"
  RMDir /r "$INSTDIR"
SectionEnd
