# Local AI: the server

**The inference server of [Local AI](../README.md): a loopback-only, OpenAI- and Anthropic-compatible control plane in Go in front of `llama.cpp`, with admission control, a FIFO queue and a browser monitor.**

This is the developer guide for `server/`. The overview, the results, the model roster, the security summary and the hardware are in the [repository README](../README.md); the full security policy is in [SECURITY.md](../SECURITY.md). Agents start with [AGENTS.md](AGENTS.md). Until 2026-12-08 this was the repository `Sitr3n01/local-ai-provider`.

The deliberate scope limit is the point: this is an **inference and admission-control plane**, not an agent framework. It has no conversation history, no prompt store, no model chooser, and no network path to any cloud provider. Models move through `candidate → qualified → enabled → retired`; see [Model promotion](docs/MODEL_PROMOTION.md).

> **Names.** Every executable carries the `cia-` prefix, from the install root `C:\IA` (*IA* is Portuguese for *AI*). No relation to the agency.

## Architecture

```mermaid
flowchart LR
    C["Codex profile"] --> E
    O["OpenCode provider"] --> E
    K["Claude Local<br/>Claude Desktop, 3P"] --> E
    D["Cloud agent +<br/>cia-mcp-inference"] --> E
    E["cia-edge<br/>data :18090"] --> S
    S["llama-swap :19292"] --> L["llama-server<br/>ROCm"]
    L --> G["Qualified GGUF"]
    T["Local AI app<br/>tray and server panel"] --> P
    W["cia-monitor<br/>browser monitor"] --> P
    M["cia-mcp<br/>read-only"] --> P
    A["cia-mcp-admin<br/>opt-in, unregistered"] -.-> P
    P["cia-edge<br/>control :18091"]
    U["Unsloth<br/>train / export"] --> Q["Promotion gate"]
    Q --> G
```

Ports are the canary deployment's; the final deployment uses `8090`, `8091` and `9292`. Requests enter on loopback only. The edge strips the client's `Authorization` header, validates the payload against a route-specific contract, injects a *separate* router credential, and streams upstream bytes back incrementally with cancellation propagation. An unknown route, unknown model, unsupported encoding, or malformed tool shape **fails closed** — there is no second opinion to fall back to.

Full detail: [Architecture](docs/ARCHITECTURE.md) · [Threat model](docs/THREAT_MODEL.md) · [Runbook](docs/RUNBOOK.md) · [Tuning](docs/TUNING.md) · [ADRs](docs/adr/README.md)

## Components

| Executable | Purpose | Exposure |
|---|---|---|
| `cia-edge` | Data + control plane: auth, validation, queue, streaming | `127.0.0.1:18090` / `:18091` (canary); `:8090` / `:8091` (final) |
| `cia-supervisor` | Job Object containment, 1–15 min exponential restart backoff | Scheduled-task action |
| `cia-tray` | Headless helper since [ADR 0030](docs/adr/0030-the-desktop-app-is-the-only-tray.md): `-diagnose` prints a status snapshot, `-claude-open` and `-claude-local` open Claude Desktop, and with no flags it starts the router and edge tasks. The desktop app's tray replaced its window | Command line; the old logon entry |
| `cia-monitor` | Browser monitor — request phase, tokens/s, GPU, RAM, commit; load/unload a model behind a native confirmation | `127.0.0.1:18095` (canary) / `:8095` (final) |
| `cia-credential` | Windows Credential Manager helper | Local process only |
| `cia-mcp` | Read-only operational MCP (5 side-effect-free tools) | Harness stdio |
| `cia-mcp-inference` | One stateless, text-only tool a cloud coding agent can use to hand a subtask to the local model | Harness stdio |
| `cia-mcp-admin` | Lifecycle administration MCP | **Not registered by default** |
| `cia-mcp-smoke` | Live probe of the installed `cia-mcp-inference`: MCP handshake, single-tool surface, exact synthetic marker; metadata-only report | Operator; launches the MCP server as a stdio child |
| `cia-manifest` | JSON Schema validation of the versioned model manifest | Operator / CI |
| `cia-fork-gate` | Provenance gate: decides whether a pinned `buun-llama-cpp` commit may be built and adopted as the Qwen3.8 agentic runtime; never loads a model, opens a port, or reaches the network | Operator, via `Build-V2ForkRuntime.ps1` |

