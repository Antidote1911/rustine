; Installateur Windows : makensis -DVERSION=1.2.3 -DSOURCE=dossier -DOUTPUT=fichier.exe windows.nsi
; Pour l'utilisateur courant : aucun droit d'administrateur n'est demandé.
; Silencieux : /S. Sans icône sur le bureau : /NODESKTOP. Sans entrée dans le menu : /NOMENU.
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include FileFunc.nsh
!include Sections.nsh
!include WinVer.nsh
!include x64.nsh

!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustine"
Name "Rustine ${VERSION}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Rustine"
InstallDirRegKey HKCU "Software\Rustine" "Folder"
RequestExecutionLevel user
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Rustine"
VIAddVersionKey FileDescription "Rustine ${VERSION} setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "GNU GPL v3"

!define MUI_ICON "../crates/rustine/resources/rustine.ico"
!define MUI_UNICON "../crates/rustine/resources/rustine.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\rustine.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English" ; la première sert aux autres langues
!insertmacro MUI_LANGUAGE "French"

LangString MENU ${LANG_ENGLISH} "Start menu entry"
LangString MENU ${LANG_FRENCH} "Entrée dans le menu Démarrer"
LangString DESKTOP ${LANG_ENGLISH} "Desktop icon"
LangString DESKTOP ${LANG_FRENCH} "Icône sur le bureau"
LangString ABOUT_PROGRAM ${LANG_ENGLISH} "The studio, its manual and its licenses."
LangString ABOUT_PROGRAM ${LANG_FRENCH} "Le studio, sa notice et ses licences."
LangString ABOUT_MENU ${LANG_ENGLISH} "Adds Rustine to the Start menu."
LangString ABOUT_MENU ${LANG_FRENCH} "Ajoute Rustine au menu Démarrer."
LangString ABOUT_DESKTOP ${LANG_ENGLISH} "Adds a shortcut to the desktop."
LangString ABOUT_DESKTOP ${LANG_FRENCH} "Ajoute un raccourci sur le bureau."
LangString TOO_OLD ${LANG_ENGLISH} "Rustine needs 64-bit Windows 10 or later."
LangString TOO_OLD ${LANG_FRENCH} "Rustine demande Windows 10 ou plus récent, en 64 bits."
LangString RUNNING ${LANG_ENGLISH} "Rustine is running. Close it, then try again."
LangString RUNNING ${LANG_FRENCH} "Rustine est ouvert. Fermez-le, puis réessayez."

; Un programme ouvert ne peut pas être remplacé.
!macro CLOSED
  retry:
  ClearErrors
  ${If} ${FileExists} "$INSTDIR\rustine.exe"
    FileOpen $0 "$INSTDIR\rustine.exe" a
    ${If} ${Errors}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(RUNNING)" /SD IDCANCEL IDRETRY retry
      SetErrorLevel 2
      Quit
    ${EndIf}
    FileClose $0
  ${EndIf}
!macroend

Section "Rustine" PROGRAM
  SectionIn RO
  !insertmacro CLOSED
  SetOutPath "$INSTDIR"
  File /r "${SOURCE}/*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Rustine" "Folder" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Rustine"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\rustine.exe"
  WriteRegStr HKCU "${KEY}" "Publisher" "Antidote1911"
  WriteRegStr HKCU "${KEY}" "URLInfoAbout" "https://github.com/Antidote1911/rustine"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $0
  ; Réinstaller en décochant une case enlève le raccourci.
  Delete "$SMPROGRAMS\Rustine.lnk"
  Delete "$DESKTOP\Rustine.lnk"
SectionEnd

Section "$(MENU)" MENU_ENTRY
  CreateShortcut "$SMPROGRAMS\Rustine.lnk" "$INSTDIR\rustine.exe"
SectionEnd

Section "$(DESKTOP)" DESKTOP_ICON
  CreateShortcut "$DESKTOP\Rustine.lnk" "$INSTDIR\rustine.exe"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${PROGRAM} "$(ABOUT_PROGRAM)"
  !insertmacro MUI_DESCRIPTION_TEXT ${MENU_ENTRY} "$(ABOUT_MENU)"
  !insertmacro MUI_DESCRIPTION_TEXT ${DESKTOP_ICON} "$(ABOUT_DESKTOP)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
  ${IfNot} ${AtLeastWin10}
  ${OrIfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "$(TOO_OLD)" /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/NODESKTOP" $1
  ${IfNot} ${Errors}
    !insertmacro UnselectSection ${DESKTOP_ICON}
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/NOMENU" $1
  ${IfNot} ${Errors}
    !insertmacro UnselectSection ${MENU_ENTRY}
  ${EndIf}
FunctionEnd

; Les réglages et les skins de l'utilisateur restent, dans AppData.
Section "Uninstall"
  !insertmacro CLOSED
  Delete "$SMPROGRAMS\Rustine.lnk"
  Delete "$DESKTOP\Rustine.lnk"
  Delete "$INSTDIR\rustine.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\README.fr.md"
  Delete "$INSTDIR\TECHNICAL.md"
  Delete "$INSTDIR\TECHNICAL.fr.md"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD-PARTY.md"
  Delete "$INSTDIR\docs\manual.html"
  RMDir "$INSTDIR\docs"
  Delete "$INSTDIR\licenses\*.txt"
  RMDir "$INSTDIR\licenses"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR" ; seulement s'il est vide
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "Software\Rustine"
SectionEnd
