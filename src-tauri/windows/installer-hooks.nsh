; Reuse the same digest check as the editor. Do not block unattended upgrades
; on transient CDN errors. Startup retries before opening the editor.
; When a future release retires bundled binaries, DLLs or subdirectories from $INSTDIR,
; add explicit Delete / RMDir entries here so in-place upgrades never leave obsolete files behind.
!macro NSIS_HOOK_POSTINSTALL
  Push $0
  DetailPrint "Preparing PK-Foto color profiles and cleaning obsolete caches..."
  ClearErrors
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --prepare-packs' $0
  IfErrors pk_pack_retry
  StrCmp $0 0 pk_pack_done
  pk_pack_retry:
    DetailPrint "PK-Foto will retry the color profile download at startup."
    ClearErrors
  pk_pack_done:
  Pop $0
!macroend
