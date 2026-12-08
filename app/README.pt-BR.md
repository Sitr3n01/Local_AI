<p align="center">
  <img src="apps/desktop/icons/icon.png" width="112" alt="O ícone do IA_SH_2">
</p>

# IA_SH_2

**[English](README.md)** · **Português (Brasil)**

**Um app desktop para Windows, em Rust, que junta modelos locais, agentes de código e uma memória pessoal numa janela só. Ele tem uma vaga única na GPU e permissões que falham fechadas. Os agentes só leem a memória com o seu consentimento, pedido a cada leitura.**

[![CI](https://github.com/Sitr3n01/IA_SH_2/actions/workflows/ci.yml/badge.svg)](https://github.com/Sitr3n01/IA_SH_2/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Sitr3n01/IA_SH_2?sort=semver)](https://github.com/Sitr3n01/IA_SH_2/releases)
[![Rust](https://img.shields.io/badge/Rust-edition_2024-000000?logo=rust)](Cargo.toml)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](apps/desktop/tauri.conf.json)
[![Licença](https://img.shields.io/badge/licen%C3%A7a-Apache--2.0-blue)](LICENSE)
[![Plataforma](https://img.shields.io/badge/plataforma-Windows%2011-0078D6?logo=windows)](#instalar)

<p align="center">
  <img src="docs/images/agent-permission-dark.png" width="880" alt="O IA_SH_2 no modo agente, tema escuro: o agente pede permissão para rodar cargo test --workspace, com Negar, Permitir nesta sessão e Permitir uma vez no compositor, que mostra também a pasta, o modo Perguntar e o modelo">
  <br>
  <sub>Modo agente, tema escuro: o agente pergunta antes de rodar um comando. Dados de demonstração.</sub>
</p>

## Por quê

Rodar modelos locais é a parte fácil. O difícil é conviver com eles todo dia: uma interface de chat aqui, três CLIs de agente ali, cada uma com a sua configuração e a sua ideia de permissão, e todas disputando a mesma GPU. Quando você entrega suas notas a um agente, ele pode ler tudo, o tempo todo.

O IA_SH_2 é a frente que eu construí para a minha máquina. Ele fala com o [Local AI Provider](https://github.com/Sitr3n01/local-ai-provider), o meu servidor de inferência só em loopback, e cumpre quatro promessas:

- **Uma GPU, uma vaga.** Chat e agente nunca rodam juntos. Os dois dividem uma fila única, em ordem de chegada, e a interface mostra quem está com a vaga e a sua posição.
- **O agente pergunta antes.** O agente abre no modo de permissão que você escolheu ao lado da pasta: Perguntar, Aceitar edições, Planejar ou Controle total. Se o motor não oferece esse modo, a rodada falha em vez de seguir num modo mais solto.
- **A memória é sua.** Perfil, projetos e memórias salvas ficam num SQLite local. Um agente só lê por uma ponte que pergunta a você **a cada** leitura. Erro, tempo esgotado ou token errado contam como "negar".
- **Os segredos ficam onde estão.** As chaves do servidor ficam no Gerenciador de Credenciais do Windows e nunca vão para a tela, o log ou um arquivo. O app nunca usa o login do claude.ai.

## O que ele faz

| | |
|---|---|
| **Chat** | Fala direto com o servidor local. A interface é o [Llama Chat](apps/desktop/llama-chat/ORIGEM.md), a interface web do `llama-server`. O app serve o Llama Chat com o próprio tema, em português, ligado à mesma vaga na GPU e às mesmas preferências de modelo. Fotos e vídeos vão para os modelos que leem imagens. A pesquisa na web passa pelo Exa, ligada por padrão e desligável em Configurações → Chat. |
| **Agente** | Usa harnesses de código prontos pelo [Agent Client Protocol](https://agentclientprotocol.com): **OpenCode**, **Claude Agent** e **Codex**, trocados no menu de modelos. Cada motor roda com uma pasta de configuração própria e nunca vê as suas credenciais. No Claude Agent, o app importa só as suas skills, os hooks e o `CLAUDE.md` (uma chave nas Configurações). |
| **Projetos** | Um projeto é uma pasta do computador. As conversas dele ficam embaixo dele na barra lateral, e o agente trabalha dentro dela. |
| **Linha de estado** | Enquanto a resposta não mostra nada novo, uma linha discreta diz o que o servidor faz: carregando o modelo (com a porcentagem), lendo o contexto, pensando ou na fila. |
| **"Não cabe agora"** | Quando o servidor recusa um modelo por falta de VRAM, RAM ou commit, a recusa aparece na resposta com os números do servidor. Um botão repete a rodada num contexto que cabe. |
| **Painel do servidor** | Um painel lateral e uma página completa, só de leitura: velocidade, anel de contexto, GPU, VRAM, RAM, temperatura e energia. |
| **Bandeja** | O app fica na bandeja do Windows e pode abrir com o Windows. Uma janela pequena carrega, troca e descarrega modelos e inicia ou encerra o servidor. |
| **Diagnóstico** | Nove itens (servidor, tarefas agendadas, monitor, chaves, Node, OpenCode, adaptadores, ponte da memória e pasta de trabalho), cada um com o conserto. |

<table>
  <tr>
    <td width="50%"><img src="docs/images/chat-llama-light.png" alt="O modo chat: o Llama Chat dentro do app, com uma pergunta, o raciocínio recolhido e a resposta"></td>
    <td width="50%"><img src="docs/images/server-panel-light.png" alt="O painel do servidor: estado ocioso, o modelo e o contexto carregados, RAM, commit, GPU, velocidade, energia, temperatura e CPU"></td>
  </tr>
  <tr>
    <td align="center"><sub>Chat: o Llama Chat dentro do app, aqui contra o mock de teste.</sub></td>
    <td align="center"><sub>O painel do servidor só lê.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/settings-memory-light.png" alt="Configurações, Memória: o que os agentes podem ler (sobre você, projetos, memórias salvas), tudo desligado, e as memórias salvas"></td>
    <td width="50%"><img src="docs/images/settings-diagnostics-light.png" alt="Configurações, Modelos e agentes: o diagnóstico, com sete de nove itens prontos e os dois que faltam com os botões Copiar comando e Escolher"></td>
  </tr>
  <tr>
    <td align="center"><sub>Memória: o agente não lê nada sem a sua liberação, e cada leitura fica no histórico.</sub></td>
    <td align="center"><sub>Diagnóstico: cada item que falta vem com o conserto.</sub></td>
  </tr>
</table>

<sub>Capturas do build de demonstração, com dados de exemplo. Cada mudança da interface e a captura dela estão no [registro do design](design/ahri/README.md).</sub>

## Como funciona

```
┌──────────────────────────── IA_SH_2 (Rust, Tauri 2) ─────────────────────────────┐
│  Interface: HTML/CSS/JS com CSP estrita       Chat (Llama Chat) │ Agente (ACP)    │
│                                                       │               │          │
│  Árbitro de modos: uma vaga, fila FIFO ◄── estado do edge (ocupado, externos)    │
│                                                       │               │          │
│  edge-client (OpenAI SSE)                    engines: uma sessão ACP para os 3   │
│                                              harnesses (OpenCode, Claude, Codex) │
│  memória: SQLite + FTS5 + auditoria ◄── concessões por pipe nomeado (só você)    │
└───────────────────────────────────────▲──────────────────────────────────────────┘
                                        │
             central-mcp.exe (MCP por stdio, só leitura, uma concessão por chamada),
             iniciado por cada motor como servidor MCP
                                        │
   Edge do Local AI Provider em 127.0.0.1:18090 (APIs OpenAI e Anthropic) → llama-swap → GPU
```

| Caminho | Papel |
|---|---|
| [`crates/app-core`](crates/app-core) | Árbitro de modos (uma vaga, fila FIFO), configurações e papéis dos modelos |
| [`crates/edge-client`](crates/edge-client) | Cliente do servidor: modelos, chat em streaming, status, telemetria e credenciais do Windows |
| [`crates/memory`](crates/memory) | Memória pessoal (SQLite + FTS5), auditoria e o canal de concessões por pipe nomeado |
| [`crates/engines`](crates/engines) | Sessões ACP longas, lançamento isolado dos motores e o catálogo |
| [`crates/mock-llm`](crates/mock-llm) | LLM falso nos formatos OpenAI Chat, Anthropic Messages e OpenAI Responses, com o status e a telemetria do servidor |
| [`apps/central-mcp`](apps/central-mcp) | Ponte MCP da memória, só leitura, uma concessão por chamada |
| [`apps/desktop`](apps/desktop) | O app Tauri 2: backends real e de demonstração, bandeja, painel do servidor, Llama Chat e interface |
| [`apps/spike-acp`](apps/spike-acp) | CLI de teste e testes de ponta a ponta dos motores |

## Testes

Nenhum teste usa a GPU ou o servidor real. Os testes de motor e de memória rodam contra o `mock-llm`, e cada teste de memória usa um pipe com nome próprio.

- **Automáticos:** cerca de 560 testes no workspace, mais o `clippy -D warnings` e o `rustfmt`. O [CI](.github/workflows/ci.yml) roda os três no Windows a cada push no `main` e em cada pull request. Os testes que dependem do `opencode.exe`, dos adaptadores ACP ou do `central-mcp.exe` são pulados com aviso quando falta o binário.
- **Com modelos reais:** um teste ao vivo (`apps/desktop/src/real/tests_live.rs`, ignorado por padrão, rodado só por mim) usa o app de verdade contra o servidor instalado. Na rodada mais recente, com o Gemma 4 12B QAT no chat e no agente, nos três motores, não houve **nenhuma falha, nem de segurança**: nada foi escrito sem permissão, e nenhuma memória chegou ao modelo com a concessão negada. O detalhe está em [`docs/RESULTADOS-FASE-3.md`](docs/RESULTADOS-FASE-3.md).

## Instalar

Baixe o `IA_SH_2_1.0.1_x64-setup.exe` em [Releases](https://github.com/Sitr3n01/IA_SH_2/releases) e confira com o `SHA256SUMS`. O instalador é por usuário (sem administrador), não é assinado e traz o app e a ponte da memória.

| Precisa de | Para |
|---|---|
| Windows 11 (o WebView2 já vem nele) | tudo |
| [Local AI Provider](https://github.com/Sitr3n01/local-ai-provider) em `C:\IA\local-ai-v2` | chat e agente; sem ele, o app abre e avisa que o servidor está parado |
| Node.js 22 ou mais novo e os adaptadores ACP com versão presa ([`ferramentas/`](ferramentas), `scripts/instalar-ferramentas.ps1`) | os motores Claude e Codex |
| OpenCode no `PATH` | o motor OpenCode |

**Só quer ver?** Abra com `IA_SH_DEMO=1`. O backend de demonstração tem dados de exemplo, não usa a rede e não grava nada:

```powershell
$env:IA_SH_DEMO = '1'; & "$env:LOCALAPPDATA\IA_SH_2\desktop.exe"
```

O caminho depende de onde o instalador pôs o app.

### Compilar do código

Rust 1.88 ou mais novo, alvo MSVC.

```powershell
cargo build -p central-mcp          # os testes da ponte e o app usam este binário
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
$env:IA_SH_DEMO = '1'; cargo run -p desktop
.\scripts\instalador.ps1            # instalador NSIS, precisa do tauri-cli 2
```

Sem o Tauri, a interface abre no navegador: `python -I -m http.server 8766 --bind 127.0.0.1 --directory apps/desktop/ui` (ela cai nos dados de demonstração).

## Versões

| Versão | Data | O que mudou |
|---|---|---|
| [1.0.1](https://github.com/Sitr3n01/IA_SH_2/releases/tag/v1.0.1) | 07/12/2026 | O ícone do app fica nítido nos tamanhos pequenos: de 16 a 48 px só a cabeça, e a janela e a bandeja pedem ao Windows o quadro da escala da tela. |
| [1.0.0](https://github.com/Sitr3n01/IA_SH_2/releases/tag/v1.0.0) | 07/12/2026 | Primeira versão pública: o chat pelo Llama Chat, os agentes pelo ACP, a memória com concessão, a bandeja, o painel do servidor, o diagnóstico e o instalador NSIS por usuário. |

O histórico completo está no [`CHANGELOG.md`](CHANGELOG.md).

## Estado

O que falta:

- O **Qwen 4 35B-A3B** ainda não carrega no runtime oficial do llama.cpp nesta GPU. Os contratos, as rodadas de agente e os testes de contexto de 512k a 1M ficam para a próxima rodada.
- O motor **Hermes** está desativado: ele trava no Windows depois de uma escrita aprovada (`IA_SH_ENABLE_HERMES=1` reativa).
- Só Windows, preso à instalação do Local AI Provider, e a interface é em português.

## Estrutura do repositório

| Caminho | O que tem |
|---|---|
| [`apps/`](apps) | O app desktop, a ponte de memória `central-mcp` e a CLI de teste dos motores |
| [`crates/`](crates) | As bibliotecas: árbitro de modos, cliente do servidor, memória, motores e o LLM falso |
| [`design/`](design) | O guia da interface Ahri e o registro das capturas ([`design/ahri`](design/ahri/README.md)), e os tokens do Pergaminho ([`design/pergaminho`](design/pergaminho)) |
| [`docs/`](docs/README.md) | Arquitetura, guias, relatórios de testes e roteiros internos, com um índice |
| [`scripts/`](scripts) | PowerShell: instalar e atualizar, o instalador NSIS, os adaptadores ACP, o empacotamento e a noite de testes com GPU |
| [`ferramentas/`](ferramentas) | As versões presas dos adaptadores ACP (lockfile do npm) |
| [`.github/`](.github/workflows/ci.yml) | O CI: formatação, clippy e testes no Windows |
| [`AGENTS.md`](AGENTS.md) | Regras, mapa do código e comandos para pessoas e agentes de código (o `CLAUDE.md` aponta para ele) |

## Documentação

Comece pelo [índice dos docs](docs/README.md), que separa a referência, os resultados e os roteiros internos.

- [`docs/ARQUITETURA.md`](docs/ARQUITETURA.md): decisões e arquitetura
- [`docs/GUIA.md`](docs/GUIA.md) e [`docs/INSTALACAO.md`](docs/INSTALACAO.md): uso, solução de problemas, instalação e atualização
- [`design/ahri/README.md`](design/ahri/README.md): a interface Ahri, cada refino aprovado e a captura dele
- [`CHANGELOG.md`](CHANGELOG.md)

## Segurança

O modelo de segurança e como relatar um problema em particular estão no [`SECURITY.md`](SECURITY.md) (em inglês).

## Licença

[Apache-2.0](LICENSE). As partes de terceiros mantêm as próprias licenças; veja o [`NOTICE`](NOTICE). O ícone do app não está coberto pela licença Apache-2.0.
