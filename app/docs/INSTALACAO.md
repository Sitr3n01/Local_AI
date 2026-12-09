# Instalar o app a partir do código

Para instalar e usar o Local AI, siga o [guia de instalação](../../docs/guide/INSTALL.pt-BR.md): ele cobre o servidor e o instalador do app. Esta página é para quem compila o app no repositório: instalar uma versão de desenvolvimento, voltar à anterior e gerar o instalador.

## Instalar e atualizar uma versão de desenvolvimento
Na pasta `app/` do repositório, num PowerShell:

```powershell
# 1. Prévia: mostra o que seria feito e não muda nada.
.\scripts\atualizar.ps1

# 2. Instala (compila em release, instala e guarda a versão anterior).
.\scripts\atualizar.ps1 -Apply

# Na primeira vez, traga também os motores do .tools do repositório e crie o atalho:
.\scripts\atualizar.ps1 -Apply -Ferramentas -Atalho
```

- O destino é `%LOCALAPPDATA%\Programs\Local AI` (mude com `-Destino`), separado do instalador, que usa `%LOCALAPPDATA%\Local AI`.
- **Se o app está aberto**, o script para e pede para sair pelo menu do ícone da bandeja (clique direito → Sair). Ele não encerra o processo.
- Para não disputar o PC com um modelo carregado, compile com `$env:CARGO_TARGET_DIR = 'target/instalador'; $env:CARGO_BUILD_JOBS = '3'`.
- `-Ferramentas` espelha o `.tools` do repositório para `%APPDATA%\app.local-ai.desktop\tools`, sem baixar nada. Sem ele, o app instala os motores pelo diagnóstico (Configurações → Modelos e agentes → Instalar), e no repositório o `.\scripts\instalar-ferramentas.ps1` faz o mesmo no `.tools`.
- Os dados (conversas, memória, configurações) ficam em `%APPDATA%\app.local-ai.desktop`, e os do WebView2 (as conversas do Llama Chat) em `%LOCALAPPDATA%\app.local-ai.desktop`. Eles não mudam com a atualização. Na primeira abertura depois da troca de nome (08/12/2026), o app renomeia as pastas antigas (`%APPDATA%\IA_SH_2` e `%LOCALAPPDATA%\app.ia-sh-2.desktop`); se o IA_SH_2 antigo estiver aberto, ele avisa e fecha.

### Voltar à versão anterior
```powershell
.\scripts\atualizar.ps1 -Voltar          # prévia
.\scripts\atualizar.ps1 -Voltar -Apply   # troca
```
A instalação atual vira a "anterior" (a pasta de destino com o sufixo `.anterior`, ao lado), então rodar de novo desfaz a volta. O script guarda só uma versão anterior. Os dados do app não voltam junto: se uma versão migrou o banco de conversas, a anterior pode não abri-lo.

## Abrir com o Windows e iniciar o servidor junto
Em Configurações → Preferências:

- **Abrir o Local AI com o Windows:** grava o app na chave `Run` do seu usuário, com `--bandeja`. Ele sobe no logon só com o ícone perto do relógio, sem abrir a janela. Também desabilita a entrada de inicialização do servidor (`cia-tray`), para não haver duas. Desligar a opção tira a entrada e devolve a do servidor; o desinstalador faz o mesmo (`local-ai.exe --desinstalar`).
- **Iniciar o servidor junto** (ligada por padrão): quando o app abre, ele sobe o servidor se estiver instalado e parado. Nenhum modelo carrega: o modelo carrega na primeira mensagem ou pela bandeja.

Atualizar o app troca o `local-ai.exe` no mesmo caminho, então a entrada do Windows continua valendo. Se você mudar o `-Destino`, ligue a opção de novo.

## Gerar o instalador NSIS
Precisa do `tauri-cli` 2.13.0 (`cargo install tauri-cli --version 2.13.0 --locked`, do crates.io). O NSIS 3 e o plugin `nsis_tauri_utils` vêm do GitHub `tauri-apps`, baixados pelo próprio `tauri-cli` na primeira vez, para `%LOCALAPPDATA%\tauri`.

```powershell
.\scripts\instalador.ps1 -Verificar     # confere os pré-requisitos
.\scripts\instalador.ps1 -BaixarNsis    # gera o instalador (sem o NSIS, deixa o tauri-cli baixar o dele)
```

O instalador sai em `<target>\release\bundle\nsis\`. Ele usa `apps/desktop/tauri.installer.conf.json` (modo `currentUser`, o `central-mcp` como `externalBin`, o `modelos.toml` já embutido no app, e os ganchos de `apps/desktop/installer/ganchos.nsh`). A config é separada de propósito: o `tauri-build` confere o `externalBin` em todo `cargo build`, e o arquivo só existe na hora de empacotar. O instalador não inclui os motores do agente nem o Node.js.

Uma versão publicada não sai daqui: a tag `app-v*` roda o [`app-release.yml`](../../.github/workflows/app-release.yml), que gera o mesmo instalador no CI, com o `SHA256SUMS` e o atestado de proveniência.
