; Aero's installer: for the current user only, so it needs no administrator.
; Built by scripts\package.ps1, which passes VERSION, STAGE (the files) and OUT.
Unicode true
!include MUI2.nsh
!include FileFunc.nsh
!define APP "Aero"
!define CLIENT "Software\Clients\StartMenuInternet\Aero"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Aero"
!define PROGID "AeroHTML"

Name "${APP}"
OutFile "${OUT}"
!ifdef SIGN
  !uninstfinalize 'powershell -NoProfile -ExecutionPolicy Bypass -File "${SIGN}" "%1"' = 0
!endif
InstallDir "$LOCALAPPDATA\Programs\Aero"
InstallDirRegKey HKCU "${UNINST}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "Aero ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Aero"
VIAddVersionKey FileDescription "Aero Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "MIT"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\aero.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(OPEN)"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; The first one stands in for all others. NSIS takes the one Windows has, as Aero does.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Turkish"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "Russian"

LangString OPEN ${LANG_ENGLISH} "Open Aero"
LangString OPEN ${LANG_TURKISH} "Aero'yu aç"
LangString OPEN ${LANG_GERMAN} "Aero öffnen"
LangString OPEN ${LANG_FRENCH} "Ouvrir Aero"
LangString OPEN ${LANG_SPANISH} "Abrir Aero"
LangString OPEN ${LANG_RUSSIAN} "Открыть Aero"

LangString IS_OPEN ${LANG_ENGLISH} "Aero is open. Close it and try again."
LangString IS_OPEN ${LANG_TURKISH} "Aero açık. Aero'yu kapatıp yeniden dene."
LangString IS_OPEN ${LANG_GERMAN} "Aero ist geöffnet. Schließe es und versuche es erneut."
LangString IS_OPEN ${LANG_FRENCH} "Aero est ouvert. Fermez-le et réessayez."
LangString IS_OPEN ${LANG_SPANISH} "Aero está abierto. Ciérralo e inténtalo de nuevo."
LangString IS_OPEN ${LANG_RUSSIAN} "Aero открыт. Закройте его и попробуйте снова."

LangString WHAT ${LANG_ENGLISH} "Web browser"
LangString WHAT ${LANG_TURKISH} "Web tarayıcısı"
LangString WHAT ${LANG_GERMAN} "Webbrowser"
LangString WHAT ${LANG_FRENCH} "Navigateur web"
LangString WHAT ${LANG_SPANISH} "Navegador web"
LangString WHAT ${LANG_RUSSIAN} "Веб-браузер"

LangString ABOUT ${LANG_ENGLISH} "A web browser that uses little memory"
LangString ABOUT ${LANG_TURKISH} "Az bellek harcayan web tarayıcısı"
LangString ABOUT ${LANG_GERMAN} "Ein Webbrowser, der wenig Speicher braucht"
LangString ABOUT ${LANG_FRENCH} "Un navigateur web qui utilise peu de mémoire"
LangString ABOUT ${LANG_SPANISH} "Un navegador web que usa poca memoria"
LangString ABOUT ${LANG_RUSSIAN} "Веб-браузер, которому нужно мало памяти"

LangString DOCUMENT ${LANG_ENGLISH} "Aero HTML Document"
LangString DOCUMENT ${LANG_TURKISH} "Aero HTML Belgesi"
LangString DOCUMENT ${LANG_GERMAN} "Aero-HTML-Dokument"
LangString DOCUMENT ${LANG_FRENCH} "Document HTML Aero"
LangString DOCUMENT ${LANG_SPANISH} "Documento HTML de Aero"
LangString DOCUMENT ${LANG_RUSSIAN} "HTML-документ Aero"

LangString FORGET ${LANG_ENGLISH} "Delete bookmarks, history, cookies and settings as well?$\r$\nThis cannot be undone."
LangString FORGET ${LANG_TURKISH} "Yer imleri, geçmiş, çerezler ve ayarlar da silinsin mi?$\r$\nBu geri alınamaz."
LangString FORGET ${LANG_GERMAN} "Auch Lesezeichen, Verlauf, Cookies und Einstellungen löschen?$\r$\nDas lässt sich nicht rückgängig machen."
LangString FORGET ${LANG_FRENCH} "Supprimer aussi les favoris, l'historique, les cookies et les paramètres ?$\r$\nCette action est irréversible."
LangString FORGET ${LANG_SPANISH} "¿Eliminar también los marcadores, el historial, las cookies y los ajustes?$\r$\nNo se puede deshacer."
LangString FORGET ${LANG_RUSSIAN} "Удалить также закладки, историю, cookie и настройки?$\r$\nЭто нельзя отменить."

