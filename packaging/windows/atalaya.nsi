; Instalador de Atalaya para Windows 10 (NSIS). Se compila en un runner de Windows:
;   makensis /DVERSION=0.1.0 packaging\windows\atalaya.nsi   → dist\Atalaya-0.1.0-setup.exe
; Instala solo para el usuario actual (en %LOCALAPPDATA%): NO pide administrador.
Unicode true
!ifndef VERSION
  !define VERSION "0.1.0"
!endif

Name "Atalaya"
OutFile "..\..\dist\Atalaya-${VERSION}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Atalaya"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!define MUI_ICON "atalaya.ico"
!define MUI_UNICON "atalaya.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\atalaya.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir Atalaya"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"

Section "Atalaya"
  SetOutPath "$INSTDIR"
  File "..\..\target\release\atalaya.exe"
  File "atalaya.ico"
  WriteUninstaller "$INSTDIR\desinstalar.exe"

  CreateDirectory "$SMPROGRAMS\Atalaya"
  CreateShortcut "$SMPROGRAMS\Atalaya\Atalaya.lnk" "$INSTDIR\atalaya.exe" "" "$INSTDIR\atalaya.ico"

  ; Entrada en «Aplicaciones instaladas» (solo del usuario actual)
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Atalaya" "DisplayName" "Atalaya"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Atalaya" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Atalaya" "DisplayIcon" "$INSTDIR\atalaya.ico"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Atalaya" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Atalaya" "UninstallString" '"$INSTDIR\desinstalar.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Atalaya" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Atalaya" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\atalaya.exe"
  Delete "$INSTDIR\atalaya.ico"
  Delete "$INSTDIR\desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Atalaya\Atalaya.lnk"
  RMDir "$SMPROGRAMS\Atalaya"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Atalaya"
  ; Las preferencias (%APPDATA%\atalaya\config.toml) no se borran: son del usuario.
SectionEnd