## Getting started

### Prerequisites

- Windows 11 with PowerShell 5.1 or later.
- Go 1.26.11 or later ([go.mod](go.mod) sets the toolchain floor; CI resolves its version from that file).
- For serving: an AMD GPU with a ROCm build of `llama-server`, and `llama-swap` — installed as pinned, hash-verified artifacts as described in the [Runbook](docs/RUNBOOK.md#2-install-pinned-artifacts).
- Node.js 20.19 or later, only to run the monitor page's lint and DOM tests.

### Build and test

```powershell
go test ./...
go vet ./...
go build -trimpath -o bin/cia-edge.exe ./cmd/cia-edge
go build -trimpath -ldflags="-H=windowsgui" -o bin/cia-tray.exe ./cmd/cia-tray   # the headless helper

# Monitor page lint and DOM tests
cd frontend; npm ci; npm run lint:monitor; npm run test:monitor
```

The remaining binaries follow the same pattern under `./cmd/`. The race detector needs cgo, so CI runs `go test -race ./...` on Linux, where build tags leave out the Windows-only code; on Windows, run it under WSL or with `CGO_ENABLED=1` and a C compiler on `PATH`. These builds are disposable developer outputs — deployment uses the staged, hash-reviewed path described in the [Runbook](docs/RUNBOOK.md).

### Deploy

Scripts preview by default; mutation is always a separate, explicit invocation.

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

## Operator interfaces

**Browser monitor (`cia-monitor`).** A loopback page that shows, every second, what the server is doing — the request's phase, tokens per second, time to first token, cache reuse and context fill — alongside GPU, power, VRAM, CPU, RAM, commit and disk. It also sees other local model servers (LM Studio, Ollama, standalone llama.cpp) without depending on the edge, and it can load or unload a model only after a native Windows confirmation the page cannot reach. It holds no credential. Details: [Monitor](docs/MONITOR.md) · [ADR 0019](docs/adr/0019-browser-monitor.md) · [ADR 0020](docs/adr/0020-monitor-describes-the-machine.md).

```powershell
go build -trimpath -o bin/cia-monitor.exe ./cmd/cia-monitor
.\bin\cia-monitor.exe -open                      # canary: http://127.0.0.1:18095
.\bin\cia-monitor.exe -environment final -open   # final:  http://127.0.0.1:8095
```

**The desktop app ([`../app`](../app)).** Its tray loads, switches and unloads models, starts and stops the server and opens Claude Desktop; its server panel reads the monitor. The old `cia-tray` window is gone ([ADR 0030](docs/adr/0030-the-desktop-app-is-the-only-tray.md)); the executable stays as the headless helper the app, the Claude Local shortcuts and the scripts call. See [Claude Desktop](docs/CLAUDE_DESKTOP.md).

**Harness integrations.** Templates for Codex, OpenCode and Unsloth live under [`integrations/`](integrations/) and contain no secrets. Codex keeps its normal OpenAI login untouched — local access is an explicitly selected profile, with endpoint and model pinned at CLI precedence, so a repository-level config cannot silently redirect a session the user asked to keep local.

## Engineering practices

**Testing.** The Go suite covers credentials, body limits, queueing, cancellation, model capabilities, protocol adaptation, and negative authorization paths. Transport tests use disposable Windows pipes.

**CI.** The jobs in [server-ci.yml](../.github/workflows/server-ci.yml) validate PowerShell and harness templates; Go with formatting, vet, [Staticcheck](https://staticcheck.dev/), [govulncheck](https://go.dev/blog/govulncheck) and a [CycloneDX SBOM](https://cyclonedx.org/); races in the portable core; fork provenance; secrets with [Gitleaks](https://github.com/gitleaks/gitleaks) over the full history; and the monitor page's lint and DOM tests. [CodeQL](../.github/workflows/codeql.yml) analyzes the Go, JavaScript, Python and workflow code, and Dependabot keeps the pinned modules and actions current. A dedicated step fails the build if a `.gguf`, `.safetensors`, `.exe`, or archive is ever tracked. All six CI checks are required on `main`.

**Qualified capabilities.** Before a request takes the inference slot, the edge checks the route and the features it asks for — Responses, streaming, tools, structured output, reasoning — against the model's qualified `capabilities` in the manifest. An unqualified feature is refused with `400 unsupported_feature` on the OpenAI routes and `invalid_request_error` on `/v1/messages`; an edge route's existence never qualifies a model.

**Decision records.** The [ADRs](docs/adr/README.md) document the *why* behind the architecture — admission, manifest and promotion, artifact security, offload, the browser monitor, and the local Claude instance.

**Reproducibility.** Direct and transitive modules are pinned. Deployment never copies from the worktree: release candidates build into a staging area, are reviewed by SHA-256, then install atomically into a protected directory. [Releases](https://github.com/Sitr3n01/Local_AI/releases) (tags `server-v*`) carry the Windows binaries, an SBOM and `SHA256SUMS`.

**Preview-first operations.** The PowerShell deployment scripts in [scripts/v2](scripts/v2/) preview by default; changes require an explicit `-Apply`, and the Start-V2 launchers start a process only with `-Run`. Firewall and ACL changes additionally require an elevated shell and write a pre-change SDDL recovery record. `New-V2ClientCatalogs.ps1` is not a deployment script: it rewrites the tracked client catalogs directly.

## Repository map

```
cmd/                 one directory per Go executable (edge, supervisor, monitor, MCP servers, the
                     headless cia-tray helper, tooling)
internal/            Go packages: edge, adminpipe, credential, supervisor, monitor, panel,
                     MCP servers, claudedesktop, forkgate, manifestvalidator, rotatelog
config/              versioned model manifest + JSON Schema (source of truth), llama-swap template,
                     edge settings reference (read by no program), chat-template override
                     procedure (no overrides in use)
scripts/v2/          PowerShell deployment scripts (preview-first; -Apply to mutate, -Run for the
                     Start-V2 launchers), qualification and measurement drivers, client-catalog
                     generator (writes directly); Python eval/
scripts/             per-profile tooling, mostly driven by model-test-matrix.json: downloads,
                     llama-bench and chat benchmarks, smoke, quality and stress evals, a standalone
                     llama-server launcher and device listing, Codex/Unsloth catalog sync,
                     Unsloth helpers
integrations/        Codex, OpenCode, and Unsloth launchers and profile templates; MCP inference
                     bridge registration notes (secret-free)
frontend/            the monitor page's lint and DOM tests (Node; nothing here is built or shipped)
docs/                architecture, threat model, runbook, benchmarks, promotion, tuning, monitor,
                     Claude Desktop, ADRs, reports, images
incident-reports/    sanitized v1 credential-exposure record
benchmarks/          recorded model benchmark and qualification evidence (synthetic inputs only)
```

## Documentation

| Document | Contents |
|---|---|
| [Architecture](docs/ARCHITECTURE.md) | Component contracts, state machine, failure behavior, architectural invariants |
| [Threat model](docs/THREAT_MODEL.md) | Assets, trust boundaries, threat/control/verification matrix, residual risks |
| [Runbook](docs/RUNBOOK.md) | Operational procedures and rollback boundaries |
| [Model promotion](docs/MODEL_PROMOTION.md) | Qualification criteria and gate enforcement |
| [Benchmarks](docs/BENCHMARKS.md) | Measurement methodology and evidence format |
| [Tuning](docs/TUNING.md) | Bottleneck diagnosis and the memory-bandwidth ceiling |
| [Monitor](docs/MONITOR.md) | What the browser monitor shows, where each number comes from, and its controls |
| [Claude Desktop](docs/CLAUDE_DESKTOP.md) | Claude Desktop's third-party-inference client contract; the local instance beside the signed-in one |
| [ADRs](docs/adr/README.md) | Architecture decision records, with an index and the status vocabulary |
| [Reports](docs/reports/) | Canary validations, qualification campaigns, audits, and readiness reviews |
| [Changelog](CHANGELOG.md) | Notable changes per release |
| [Security policy](../SECURITY.md) | Private vulnerability reporting and incident response |
| [Contributing](../CONTRIBUTING.md) · [Code of conduct](../CODE_OF_CONDUCT.md) | How changes are made and reviewed |

The index of everything under `docs/` is [docs/README.md](docs/README.md).
