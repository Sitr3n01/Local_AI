; Ganchos do instalador NSIS do Local AI (tauri.installer.conf.json: bundle.windows.nsis.installerHooks).
;
; Antes de apagar os arquivos, o desinstalador roda o próprio app com --desinstalar: ele desliga a
; abertura com o Windows (tira o valor "Local AI" da chave Run do usuário) e devolve a bandeja antiga
; do servidor, se foi o app que a desligou. É o mesmo código da opção "Abrir o Local AI com o
; Windows" desligada (src/system.rs), sem abrir janela. Os dados do usuário (conversas, memória,
; motores) ficam em %APPDATA% e %LOCALAPPDATA%\app.local-ai.desktop e não são apagados.

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --desinstalar'
  Pop $0
!macroend
