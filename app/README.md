<p align="center">
  <img src="apps/desktop/icons/icon.png" width="112" alt="The Local AI app icon">
</p>

# Local AI: the app

**The desktop app of [Local AI](../README.md): a Windows app in Rust (Tauri 2) that puts local models, coding agents and a personal memory behind one window, with a single GPU slot, permissions that fail closed, and memory that agents read only with your consent, one read at a time.**

This is the developer guide for `app/`. The overview, the results and the security summary are in the [repository README](../README.md), and the full policy in [SECURITY.md](../SECURITY.md). Until 2026-12-08 the app was called IA_SH_2 and had its own repository.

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
| **Diagnostics** | Eight checks (server, scheduled tasks, monitor, keys, Node, the agent engines, memory bridge, work folder), each with its fix. |

<table>
  <tr>
    <td width="50%"><img src="docs/images/chat-llama-light.png" alt="Chat mode: Llama Chat inside the app answers how to run a minimal HTTP server in Go that accepts only local connections, with the collapsed reasoning, inline code and a Go code block"></td>
    <td width="50%"><img src="docs/images/agent-engines-light.png" alt="Agent mode: the model menu with the Engine submenu open, OpenCode selected, Claude Agent and Codex marked as not installed with a pointer to Models and agents, and the model, context and effort below"></td>
  </tr>
  <tr>
    <td align="center"><sub>Chat: Llama Chat inside the app, here against the test mock with a sample answer.</sub></td>
    <td align="center"><sub>Agent: engine, model, context and effort in one menu. A missing engine says where to fix it.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/server-page-light.png" alt="The server page: ready, the loaded model and context tier, cards for VRAM, physical RAM, virtual memory and GPU, then speed, context, power, temperature, CPU, disk and shared memory"></td>
    <td width="50%"><img src="docs/images/tray-light.png" alt="The tray window: ready, the loaded model with its context tier, a second model refused for lack of physical RAM (2.4 GiB short), the Unload button, the machine's VRAM, RAM and virtual memory, and Open app, Panel and Stop"></td>
  </tr>
  <tr>
    <td align="center"><sub>The server page: what the local model is using. It only reads.</sub></td>
    <td align="center"><sub>The tray: load, swap and unload models, start and stop the server.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/settings-memory-light.png" alt="Settings, Memory: the access history, with a read allowed once, a denied read, a read allowed for the session and a read denied because nobody answered, each with the tool, the agent and the time"></td>
    <td width="50%"><img src="docs/images/settings-diagnostics-light.png" alt="Settings, Models and agents: the diagnostics list, seven of eight checks ready and the agent engines missing, with an Install button"></td>
  </tr>
  <tr>
    <td align="center"><sub>Memory: every read an agent asks for is logged. No answer means deny.</sub></td>
    <td align="center"><sub>Diagnostics: each missing piece comes with its fix.</sub></td>
  </tr>
</table>

<sub>Screenshots from the demo build, with sample data. Every UI change and its screenshot is in the [design log](design/ahri/README.md).</sub>

## How it works

```
┌──────────────────────────── Local AI (Rust, Tauri 2) ────────────────────────────┐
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
   the server (../server): cia-edge on 127.0.0.1:18090 (OpenAI + Anthropic APIs) → llama-swap → GPU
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

- **Automated:** about 560 tests across the workspace, plus `clippy -D warnings` and `rustfmt`. [app-ci](../.github/workflows/app-ci.yml) runs all three on Windows on every push to `main` and on pull requests. Tests that need `opencode.exe`, the ACP adapters or `central-mcp.exe` skip with a warning when the binary is missing.
- **Against real models:** a live test (`apps/desktop/src/real/tests_live.rs`, ignored by default, run only by me) drives the real app against the installed server. The latest round, with Gemma 4 12B QAT on chat and agent across all three engines, had **no failures and no security failures**: nothing was written without permission, and no memory reached the model when the grant was denied. Details in [`docs/historico/RESULTADOS-FASE-3.md`](docs/historico/RESULTADOS-FASE-3.md).

## Install

App releases are tagged `app-v*` on [Local_AI releases](https://github.com/Sitr3n01/Local_AI/releases); the 1.0.0 and 1.0.1 installers, from before the rename, stay on the [IA_SH_2 releases](https://github.com/Sitr3n01/IA_SH_2/releases). Check an installer against `SHA256SUMS`. It is per-user (no admin), unsigned, and includes the app and the memory bridge.

**Data folders.** Settings, conversations, memory and preferences live in `%APPDATA%\app.local-ai.desktop`, and the WebView2 data (Llama Chat's conversations) in `%LOCALAPPDATA%\app.local-ai.desktop`. On its first start, the app renames the folders of the old name (`%APPDATA%\IA_SH_2` and `%LOCALAPPDATA%\app.ia-sh-2.desktop`); if the old IA_SH_2 is still open, it says so and exits.

| Needs | For |
|---|---|
| Windows 11 (WebView2 ships with it) | everything |
| The server ([`../server`](../server)) installed at `C:\IA\local-ai-v2` | chat and agent; without it the app opens and says the server is stopped |
| Node.js 22+; the app then installs the pinned engines (OpenCode and the Claude and Codex ACP adapters, [`ferramentas/`](ferramentas)) from Settings → Models and agents; in the repository, `scripts/instalar-ferramentas.ps1` | agent mode |
| OpenCode on `PATH` | the OpenCode engine |

**Just looking?** Start it with `IA_SH_DEMO=1` for a demo backend with sample data, no network and nothing written to disk:

```powershell
$env:IA_SH_DEMO = '1'; & "$env:LOCALAPPDATA\Local AI\local-ai.exe"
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

## Repository layout

| Path | What's there |
|---|---|
| [`apps/`](apps) | The desktop app, the `central-mcp` memory bridge and the engine test CLI |
| [`crates/`](crates) | The libraries: mode arbiter, server client, memory, engines and the mock LLM |
| [`design/`](design) | The Ahri UI guide and its screenshot log ([`design/ahri`](design/ahri/README.md)), and the Pergaminho design tokens ([`design/pergaminho`](design/pergaminho)) |
| [`docs/`](docs/README.md) | Architecture, guides, test reports and internal runbooks, with an index |
| [`scripts/`](scripts) | PowerShell: install and update, the NSIS installer, the ACP adapters, packaging and the GPU test night |
| [`ferramentas/`](ferramentas) | The pinned versions of the ACP adapters (npm lockfile) |

## Docs

The project docs are in Portuguese. Start with the [docs index](docs/README.md), which groups them into reference, results and internal runbooks.

- [`docs/ARQUITETURA.md`](docs/ARQUITETURA.md): decisions and architecture
- [`docs/GUIA.md`](docs/GUIA.md) and [`docs/INSTALACAO.md`](docs/INSTALACAO.md): usage, troubleshooting, install and update
- [`design/ahri/README.md`](design/ahri/README.md): the Ahri UI, every approved refinement and its screenshot
- [`CHANGELOG.md`](CHANGELOG.md)
