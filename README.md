<p align="center">
  <img src="app/apps/desktop/icons/icon.png" width="112" alt="The Local AI app icon">
</p>

# Local AI

**English** · **[Português (Brasil)](README.pt-BR.md)**

**A local AI stack for Windows: a loopback-only inference server and a desktop app that put local models, coding agents and a consent-gated personal memory behind one window, without code, prompts or credentials leaving the machine.**

[![server-ci](https://github.com/Sitr3n01/Local_AI/actions/workflows/server-ci.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/server-ci.yml)
[![app-ci](https://github.com/Sitr3n01/Local_AI/actions/workflows/app-ci.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/app-ci.yml)
[![CodeQL](https://github.com/Sitr3n01/Local_AI/actions/workflows/codeql.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/codeql.yml)
[![Go](https://img.shields.io/badge/Go-1.26-00ADD8?logo=go&logoColor=white)](server/go.mod)
[![Rust](https://img.shields.io/badge/Rust-2024_edition-000000?logo=rust)](app/Cargo.toml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%2011%20%7C%20AMD%20ROCm-0078D6?logo=windows)](#hardware)

<p align="center">
  <img src="app/docs/images/agent-permission-dark.png" width="880" alt="Local AI in agent mode, dark theme: the agent asks for permission to run cargo test --workspace, with Deny, Allow for this session and Allow once on the composer">
  <br>
  <sub>Agent mode, dark theme: the agent asks before it runs a command. Demo data; the UI is in Portuguese.</sub>
</p>

## The problem

Coding harnesses like Codex, Claude Code and OpenCode send prompts to a cloud provider, and a prompt is rarely just a question: it carries source code, file trees and tool schemas. Pointing them at a local model looks trivial, but a naive OpenAI-compatible shim quietly brings the risks back. It forwards the client's bearer token upstream, falls back to the cloud when the local model errors, logs request bodies, or listens on `0.0.0.0`.

And running models locally is the easy part. Living with them every day is not: a chat UI here, three agent CLIs there, each with its own config and its own idea of permissions, all competing for one GPU. Hand an agent your notes and it can read everything, all the time.

## What it is

Two parts in one repository, built to work together:

| Part | What it does | Where |
|---|---|---|
| **Server** | A Go control plane in front of `llama.cpp`: authentication, validation, admission by RAM, commit and VRAM, a FIFO queue, protocol adaptation (OpenAI Chat, Responses and Anthropic Messages), supervision and a browser monitor. Only an inference and admission plane: no conversation history, no prompt store, no path to any cloud provider. | [`server/`](server/) |
| **App** | A Rust desktop app (Tauri 2): chat through Llama Chat, coding agents (OpenCode, Claude Agent, Codex) over the Agent Client Protocol, a personal memory in SQLite that agents read only with your consent, and the only tray, which loads models and starts or stops the server. | [`app/`](app/) |

```
┌──────────────────────── Local AI app (Rust, Tauri 2) ────────────────────────┐
│  Chat (Llama Chat)  │  Agent (ACP: OpenCode, Claude Agent, Codex)  │  Tray    │
│  one GPU slot, FIFO │  permissions that fail closed                │  panel   │
│  memory: SQLite + FTS5 + audit ◄── a grant per read, over a named pipe       │
└──────────────────────────────────────┬───────────────────────────────────────┘
                                       │ 127.0.0.1 only
┌──────────────────────── server (Go) ─▼───────────────────────────────────────┐
│ cia-edge :18090 data / :18091 control → llama-swap → llama-server (ROCm)     │
│ cia-supervisor · cia-monitor :18095 · cia-mcp · cia-mcp-inference · cia-tray │
└──────────────────────────────────────────────────────────────────────────────┘
```

The app keeps four promises:

- **One GPU, one slot.** Chat and agent never run at the same time. They share one first-come, first-served queue, and the UI shows who holds the slot.
- **Agents ask first.** An agent session opens in the permission mode you chose (Ask, Accept edits, Plan or Full control). If an engine doesn't offer that mode, the turn fails instead of running in a looser one.
- **Memory is yours.** An agent reads your profile, projects and memories only through a bridge that asks you on every read. An error, a timeout or a wrong token all count as "deny".
- **Secrets stay put.** Server keys live in Windows Credential Manager and are never printed, logged or written to disk.

## Results at a glance

Measured on the [hardware below](#hardware). Each row links to its evidence.

| Measure | Result | Evidence |
|---|---|---|
| Edge overhead | p95 of **18.2 ms** over 30 warm request pairs, against a 50 ms gate | [Readiness review](server/docs/reports/2026-10-01-deploy-readiness.md#evidence-completed-in-this-review) |
| Real agent session | Codex fixed a failing Go test and got the suite passing in **114 s**, original tests untouched | [Readiness review](server/docs/reports/2026-10-01-deploy-readiness.md#real-model-contracts) |
| Live app round | Gemma 4 12B QAT on chat and agent across all three engines: **no failures and no security failures** | [App phase 3](app/docs/RESULTADOS-FASE-3.md) |
| Qwen 4 35B-A3B | Measured from 32k to 1M tokens of context on a 16 GB card, on the Unsloth ROCm build | [App phase 3](app/docs/RESULTADOS-FASE-3.md) |
| Tests | Server: the Go suite plus nine PowerShell harness suites; app: about 560 tests, `clippy -D warnings` and `rustfmt` | [server-ci](.github/workflows/server-ci.yml) · [app-ci](.github/workflows/app-ci.yml) |

## Models

A client picks a model by id; the edge picks the context tier that fits and refuses what does not fit in memory. The roster of 2026-12-08:

| Model | Context | Job | State |
|---|---|---|---|
| Gemma 4 12B QAT (UD-Q4_K_XL) | 32k, 256k; 1M experimental | Public model: chat, tools, images | enabled |
| Qwen 4 35B-A3B (UD-IQ3_XXS) | 32k to 512k | Agents and long context (MoE, 3B active) | candidate |
| Qwen 4 35B-A3B (UD-IQ1_M) | 32k to 512k; 1M experimental | The same model in less memory | candidate |
| gpt-oss 20B (MXFP4) | 32k; 128k experimental | Chat and reasoning | candidate |

Models move through `candidate → qualified → enabled → retired`; a capability is on only with recorded evidence, and the edge refuses the rest. Details: [Model promotion](server/docs/MODEL_PROMOTION.md).

## Security

Enforced in code and asserted by tests:

- **Loopback only.** Every listener binds to `127.0.0.1`; the config rejects anything else.
- **Client credentials never reach the model.** The edge strips `Authorization` and cookies and injects a separate router key.
- **No cloud fallback, ever.** Unknown routes and models fail locally; outbound firewall rules block the runtimes.
- **Logs are metadata only.** Never prompts, bodies, headers or tokens.
- **Permissions fail closed** in the app, and **memory reads need a grant every time**, written to an audit log.
- **Engines run isolated**, each with its own config home, so they never read your credentials.
- **Nothing sensitive in Git.** CI rejects tracked binaries and weights, and Gitleaks scans the full history.

The full model, and how to report a problem privately: [SECURITY.md](SECURITY.md).

## Hardware

| Part | Spec |
|---|---|
| GPU | AMD Radeon RX 9070 XT, 16 GB (gfx1201), ROCm |
| CPU | AMD Ryzen 7 7700X, 8 cores / 16 threads |
| Memory | 32 GB DDR5-6000 |
| OS | Windows 11 Pro |

## Getting started

| Needs | For |
|---|---|
| Windows 11 and PowerShell 5.1 | everything |
| Go 1.26.11 | the server ([`server/go.mod`](server/go.mod)) |
| Rust 1.88 or newer, MSVC target | the app |
| Node.js 22+ and the pinned ACP adapters | the Claude and Codex engines ([`app/ferramentas/`](app/ferramentas)) |
| An AMD GPU with a ROCm `llama-server`, and `llama-swap` | serving models ([Runbook](server/docs/RUNBOOK.md#2-install-pinned-artifacts)) |

```powershell
# Server
cd server
go test ./...
go vet ./...

# App
cd app
cargo build -p central-mcp          # the bridge tests and the app use this binary
cargo test --workspace
$env:IA_SH_DEMO = '1'; cargo run -p desktop   # demo data, no network, nothing written
```

Deploying the server is preview-first: every script under `server/scripts/v2` shows what it would do and changes nothing without `-Apply`. The app installs per user, without admin. See [server/README.md](server/README.md) and [app/README.md](app/README.md).

## Repository layout

| Path | What's there |
|---|---|
| [`server/`](server/) | The inference server: Go commands and packages, the model manifest, the PowerShell deployment and measurement scripts, the monitor page tests, benchmarks and docs (in English) |
| [`app/`](app/) | The desktop app: the Rust workspace (app, memory bridge, engines, server client, mock LLM), the UI, the design guide, scripts and docs (in Portuguese) |
| [`.github/`](.github/) | `server-ci`, `app-ci`, CodeQL, the server release, Dependabot and the issue templates |
| [`AGENTS.md`](AGENTS.md) | Rules, map and commands for people and coding agents (`CLAUDE.md` points here) |

## Documentation

| Server (English) | App (Portuguese) |
|---|---|
| [Architecture](server/docs/ARCHITECTURE.md) · [Threat model](server/docs/THREAT_MODEL.md) · [Runbook](server/docs/RUNBOOK.md) · [ADRs](server/docs/adr/README.md) · [Monitor](server/docs/MONITOR.md) · [Changelog](server/CHANGELOG.md) | [Arquitetura](app/docs/ARQUITETURA.md) · [Guia](app/docs/GUIA.md) · [Instalação](app/docs/INSTALACAO.md) · [Design Ahri](app/design/ahri/README.md) · [Changelog](app/CHANGELOG.md) |

## Releases

Server releases are tagged `server-v*` and carry the Windows binaries, an SBOM and `SHA256SUMS`. App releases are tagged `app-v*`. The app's 1.0.0 and 1.0.1 installers stay on the [IA_SH_2 releases page](https://github.com/Sitr3n01/IA_SH_2/releases), its name before the merge.

## How this was built

A solo project, built with AI coding assistants: mostly Claude Code, with OpenAI Codex for review passes. The owner sets the direction and makes the calls the documents record: scope and trust boundaries, which models make the roster, what counts as qualified, what was waived and why. Every change, whoever drafted it, passes the same gates: tests, static analysis, secret scanning, and measured evidence before a capability or a model is promoted.

The two parts were separate repositories until 2026-12-08: [`local-ai-provider`](https://github.com/Sitr3n01/local-ai-provider) (this repository, renamed) and [`IA_SH_2`](https://github.com/Sitr3n01/IA_SH_2) (archived). Both histories are here, unrewritten.

## License

[Apache-2.0](LICENSE). Third-party parts keep their own licenses; see [`NOTICE`](NOTICE). The app icon is not covered by the Apache-2.0 license.
