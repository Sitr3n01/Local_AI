<p align="center">
  <img src="apps/desktop/icons/icon.png" width="112" alt="The IA_SH_2 app icon">
</p>

# IA_SH_2

**English** · **[Português (Brasil)](README.pt-BR.md)**

**A Windows desktop app in Rust that puts local models, coding agents and a personal memory behind one window — with a single GPU slot, permissions that fail closed, and memory that agents can only read with your consent, one read at a time.**

[![CI](https://github.com/Sitr3n01/IA_SH_2/actions/workflows/ci.yml/badge.svg)](https://github.com/Sitr3n01/IA_SH_2/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Sitr3n01/IA_SH_2?sort=semver)](https://github.com/Sitr3n01/IA_SH_2/releases)
[![Rust](https://img.shields.io/badge/Rust-2024_edition-000000?logo=rust)](Cargo.toml)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](apps/desktop/tauri.conf.json)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%2011-0078D6?logo=windows)](#install)

<p align="center">
  <img src="docs/images/agent-permission-dark.png" width="880" alt="IA_SH_2 in agent mode, dark theme: the agent asks for permission to run cargo test --workspace, with Deny, Allow for this session and Allow once on the composer, which also shows the work folder, the Ask permission mode and the model">
  <br>
  <sub>Agent mode, dark theme: the agent asks before it runs a command. Demo data; the UI is in Portuguese.</sub>
</p>

## Why

Running models locally is the easy part. Living with them every day is not: a chat UI here, three agent CLIs there, each with its own config, its own idea of permissions, and all of them competing for the same GPU. Hand an agent your notes and it can read everything, all the time.

IA_SH_2 is the front end I built for my own machine. It talks to [Local AI Provider](https://github.com/Sitr3n01/local-ai-provider), my loopback-only inference server, and keeps four promises:

- **One GPU, one slot.** Chat and agent never run at the same time. They share one first-come, first-served queue, and the UI shows who holds the slot and your place in line.
- **Agents ask first.** The agent opens in the permission mode you chose next to the folder (Ask, Accept edits, Plan or Full control). If an engine doesn't offer that mode, the turn fails instead of running in a looser one.
- **Memory is yours.** Profile, projects and saved memories live in a local SQLite database. An agent reads them only through a bridge that asks you on **every** read. An error, a timeout or a wrong token all count as "deny".
- **Secrets stay put.** Server keys live in Windows Credential Manager and are never printed, logged or written to disk. The app never uses a claude.ai login.

## What it does

| | |
|---|---|
| **Chat** | Talks straight to the local server. The chat UI is [Llama Chat](apps/desktop/llama-chat/ORIGEM.md), the web UI of `llama-server`, served by the app, themed like the rest of it, translated to Portuguese and wired to the same GPU slot and model preferences. Photos and videos attach to models that read images. Web search goes through Exa, on by default and off in Settings → Chat. |
| **Agent** | Runs ready-made coding harnesses over the [Agent Client Protocol](https://agentclientprotocol.com): **OpenCode**, **Claude Agent** and **Codex**, switchable from the model menu. Each engine runs with its own config folder and never sees your credentials. For Claude Agent, the app imports only your skills, hooks and `CLAUDE.md` (a switch in Settings). |
| **Projects** | A project is a folder on disk. Its conversations live under it in the sidebar, and the agent works inside it. |
| **Status line** | While an answer shows nothing new, one quiet line says what the server is doing: loading the model (with a percentage), reading the context, thinking, or queued. |
| **"Doesn't fit right now"** | When the server refuses a model for lack of VRAM, RAM or commit, the refusal shows up in the answer with the server's numbers and a one-click retry at a context size that fits. |
| **Server panel** | A read-only side panel and full page: speed, context ring, GPU, VRAM, RAM, temperature and power. |
| **Tray** | The app lives in the Windows tray, can start with Windows, and has a small window to load, swap and unload models and to start or stop the server. |
| **Diagnostics** | Nine checks (server, scheduled tasks, monitor, keys, Node, OpenCode, adapters, memory bridge, work folder), each with its fix. |

<table>
  <tr>
    <td width="50%"><img src="docs/images/chat-llama-light.png" alt="Chat mode: Llama Chat inside the app, with a question, the collapsed reasoning and the answer"></td>
    <td width="50%"><img src="docs/images/server-panel-light.png" alt="The server panel: idle state, the loaded model and context, RAM, commit, GPU, speed, power, temperature and CPU"></td>
  </tr>
  <tr>
    <td align="center"><sub>Chat: Llama Chat inside the app, here against the test mock.</sub></td>
    <td align="center"><sub>The server panel only reads.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/settings-memory-light.png" alt="Settings, Memory: what agents may read (about you, projects, saved memories), all off, and the saved memories"></td>
    <td width="50%"><img src="docs/images/settings-diagnostics-light.png" alt="Settings, Models and agents: the diagnostics list, seven of nine checks ready, the two missing ones with a copy-command and a choose-folder button"></td>
  </tr>
  <tr>
    <td align="center"><sub>Memory: agents read nothing until you allow it, and every read is logged.</sub></td>
    <td align="center"><sub>Diagnostics: each missing piece comes with its fix.</sub></td>
  </tr>
</table>

<sub>Screenshots from the demo build, with sample data. Every UI change and its screenshot is in the [design log](design/ahri/README.md).</sub>

## How it works

```
┌──────────────────────────── IA_SH_2 (Rust, Tauri 2) ─────────────────────────────┐
│  UI: HTML/CSS/JS under a strict CSP          Chat (Llama Chat) │ Agent (ACP)      │
│                                                       │               │          │
│  Mode arbiter: one lease, FIFO queue ◄── edge status (busy, external clients)    │
│                                                       │               │          │
│  edge-client (OpenAI SSE)                    engines: one ACP session for 3      │
│                                              harnesses (OpenCode, Claude, Codex) │
│  memory: SQLite + FTS5 + audit ◄── grants over a named pipe (your user only)     │
└───────────────────────────────────────▲──────────────────────────────────────────┘
                                        │
             central-mcp.exe (MCP over stdio, read-only, a grant per call),
             started by each engine as an MCP server
                                        │
   Local AI Provider edge on 127.0.0.1:18090 (OpenAI + Anthropic APIs) → llama-swap → GPU
```

| Path | Role |
|---|---|
| [`crates/app-core`](crates/app-core) | Mode arbiter (one slot, FIFO queue), settings, model roles |
| [`crates/edge-client`](crates/edge-client) | Server client: models, streaming chat, status, telemetry, Windows credentials |
| [`crates/memory`](crates/memory) | Personal memory (SQLite + FTS5), audit log, grant channel over a named pipe |
| [`crates/engines`](crates/engines) | Long-lived ACP sessions, isolated engine launch, engine catalog |
| [`crates/mock-llm`](crates/mock-llm) | Fake LLM speaking OpenAI Chat, Anthropic Messages and OpenAI Responses, plus the server's status and telemetry |
| [`apps/central-mcp`](apps/central-mcp) | MCP bridge to the memory, read-only, one grant per call |
| [`apps/desktop`](apps/desktop) | The Tauri 2 app: real and demo backends, tray, server panel, Llama Chat host, UI |
| [`apps/spike-acp`](apps/spike-acp) | Test CLI and end-to-end engine tests |

## Testing

No test touches the GPU or the real server. Every engine and memory test runs against `mock-llm`, and every memory test uses its own pipe name.

- **Automated:** about 560 tests across the workspace, plus `clippy -D warnings` and `rustfmt`. [CI](.github/workflows/ci.yml) runs all three on Windows on every push to `main` and on pull requests. Tests that need `opencode.exe`, the ACP adapters or `central-mcp.exe` skip with a warning when the binary is missing.
- **Against real models:** a live test (`apps/desktop/src/real/tests_live.rs`, ignored by default, run only by me) drives the real app against the installed server. The latest round, with Gemma 4 12B QAT on chat and agent across all three engines, had **no failures and no security failures**: nothing was written without permission, and no memory reached the model when the grant was denied. Details in [`docs/RESULTADOS-FASE-3.md`](docs/RESULTADOS-FASE-3.md).

## Install

Download `IA_SH_2_1.0.1_x64-setup.exe` from [Releases](https://github.com/Sitr3n01/IA_SH_2/releases) and check it against `SHA256SUMS`. The installer is per-user (no admin), unsigned, and includes the app and the memory bridge.

| Needs | For |
|---|---|
| Windows 11 (WebView2 ships with it) | everything |
| [Local AI Provider](https://github.com/Sitr3n01/local-ai-provider) at `C:\IA\local-ai-v2` | chat and agent; without it the app opens and says the server is stopped |
| Node.js 22+ and the pinned ACP adapters ([`ferramentas/`](ferramentas), `scripts/instalar-ferramentas.ps1`) | the Claude and Codex engines |
| OpenCode on `PATH` | the OpenCode engine |

**Just looking?** Start it with `IA_SH_DEMO=1` for a demo backend with sample data, no network and nothing written to disk:

```powershell
$env:IA_SH_DEMO = '1'; & "$env:LOCALAPPDATA\IA_SH_2\desktop.exe"
```

The path depends on where the installer put the app.

### Build from source

Rust 1.88 or newer, MSVC target.

```powershell
cargo build -p central-mcp          # the bridge tests and the app use this binary
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
$env:IA_SH_DEMO = '1'; cargo run -p desktop
.\scripts\instalador.ps1            # NSIS installer, needs tauri-cli 2
```

Without Tauri, the UI previews in a browser: `python -I -m http.server 8766 --bind 127.0.0.1 --directory apps/desktop/ui` (it falls back to demo data).

## Releases

| Version | Date | What changed |
|---|---|---|
| [1.0.1](https://github.com/Sitr3n01/IA_SH_2/releases/tag/v1.0.1) | Dec 7, 2026 | The app icon stays sharp at small sizes: head-only frames from 16 to 48 px, and the window and tray ask Windows for the frame that matches the display scale. |
| [1.0.0](https://github.com/Sitr3n01/IA_SH_2/releases/tag/v1.0.0) | Dec 7, 2026 | First public release: chat through Llama Chat, agents over ACP, consent-gated memory, tray, server panel, diagnostics and a per-user NSIS installer. |

The full history, in Portuguese, is in [`CHANGELOG.md`](CHANGELOG.md).

## Status

Still open:

- **Qwen 4 35B-A3B** doesn't load on the official llama.cpp runtime on this GPU yet. Its contracts, agent runs and 512k-to-1M context tests are the next round.
- The **Hermes** engine is disabled: it hangs on Windows after an approved write (`IA_SH_ENABLE_HERMES=1` turns it back on).
- Windows only, tied to the Local AI Provider layout, and the UI is in Portuguese.

## Repository layout

| Path | What's there |
|---|---|
| [`apps/`](apps) | The desktop app, the `central-mcp` memory bridge and the engine test CLI |
| [`crates/`](crates) | The libraries: mode arbiter, server client, memory, engines and the mock LLM |
| [`design/`](design) | The Ahri UI guide and its screenshot log ([`design/ahri`](design/ahri/README.md)), and the Pergaminho design tokens ([`design/pergaminho`](design/pergaminho)) |
| [`docs/`](docs/README.md) | Architecture, guides, test reports and internal runbooks, with an index |
| [`scripts/`](scripts) | PowerShell: install and update, the NSIS installer, the ACP adapters, packaging and the GPU test night |
| [`ferramentas/`](ferramentas) | The pinned versions of the ACP adapters (npm lockfile) |
| [`.github/`](.github/workflows/ci.yml) | CI: formatting, clippy and tests on Windows |
| [`AGENTS.md`](AGENTS.md) | Rules, code map and commands for people and coding agents (`CLAUDE.md` points here) |

## Docs

The project docs are in Portuguese. Start with the [docs index](docs/README.md), which groups them into reference, results and internal runbooks.

- [`docs/ARQUITETURA.md`](docs/ARQUITETURA.md): decisions and architecture
- [`docs/GUIA.md`](docs/GUIA.md) and [`docs/INSTALACAO.md`](docs/INSTALACAO.md): usage, troubleshooting, install and update
- [`design/ahri/README.md`](design/ahri/README.md): the Ahri UI, every approved refinement and its screenshot
- [`CHANGELOG.md`](CHANGELOG.md)

## Security

The security model and how to report a problem privately are in [`SECURITY.md`](SECURITY.md).

## License

[Apache-2.0](LICENSE). Third-party parts keep their own licenses; see [`NOTICE`](NOTICE). The app icon is not covered by the Apache-2.0 license.
