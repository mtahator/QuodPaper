; Installer text and steps added to the generated NSIS installer (tauri.conf.json:
; bundle.windows.nsis; docs/design/first-run-setup.md). This file is included before the pages,
; so the defines below set the text of the welcome and finish pages.
;
; The choices (AI model, page models, online sources, theme) are asked by the app on its first
; start, in its own theme, not here.

!define MUI_WELCOMEPAGE_TITLE "Welcome to QuodPaper"
!define MUI_WELCOMEPAGE_TEXT "The paper reader that shows its work.$\r$\n$\r$\nAsk your papers and every answer cites the page it came from. Explain any term in place, pin figures and tables from several papers, and discover the literature around a paper.$\r$\n$\r$\nThis takes about a minute. When QuodPaper first starts, it helps you choose your AI model and what to download.$\r$\n$\r$\nClick Next to continue."
!define MUI_FINISHPAGE_TITLE "QuodPaper is ready"
!define MUI_FINISHPAGE_TEXT "QuodPaper is installed.$\r$\n$\r$\nOn its first start, a short setup lets you pick a theme, connect or download an AI model, and choose the page models. You can change everything later in Settings."

!macro NSIS_HOOK_POSTINSTALL
  ; PDF files opened with the app show the Quod PDF icon, not the app's own.
  WriteRegStr HKCU "Software\Classes\ElectroPaper.PDF\DefaultIcon" "" "$INSTDIR\icons\pdf.ico"
  ; A flag the first alpha's installer could leave; the first-run setup asks instead.
  Delete "$INSTDIR\get-layout-model"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\get-layout-model"
!macroend
