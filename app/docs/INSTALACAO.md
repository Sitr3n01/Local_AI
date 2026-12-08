# Instalação e atualização do IA_SH_2

App desktop para Windows 11, instalado só para o seu usuário (sem administrador).

## Pré-requisitos
| O quê | Onde | Observação |
|---|---|---|
| Servidor IA Local | `C:\IA\local-ai-v2` | O app fala com ele em `127.0.0.1:18090`. Sem o servidor, o app abre, mas o chat e o agente avisam que ele está parado. A instalação e as atualizações do servidor são do dono (script de deploy com prévia). |
| Node.js 22 ou mais novo | no PATH | Os adaptadores do Claude e do Codex rodam com `node`. |
| Adaptadores do Claude e do Codex | `%APPDATA%\app.local-ai.desktop\tools` | Cerca de 1 GB. Ficam fora do app, com a versão presa em `ferramentas/package.json`. |
| OpenCode | no PATH ou `%APPDATA%\npm\node_modules\opencode-ai\bin\opencode.exe` | Só para o motor OpenCode. |
| WebView2 | já vem no Windows 11 | |

O app procura os adaptadores em `IA_SH_TOOLS`, numa pasta `.tools` acima do executável ou em `%APPDATA%\app.local-ai.desktop\tools`. Instalado em `%LOCALAPPDATA%\Programs`, só a última existe.

O diagnóstico (Configurações → Modelos e agentes) confere tudo isso e mostra o comando de conserto.

## Instalar e atualizar (hoje)
No repositório, num PowerShell:

```powershell
# 1. Prévia: mostra o que seria feito e não muda nada.
.\scripts\atualizar.ps1

# 2. Instala (compila em release, instala e guarda a versão anterior).
.\scripts\atualizar.ps1 -Apply

# Na primeira vez, traga também os adaptadores do .tools do repositório e crie o atalho:
.\scripts\atualizar.ps1 -Apply -Ferramentas -Atalho
```

- O destino é `%LOCALAPPDATA%\Programs\Local AI` (mude com `-Destino`).
- **Se o app está aberto**, o script para e pede para sair pelo menu do ícone da bandeja (clique direito → Sair). Ele não encerra o processo.
- Para não disputar o PC com um modelo carregado, compile com `$env:CARGO_TARGET_DIR = 'target/instalador'; $env:CARGO_BUILD_JOBS = '3'`.
- `-Ferramentas` espelha o `.tools` do repositório para `%APPDATA%\app.local-ai.desktop\tools`, sem baixar nada. Sem o repositório, instale do zero com `.\scripts\instalar-ferramentas.ps1 -Destino "$env:APPDATA\IA_SH_2\tools"` (baixa do npm; versões presas no lock).
- Os dados (conversas, memória, configurações) ficam em `%APPDATA%\app.local-ai.desktop`, e os do WebView2 (as conversas do Llama Chat) em `%LOCALAPPDATA%\app.local-ai.desktop`. Eles não mudam com a atualização. Na primeira abertura depois da troca de nome (08/12), o app renomeia as pastas antigas (`%APPDATA%\IA_SH_2` e `%LOCALAPPDATA%\app.ia-sh-2.desktop`); se o IA_SH_2 antigo estiver aberto, ele avisa e fecha.

### Voltar à versão anterior
```powershell
.\scripts\atualizar.ps1 -Voltar          # prévia
.\scripts\atualizar.ps1 -Voltar -Apply   # troca
```
A instalação atual vira a "anterior" (`IA_SH_2.anterior`, ao lado), então rodar de novo desfaz a volta. O script guarda só uma versão anterior. Os dados do app não voltam junto: se uma versão migrou o banco de conversas, a anterior pode não abri-lo.

## Abrir com o Windows e iniciar o servidor junto
Em Configurações → Preferências:

- **Abrir o IA_SH_2 com o Windows:** grava o app na chave `Run` do seu usuário, com `--bandeja`. Ele sobe no logon só com o ícone perto do relógio, sem abrir a janela. Também desabilita a bandeja antiga do servidor (`cia-tray`), para não haver dois ícones. Desligar a opção tira a entrada.
- **Iniciar o servidor junto** (ligada por padrão): quando o app abre, ele sobe o servidor se estiver instalado e parado. Nenhum modelo carrega: o modelo carrega na primeira mensagem ou pela bandeja.

Atualizar o app troca o `desktop.exe` no mesmo caminho, então a entrada do Windows continua valendo. Se você mudar o `-Destino`, ligue a opção de novo.

## Instalador NSIS
O dono aprovou os downloads em 04/12. O `tauri-cli` 2.x já está instalado (`cargo install tauri-cli --version "^2" --locked`, do crates.io). O NSIS 3.13 e o plugin `nsis_tauri_utils` vêm do GitHub `tauri-apps`, baixados pelo próprio `tauri-cli` na primeira vez, para `%LOCALAPPDATA%\tauri`.

```powershell
.\scripts\instalador.ps1 -Verificar     # confere os pré-requisitos
.\scripts\instalador.ps1 -BaixarNsis    # gera o instalador (sem o NSIS, deixa o tauri-cli baixar o dele)
```

O instalador sai em `<target>\release\bundle\nsis\`. Ele usa `apps/desktop/tauri.installer.conf.json` (modo `currentUser`, o `central-mcp` como `externalBin`, o `modelos.toml` já embutido no app). A config é separada de propósito: o `tauri-build` confere o `externalBin` em todo `cargo build`, e o arquivo só existe na hora de empacotar. O instalador não inclui os adaptadores nem o Node; instale-os como acima.