; Aero starts its own update with /S /UPDATE and then closes: wait for that, and
; open it again at the end.
Var Update
Function .onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  IfErrors done
  StrCpy $Update 1
  ; Up to 30 seconds.
  StrCpy $2 0
  again:
  ClearErrors
  FileOpen $0 "$INSTDIR\aero.dll" a
  IfErrors 0 free
  IntOp $2 $2 + 1
  IntCmp $2 120 late
  Sleep 250
  Goto again
  free:
  FileClose $0
  Goto done
  late:
  ; A private window, perhaps. The old version goes on.
  Exec '"$INSTDIR\aero.exe" --restart-after 0'
  SetErrorLevel 1
  Quit
  done:
FunctionEnd

Function .onInstSuccess
  StrCmp $Update 1 0 +2
  Exec '"$INSTDIR\aero.exe" --restart-after 0'
FunctionEnd

; A running Aero keeps its files locked.
!macro WaitUntilClosed
  retry:
  IfFileExists "$INSTDIR\aero.dll" 0 free
  ClearErrors
  FileOpen $0 "$INSTDIR\aero.dll" a
  IfErrors 0 close
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(IS_OPEN)" /SD IDCANCEL IDRETRY retry
  SetErrorLevel 1
  Quit
  close:
  FileClose $0
  free:
!macroend

!macro RemoveFiles
  !include "${STAGE}.remove.nsh"
!macroend

Section
  !insertmacro WaitUntilClosed
  SetOutPath "$INSTDIR"
  File /r "${STAGE}\*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  ; The Start menu entry is what Windows search finds.
  CreateShortcut "$SMPROGRAMS\Aero.lnk" "$INSTDIR\aero.exe" "" "$INSTDIR\aero.exe" 0 SW_SHOWNORMAL "" "$(WHAT)"
  ; Not again on an update: the user may have removed it.
  StrCmp $Update 1 +2
  CreateShortcut "$DESKTOP\Aero.lnk" "$INSTDIR\aero.exe"

  ; What a page or a link opens with. See `Cli::from_env` for the switch.
  WriteRegStr HKCU "Software\Classes\${PROGID}" "" "$(DOCUMENT)"
  WriteRegStr HKCU "Software\Classes\${PROGID}\DefaultIcon" "" "$INSTDIR\aero.exe,0"
  WriteRegStr HKCU "Software\Classes\${PROGID}\Application" "ApplicationName" "Aero"
  WriteRegStr HKCU "Software\Classes\${PROGID}\Application" "ApplicationIcon" "$INSTDIR\aero.exe,0"
  WriteRegStr HKCU "Software\Classes\${PROGID}\shell\open\command" "" '"$INSTDIR\aero.exe" --single-argument %1'
  WriteRegStr HKCU "Software\Classes\.html\OpenWithProgids" "${PROGID}" ""
  WriteRegStr HKCU "Software\Classes\.htm\OpenWithProgids" "${PROGID}" ""

  ; Offers Aero under "Default apps"; the user chooses there.
  WriteRegStr HKCU "${CLIENT}" "" "Aero"
  WriteRegStr HKCU "${CLIENT}\DefaultIcon" "" "$INSTDIR\aero.exe,0"
  WriteRegStr HKCU "${CLIENT}\shell\open\command" "" '"$INSTDIR\aero.exe"'
  WriteRegStr HKCU "${CLIENT}\Capabilities" "ApplicationName" "Aero"
  WriteRegStr HKCU "${CLIENT}\Capabilities" "ApplicationDescription" "$(ABOUT)"
  WriteRegStr HKCU "${CLIENT}\Capabilities" "ApplicationIcon" "$INSTDIR\aero.exe,0"
  WriteRegStr HKCU "${CLIENT}\Capabilities\StartMenu" "StartMenuInternet" "Aero"
  WriteRegStr HKCU "${CLIENT}\Capabilities\URLAssociations" "http" "${PROGID}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\URLAssociations" "https" "${PROGID}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".html" "${PROGID}"
  WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".htm" "${PROGID}"
  WriteRegStr HKCU "Software\RegisteredApplications" "Aero" "${CLIENT}\Capabilities"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\aero.exe" "" "$INSTDIR\aero.exe"

  WriteRegStr HKCU "${UNINST}" "DisplayName" "Aero"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\aero.exe,0"
  WriteRegStr HKCU "${UNINST}" "Publisher" "Aero"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" "$0"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section Uninstall
  !insertmacro WaitUntilClosed
  ; Only what the installer put there: the folder may be one the user chose.
  !insertmacro RemoveFiles
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Aero.lnk"
  Delete "$DESKTOP\Aero.lnk"
  DeleteRegKey HKCU "Software\Classes\${PROGID}"
  DeleteRegValue HKCU "Software\Classes\.html\OpenWithProgids" "${PROGID}"
  DeleteRegValue HKCU "Software\Classes\.htm\OpenWithProgids" "${PROGID}"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Aero"
  DeleteRegKey HKCU "${CLIENT}"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\aero.exe"
  DeleteRegKey HKCU "${UNINST}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(FORGET)" /SD IDNO IDNO keep
  RMDir /r "$LOCALAPPDATA\Aero\Profile"
  RMDir "$LOCALAPPDATA\Aero"
  keep:
SectionEnd
