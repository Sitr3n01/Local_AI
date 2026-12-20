<p align="center">
  <img src="app/apps/desktop/icons/icon.png" width="112" alt="The Local AI app icon">
</p>

# Local AI

**English** · **[Português (Brasil)](README.pt-BR.md)**

**A local AI stack for Windows: a loopback-only inference server and a desktop app that put local models, coding agents and a consent-gated personal memory behind one window, without code, prompts or credentials leaving the machine.**

[![server-ci](https://github.com/Sitr3n01/Local_AI/actions/workflows/server-ci.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/server-ci.yml)
[![app-ci](https://github.com/Sitr3n01/Local_AI/actions/workflows/app-ci.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/app-ci.yml)
[![CodeQL](https://github.com/Sitr3n01/Local_AI/actions/workflows/codeql.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/codeql.yml)
[![Server release](https://img.shields.io/github/v/release/Sitr3n01/Local_AI?include_prereleases&sort=semver&label=server%20release)](https://github.com/Sitr3n01/Local_AI/releases)
[![Go](https://img.shields.io/badge/Go-1.26-00ADD8?logo=go&logoColor=white)](server/go.mod)
[![Rust](https://img.shields.io/badge/Rust-2024_edition-000000?logo=rust)](app/Cargo.toml)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](app/apps/desktop/tauri.conf.json)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%2011%20%7C%20AMD%20ROCm-0078D6?logo=windows)](#hardware-baseline)

<p align="center">
  <img src="docs/images/hero.png" width="880" alt="Local AI in agent mode, dark theme: the agent asks for permission to run cargo test --workspace, with Deny, Allow for this session and Allow once on the composer, and the server panel on the right shows the loaded model, VRAM, physical RAM, virtual memory, GPU, CPU, speed, temperature, power, shared memory and disk, and a model refused for lack of physical RAM">
  <br>
  <sub>Agent mode, dark theme: the agent asks before it runs a command, and the server panel shows what the local model is using. Demo data; the UI is in Portuguese.</sub>
</p>

## The problem

Coding harnesses like Codex, Claude Code and OpenCode send prompts to a cloud provider, and a prompt is rarely just a question. It carries source code, file trees, directory structure and tool schemas.

Pointing those harnesses at a local model looks trivial: expose an OpenAI-compatible endpoint and change the base URL. Done badly, that shim quietly brings back every risk it was meant to remove:

- it **forwards the client's bearer token** upstream, because proxies copy headers by default;
- it **falls back to the cloud** when the local model errors, so a failure silently becomes exfiltration;
- it **logs request bodies** for debugging, so prompts and credentials land in plaintext on disk;
- it **binds to `0.0.0.0`**, so every device on the network can reach the inference API.

The server in this repository is the careful version of that shim. Each of those four failures is a tested, enforced invariant here, the third one because it actually happened to the v1 prototype, and the [incident is documented in the open](server/incident-reports/2026-07-20-panel-zstd-credential-exposure.md).

And running models locally is the easy part. Living with them every day is not: a chat UI here, three agent CLIs there, each with its own config and its own idea of permissions, all competing for one GPU. Hand an agent your notes and it can read everything, all the time. The app is the front end for that: one window, one GPU slot, permissions that fail closed, and a memory that agents read only with your consent.

## What it is

Two parts in one repository, built to work together:

| Part | What it does | Where |
|---|---|---|
| **Server** | A Go control plane in front of `llama.cpp`: authentication, validation, admission by RAM, commit and VRAM, a FIFO queue, protocol adaptation (OpenAI Chat, Responses and Anthropic Messages), supervision and a browser monitor. Only an inference and admission plane: no conversation history, no prompt store, no path to any cloud provider. | [`server/`](server/) |
| **App** | A Rust desktop app (Tauri 2): chat through Llama Chat, coding agents (OpenCode, Claude Agent, Codex) over the Agent Client Protocol, a personal memory in SQLite that agents read only with your consent, and the only tray, which loads models and starts or stops the server. | [`app/`](app/) |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/architecture-dark.svg">
    <img src="docs/images/architecture-light.svg" alt="Architecture. Inside the Local AI app, which gives chat and agent one GPU slot in arrival order: the tray and server panel, Llama Chat, the agents over ACP (OpenCode, Claude Agent, Codex) and the personal memory in SQLite with FTS5 and an audit log. The app and other clients (Codex, OpenCode, Claude Local, a cloud agent with cia-mcp-inference) reach the server only on 127.0.0.1: chat, agents and clients call cia-edge on port 18090, which hands requests to llama-swap on 19292 and llama-server on ROCm. The tray loads, swaps and unloads models through cia-edge's control port 18091 and admin pipe, and reads cia-monitor on 18095; cia-mcp and cia-monitor use the same control port. Agents reach the memory only through central-mcp, a read-only bridge started over MCP stdio that asks you on every read over a named pipe. Models come from Unsloth through a promotion gate, and llama-server loads only qualified GGUF weights. cia-supervisor contains the services and restarts them with backoff; keys stay in Windows Credential Manager.">
  </picture>
  <br>
  <sub>Every hop stays on loopback, and chat and agent take turns on one GPU slot. Drawn by <a href="docs/images/architecture.py"><code>architecture.py</code></a>, in a light and a dark version.</sub>
</p>

> **Names.** The project is *Local AI*. Until 2026-12-08 the server was *Local AI Provider* and the app *IA_SH_2*, each in its own repository. Every server executable carries the `cia-` prefix, from the install root `C:\IA` (*IA* is Portuguese for *AI*). No relation to the agency.

## Results at a glance

Measured on the [hardware below](#hardware-baseline). Every row links to the versioned evidence it comes from; the [evidence index](docs/EVIDENCE.md) lists each figure with its date and where its raw data is.

| Measure | Result | Evidence |
|---|---|---|
| Live app round | Gemma 4 12B QAT on chat and agent, through the edge, across OpenCode, Claude Agent and Codex: **22 passed, 0 failed**, 6 inconclusive on the model's own choices, and **no security failure**. Nothing was written without permission, and no memory reached the model when the grant was denied | [App phase 3](app/docs/historico/RESULTADOS-FASE-3.md) |
| Long context, Qwen 4 35B-A3B | Planted-fact retention **12/12** at 512k (UD-IQ3_XXS) and at 256k, 512k and **1M** tokens (UD-IQ1_M), on a 16 GB card | [Model promotion](server/docs/MODEL_PROMOTION.md#definitive-roster-2026-12-08) |
| Long context, Gemma 4 12B QAT | Retention **12/12** with about 470k tokens in its 512k tier (YaRN over the trained 256k), at 10.6 GiB of VRAM; **59/60** up to 240k in its 256k window | [Model promotion](server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) · [Final roster](server/docs/history/reports/FINAL-ROSTER-20260825.md#retention-up-the-ramp) |
| Decode | One runtime for the three models: **65.5 tok/s** for Gemma and **80.6 tok/s** for gpt-oss at 16k occupancy; **35 tok/s** (UD-IQ1_M) and **28 tok/s** (UD-IQ3_XXS) for Qwen 4 at 32k and 128k, with part of the experts on the CPU | [Model promotion](server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| Contracts | Tools **9/9** for Gemma and each Qwen 4 file and **8/9** for gpt-oss (its one miss comes from the GGUF template and disappears through the edge); image input and JSON schema output pass on all three | [Model promotion](server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| Edge overhead | p95 of **18.2 ms** over 30 short, warm request pairs, against a 50 ms gate; throughput difference −0.085%, within noise | [Readiness review](server/docs/history/reports/2026-10-01-deploy-readiness.md#evidence-completed-in-this-review) |
| Tests (2026-12-12) | Server: **915** Go tests and subtests on Windows, the race detector on Linux, the PowerShell self-tests under pwsh and Windows PowerShell 5.1. App: **592** tests, the engine and permission tests included, run against `mock-llm` with the pinned engines installed; `clippy -D warnings`, `rustfmt`, `cargo-deny` | [server-ci](.github/workflows/server-ci.yml) · [app-ci](.github/workflows/app-ci.yml) |
| Earlier rosters (retired) | Qwen3.6 35B-A3B: **120/120** recall to 240k tokens at 50.4 and 32.9 tok/s; Codex fixing a failing Go test in **114 s** on the October profile; 27 and 28 protocol contract checks; reproducible edge builds | [Evidence index](docs/EVIDENCE.md#earlier-rosters-retired) |

## The server

<p align="center">
  <img src="server/docs/images/monitor-overview.png" width="880" alt="The cia-monitor page, idle: the next model and whether it fits, the VRAM, RAM, commit and GPU it would use, then speed, context, power, temperature, CPU, disk and shared memory, recent requests and the timeline">
  <br>
  <sub>The browser monitor, idle, replaying a sample snapshot (no server or model was touched): the badges say whether the next model fits in VRAM, RAM and commit right now. The UI is in Portuguese.</sub>
</p>

A Go control plane in front of `llama.cpp`, plus the Windows plumbing needed to run it as a real, supervised service:

| Concern | Owner |
|---|---|
| Agent loop, context, tool execution, retries | **The harness**, never this server |
| AuthN/Z, validation, queueing, cancellation, protocol adaptation | `cia-edge` |
| Lazy model start, one-model lifecycle, idle unload | `llama-swap` |
| Token generation | `llama-server` on AMD ROCm |
| Credential storage, process containment, restart backoff | `cia-supervisor` + Windows Credential Manager |

The deliberate scope limit is the point: this is an **inference and admission-control plane**, not an agent framework. It has no conversation history, no prompt store, no model chooser, and no network path to any cloud provider.

### Architecture

The [diagram above](#what-it-is) draws the whole path. Ports are the canary deployment's; the final deployment uses `8090`, `8091` and `9292`. Requests enter on loopback only. The edge strips the client's `Authorization` header, validates the payload against a route-specific contract, injects a *separate* router credential, and streams upstream bytes back incrementally with cancellation propagation. An unknown route, unknown model, unsupported encoding, or malformed tool shape **fails closed**: there is no second opinion to fall back to.

Full detail: [Architecture](server/docs/ARCHITECTURE.md) · [Threat model](server/docs/THREAT_MODEL.md) · [Runbook](server/docs/RUNBOOK.md) · [Tuning](server/docs/TUNING.md) · [ADRs](server/docs/adr/README.md)

### Components

| Executable | Purpose | Exposure |
|---|---|---|
| `cia-edge` | Data + control plane: auth, validation, queue, streaming | `127.0.0.1:18090` / `:18091` (canary); `:8090` / `:8091` (final) |
| `cia-supervisor` | Job Object containment, 1–15 min exponential restart backoff | Scheduled-task action |
| `cia-tray` | Headless helper since [ADR 0030](server/docs/adr/0030-the-desktop-app-is-the-only-tray.md): `-diagnose` prints a status snapshot, `-claude-open` and `-claude-local` open Claude Desktop, and with no flags it starts the router and edge tasks. The app's tray replaced its window | Command line; the old logon entry |
| `cia-monitor` | Browser monitor: request phase, tokens/s, GPU, RAM, commit; load/unload a model behind a native confirmation | `127.0.0.1:18095` (canary) / `:8095` (final) |
| `cia-credential` | Windows Credential Manager helper | Local process only |
| `cia-mcp` | Read-only operational MCP (5 side-effect-free tools) | Harness stdio |
| `cia-mcp-inference` | One stateless, text-only tool a cloud coding agent can use to hand a subtask to the local model | Harness stdio |
| `cia-mcp-admin` | Lifecycle administration MCP | **Not registered by default** |
| `cia-mcp-smoke` | Live probe of the installed `cia-mcp-inference`: MCP handshake, single-tool surface, exact synthetic marker; metadata-only report | Operator; launches the MCP server as a stdio child |
| `cia-manifest` | JSON Schema validation of the versioned model manifest | Operator / CI |

### Model roster

The owner fixed the roster on 2026-12-08: three models, four profiles, on one runtime since the validation night of 2026-12-09. A client picks one by model id; the edge picks the context tier that fits and refuses what does not fit in memory, and switching is a model swap in llama-swap, not a reconfiguration.

| Model id | Weights | Context tiers | Max output | Job | State |
|---|---|---|---:|---|---|
| **`gemma4-12b-qat-ud-q4xl-256k`** | Gemma 4 12B QAT UD-Q4_K_XL | 32k, 256k; 512k experimental | 8k | **Public model**, the default for chat and agent: Responses, tools, reasoning, images and JSON output | `candidate` |
| `qwen4-35b-a3b-iq3xxs-512k` | Qwen 4 35B-A3B UD-IQ3_XXS (MoE, 3B active) | 32k to 512k | 16k | Long context, quality; images and JSON output | `candidate` |
| `qwen4-35b-a3b-iq1m-512k` | Qwen 4 35B-A3B UD-IQ1_M (MoE, 3B active) | 32k to 512k; 1M experimental | 16k | Long context, faster; the only 1M tier; images and JSON output | `candidate` |
| `gptoss-20b-mxfp4-128k` | gpt-oss 20B MXFP4 (MoE, 3.6B active) | 32k; 128k and 256k experimental | 8k | Alternative for chat and agent, with reasoning and JSON output | `candidate` |

A capability is on only with recorded evidence. Gemma's Responses, tools and reasoning come from its contracts; images and JSON schema output come from the contracts of 2026-12-09, with the image check and the projector loaded. The Qwen 4 files and gpt-oss do not declare tools yet: the edge refuses them, and the Responses route, until the round trip through the edge passes on the deployed runtime. Vision ([ADR 0029](server/docs/adr/0029-vision-projector-and-capability.md)) loads each model's projector: on the GPU for the Qwen 4 UD-IQ3_XXS, in host memory for Gemma and for the UD-IQ1_M, whose 1M tier would not fit with it.

The thinking models carry `reasoning_budget: 6144` under the server's output ceiling (`n_predict`). That is not decoration: without the budget, a thinking model can spend its whole allowance reasoning and return an empty answer, as measured on the hardest coding tasks. gpt-oss's `high` effort is experimental for the same reason: in the reasoning probe it spent its whole 8192-token budget and gave no answer.

The base profiles use Unsloth `b13042-mix` for ROCm. The official b12973 ZIP lacked `hipblas.dll` and listed no GPU. On the reference machine b13042 matched the older Gemma and gpt-oss runtimes in every suite and improved decode from 58.8 to 65.5 tok/s for Gemma and from 75.1 to 80.6 for gpt-oss. A runtime change invalidates qualification, so Gemma remains a candidate until its live app run is repeated. The Qwen 4 base profiles keep 24 expert layers on the CPU for UD-IQ1_M and 30 for UD-IQ3_XXS at 32k and 128k. From 256k up all 40 stay on the CPU.

The proposed canary also has [seven Qwen 4 alternatives at 32k](server/docs/experimental/32k-inference-2026-12-18.md#runtime-selection-after-the-trials) on `b13171-mix`. The edge chooses a split based on available memory and keeps the current process while the conversation fits. The direct measurements predate integration of the second build. End-to-end validation is pending.

Outside the roster, the Gemma 4 12B Uncensored (refusals removed; in the agent too since 2026-12-10, once its tools pass through the edge) stays a canary candidate, and the Gemma 4 12B Coding-Monkey (a coding LoRA) was retired on 2026-12-09. The earlier profiles (the October Qwen3.8 27B Deep and Agent, the Qwen3.6 35B-A3B Huge, and the candidates of 2026-11-28) are `retired`; their evidence stays in [the reports](server/docs/history/reports/).

<details>
<summary>Screenshot: the model cards in the monitor, with capability flags and admission</summary>
<br>
<img src="server/docs/images/monitor-models.png" width="880" alt="The monitor's Models tab: the canary models with their physical RAM verdicts, Gemma 4 12B QAT selected with its capabilities and requirements, and what holds the machine's VRAM and RAM; the Qwen 4 35B-A3B UD-IQ3_XXS card is refused for insufficient physical RAM">
<br>
<sub>From the same sample snapshot, with the canary manifest. Admission control at work: the Qwen 4 35B-A3B UD-IQ3_XXS asks for 18.1 GiB of physical RAM with 16.2 GiB free, so the edge refuses to load it rather than let it page.</sub>
</details>

Details, measured evidence and known limitations: [Model promotion](server/docs/MODEL_PROMOTION.md#definitive-roster-2026-12-08), [the night of 2026-12-09](server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) and the app's [phase 3 results](app/docs/historico/RESULTADOS-FASE-3.md).

### Model promotion gate

Models do not become available by existing on disk. They move through an explicit state machine:

```text
candidate ──▶ qualified ──▶ enabled ──▶ retired
    ▲             │
    └─────────────┘  regression requires requalification
```

`candidate` runs only on canary ports. Reaching `qualified` requires immutable SHA-256 hashes, license and provenance records, protocol contract tests, measured RAM/commit/VRAM envelopes, failure-recovery evidence, and soak results. The production config generator **refuses to emit a `candidate` model**; see [Model promotion](server/docs/MODEL_PROMOTION.md).

### Operator interfaces

**Browser monitor (`cia-monitor`).** A loopback page that shows, every second, what the server is doing (the request's phase, tokens per second, time to first token, cache reuse and context fill) alongside GPU, power, VRAM, CPU, RAM, commit and disk. It also sees other local model servers (LM Studio, Ollama, standalone llama.cpp) without depending on the edge, and it can load or unload a model only after a native Windows confirmation the page cannot reach. It holds no credential. Details: [Monitor](server/docs/MONITOR.md) · [ADR 0019](server/docs/adr/0019-browser-monitor.md) · [ADR 0020](server/docs/adr/0020-monitor-describes-the-machine.md).

**The app's tray.** It loads, switches and unloads models, starts and stops the server and opens Claude Local beside the signed-in Claude Desktop; its server panel reads the monitor. The old `cia-tray` window is gone ([ADR 0030](server/docs/adr/0030-the-desktop-app-is-the-only-tray.md)), and the app owns the logon entry ([ADR 0028](server/docs/adr/0028-ia-sh-2-owns-the-logon-entry.md)). See [Claude Desktop](server/docs/CLAUDE_DESKTOP.md).

**Harness integrations.** Templates for Codex, OpenCode and Unsloth live under [`server/integrations/`](server/integrations/) and contain no secrets. Codex keeps its normal OpenAI login untouched: local access is an explicitly selected profile, with endpoint and model pinned at CLI precedence, so a repository-level config cannot silently redirect a session the user asked to keep local.

## The app

<table>
  <tr>
    <td width="50%"><img src="app/docs/images/chat-llama-light.png" alt="Chat mode: Llama Chat inside the app answers how to run a minimal HTTP server in Go that accepts only local connections, with the collapsed reasoning, inline code and a Go code block"></td>
    <td width="50%"><img src="app/docs/images/agent-engines-light.png" alt="Agent mode: the model menu with the Engine submenu open, OpenCode selected, Claude Agent and Codex marked as not installed with a pointer to Models and agents, and the model, context and effort below"></td>
  </tr>
  <tr>
    <td align="center"><sub>Chat: Llama Chat inside the app, here against the test mock with a sample answer.</sub></td>
    <td align="center"><sub>Agent: engine, model, context and effort in one menu. A missing engine says where to fix it.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="app/docs/images/server-page-light.png" alt="The server page: ready, the loaded model and context tier, cards for VRAM, physical RAM, virtual memory and GPU, then speed, context, power, temperature, CPU, disk and shared memory"></td>
    <td width="50%"><img src="app/docs/images/tray-light.png" alt="The tray window: ready, the loaded model with its context tier, a second model refused for lack of physical RAM (2.4 GiB short), the Unload button, the machine's VRAM, RAM and virtual memory, and Open app, Panel and Stop"></td>
  </tr>
  <tr>
    <td align="center"><sub>The server page: what the local model is using. It only reads.</sub></td>
    <td align="center"><sub>The tray: load, swap and unload models, start and stop the server.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="app/docs/images/settings-memory-light.png" alt="Settings, Memory: the access history, with a read allowed once, a denied read, a read allowed for the session and a read denied because nobody answered, each with the tool, the agent and the time"></td>
    <td width="50%"><img src="app/docs/images/settings-diagnostics-light.png" alt="Settings, Models and agents: the diagnostics list, seven of eight checks ready and the agent engines missing, with an Install button"></td>
  </tr>
  <tr>
    <td align="center"><sub>Memory: every read an agent asks for is logged. No answer means deny.</sub></td>
    <td align="center"><sub>Diagnostics: each missing piece comes with its fix.</sub></td>
  </tr>
</table>

<sub>Screenshots from the demo build, with sample data. Every UI change and its screenshot is in the [design log](app/design/ahri/README.md).</sub>

The app talks to the server and keeps four promises:

- **One GPU, one slot.** Chat and agent never run at the same time. They share one first-come, first-served queue, and the UI shows who holds the slot and your place in line.
- **Agents ask first.** The agent opens in the permission mode you chose next to the folder (Ask, Accept edits, Plan or Full control). If an engine doesn't offer that mode, the turn fails instead of running in a looser one.
- **Memory is yours.** Profile, projects and saved memories live in a local SQLite database. An agent reads them only through a bridge that asks you on **every** read. An error, a timeout or a wrong token all count as "deny".
- **Secrets stay put.** Server keys live in Windows Credential Manager and are never printed, logged or written to disk. The app never uses a claude.ai login.

### What it does

| | |
|---|---|
| **Chat** | Talks straight to the local server. The chat UI is [Llama Chat](app/apps/desktop/llama-chat/ORIGEM.md), the web UI of `llama-server`, served by the app, themed like the rest of it, translated to Portuguese and wired to the same GPU slot and model preferences. Photos and videos attach to models that read images. Web search goes through Exa, off until you turn it on in Settings → Chat. |
| **Agent** | Runs ready-made coding harnesses over the [Agent Client Protocol](https://agentclientprotocol.com): **OpenCode**, **Claude Agent** and **Codex**, switchable from the model menu. Each engine runs with its own config folder and never sees your credentials. For Claude Agent, the app imports only your skills, hooks and `CLAUDE.md` (a switch in Settings). |
| **Projects** | A project is a folder on disk. Its conversations live under it in the sidebar, and the agent works inside it. |
| **Status line** | While an answer shows nothing new, one quiet line says what the server is doing: loading the model (with a percentage), reading the context, thinking, or queued. |
| **"Doesn't fit right now"** | When the server refuses a model for lack of VRAM, RAM or commit, the refusal shows up in the answer with the server's numbers and a one-click retry at a context size that fits. |
| **Server panel** | A side panel and a full page: speed, context ring, GPU, VRAM, RAM, temperature and power. The side panel's eject button takes the loaded model out of memory. |
| **Tray** | The app lives in the Windows tray, can start with Windows, and has a small window to load, swap and unload models and to start or stop the server. |
| **Diagnostics** | Eight checks (server, scheduled tasks, monitor, keys, Node, the agent engines, memory bridge, work folder), each with its fix. |

### How it works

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
   the server (server/): cia-edge on 127.0.0.1:18090 (OpenAI + Anthropic APIs) → llama-swap → GPU
```

| Path | Role |
|---|---|
| [`app/crates/app-core`](app/crates/app-core) | Mode arbiter (one slot, FIFO queue), settings, model roles, data folders |
| [`app/crates/edge-client`](app/crates/edge-client) | Server client: models, streaming chat, status, telemetry, Windows credentials |
| [`app/crates/memory`](app/crates/memory) | Personal memory (SQLite + FTS5), audit log, grant channel over a named pipe |
| [`app/crates/engines`](app/crates/engines) | Long-lived ACP sessions, isolated engine launch, engine catalog |
| [`app/crates/mock-llm`](app/crates/mock-llm) | Fake LLM speaking OpenAI Chat, Anthropic Messages and OpenAI Responses, plus the server's status and telemetry |
| [`app/apps/central-mcp`](app/apps/central-mcp) | MCP bridge to the memory, read-only, one grant per call |
| [`app/apps/desktop`](app/apps/desktop) | The Tauri 2 app: real and demo backends, tray, server panel, Llama Chat host, UI |
| [`app/apps/spike-acp`](app/apps/spike-acp) | Test CLI and end-to-end engine tests |

## Security invariants

Enforced in code and asserted by tests, not just documented:

| Invariant | How it is enforced |
|---|---|
| Every listener is literal loopback | Config rejects `0.0.0.0`, `::`, and LAN addresses; the installation audit inspects live listeners |
| Client credentials never reach the model | The edge removes `Authorization` and cookies; verified against a fake upstream in integration tests |
| Three independent secrets | Distinct inference / admin / router credentials in Windows Credential Manager |
| No cloud fallback, ever | No remote upstream is reachable; route + model allowlists; outbound firewall deny rules |
| Logs are metadata-only | Request ID, method, sanitized route, status, latency. Never prompts, bodies, headers, or tokens |
| Bounded decompression | 16 MiB wire / 64 MiB decoded / 100:1 expansion ceiling on identity, gzip, and zstd |
| Bounded concurrency | Defaults: one active inference and up to 16 queued, served in arrival order; the wait is 120 s, or 900 s for long-running agent clients such as Eigent. Overflow or timeout returns `429` with a `Retry-After` computed from queue position and recent service time. Bounded body reading happens before the wait and has its own concurrency limit |
| Direct model access is authenticated | `llama-server` requires the router key file; unauthenticated inference on the dynamic port returns `401` |
| No secrets on command lines | The supervisor injects them into a process-local environment allowlist |
| Agent permissions fail closed | The app opens each session in the permission mode the owner chose; if the engine does not offer it, the turn fails. Outside that mode, no path approves an action by itself |
| Memory reads need a grant every time | The memory bridge asks on every call, over a named pipe only your user can open; an error, a timeout or a wrong token mean "deny", and every read goes to an audit log |
| Engines run isolated | Each engine gets its own config home and never reads your credentials; the app never uses a claude.ai login |
| Nothing sensitive in Git | CI rejects tracked binaries and weights; Gitleaks scans the full history |

The privilege split is deliberate at every layer: the control plane is a separate listener from the data plane, the administrative MCP is a **separate executable that is never registered by default**, and the periodic status poll is unauthenticated and sanitized, so a loopback impostor has no unattended capture path.

The full model, and how to report a problem privately: [SECURITY.md](SECURITY.md).

## Project status

**Server: v2 canary; production promotion is intentionally blocked.** The edge, MCP servers, manifest, lifecycle router, credential helper, supervisor, monitor, deployment scripts, tests and documentation are implemented and pass CI. Canary validation covered native Responses, true SSE streaming, Chat Completions, zstd, function calling, queue overflow, cancellation, TTL/unload, MCP discovery, router/edge restart, and Job Object containment. The [2026-10-01 readiness review](server/docs/history/reports/2026-10-01-deploy-readiness.md) fixed launchers, protocol contracts and memory admission during model swaps, and qualified capabilities only on recorded contract evidence.

Still open:

- **Production artifact qualification and publication** into the protected store. Today the roster runs on the canary deployment.
- **The live app run on the `b13042-mix` runtime**, deployed on 2026-12-09, through the edge, for the three models and the Uncensored's contract. After it, Gemma can go back to `enabled` and tools can turn on for Qwen 4 and gpt-oss.
- What was measured but not deployed: Qwen 4 MTP, a higher admission ceiling, "dedicated" profiles ([Measured, not deployed](server/docs/experimental/MEASURED-NOT-DEPLOYED.md)).
- Windows only, on the reference AMD card, and the app's UI is in Portuguese.

The owner explicitly waived the 72-hour soak in the October review. It is recorded as `waived`, not as evidence of long-run stability. See [Model promotion](server/docs/MODEL_PROMOTION.md).

## Hardware baseline

| Part | Spec |
|---|---|
| GPU | AMD Radeon RX 9070 XT, 16 GB (gfx1201), ROCm |
| CPU | AMD Ryzen 7 7700X, 8 cores / 16 threads |
| Memory | 32 GB DDR5-6000 |
| OS | Windows 11 Pro |

The runtime is pinned by measured SHA-256 rather than by its directory label, because vendor archive names have proven unreliable as version identity. On a 16 GB card the Qwen 4 35B-A3B keeps part or all of its expert layers on the CPU, trading speed for context: about 35 tok/s with the UD-IQ1_M and 28 tok/s with the UD-IQ3_XXS at 32k and 128k. Methodology and recorded results: [Benchmarks](server/docs/BENCHMARKS.md) and the [qualification campaign](server/docs/history/reports/QUALIFICATION-CAMPAIGN-20260823.md).

## Getting started

**To install and use Local AI, follow the [installation guide](docs/guide/INSTALL.md)**, then [Use](docs/guide/USE.md) and [Troubleshooting](docs/guide/TROUBLESHOOTING.md) (also [in Portuguese](docs/guide/INSTALL.pt-BR.md)). This section is for building and testing from source.

### Prerequisites

| Needs | For |
|---|---|
| Windows 11 and PowerShell 5.1 or later (WebView2 ships with Windows 11) | everything |
| Go 1.26.12 or later ([`server/go.mod`](server/go.mod) sets the toolchain floor; CI resolves its version from that file) | the server |
| An AMD Radeon RX 9070-class GPU (16 GB); `Get-V2Prerequisites.ps1` fetches the pinned ROCm runtime, `llama-swap` and the models, each checked by SHA-256 | serving models ([Install](docs/guide/INSTALL.md#the-server)) |
| Node.js 20.19 or later | only the monitor page's lint and DOM tests |
| Rust 1.88 or newer, MSVC target | the app |
| Node.js 22+; the app then installs the pinned engines (OpenCode and the Claude and Codex ACP adapters, [`app/ferramentas/`](app/ferramentas)) from Settings → Models and agents | agent mode |

### Server: build and test

```powershell
cd server
go test ./...
go vet ./...
go build -trimpath -o bin/cia-edge.exe ./cmd/cia-edge
go build -trimpath -o bin/cia-monitor.exe ./cmd/cia-monitor

# Monitor page lint and DOM tests
cd frontend; npm ci; npm run lint:monitor; npm run test:monitor
```

The remaining binaries follow the same pattern under `./cmd/`. The race detector needs cgo, so CI runs `go test -race ./...` on Linux, where build tags leave out the Windows-only code; on Windows, run it under WSL or with `CGO_ENABLED=1` and a C compiler on `PATH`. These builds are disposable developer outputs: deployment uses the staged, hash-reviewed path described in the [Runbook](server/docs/RUNBOOK.md).

```powershell
.\bin\cia-monitor.exe -open                      # canary: http://127.0.0.1:18095
.\bin\cia-monitor.exe -environment final -open   # final:  http://127.0.0.1:8095
```

### Server: deploy

Scripts preview by default; mutation is always a separate, explicit invocation. From `server/`:

```powershell
# Validate tracked model and harness metadata
.\scripts\v2\Test-V2Manifest.ps1
.\scripts\v2\Test-V2HarnessConfig.ps1

# Initialize only missing secrets; existing credentials are preserved
.\scripts\v2\Initialize-V2Secrets.ps1 -Apply

# Preview, then generate the canary deployment
.\scripts\v2\New-V2Config.ps1 -Environment Canary
.\scripts\v2\New-V2Config.ps1 -Environment Canary -Apply
```

The whole first installation, downloads and approvals included, is [step by step in the installation guide](docs/guide/INSTALL.md#the-server).

### App: install

Download the installer from the [releases](https://github.com/Sitr3n01/Local_AI/releases) (tags `app-v*`, from 1.1.0; the 1.0.x installers, from before the rename, stay on the [IA_SH_2 releases page](https://github.com/Sitr3n01/IA_SH_2/releases)). CI builds it from the tag with a pinned `tauri-cli` and attests its provenance; check it against `SHA256SUMS`. It is per-user (no admin), unsigned, and includes the app and the memory bridge; the agent engines install from the app. Chat and agent need the server installed at `C:\IA\local-ai-v2`; without it the app opens and says the server is stopped.

**Data folders.** Settings, conversations, memory and preferences live in `%APPDATA%\app.local-ai.desktop`, and the WebView2 data (Llama Chat's conversations) in `%LOCALAPPDATA%\app.local-ai.desktop`. On its first start, the app renames the folders of the old name (`%APPDATA%\IA_SH_2` and `%LOCALAPPDATA%\app.ia-sh-2.desktop`); if the old IA_SH_2 is still open, it says so and exits.

**Just looking?** Start it with `IA_SH_DEMO=1` for a demo backend with sample data, no network and nothing written to disk:

```powershell
$env:IA_SH_DEMO = '1'; & "$env:LOCALAPPDATA\Local AI\local-ai.exe"
```

The path depends on where the installer put the app.

### App: build from source

```powershell
cd app
cargo build -p central-mcp          # the bridge tests and the app use this binary
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
$env:IA_SH_DEMO = '1'; cargo run -p desktop
.\scripts\instalador.ps1            # NSIS installer, needs tauri-cli 2.13.0
```

Without Tauri, the UI previews in a browser: `python -I -m http.server 8766 --bind 127.0.0.1 --directory apps/desktop/ui` from `app/` (it falls back to demo data).

## Engineering practices

**Testing.** The server's Go suite covers credentials, body limits, queueing, cancellation, model capabilities, protocol adaptation, and negative authorization paths; transport tests use disposable Windows pipes. In the app, no test touches the GPU or the real server: every engine and memory test runs against `mock-llm`, and every memory test uses its own pipe name. Tests that need `opencode.exe`, the ACP adapters or `central-mcp.exe` skip with a warning when the binary is missing. A live test (`app/apps/desktop/src/real/tests_live.rs`, ignored by default, run only by the owner) drives the real app against the installed server.

**CI.** [server-ci](.github/workflows/server-ci.yml) validates PowerShell and harness templates; Go with formatting, vet, [Staticcheck](https://staticcheck.dev/), [govulncheck](https://go.dev/blog/govulncheck) and a [CycloneDX SBOM](https://cyclonedx.org/); races in the portable core; fork provenance; secrets with [Gitleaks](https://github.com/gitleaks/gitleaks) over the full history; and the monitor page's lint and DOM tests. A dedicated step fails the build if a `.gguf`, `.safetensors`, `.exe`, or archive is ever tracked. [app-ci](.github/workflows/app-ci.yml) runs `rustfmt`, `clippy -D warnings` and the tests on Windows. [CodeQL](.github/workflows/codeql.yml) analyzes the Go, Rust, JavaScript, Python and workflow code, and Dependabot keeps the pinned modules, crates and actions current. All seven checks are required on `main`.

**Qualified capabilities.** Before a request takes the inference slot, the edge checks the route and the features it asks for (Responses, streaming, tools, structured output, reasoning, images) against the model's qualified `capabilities` in the manifest. An unqualified feature is refused with `400 unsupported_feature` on the OpenAI routes and `invalid_request_error` on `/v1/messages`; an edge route's existence never qualifies a model.

**Decision records.** The [ADRs](server/docs/adr/README.md) document the *why* behind the server's architecture: admission, manifest and promotion, artifact security, offload, the browser monitor, the local Claude instance, and the app as the only tray. The app's decisions are in [ARQUITETURA](app/docs/ARQUITETURA.md) and the approved UI in the [Ahri design log](app/design/ahri/README.md).

**Reproducibility.** Direct and transitive Go modules are pinned, and so are the app's crates (`Cargo.lock`) and ACP adapters (`package-lock.json`). Deployment never copies from the worktree: release candidates build into a staging area, are reviewed by SHA-256, then install atomically into a protected directory.

**Preview-first operations.** The PowerShell deployment scripts in [server/scripts/v2](server/scripts/v2/) preview by default; changes require an explicit `-Apply`, and the Start-V2 launchers start a process only with `-Run`. Firewall and ACL changes additionally require an elevated shell and write a pre-change SDDL recovery record. `New-V2ClientCatalogs.ps1` is not a deployment script: it rewrites the tracked client catalogs directly.

## Releases

Server releases are tagged `server-v*` and carry the Windows binaries, an SBOM and `SHA256SUMS`; the earlier ones keep their `v2.0.0-canary.N` tags. App releases are tagged `app-v*` and carry the installer, `SHA256SUMS` and a build provenance attestation. The raw benchmark data is the [evidence archive](https://github.com/Sitr3n01/Local_AI/releases/tag/evidence-2026-12).

| App version | Date | What changed |
|---|---|---|
| [1.2.0](https://github.com/Sitr3n01/Local_AI/releases/tag/app-v1.2.0) | Dec 12, 2026 | Fixes and tidying from the first real use. Photos in Llama Chat stop counting as millions of tokens, Llama Chat settings save as you type, and the settings are six pages (Preferências is now Geral). The agent marks models without server tools, the model menu uses short names, and the server panel and tray are clearer. The installer ships the third-party licenses. |
| [1.1.2](https://github.com/Sitr3n01/Local_AI/releases/tag/app-v1.1.2) | Dec 10, 2026 | Fixes from the first real use: the chat scrolls again, Llama Chat no longer falls back to the custom interface by itself, the token badges stop copying on click and use one number format, web search is off by default. New: an eject button in the server panel and the theme button in Llama Chat's sidebar. |
| [1.1.1](https://github.com/Sitr3n01/Local_AI/releases/tag/app-v1.1.1) | Dec 10, 2026 | The agent engines updated: OpenCode 1.19.6, the Claude adapter 0.115.0 and the Codex adapter 2.13.0. The diagnostic offers **Instalar** to anyone on the 1.1.0 engines, and it now checks the version of the OpenCode in the app's folder too. |
| [1.1.0](https://github.com/Sitr3n01/Local_AI/releases/tag/app-v1.1.0) | Dec 9, 2026 | The launch: the agent engines install from the app, no setup reminders on the home screen, Hermes removed, `local-ai.exe` with an uninstaller that turns off the Windows startup entry, loopback-only server clients, and the app now lives in this repository. |
| [1.0.1](https://github.com/Sitr3n01/IA_SH_2/releases/tag/v1.0.1) | Dec 7, 2026 | The app icon stays sharp at small sizes: head-only frames from 16 to 48 px, and the window and tray ask Windows for the frame that matches the display scale. |
| [1.0.0](https://github.com/Sitr3n01/IA_SH_2/releases/tag/v1.0.0) | Dec 7, 2026 | First public release: chat through Llama Chat, agents over ACP, consent-gated memory, tray, server panel, diagnostics and a per-user NSIS installer. |

The full histories are in [`CHANGELOG.md`](CHANGELOG.md), [`server/CHANGELOG.md`](server/CHANGELOG.md) and [`app/CHANGELOG.md`](app/CHANGELOG.md) (in Portuguese).

## Repository layout

| Path | What's there |
|---|---|
| [`server/`](server/) | The inference server, documented in English (map below) |
| [`app/`](app/) | The desktop app, documented in Portuguese (map below) |
| [`.github/`](.github/) | `server-ci`, `app-ci`, CodeQL, the server and app releases, Dependabot, issue and pull request templates |
| [`SECURITY.md`](SECURITY.md) · [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Security policy, how changes are made, code of conduct |

```
server/
  cmd/               one directory per Go executable (edge, supervisor, monitor, MCP servers, the
                     headless cia-tray helper, tooling)
  internal/          Go packages: edge, adminpipe, credential, supervisor, monitor, panel,
                     MCP servers, claudedesktop, manifestvalidator, rotatelog
  config/            versioned model manifest + JSON Schema (source of truth), llama-swap template,
                     edge settings reference (read by no program), chat-template override
                     procedure (no overrides in use)
  scripts/v2/        PowerShell deployment scripts (preview-first; -Apply to mutate, -Run for the
                     Start-V2 launchers), qualification and measurement drivers, client-catalog
                     generator (writes directly); Python eval/
  integrations/      Codex and OpenCode launchers and profile templates; MCP inference
                     bridge registration notes (secret-free)
  frontend/          the monitor page's lint and DOM tests (Node; nothing here is built or shipped)
  docs/              architecture, threat model, runbook, benchmarks, promotion, tuning, monitor,
                     Claude Desktop, ADRs, reports, images
  incident-reports/  sanitized v1 credential-exposure record
  benchmarks/        recorded model benchmark and qualification evidence (synthetic inputs only)

app/
  apps/              the desktop app, the central-mcp memory bridge and the engine test CLI
  crates/            the libraries: mode arbiter, server client, memory, engines and the mock LLM
  design/            the Ahri UI guide and its screenshot log, and the Pergaminho design tokens
  docs/              architecture, guides, test reports and internal runbooks, with an index
  scripts/           PowerShell: install and update, the NSIS installer, the ACP adapters,
                     packaging and the GPU test night
  ferramentas/       the pinned versions of the ACP adapters (npm lockfile)
```

## Documentation

| Guides | Contents |
|---|---|
| [Install](docs/guide/INSTALL.md) · [Use](docs/guide/USE.md) · [Troubleshooting](docs/guide/TROUBLESHOOTING.md) | The server and the app, step by step, for someone new to the project (also in Portuguese) |
| [Evidence](docs/EVIDENCE.md) | Every published figure, its date, its source and its raw data |
| [docs/README.md](docs/README.md) | Where everything is: current, experimental and history |

| Server (English) | Contents |
|---|---|
| [Architecture](server/docs/ARCHITECTURE.md) | Component contracts, state machine, failure behavior, architectural invariants |
| [Threat model](server/docs/THREAT_MODEL.md) | Assets, trust boundaries, threat/control/verification matrix, residual risks |
| [Runbook](server/docs/RUNBOOK.md) | Operational procedures and rollback boundaries |
| [Model promotion](server/docs/MODEL_PROMOTION.md) | Qualification criteria, gate enforcement and the roster |
| [Benchmarks](server/docs/BENCHMARKS.md) | Measurement methodology and evidence format |
| [Tuning](server/docs/TUNING.md) | Bottleneck diagnosis and the memory-bandwidth ceiling |
| [Monitor](server/docs/MONITOR.md) | What the browser monitor shows, where each number comes from, and its controls |
| [Claude Desktop](server/docs/CLAUDE_DESKTOP.md) | Claude Desktop's third-party-inference client contract; the local instance beside the signed-in one |
| [ADRs](server/docs/adr/README.md) | Architecture decision records, with an index and the status vocabulary |
| [Experimental](server/docs/experimental/MEASURED-NOT-DEPLOYED.md) | Measured but not deployed: MTP, the real VRAM ceiling, dedicated profiles |
| [History](server/docs/history/reports/) | Dated canary validations, qualification campaigns, audits, and readiness reviews |
| [docs/README.md](server/docs/README.md) | The index of everything under `server/docs/` |

| App (Portuguese) | Contents |
|---|---|
| [Arquitetura](app/docs/ARQUITETURA.md) | Decisions and architecture |
| [Instalação](app/docs/INSTALACAO.md) | Building from source: a development install, rolling back, the installer |
| [Design Ahri](app/design/ahri/README.md) | The Ahri UI, every approved refinement and its screenshot |
| [History](app/docs/historico/) | The results of each phase, the live rounds against real models included |
| [docs/README.md](app/docs/README.md) | The index of everything under `app/docs/`: current and history |

## How this was built

A solo project, built with AI coding assistants: mostly Claude Code, with OpenAI Codex for review and readiness passes. That is visible in the history: most commits carry a `Co-Authored-By` trailer, and the first five pull requests came from Claude Code sessions. The owner sets the direction and makes the calls the documents record: scope and trust boundaries, which models make the roster and which are retired, what counts as qualified, and what was waived and why. Every change, whoever drafted it, passes the same gates: tests, static analysis, secret scanning, and measured evidence before a capability or a model is promoted.

The two parts were separate repositories until 2026-12-08: [`local-ai-provider`](https://github.com/Sitr3n01/local-ai-provider) (this repository, renamed) and [`IA_SH_2`](https://github.com/Sitr3n01/IA_SH_2) (archived). Both histories are here, unrewritten.

## License

Source code is [Apache-2.0](LICENSE). Third-party parts keep their own licenses; their licenses and hashes are recorded in [`NOTICE`](NOTICE) and the model manifest. No model weights or runtime executables are redistributed. The app icon is not covered by the Apache-2.0 license.
