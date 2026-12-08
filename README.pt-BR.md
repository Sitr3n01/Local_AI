<p align="center">
  <img src="app/apps/desktop/icons/icon.png" width="112" alt="O ícone do app Local AI">
</p>

# Local AI

**[English](README.md)** · **Português (Brasil)**

**Uma pilha de IA local para Windows: um servidor de inferência só em loopback e um app desktop que reúnem modelos locais, agentes de código e uma memória pessoal com consentimento numa janela só, sem que código, prompts ou credenciais saiam da máquina.**

[![server-ci](https://github.com/Sitr3n01/Local_AI/actions/workflows/server-ci.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/server-ci.yml)
[![app-ci](https://github.com/Sitr3n01/Local_AI/actions/workflows/app-ci.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/app-ci.yml)
[![CodeQL](https://github.com/Sitr3n01/Local_AI/actions/workflows/codeql.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/codeql.yml)
[![Go](https://img.shields.io/badge/Go-1.26-00ADD8?logo=go&logoColor=white)](server/go.mod)
[![Rust](https://img.shields.io/badge/Rust-2024_edition-000000?logo=rust)](app/Cargo.toml)
[![Licença](https://img.shields.io/badge/licen%C3%A7a-Apache--2.0-blue)](LICENSE)
[![Plataforma](https://img.shields.io/badge/plataforma-Windows%2011%20%7C%20AMD%20ROCm-0078D6?logo=windows)](#hardware)

<p align="center">
  <img src="app/docs/images/agent-permission-dark.png" width="880" alt="O Local AI no modo agente, tema escuro: o agente pede permissão para rodar cargo test --workspace, com Negar, Permitir nesta sessão e Permitir uma vez no compositor">
  <br>
  <sub>Modo agente, tema escuro: o agente pergunta antes de rodar um comando. Dados de demonstração.</sub>
</p>

## O problema

Harnesses de código como Codex, Claude Code e OpenCode mandam os prompts para um provedor na nuvem, e um prompt raramente é só uma pergunta: ele leva código-fonte, árvores de arquivos e esquemas de ferramentas. Apontá-los para um modelo local parece trivial, mas um proxy compatível com a OpenAI feito às pressas traz os riscos de volta. Ele repassa o token do cliente, cai para a nuvem quando o modelo local erra, grava o corpo das requisições em log ou escuta em `0.0.0.0`.

E rodar modelos localmente é a parte fácil. Difícil é conviver com eles todo dia: uma interface de chat aqui, três CLIs de agente ali, cada uma com a sua configuração e a sua ideia de permissão, todas disputando uma GPU. Entregue as suas notas a um agente e ele lê tudo, o tempo todo.

## O que é

Duas partes num repositório só, feitas para funcionar juntas:

| Parte | O que faz | Onde |
|---|---|---|
| **Servidor** | Um plano de controle em Go na frente do `llama.cpp`: autenticação, validação, admissão por RAM, commit e VRAM, uma fila FIFO, adaptação de protocolo (OpenAI Chat, Responses e Anthropic Messages), supervisão e um monitor no navegador. Só um plano de inferência e admissão: sem histórico de conversa, sem guardar prompts, sem caminho para nuvem nenhuma. | [`server/`](server/) |
| **App** | Um app desktop em Rust (Tauri 2): o chat pelo Llama Chat, agentes de código (OpenCode, Claude Agent, Codex) pelo Agent Client Protocol, uma memória pessoal em SQLite que os agentes só leem com o seu consentimento, e a única bandeja, que carrega modelos e liga ou desliga o servidor. | [`app/`](app/) |

```
┌──────────────────────── app Local AI (Rust, Tauri 2) ────────────────────────┐
│  Chat (Llama Chat)  │  Agente (ACP: OpenCode, Claude Agent, Codex) │ Bandeja  │
│  uma vaga de GPU    │  permissões que falham fechadas              │ painel   │
│  memória: SQLite + FTS5 + auditoria ◄── uma concessão por leitura (pipe)     │
└──────────────────────────────────────┬───────────────────────────────────────┘
                                       │ só 127.0.0.1
┌──────────────────────── servidor (Go)▼───────────────────────────────────────┐
│ cia-edge :18090 dados / :18091 controle → llama-swap → llama-server (ROCm)   │
│ cia-supervisor · cia-monitor :18095 · cia-mcp · cia-mcp-inference · cia-tray │
└──────────────────────────────────────────────────────────────────────────────┘
```

O app cumpre quatro promessas:

- **Uma GPU, uma vaga.** Chat e agente nunca rodam juntos. Os dois dividem uma fila por ordem de chegada, e a interface mostra quem está com a vaga.
- **O agente pergunta antes.** A sessão abre no modo de permissão que você escolheu (Perguntar, Aceitar edições, Planejar ou Controle total). Se o motor não oferece esse modo, a rodada falha em vez de rodar num mais solto.
- **A memória é sua.** Um agente lê o seu perfil, os projetos e as memórias só por uma ponte que pergunta a você a cada leitura. Erro, tempo esgotado ou token errado contam como "negar".
- **Os segredos ficam no lugar.** As chaves do servidor moram no Gerenciador de Credenciais do Windows e nunca são impressas, gravadas em log ou em disco.

## Resultados

Medidos no [hardware abaixo](#hardware). Cada linha leva à evidência.

| Medida | Resultado | Evidência |
|---|---|---|
| Custo do edge | p95 de **18,2 ms** em 30 pares de requisições quentes, contra um limite de 50 ms | [Revisão de prontidão](server/docs/reports/2026-10-01-deploy-readiness.md#evidence-completed-in-this-review) |
| Sessão real de agente | O Codex consertou um teste Go quebrado e deixou a suíte passando em **114 s**, sem mexer nos testes originais | [Revisão de prontidão](server/docs/reports/2026-10-01-deploy-readiness.md#real-model-contracts) |
| Rodada ao vivo do app | Gemma 4 12B QAT no chat e no agente, nos três motores: **nenhuma falha e nenhuma falha de segurança** | [Fase 3 do app](app/docs/RESULTADOS-FASE-3.md) |
| Qwen 4 35B-A3B | Medido de 32k a 1M tokens de contexto numa placa de 16 GB, no build ROCm da Unsloth | [Fase 3 do app](app/docs/RESULTADOS-FASE-3.md) |
| Testes | Servidor: a suíte Go e nove suítes PowerShell; app: cerca de 560 testes, `clippy -D warnings` e `rustfmt` | [server-ci](.github/workflows/server-ci.yml) · [app-ci](.github/workflows/app-ci.yml) |

## Modelos

O cliente escolhe o modelo pelo id; o edge escolhe o degrau de contexto que cabe e recusa o que não cabe na memória. O elenco de 08/12/2026:

| Modelo | Contexto | Papel | Estado |
|---|---|---|---|
| Gemma 4 12B QAT (UD-Q4_K_XL) | 32k, 256k; 1M experimental | Modelo público: chat, ferramentas, imagens | habilitado |
| Qwen 4 35B-A3B (UD-IQ3_XXS) | 32k a 512k | Agentes e contexto longo (MoE, 3B ativos) | candidato |
| Qwen 4 35B-A3B (UD-IQ1_M) | 32k a 512k; 1M experimental | O mesmo modelo em menos memória | candidato |
| gpt-oss 20B (MXFP4) | 32k; 128k experimental | Chat e raciocínio | candidato |

Os modelos passam por `candidate → qualified → enabled → retired`; uma capacidade só liga com evidência registrada, e o edge recusa o resto. Detalhes: [Promoção de modelos](server/docs/MODEL_PROMOTION.md).

## Segurança

Garantido no código e conferido por testes:

- **Só loopback.** Todo listener fica em `127.0.0.1`; a configuração recusa outro endereço.
- **A credencial do cliente nunca chega ao modelo.** O edge tira o `Authorization` e os cookies e põe uma chave própria do roteador.
- **Nunca cai para a nuvem.** Rota ou modelo desconhecido falha localmente; regras de firewall bloqueiam a saída dos runtimes.
- **Os logs só têm metadados.** Nunca prompts, corpos, cabeçalhos ou tokens.
- **As permissões falham fechadas** no app, e **cada leitura da memória pede concessão**, registrada numa auditoria.
- **Os motores rodam isolados**, cada um com a sua pasta de configuração, sem ver as suas credenciais.
- **Nada sensível no Git.** O CI recusa binários e pesos rastreados, e o Gitleaks varre o histórico inteiro.

O modelo completo e como reportar um problema em particular: [SECURITY.md](SECURITY.md).

## Hardware

| Peça | Especificação |
|---|---|
| GPU | AMD Radeon RX 9070 XT, 16 GB (gfx1201), ROCm |
| CPU | AMD Ryzen 7 7700X, 8 núcleos / 16 threads |
| Memória | 32 GB DDR5-6000 |
| Sistema | Windows 11 Pro |

## Primeiros passos

| Precisa de | Para |
|---|---|
| Windows 11 e PowerShell 5.1 | tudo |
| Go 1.26.11 | o servidor ([`server/go.mod`](server/go.mod)) |
| Rust 1.88 ou mais novo, alvo MSVC | o app |
| Node.js 22+ e os adaptadores ACP presos | os motores Claude e Codex ([`app/ferramentas/`](app/ferramentas)) |
| Uma GPU AMD com um `llama-server` ROCm, e o `llama-swap` | servir modelos ([Runbook](server/docs/RUNBOOK.md#2-install-pinned-artifacts)) |

```powershell
# Servidor
cd server
go test ./...
go vet ./...

# App
cd app
cargo build -p central-mcp          # os testes da ponte e o app usam este binário
cargo test --workspace
$env:IA_SH_DEMO = '1'; cargo run -p desktop   # dados de demonstração, sem rede, sem gravar nada
```

O deploy do servidor mostra antes o que vai fazer: cada script de `server/scripts/v2` só muda algo com `-Apply`. O app instala por usuário, sem administrador. Veja [server/README.md](server/README.md) e [app/README.md](app/README.md).

## Organização do repositório

| Pasta | O que tem |
|---|---|
| [`server/`](server/) | O servidor de inferência: comandos e pacotes Go, o manifesto dos modelos, os scripts PowerShell de deploy e medição, os testes da página do monitor, benchmarks e documentação (em inglês) |
| [`app/`](app/) | O app desktop: o workspace Rust (app, ponte da memória, motores, cliente do servidor, LLM falso), a interface, o guia de design, scripts e documentação (em português) |
| [`.github/`](.github/) | `server-ci`, `app-ci`, CodeQL, o release do servidor, Dependabot e os modelos de issue |
| [`AGENTS.md`](AGENTS.md) | Regras, mapa e comandos para pessoas e agentes de código (o `CLAUDE.md` aponta para ele) |

## Documentação

| Servidor (inglês) | App (português) |
|---|---|
| [Architecture](server/docs/ARCHITECTURE.md) · [Threat model](server/docs/THREAT_MODEL.md) · [Runbook](server/docs/RUNBOOK.md) · [ADRs](server/docs/adr/README.md) · [Monitor](server/docs/MONITOR.md) · [Changelog](server/CHANGELOG.md) | [Arquitetura](app/docs/ARQUITETURA.md) · [Guia](app/docs/GUIA.md) · [Instalação](app/docs/INSTALACAO.md) · [Design Ahri](app/design/ahri/README.md) · [Changelog](app/CHANGELOG.md) |

## Versões

As versões do servidor têm a tag `server-v*` e levam os binários Windows, um SBOM e o `SHA256SUMS`. As do app têm a tag `app-v*`. Os instaladores 1.0.0 e 1.0.1 do app continuam na [página de versões do IA_SH_2](https://github.com/Sitr3n01/IA_SH_2/releases), o nome dele antes da fusão.

## Como foi feito

Um projeto de uma pessoa, feito com assistentes de código: quase tudo com o Claude Code, com o OpenAI Codex nas revisões. O dono define a direção e toma as decisões que os documentos registram: escopo e limites de confiança, quais modelos entram no elenco, o que conta como qualificado, o que foi dispensado e por quê. Toda mudança, de quem for o rascunho, passa pelos mesmos portões: testes, análise estática, varredura de segredos e evidência medida antes de promover uma capacidade ou um modelo.

As duas partes foram repositórios separados até 08/12/2026: [`local-ai-provider`](https://github.com/Sitr3n01/local-ai-provider) (este repositório, renomeado) e [`IA_SH_2`](https://github.com/Sitr3n01/IA_SH_2) (arquivado). Os dois históricos estão aqui, sem reescrita.

## Licença

[Apache-2.0](LICENSE). As partes de terceiros mantêm as próprias licenças; veja o [`NOTICE`](NOTICE). O ícone do app não está coberto pela licença Apache-2.0.
