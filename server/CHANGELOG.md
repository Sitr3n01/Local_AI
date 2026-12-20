# Changelog

All notable changes are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/). While v2 is in canary, releases are
pre-releases (`2.0.0-canary.N`).

## [Unreleased]

### Changed

- Seven measured Qwen 4 alternatives at 32k select the pinned Unsloth
  b13171 ROCm build. All base windows, larger windows, GPT-OSS and Gemma
  retain b13042. The monitor identifies the selected build per request.
  The generator checks flags against each executable. The firewall and
  release inventory include both. The new combination awaits integration
  checks. See the [build selection notes](docs/experimental/32k-inference-2026-12-18.md#runtime-selection-after-the-trials).
- `Get-V2Prerequisites.ps1 -Offline` can reuse previously acquired ZIP
  archives after size and SHA-256 checks, without a network fallback.

- The monitor separates shared GPU memory attributed to a single server
  process from the adapter total. During inference it shows the change
  from that process's last idle reading when both are available.

- Automatic context starts administrative preloads of both Qwen 4 candidates
  at 32k. A larger stable window can still serve a larger request, or a
  smaller one when moving more experts to the CPU is the only way to fit.
  Each explicit context request has a separate capacity verdict. A resident
  process keeps its prefix while the window suffices.
- A long text input with a short output limit can prefer a faster prompt
  processor for IQ1_M. This does not lower the output limit, choose a
  different window or replace a running process.
- The GPT-OSS 20B and Qwen 4 candidates can use measured 32k alternatives
  on a cold load. Selection checks the current desktop, host RAM and commit
  before launch and after a swap. The reference runtime imposes a tighter
  12,544 MiB live limit on these alternatives. Public model IDs, larger
  window profiles and capability declarations are unchanged.
  See [ADR 0031](docs/adr/0031-measured-placements-within-a-window.md) and
  the [direct measurements](docs/experimental/32k-inference-2026-12-18.md).
- The monitor reports the selected placement, first streamed text and
  optional draft counts. An overflow retry is attributed to the process
  that serves it. An unreadable shared GPU counter leaves pressure unknown.

- The Gemma 12B Uncensored declares `function_calling`, at the owner's request
  to use it in the agent: `edge_contract.py` straight on `llama-server` gave 9/9
  on the mix at 32k. The round trip through the edge, which the flag cannot
  have while it is false, runs right after the deployment; a failure turns the
  flag back off (`docs/MODEL_PROMOTION.md`). The Codex and OpenCode catalogs
  follow it.

### Fixed

- The context estimate priced an image's base64 as prompt text: one photo of a
  few megabytes in a chat's history made every later turn look like a prompt
  of over a million tokens, refused before the queue ("O prompt tem 1417774
  tokens") or, when it fit, sized onto the largest tier, with a reload
  (2026-12-10). Image parts (Chat Completions `image_url`, Responses
  `input_image`) now cost a fixed allowance each, and a request that carries
  images no longer teaches the model's bytes-per-token ratio. The allowance is
  per model: the optional profile field `image_tokens` (1 to 16384) states the
  worst measured cost of one image, and 2048 applies when it is absent. A flat
  4096 was 14 times what Gemma 4 spends (292 per photo) and priced an
  eight-frame video at 32768 tokens, enough to force a reload at a larger tier;
  the vision profiles now declare 320 (Gemma 4 12B QAT) and 1792 (Qwen 4 35B
  A3B, 1,755 measured at 1536 px).
- `Set-V2Firewall.ps1` resolved the path of every runtime in the manifest, the
  retired ones included, and failed when one did not exist: the 2026-12-09
  deployment of `2.0.0-canary.2` failed on the retired Unsloth runtime and
  rolled back, and on a clean machine, which has none of the retired runtimes,
  every first installation would have failed the same way. Egress rules now
  cover the runtimes of the models that belong to a deployment, the only ones
  the router can start; a missing one still fails closed. `Test-V2Firewall.ps1`
  checks it in CI.
- `Test-V2Installation.ps1`, the deployment's last check, required the file of
  every runtime in the manifest, which would have failed the same deployment
  next and every clean installation. Like the models, a runtime is required
  when a non-retired model uses it.
- `Set-V2Firewall.ps1` disabled the broad inbound rules of the first
  `python.exe` on PATH only, since its default stopped naming one user's
  Python: a virtual environment early on PATH hid the installed Python. It now
  takes every `python.exe` on PATH, or the one `-PythonPath` names.

### Security

- Go 1.26.12 (from 1.26.11), for three `net/http` advisories that
  `govulncheck` reports on the server's call paths: GO-2026-7049, GO-2026-7051
  and GO-2026-7052, all fixed in 1.26.12. The install guide and the READMEs
  name the new floor.

## [2.0.0-canary.2] - 2026-12-09

### Changed

- The deployable roster runs on one runtime: the Gemma 12B Uncensored, the only
  model the owner kept outside the roster, moves to `amd-rocm-b13042-mix` (its
  contract there is still to run), Coding-Monkey is `retired`, the Unsloth
  b10225 runtime is `retired`, and the two runtimes no model referenced
  (`amd-rocm-baseline`, `amd-rocm-b12973`) leave the manifest. Retired entries
  stay as provenance and as the edge tests' fixtures.
- The documentation is split into current, experimental and history:
  `docs/reports/` moves to `docs/history/reports/`, the Qwen3.8 and fork
  sections of the runbook (11 to 13) move to `docs/history/`, and
  `docs/experimental/MEASURED-NOT-DEPLOYED.md` records what the night of
  2026-12-09 measured but did not deploy (Qwen 4 MTP, the adapter's real VRAM
  ceiling, "dedicated" profiles, the reasoning stop). The architecture, runbook,
  monitor, threat-model and Claude Desktop pages describe the app as the tray
  (ADR 0030); the threat model's queue figure is the code's (16 waiting, not 4).
  ADR 0005 is superseded by 0030, ADR 0010 is withdrawn, and ADRs 0012 and 0016
  are superseded by the roster.
- Scripts default to no one's paths: the Codex home from `%USERPROFILE%`, Go and
  Python from `PATH`.
- The server joined the desktop app in one repository, `Sitr3n01/Local_AI`
  (formerly `local-ai-provider`). Everything moved under `server/`, unchanged and
  with its history; the CI, release and CodeQL workflows run there, and server
  releases are tagged `server-v*` (the app is tagged `app-v*`). The Go module is
  now `github.com/Sitr3n01/Local_AI/server`. `Release.ps1` checks only the
  server's own folder for uncommitted changes, so pending app work does not mark
  a server release dirty.
- The IA Local tray window is gone (ADR 0030): `internal/trayui` and its icon
  generator are removed, and the desktop app's tray is the only one.
  `cia-tray.exe` keeps its name and its headless flags (`-diagnose`,
  `-claude-open`, `-claude-local`), which the app, the Claude Local shortcuts
  and `Configure-ClaudeDesktop.ps1` call; started with no flags, as by the old
  logon entry, it starts the router and edge tasks and exits.
- The browser monitor is called Local AI: its title, header and footer, and the
  native confirmation it shows before loading or unloading a model, no longer
  say IA Local, the name of the tray window that is gone. Its screenshots in
  `docs/images` are new, taken from a sample snapshot with no server running.
- The owner's definitive roster of 2026-12-08 (`docs/MODEL_PROMOTION.md`):
  Gemma 4 12B QAT, Qwen 4 35B-A3B and gpt-oss 20B, with the profiles the
  2026-12-03 and 2026-12-08 GPU campaigns measured.
  - Qwen 4: both files move to a new runtime, `amd-rocm-b13042-mix` (the
    Unsloth `b13042-mix-4eb7550` ROCm gfx120X release), and `amd-rocm-b12973`
    is retired, because the official b12973 zip has no `hipblas.dll` and lists
    no GPU. At 32k and 128k, KV is q8_0 and 24 (IQ1_M) or 30 (IQ3_XXS) of the
    40 expert layers stay on the CPU; from 256k all of them do. The IQ3_XXS
    loses its 1M tier, which paged into shared memory on load; the IQ1_M keeps
    it as experimental. Every tier carries measured envelopes, or envelopes
    bounded by a larger measured tier, in place of the estimates (the 1M was
    12.75 GiB against an estimated 11.9; the 512k commit 9.5 GiB against 6.0).
    `reasoning` is declared.
  - gpt-oss: the 32k tier carries its measured envelope and becomes the
    ceiling; the 128k tier, which paged on 2026-12-03, is experimental until
    measured. `reasoning` is declared, and the `high` effort moves to
    experimental: it spent the whole budget reasoning without an answer.
  - Gemma 4 12B QAT is unchanged: its measured tiers already hold.
  - The client catalogs follow (reasoning for OpenCode, gpt-oss's 32k window),
    and the gpt-oss `cia` golden is renamed `gptoss-reasoning-32k`.
- The validation night of 2026-12-09 (`docs/MODEL_PROMOTION.md`, "Roster
  changes from the night of 2026-12-09"), approved by the owner:
  - Gemma and gpt-oss move to `amd-rocm-b13042-mix`, so the three models share
    one runtime; it matched the older runtimes in every suite and was faster.
    The runtime change returns Gemma to `candidate` until the live app run
    repeats on it.
  - Gemma's 1024k tier, which the old runtime capped at 262,144 and which does
    not fit on the mix, gives way to a measured experimental 512k tier (YaRN 2
    over 262,144): retention 12/12 with about 470k tokens, 10.57 GiB.
  - gpt-oss: the 32k peak is 10.14 GiB (the old figure was taken after a
    page-out), the 128k tier keeps 8 expert layers on the CPU and is measured,
    and a new experimental 256k tier uses YaRN 64 over 4,096 and KV q4_0.
  - Gemma and both Qwen 4 files declare their projectors (`mmproj`) and
    `vision`, on the GPU only for the IQ3_XXS, and the four profiles declare
    `structured_output`. The client catalogs list images and attachments for
    the three, and the `cia` goldens follow.

### Added

- `scripts/v2/Get-V2Prerequisites.ps1` downloads and verifies what a first
  deployment needs, from the manifest: llama-swap, each runtime a deployable model
  uses, and every model file and projector at its pinned Hugging Face revision,
  each checked by size and SHA-256 before it is moved into place. Preview by
  default; a file already present is verified, never downloaded again.
  `Test-V2Prerequisites.ps1` runs it end to end against `file://` fixtures in CI.
- The manifest records where each deployable file comes from: `runtimes[].source`
  (the release archive, its size and SHA-256) and `artifact.parts` (every part of
  a split GGUF after the first). Both are optional in the schema.
- Vision, as a mechanism (ADR 0029). A profile may declare its projector,
  `mmproj` (artifact, source and `offload`), which the generator emits as
  `--mmproj` and, with `offload: false`, `--no-mmproj-offload`, and which canary
  generation and `Test-V2Manifest.ps1 -VerifyArtifacts` check like the weights;
  Final generation refuses it for now. `capabilities.vision` requires it, is
  published in `/v1/models` only when true, and gates the OpenAI routes: an
  image content part to a model without it is refused with
  `400 unsupported_feature` before a slot is reserved. The client catalogs list
  images for Codex and set OpenCode's `attachment` exactly when it is true, and
  `Test-V2ProfileContracts.ps1` adds an image check when the profile declares a
  projector. No profile declares one yet, so every command line and catalog is
  unchanged.
- ADR 0028: the IA_SH_2 app owns the logon entry and disables `cia-tray`'s in
  `StartupApproved`, as Task Manager would; nothing in this repository changes.

- The owner's roster of 2026-12-04. The Qwen 3.6 and 3.8 profiles (Agent,
  Deep, HauhauCS, Swift-1.5, byteshape) and the Gemma 26B A4B are retired: their
  files were deleted. The Qwen 4 35B-A3B joins as two canary candidates
  (`qwen4-35b-a3b-iq3xxs-512k`, `qwen4-35b-a3b-iq1m-512k`, Unsloth UD-IQ3_XXS
  and UD-IQ1_M) on a new runtime, `amd-rocm-b12973`: the official llama.cpp
  b12973 ROCm 10.0 build, since the architecture first shipped in b12969. Every
  experts block stays on the CPU, the per-layer n-gram table is read from disk
  on demand, KV is q4_0 at every tier (32k to 512k, 1M experimental) so a tier
  change can restore the saved slot, and every capability beyond plain chat is
  false until its contract passes. Resources are estimates until the long-context
  campaign measures them. The Gemma 12B tiers that fit without paging in the
  campaign of 2026-12-03 carry measured resources.
- Live VRAM admission (`CIA_EDGE_VRAM_ADMISSION`, on by default). A runtime may
  declare `device.usable_vram_mib`, the measured ceiling of dedicated memory the
  whole adapter reaches before the Windows driver pages into shared memory
  (12990 MiB on the reference workstation, against 16304 the card reports). A
  load is then admitted only if the tier's `peak_vram_gib` fits under that
  ceiling minus the adapter's live dedicated usage, plus what unloading the
  current model frees, with 0.5 GiB of slack; otherwise it is refused as
  `insufficient_vram_now` with the numbers and what to close. A model already
  running is never refused by it, the status and a tray load fall back to the
  largest tier that fits, and the reading after an unload is taken fresh, up to
  eight times, until the driver releases the outgoing model's memory.
- `reasoning_control.effort.via: top_level`: the effort travels as a top-level
  request field named by `key` (Qwen 4: `reasoning_effort`), because llama.cpp
  answers 500 when it travels only inside `chat_template_kwargs`. With thinking
  off the field is removed, so only `enable_thinking: false` reaches the template.
- Manifest fields `load_mode` and `lazy_mode` (emit `--load-mode` and
  `--lazy-mode`, llama.cpp b12969 and later; `lazy_mode: on` requires mapped
  loading) and `native_context_tokens`, for a GGUF trained wider than the roster's
  262144 tokens.

- Fixed request shaping in the measurement scripts, so a campaign measures the
  model rather than the edge's card sampling and tier policy. `qualify.py`,
  `edge_contract.py`, `responses_contract.py`, `edge_overhead.py` and
  `Test-V2ProfileContracts.ps1` send `X-CIA-Sampling: v=1, apply=none` and one
  fixed `X-CIA-Context` tier on every request: `--context-tier` /
  `-ContextTier`, else the model's largest non-experimental placement (none for
  a model without placements; `auto` and unknown tiers are refused). Each report
  records the requested tier, the request headers and what the edge answered
  (`X-CIA-Context-Tier`, `-Window`, `-Event`, `X-CIA-Sampling-Applied`) per row
  and per run, and a request served from another tier, without naming its tier,
  or with a sampling set, preset or header fields applied is marked
  `measurement_valid: false` (`edge_contract.py` and `responses_contract.py`
  verdict `INVALID`, `Test-V2ProfileContracts.ps1` verdict `contract_invalid`,
  `edge_overhead.py` fails). A direct llama-server sends none of those headers
  and stays valid. `Test-V2ProfileContracts.ps1` starts its llama-server at the
  chosen tier and gains `-DryRun`; `edge_overhead.py` asks the router for the same
  tier by its router key (`--direct-model` overrides); `summarize_campaign.py`
  prints invalid cells. Shared rules: `eval/cia_shaping.py` and
  `RequestShaping.ps1`, pinned to one case table (`eval/shaping-cases.json`) by
  `eval/test_cia_shaping.py` and `Test-V2RequestShaping.ps1`, both in CI.
- Adaptive context tiers and request shaping in the edge (ADR 0027, Proposed;
  the contract with the app is `CONTRATO-PERFIS.md` in IA_SH_2). A model with
  `placements` is served at the smallest tier that holds the prompt: the edge
  keeps a loaded tier while it fits and never shrinks it, grows to the smallest
  tier above the estimate (with 25% of room when a load is paid for anyway) up to
  the ceiling, and loads and unloads **per router key** (`<id>--<tier>`), checking
  capacity with the memory the outgoing tier releases before it unloads anything.
  `X-CIA-Context: auto|<tier>` selects (a named tier means "at least this", an
  experimental tier is reachable only by name); responses carry
  `X-CIA-Context-Tier`, `-Window` and `-Event` (`none|cold|switch|grow|retry-grow`).
  A prompt the runtime refuses for length (a 400 before any SSE byte) is retried
  once on a larger tier inside the same gate slot; otherwise it is answered as
  `context_length_exceeded` with `n_prompt_tokens`, `n_ctx` and `tier` on the
  OpenAI routes, and as `prompt is too long: N tokens > M maximum` on
  `/v1/messages` (it was a generic `api_error`), which Claude compacts on. The
  token estimate is body bytes over a per-model ratio learned from the runtime's
  own usage. `CIA_EDGE_CONTEXT_AUTO=off` always loads the largest non-experimental
  tier, as before. `/api/v1/status` gains `models[].loaded_tier`,
  `gate.reloading` (`{model, tier, reason, since_ms}`) and a `context` counter
  object; `/metrics` gains reload counts by reason and tier, a reload-time
  histogram, overflow, retry, unknown-tier and dropped-sampling counters.
  `GET /v1/models` (OpenAI catalog) publishes `context_length` as the auto ceiling
  and the contract's `cia` block (tiers, reasoning levels, per-mode defaults,
  derived from the manifest alone); the Claude catalog changes only its
  `context_length`.
- Request shaping from `X-CIA-Sampling: v=1, mode=, apply=fill|override|none, ...`
  and `X-CIA-Mode`. The model's card fills the sampling a client did not send
  (`fill`, the default), or wins over the body (`override`), or nothing is added
  (`none`); thinking and effort are translated to what each template reads
  (`chat_template_kwargs` keys, or `reasoning_budget_tokens`) and merged into the
  client's own `chat_template_kwargs`. Out-of-range values are dropped and
  counted, never refused, and the header value is never logged;
  `X-CIA-Sampling-Applied` lists field names per source. `max_tokens` is the
  smallest of header, body and card and never above the model's output ceiling.
  A model without `capabilities.reasoning` can only be told thinking off.
  `/v1/messages` now reads `thinking` and `output_config.effort`, and a request
  with neither is never made to reason. `CIA_EDGE_SAMPLING_POLICY=eigent:override`
  sets the default `apply` per client label.
- Context tiers and per-model sampling profiles in the manifest (ADR 0024,
  Proposed; first slice: the manifest, schema and generator). A model may declare
  `placements[]`: two or more windows (`32k` to `1024k`) with their own cache,
  offload, output ceiling, compaction threshold and a required resource envelope
  marked `estimated` or `measured`; the model-level fields keep describing the
  largest non-experimental tier, so catalogs and every present consumer are
  unchanged. A top-level `sampling_profiles` map holds the publisher-card sets
  per mode, and a model gains `sampling_profile`, `reasoning_control` (how
  thinking and effort reach it), `weight_class` and an optional `effort_policy`.
  The generator emits one llama-swap block per tier, keyed `<id>--<tier>` with
  `useModelName` so clients keep seeing one id; a model without placements
  generates exactly the block it always did (golden test). The deployment marker
  gains `router_keys`. `--rope-scaling yarn --rope-scale N --yarn-orig-ctx N` are
  emitted for a tier that sets them and checked against the runtime's option
  list. `testdata/router-keys.json` pins the key rule for both the generator and
  `internal/edge`. Roster data: tiers for ten models (an experimental YaRN
  1024k for Gemma 4 12B QAT and Coding-Monkey), per-family sampling profiles, and
  the effort mapping read from each GGUF chat template (Qwen 3.8:
  `reasoning_effort` low, medium, xhigh).
- `gemma4-12b-coding-monkey-q4km`: Coding-Monkey 12B (a LoRA on Gemma 4 12B
  instruct, Q4_K_M) as a `candidate` on the canary deployment, every capability
  `false`, thinking off by default because the LoRA was trained without
  reasoning traces. Resource figures are estimates mirroring the Uncensored 12B.
  The Codex and OpenCode catalogs list it.
- Five untested candidate profiles on the canary deployment, for GPU testing
  only on the owner's explicit start: `gptoss-20b-mxfp4-128k`,
  `qwen38-27b-swift15-iq3s-128k`, `qwen38-27b-byteshape-iq3s-128k`,
  `gemma4-26b-a4b-agentic-iq3m-128k` and `gemma4-12b-uncensored-q4km-256k`
  (chat only, refusals removed). All are `candidate` with `responses`,
  `function_calling`, `structured_output` and `reasoning` set to `false`, and
  their resource figures are estimates; context, cache, runtime and the
  arithmetic are in `docs/history/reports/ROSTER-CANDIDATES-20261128.md`. The Codex and
  OpenCode catalogs were regenerated. A canary release now publishes five more
  artifacts (about 55 GB), so they must be verified on disk first.

### Removed

- The fork runtime's tooling: `cmd/cia-fork-gate`, `internal/forkgate`,
  `Build-V2ForkRuntime.ps1` and the CI job, with no fork in the manifest (kept
  under the tag `archive/server/fork-gate`). The schema still describes a fork
  runtime, and `Compare-V2Runtimes.ps1` stays as the generic A/B comparator.
- The v1 scripts in `scripts/` and `model-test-matrix.json`, all for the retired
  Qwen3.8 roster (tag `archive/server/v1-scripts`); `Test-V2Zstd.ps1` and
  `eval/summarize_campaign.py`, referenced nowhere; the Unsloth launcher, which
  ADR 0007 already kept out of the v2 surface.
- Dead Go code: `ControlClient.StatusRaw` (for the operator console removed in
  October) and `panel.Catalog.AllModels`.
- The raw benchmark evidence (1,948 files, 32.8 MiB): it is the
  `benchmarks-2026.zip` asset of the `evidence-2026-12` release, indexed in
  `benchmarks/README.md`. The report and the censuses that code and tests read
  stay.

### Fixed

- `Set-V2Acl.ps1` no longer names one user: the serving user it grants the
  installation to is the account the serving tasks run as (the user who
  registered them), or the current user before the tasks exist, and an explicit
  `-ServingUser` must be that same account. On any machine but the original one,
  the deployment would have tried to grant access to an account that does not
  exist.
- `TestRepositoryManifestExposesCanaryModels` listed four canary models while
  the manifest had five since the Eigent roster (dfa7668); it now lists the ten
  current ones in manifest order.
- `Test-V2Manifest.ps1` assumed the first manifest entry is a candidate and
  stopped exercising the candidate-to-final refusal once the public model became
  `enabled`; the fixture now sets the state it tests.
- The inference gate is a ticketed FIFO queue: still one active request and 16
  waiting, but a freed slot goes to the longest-waiting request, and one that
  times out or disconnects leaves without reordering the rest. Each client has
  its own maximum wait: 120 s by default and 900 s for long-running agent
  clients (Eigent, identified by `X-CIA-Client: eigent` or, failing that, the
  OpenAI Python SDK User-Agent). Knobs: `CIA_EDGE_QUEUE_WAIT_AGENT` and
  `CIA_EDGE_QUEUE_WAIT_CLIENTS=label=duration,...`. `docs/adr/0026`.
- `Retry-After` on a queue refusal is now the queue position times the recent
  mean service time (clamped to 1..300 s) instead of a constant `1`, and the
  Anthropic route sends it too.
- `gate` in `/api/v1/status` and `/api/v1/inference` adds `active_client`,
  `active_model`, `active_for_ms`, `oldest_wait_ms`, `mean_service_ms` and
  `agent_wait_timeout_seconds` so a second application can tell the server is
  busy for someone else. No credential or prompt can appear in them.
- `GET /v1/models` publishes `context_length` per model (the Claude gateway
  catalog too, next to `max_input_tokens`), omitted when the manifest does not
  state a context.
- Claude Desktop's one-token start-up probe is answered with an empty message,
  without inference, while the gate is busy, so an agent run no longer makes
  Desktop report the gateway unreachable. An idle server still serves it for
  real. `CIA_EDGE_HEALTH_PROBE_SHORTCUT=false` turns it off; the counter is
  `cia_edge_health_probes_answered_total`.

### Security

- Go 1.26.11 (from 1.26.6) and `github.com/klauspost/compress` 1.20.2 (from
  1.19.0). Together they clear the twelve findings `govulncheck` reported
  against the edge and the desktop tooling: eleven in the standard library and
  GO-2026-6865 in the zstd decoder the edge uses for compressed request bodies.
  Both have to move together; either one alone leaves the CI job failing.

### Changed

- A refused model load through the control API answers with the operator-facing
  refusal text, with its numbers and what to close, as a switch and an inference
  request already did, instead of the short English reason.
- The Codex profiles default to the Gemma 4 12B QAT for agent work; the Qwen 3.8
  Agent left the roster.

- `max_tokens` (and the Responses `max_output_tokens`) is lowered to the model's
  `max_output_tokens` on every request, and a model whose card sets a `max_tokens`
  default gives one to a client that sent none; a client that sent no sampling now
  receives the card's. `/v1/messages` answers a context overflow as `prompt is
  too long`, where every upstream rejection was a generic `api_error`; other
  rejections are unchanged.
- `n_predict` rises to 20480 on the three Gemma 4 profiles that declare a
  reasoning budget and to 32768 on Qwen 3.6, so that every reasoning effort
  level (Gemma high 12288, Qwen 3.6 max 24576) still leaves the 8192 answer
  tokens the manifest rule requires. It is a server-side ceiling only.
- `cache_ram_mib` drops from 8192 to 4096 on the four active profiles. The
  public model now requires 22.9 GiB of available commit instead of 26.9, which
  an ordinary desktop on the reference workstation could not offer
  (`docs/adr/0016`, addendum). The trade-off is in `docs/TUNING.md` §1.4.

## [2.0.0-canary.1] - 2026-10-04

The first tagged release of v2: everything built since the v1 prototype, as it
runs on the canary deployment. Production promotion stays blocked by the open
gates in the [readiness review](docs/history/reports/2026-10-01-deploy-readiness.md).

### Highlights

- A loopback-only Go edge for OpenAI Chat Completions and Responses and for
  Anthropic Messages, with route contracts, capability gating against the
  manifest, a bounded queue, bounded decompression, and no cloud fallback.
- A four-model canary roster behind an evidence-gated promotion state machine:
  Gemma 4 12B at 256k as the public model, Qwen3.8 27B Deep (32k) and Agent
  (128k), and Qwen3.6 35B-A3B at 256k.
- Memory admission on RAM, commit and VRAM, including unload-and-remeasure
  during model swaps.
- A release transaction with drain and rollback, a protected production
  artifact boundary, and a named-pipe administrative transport.
- The IA Local tray as the single startup entry, the browser monitor, and
  Claude Local beside the signed-in Claude Desktop.
- Read-only, administrative (unregistered by default) and stateless inference
  MCP servers.

### Repository

- The Go module path is `github.com/Sitr3n01/local-ai-provider`, matching the
  repository.
- `README.md` is now the English README and `README.pt-BR.md` the Portuguese
  one. Both gained screenshots of the monitor, a results table with links to the
  evidence, the hardware baseline, the full four-model roster, and a getting
  started section whose test commands work on Windows.
- New `docs/MONITOR.md`, `docs/README.md` (documentation index) and
  `docs/adr/README.md` (ADR index and status vocabulary). ADRs 0001-0004 use the
  same `## Status` section as the others.
- `SECURITY.md` points to GitHub private vulnerability reporting. New
  `CODE_OF_CONDUCT.md`, issue forms and a pull request template.
  `CONTRIBUTING.md` documents commit and release conventions and states that
  `benchmarks/` holds only output generated from the synthetic evaluation
  fixtures.
- New CodeQL workflow (Go, JavaScript, Python, Actions) and Dependabot
  configuration (Go modules, actions, monitor tooling).
- `release.yml` packages `cia-monitor.exe`, publishes semantic-versioning
  pre-release tags as GitHub pre-releases, and takes curated notes from
  `docs/releases/<tag>.md`.
- `.mailmap` gives the maintainer one identity in the history, and
  `.gitattributes` marks the recorded benchmark evidence as generated.
- The non-elevated developer scripts under `scripts/` resolve the user profile
  from `$env:USERPROFILE` instead of a hard-coded account path. The elevated
  deployment scripts keep their literal `-TargetCodexHome` default on purpose:
  elevation must not be able to redirect the Codex profile to another account.

The detailed entries below are kept in the order they landed during the canary.

### Changed

- The OpenAI routes (`/v1/chat/completions`, `/v1/responses`) now enforce
  the model's manifest `capabilities` and answer `400 unsupported_feature`,
  naming the field, before the request takes an inference slot or reaches
  the runtime (`internal/edge/capabilities.go`). When the capability is
  `false` the edge refuses the route itself, `stream`, `tools`/`functions`,
  a required tool choice, tool-use history, a non-`text` `response_format`
  or `text.format`, and a `reasoning_effort` or `reasoning` object whose
  effort is not `none`. A capability field of the wrong JSON type, such as a
  string `response_format`, is `400 invalid_json`. These routes never read
  the flags before, so with this manifest `/v1/responses` on
  `qwen36-35b-a3b-huge-256k`, tools on `gemma4-12b-qat-ud-q4xl-256k` and on
  the Huge profile, and structured output on all four active models are no
  longer forwarded. Capabilities were raised only on recorded contract
  evidence (next entry), never merely to keep a previously accepted request
  working. The monitor's capability tooltips and the capability `$comment`s
  in `config/models.schema.json` now say that the edge refuses an
  unqualified feature and that Responses is qualified independently of
  tools.
- `config/models.yaml` sets `capabilities.responses: true` for
  `gemma4-12b-qat-ud-q4xl-256k`, `qwen38-27b-deep-32k` and
  `qwen38-27b-agent-128k`. `MODEL_PROMOTION.md` now qualifies `responses`
  separately from tools, on native Responses and SSE output, cancellation
  and recovery; it previously stayed `false` until a forced tool call
  passed. `function_calling` now requires forced calls with exact arguments
  and namespace round-trips (previously one valid forced tool call). The
  contracts are recorded in `benchmarks/readiness-20261001/`: 27 checks for
  Deep and 28 for Agent (namespaced tools, literal arguments, continuation,
  SSE, cancellation, recovery, refusal of remote state and, for Agent,
  refusal of a named tool constraint), and six for Gemma's plain contract
  (text, SSE, cancellation, recovery, refusal of stored and stateful
  responses). Gemma failed one of ten forced-tool cases (`namespace_tool_9`
  in `gemma-responses-contract.json`), so its `function_calling` stays
  `false`. `qwen36-35b-a3b-huge-256k` stays `false`: its physical
  revalidation is pending because admission refused the load for lack of
  free RAM.
- A named tool choice is refused on every model. The pinned b10549 runtime
  was observed ignoring it
  (`benchmarks/campaign-qwen36-35b-a3b/contract/edge-contract-direct.json`),
  so forwarding it would return a success that discarded the selection. On
  the OpenAI routes an object `tool_choice` or `function_call` is
  `400 unsupported_feature`. For a model with function calling, a
  `tool_choice` string other than `auto`, `none` or `required` is
  `400 invalid_request`, and a `function_call` string other than `auto` or
  `none` is `400 unsupported_feature`. `/v1/messages` used to drop
  `tool_choice` silently; it now forwards `auto` and `none`, maps `any` to
  `required` and `disable_parallel_tool_use` to `parallel_tool_calls`, and
  answers `type: tool`, an unknown type or field, and `any` without tools
  with `400 invalid_request_error`. A required choice on a model without
  function calling is refused, before admission, instead of being served
  without tools; optional tools are still omitted for such a model, together
  with their tool choice.
- A `CIA_EDGE_MAX_ACTIVE` other than `1` fails configuration validation,
  and the edge does not start. A model swap now unloads the outgoing model
  while it holds the inference slot (next entry), and a second active
  request could otherwise overlap that unload; the manifest and llama-swap
  were already pinned to one.
- Swap admission no longer counts the outgoing model's recorded peak as
  memory already free. That projection only decides whether to try: the
  router unloads the model, the edge confirms that `/running` is empty,
  measures RAM and commit again and admits the incoming model on those
  numbers, on the OpenAI routes, on `/v1/messages` and on the administrative
  `switch` alike. A swap the fresh measurement refuses leaves no model
  loaded. An unload the router does not confirm is answered
  `503 upstream_unavailable` (`503 api_error` on `/v1/messages`). A model
  whose admission depends on host memory is also refused with
  `resource_measurement_required` when the memory query fails, where a
  canary candidate used to be admitted as
  `canary_resource_measurement_pending`.
- `config/edge.sample.yaml`, which release bundles include, says that no
  program reads it, names the flag or environment variable behind each
  entry, and shows the code defaults for the queue: one active inference,
  the only value validation accepts, and 16 waiting requests where it said
  `4`.
- Both Codex profiles, `cia-local.config.toml` and
  `cia-local-canary.config.toml`, default to `qwen38-27b-agent-128k` instead
  of `provider.public_model`, which stays Gemma for plain inference and has
  no qualified tools. The Codex launchers read the installed manifest and
  refuse a model that is not deployed to their environment or lacks
  `responses`, `streaming` or `function_calling`, so they no longer start
  Gemma or the Huge profile. `Test-V2HarnessConfig.ps1` asserts that the
  profile default qualifies all three, instead of equalling the public
  model, and exercises each launcher's gate. Qwen Agent completed a real
  Codex CLI session that fixed a failing Go fixture without changing its
  tests (`benchmarks/readiness-20261001/codex-coding-client.json`).
- The Codex, OpenCode and Unsloth launchers, final and canary, no longer
  default `-Model` to `local-coding`, an alias retired from the roster.
  Without `-Model`, Codex takes the installed profile's `model`, OpenCode the
  installed provider's default (which must name the pinned local provider)
  and Unsloth the manifest's `provider.public_model`; an explicit `-Model` is
  honoured as before. The OpenCode launchers also refuse the compact
  `-m<model>` form, which could override the pinned model.
- `New-V2ClientCatalogs.ps1` derives the client capability fields from the
  manifest. The Codex catalog's `supported_in_api` is `true` only for a model
  qualified for Responses, streaming and function calling, now `false` for
  Gemma and the Huge profile; each OpenCode model declares `tool_call` from
  `function_calling`, `reasoning` from `reasoning`, and `attachment: false`.
  Both catalogs were regenerated, and `Test-V2HarnessConfig.ps1` checks
  `supported_in_api` and `tool_call` against the manifest.
- The project owner waived the 72-hour soak for the four definitive profiles
  on 2026-10-01. It is recorded as `waived`, never as a pass, in a new
  "Definitive roster and acceptance decision" section of
  `MODEL_PROMOTION.md`, in the soak section of `BENCHMARKS.md`, in
  `RUNBOOK.md` section 10 and in the READMEs. Contract, cancellation,
  bounded-queue, recovery, artifact-identity and admission checks stay
  required, and measured reserves are not waived.
- `MODEL_PROMOTION.md` also lists the supported tool-choice modes and why a
  named choice is refused, says that the edge now enforces
  `function_calling` instead of never reading it, describes `reasoning` as
  an observation that the edge enforces, and replaces the `local-fast`
  status line with the four definitive profiles. `ARCHITECTURE.md` replaces
  its note on raising `CIA_EDGE_MAX_ACTIVE` with the rule that it must be
  `1` and the memory check after an unload. `BENCHMARKS.md` describes
  `responses_contract.py` and `edge_overhead.py`. `CLAUDE_DESKTOP.md` and
  ADR 0022, amended 2026-10-02, describe the flyout's two Claude buttons and
  the `Claude Local` shortcuts. The three new reports under `docs/history/reports/`
  are in English, like the rest of the long-form documentation.
- Both READMEs follow the code again. The status section summarizes the
  2026-10-01 review and links `docs/history/reports/2026-10-01-deploy-readiness.md`
  in place of the two gates it listed as blocking cutover. The concurrency
  row states the default queue of 16 instead of four and that bodies are
  read before the wait; the `cia-edge` row gives the canary ports `18090`
  and `18091` beside the final ones; the components table adds
  `cia-mcp-smoke` and `cia-fork-gate`; a new
  paragraph describes the capability enforcement above; and the Go floor
  reads `1.26.6`, as `go.mod` does, instead of `1.26.5`. Test, CI-job, ADR
  and script counts give way to the commands and files that produce them.
  The repository map drops `control/`, removed with the v1 stack, adds
  `frontend/`, `scripts/` and `.github/workflows/`, and calls
  `config/edge.sample.yaml` a settings reference that no program reads; the
  documentation table adds Claude Desktop and Reports. The
  capability paragraph separates the OpenAI routes (`400
  unsupported_feature`) from `/v1/messages` (`invalid_request_error`, with
  optional tools omitted). The preview-first paragraph, which said every
  deployment script was read-only without `-Apply`, now names the Start-V2
  launchers (`-Run`) and `New-V2ClientCatalogs.ps1` as exceptions.
- `README.en.md` gains the "Qwen profiles" section and the monitor's
  external-tool and `requests[]` paragraphs that only `README.md` had. Both
  READMEs cite the retention measurements for Agent (2026-08-23 campaign)
  and the current Huge (2026-08-25 roster report), where `README.md` said
  retention was not validated for either.
- Claude Local opens beside the signed-in Claude Desktop instead of replacing
  it (ADR 0022, amended 2026-10-02). The flyout's Claude row replaces the
  Anthropic/Local switch, which closed every Claude Desktop process to change
  mode, with two buttons. `Claude oficial` opens or foregrounds the
  signed-in instance and is enabled whenever Claude Desktop was found and no
  other tray action is running, with the local server offline too;
  `Gateway local` opens Claude Local and keeps the gateway check. The 3P
  selector is held at `3p` only while one launch reads it and rests at
  `1p`; instances are told apart by their helpers' `--user-data-dir`. No CIA
  code path can stop a Desktop process any more.
  `cia-tray -claude-mode/-apply` become `-claude-open` and `-claude-local`,
  and `Configure-ClaudeDesktop.ps1` takes `-Instance Anthropic|Local`. With
  no model loaded, opening Claude Local first loads the model Desktop's
  ten-second start-up health check asks for, so the instance no longer opens
  on "Não foi possível alcançar 127.0.0.1:18090".
- The flyout's model radio follows the model in memory: when the loaded model
  changes, whoever loaded it (the tray, Claude Local, `/local`), the radio
  moves to it, and it returns to the saved choice when the model unloads. The
  saved choice is only changed by a click.
- A model that admission refuses gets an explanation in Portuguese: the
  shortfall in GiB, the headroom already counting what unloading the current
  model frees, and, for a memory shortfall, the three applications holding the
  most memory - resident for a RAM refusal, reserved (commit) for a commit
  refusal, with Cowork's `vmmem` virtual machine named as such. `/v1/messages` answers it as `400 invalid_request_error`, because
  Claude Desktop retried the former `503` ten times and showed only
  "Solicitação falhou"; the OpenAI routes keep `503 insufficient_capacity`.
- The `local_ai_delegate` tool description no longer calls the pinned model a
  9B executor, and says to leave `max_output_tokens` unset: a reasoning model
  can spend a small cap entirely before it answers.
- IA Local (`cia-tray`) is the deployment's one startup entry (ADR 0021).
  `Install-V2PanelStartup.ps1` registers a current-user `Run` value that Task
  Manager lists as "IA Local" with its icon, adds an "IA Local" Start-menu
  shortcut, and removes the legacy Startup shortcut that ran the tray through
  `wscript.exe` and showed as "Windows Script Host". `Install-V2ScheduledTasks.ps1`
  registers Router and Edge without a logon trigger; the tray starts them when
  it opens, through the Task Scheduler COM API, and "Encerrar" ends them after a
  confirmation. Disabling IA Local in Task Manager disables the whole system at
  logon.
- The tray's native menu and Win32 control window are replaced by one flyout
  drawn from the browser monitor's design tokens: status pill, state card,
  model radio list with load/switch/unload, the `Claude oficial` and
  `Gateway local` buttons, "Abrir painel" and "Encerrar". It follows the
  Windows app theme, scales per monitor, works from the keyboard, and the icon
  takes the monitor's mark coloured by state. `cia-tray.exe` now carries an
  icon, a version resource and a per-monitor-v2 DPI manifest.
- "Abrir painel" starts `cia-monitor` on demand in a job that ends with the
  tray. A second start of IA Local opens the running tray's flyout.

### Removed

- The WebView2 operator console that ADR 0019 froze: `cmd/cia-console`, its
  React and TypeScript app in `frontend/`, `docs/FRONTEND.md`, the frontend
  quality gate and their CI jobs. The browser monitor and the tray are the
  operator surfaces. `frontend/` keeps only the monitor page's lint and DOM
  tests, and `go.mod` drops `go-webview2` and `go-winloader`. ADR 0018 is
  marked superseded, and the threat model drops the console's asset, trust
  boundary, threats and residual risks. Earlier entries in this section that
  describe the console record work that no longer ships.
- `internal/modeloverlay` and its tests, which had no production consumer,
  and `claudedesktop.ProfileFingerprint`, also unused.
- `assets/ineffa-tray.ico`, the v1 tray-shortcut icon. No code, script,
  workflow or current shortcut referenced it, so `assets/` is gone too.
- The flyout's Codex and OpenCode buttons, `panel.Launcher` and its capability
  checks: both harnesses reach this server only through `/local` or the
  manual launcher scripts. `launchers` in a generated panel configuration is
  still read and no longer validated.
- Tray model folders, GGUF detection, hash validation and `-validate-model`
  (a detected GGUF could never be loaded without a manifest profile), the
  "Atualizar" and "Detalhes do status" entries, and the unused model-submenu
  map. `model_roots_path` and `validation_path` are still accepted in the panel
  configuration and ignored; `New-V2Config.ps1` stops writing them.

### Fixed

- `/v1/messages` resolves the model, refusing an unknown one, and checks
  chat completions, streaming and tool-use history against its capabilities
  before it takes the single inference slot, as the OpenAI routes now do. A
  request the edge would refuse used to wait behind any running inference:
  it failed with `429` when the queue was full or the running inference
  outlasted the queue wait (120 s by default), and otherwise held the only
  slot while it was refused. `claude.model.selected` and
  `claude.tools.omitted` are still logged only for an admitted request, and
  a regression test checks that an admissible request still queues for a
  held slot and reaches the runtime only after its release.
- OpenAI request bodies are read before the queue wait, as `/v1/messages`
  already did. A request admitted after a long wait read its body only then,
  past the server's 30-second read deadline (the queue allows 120 s), and
  failed although it was valid. A bounded reservation of
  `MaxActive+MaxQueue` now covers reading, queueing and inference on both
  routes: a request beyond it is answered `429` before its body is read, so
  the decoded bodies held in memory stay bounded. Draining and control
  operations still refuse new admissions, and a request canceled before
  admission no longer takes a free slot.
- Anthropic streams number text and tool blocks in one sequence, and each
  delta reuses its own block's index. Text was always block 0 and a tool
  after text skipped an index, so a tool opened before any text shared index
  0 with the text that followed.
- An Anthropic stream that ends without a finish reason, carries an upstream
  `error` chunk, emits invalid JSON or hits a read error now ends with an
  SSE `error` event (`api_error`), so a truncated answer is no longer
  presented as complete. A missing finish reason or an error chunk used to
  produce an invented `end_turn` and `message_stop`; invalid JSON or a read
  error ended the stream with no terminal event.
- Anthropic token counts come from `usage` or, when llama-server reports only
  `timings`, from `prompt_n` plus `cache_n` and from `predicted_n`, in
  streamed and non-streamed answers. Counts that arrive in different chunks
  are merged, and the final `message_delta` carries `input_tokens` as well as
  `output_tokens`, since a local stream knows its input count only at the
  end. Both counts were zero whenever `usage` was absent, and a stream never
  reported its input.
- The administrative pipe client's timeout and cancellation bound the whole
  exchange, not only the dial: reads and writes are interrupted with
  `CancelSynchronousIo` on their pinned OS thread. The server bounds response
  delivery and the final flush with a separate two-second deadline and the
  serving context, and `Close` cancels pending I/O and waits for it before
  releasing the handle, so a peer that stops reading can no longer hold a
  connection or block shutdown. The 10-second deadline still bounds only
  receiving a request, never an admitted operation such as a long model
  load; a client that times out may leave that operation's result uncertain,
  and the transport never retries it.
- Five v2 scripts, `Build-V2ForkRuntime.ps1`, `Install-V2Harness.ps1`,
  `New-V2Config.ps1`, `Publish-V2Artifact.ps1` and
  `Test-V2WorkstationSmoke.ps1`, computed default paths from `$PSScriptRoot`
  inside `param()` defaults, which failed when Windows PowerShell 5.1 ran the
  script directly. The defaults are resolved in the script body and an
  explicit path still wins. `Build-V2ForkRuntime.ps1` refuses a missing
  manifest before touching the checkout, since the manifest carries its guard
  against building over an existing runtime, and the smoke test names an
  unknown model or runtime instead of failing on an out-of-range index.
  `Test-V2ScriptEntryPoints.ps1` launches each script in a fresh Windows
  PowerShell 5.1 process (15 checks) and runs in CI.
- Three Go test fixtures (`cmd/cia-credential`, `cmd/cia-monitor`,
  `internal/claudedesktop`) spelled Windows absolute paths as literals; they
  now build them under `t.TempDir()`, so the same checks pass on Windows and
  in the Linux `-race` job.
- The tray no longer fails to start when the saved selection names a model the
  deployment stopped serving: it falls back to the public model and says so.
  A missing launcher script now fails only its own button.
- The Codex launch the tray implemented but never offered is a flyout button.
- The icon's tooltip is shown (NOTIFYICON_VERSION_4 needs `NIF_SHOWTIP`), and
  the Claude gateway check runs at most once a minute instead of on every
  refresh.
- A reachable edge that is not ready because its default model does not fit is
  reported as such, with the reason, instead of "not ready"; the
  `insufficient_physical_memory`, `insufficient_vram_budget` and
  `resource_profile_incomplete` capacity reasons are translated.
- The README no longer says the tray drains and resumes the provider; that is
  `cia-mcp-admin` and the release transaction.

- The browser monitor uses the context window recorded with each historical
  request, so changing or unloading an external model cannot change an old
  request's occupancy. An unknown historical window stays unknown.
- A monitor restart clears the page's old operation state; a late POST reply
  from the previous instance cannot restore it. Action receipt, including the
  response body, has a three-second deadline. After an uncertain result the
  page waits for a fresh snapshot before admitting another action and never
  retries a mutation automatically.
- Removed the unused log-selection expression and console command reexport
  module, and corrected error-string capitalization flagged by Staticcheck.

### Added

- `scripts/v2/eval/responses_contract.py`: the native, stateless Responses
  contract against a literal loopback origin: plain and streamed text,
  namespaced tools with exact arguments, continuation, cancellation and
  recovery, and refusal of stored and stateful responses. Reports carry
  statuses, timings and body hashes, never generated text or credentials, and
  its negative controls cannot pass empty output, truncated SSE, a mid-stream
  error or altered tool arguments.
- `scripts/v2/eval/edge_overhead.py`: 20 to 100 pairs (30 by default) of
  warm Chat requests, one to the edge and one directly to the router,
  alternating which goes first, with the cold warm-ups recorded apart. The
  latency overhead subtracts the runtime's own compute time, and the
  throughput regression compares full request durations. It fails on
  unequal token counts and passes below 50 ms of p95 overhead and 5% of
  throughput regression; both credentials come from the environment only.
  `test_responses_contract.py` and `test_edge_overhead.py` are pure-Python
  self-tests wired into CI beside the existing ones.
- `benchmarks/readiness-20261001/`: the metadata-only evidence of the
  2026-10-01 review: Responses contracts for Gemma, Deep and Agent, two Codex
  client sessions (a single-command check and the fixture fix), edge
  overhead (30 warm Gemma pairs: p95 overhead 18.245 ms; throughput
  regression -0.085%, edge 53.629 against direct 53.583 tok/s, within
  noise), GGUF hashes and provenance, admission, release previews, script
  entry points, the review build and its reproducible rebuilds, and the
  verification totals.
  `docs/history/reports/2026-10-01-deploy-readiness.md` summarizes it and leaves the
  Huge profile's revalidation and the final qualification and publication
  open; `docs/history/reports/2026-10-01-senior-audit-fixes.md` maps the audit's bug
  groups B01 to B09 to their fixes and regression tests.
- `scripts/v2/New-V2ClaudeShortcuts.ps1`: a `Claude Local` shortcut on the
  current user's Desktop and under `IA Local` in the Start menu that calls the
  installed tray's `-claude-local`, with the installed Claude package's logo,
  its six PNG frames copied unchanged into a content-named per-user `.ico`.
  It previews without `-Apply`, refuses to overwrite a shortcut that has
  another target, leaves an identical icon untouched, asks the Shell to
  refresh the changed items, and removes the earlier `Claude oficial` and
  `Claude Gateway` shortcuts, after a backup, only when they point at these
  CIA actions. The native `Claude` entry stays the Anthropic option
  (`docs/history/reports/2026-10-02-claude-instance-choice.md`).
- Browser-monitor lint and DOM regression tests run in CI, in their own
  `Monitor UI` job, without contacting a real service.
- The monitor now publishes a bounded `requests[]` feed that combines measured
  edge requests and external llama.cpp log requests without treating GPU bursts
  as requests. Each count or rate carries its source (`runtime-usage`,
  `runtime-timings`, `server-log`, derived log value, or estimate); absent values
  remain null. `coverage` reports separately how many detected external sources
  have per-request measurements and how many have activity only. The page marks
  estimated rates and explains derived cache counts. When an external model is
  loaded while admission lacks physical memory, it points to the existing
  confirmed stop action instead of acting automatically. Stream events counted
  without runtime usage are kept separate from exact output-token totals.
- The monitor measures requests of tools that bypass the edge. A llama.cpp
  server - the engine under LM Studio and Bionic, or one started by hand with
  `--log-file` - writes each request's counts to its log, and the monitor now
  reads them: prompt, cached tokens, output, prompt-processing and generation
  speed, time to first token, context in use and the board's energy in the
  period. Prompt and cache are derived from the counts the server itself logs;
  they matched its `usage` and `timings` in the measured sample, and only numbers
  are read, never text
  (ADR 0020, section 9). The requests table now lists the edge's requests and
  these together, each with a "via" line, and the speed, context, cache and
  totals figures follow the newest measured request from either. Servers with no
  request log (Ollama and others) still show activity, GPU and energy, with a
  note that says why there are no counts.
- A protected server's refusal is remembered (60 s for 401/403, 30 s otherwise)
  instead of being asked again every two seconds, which had filled Bionic's own
  log with a 401 per pass.
- The monitor shows more of what other tools do and can unload their models. For
  LM Studio / Bionic's own llama-server, whose API is behind a key of its own,
  the model, quantization, window and slots come from the process's launch
  arguments (an allowlist of six flags; the rest of the line, key included, is
  never kept or used), beside its RAM, its start time and the GPU it holds.
  Stretches of activity of tools the edge cannot see - duration, peak GPU and
  power, the board's energy in the period - are listed in the requests table as
  "externa". A "Encerrar processo do modelo" button on each source ends the
  process that holds its model after a native confirmation that defaults to
  Cancel; the page names a source and never a pid, the process is re-identified
  by name and creation time before it is ended, and a fixed list of system,
  desktop and deployment programs is never ended (ADR 0020, sections 6 to 8).
- The models list follows the disk and the tools, not only the manifest. The
  edge's `/api/v1/status` now reports, for each model, `artifact.present` and
  `artifact.size_matches` - from the weights file's metadata, never its path -
  and a model whose file is gone or the wrong size is `available: false` with
  the reason `artifact_missing` or `artifact_size_mismatch`; a file the edge is
  not permitted to stat is "unknown", not missing. The monitor shows it as
  "Arquivo ausente" and disables loading. Its Modelos tab also lists what the
  other tools on the machine hold - for LM Studio / Bionic and Ollama, the
  installed library as well as the loaded models - read from each tool's own
  API.
- `capabilities.reasoning` is a declared, optional capability in the manifest
  schema (it existed in the edge's types but not in the schema, so the monitor's
  "Raciocínio" tag could never light). It is `true` for the four active models,
  on the evidence of the qualification runs, where `reasoning_content` was
  present in 31 of 33 cases for Gemma, 32 of 33 for Qwen3.6 and 37 of 37 for
  each Qwen3.8 profile. It records an observation, not the quality of the
  reasoning, and the edge enforces it on the OpenAI routes like the other
  capabilities (see the capability-enforcement entry under Changed above): an
  explicit reasoning request to a model where it is `false` is refused there.
  The monitor's capability tags say in their tooltips what each one
  qualifies; a struck-through tag is a feature those routes refuse for that
  model, while `/v1/messages` omits optional tools and never forwards
  thinking (docs/MODEL_PROMOTION.md).
- The monitor describes the machine, not only the edge (ADR 0020). New cards
  report the GPU's power draw, the energy accumulated since the monitor started
  and its temperatures and clocks, read from AMD's driver library; index 73 of
  its power-management log was identified by measurement (70 W at the desktop,
  about 280 W while a model generated). A list shows which processes hold the
  GPU, whatever program they are. A discovery pass finds other inference tools
  on loopback - LM Studio / Bionic, Ollama, a stand-alone llama.cpp server and
  OpenAI-compatible servers - with GET only and no credential, and reports the
  models they have loaded, their quantization and window, and whether they are
  working; llama.cpp's slots also give a live token rate. When another tool is
  using the GPU the page says so (phases `external` and `external_ready`)
  instead of "Ocioso", and it keeps describing the machine when the edge does
  not answer. Off AMD hardware the power cards read as unavailable.
- Evaluated and rejected on 2026-09-29: yuxinlu1's agentic fine-tune of Gemma 4
  12B (Q4_K_M, Apache-2.0) at 262144 tokens. Admissible at 256k, retention 0.96
  to 196k and 0.875 at 240k, 27/33 on the quality suites in a third of the time
  because it reasons far less, but it rewrites literal tool arguments (3 of 3
  failures) and its lead over the QAT does not survive the QAT's reasoning
  budget. The manifest entry and the GGUF were removed; the campaign evidence
  and `docs/history/reports/GEMMA4-AGENTIC-QUALIFICATION-20260929.md` stay.
- `cia-monitor` (`cmd/cia-monitor`, `internal/monitor`): a read-only browser
  monitor in the spirit of Strata's Monitor tab (ADR 0019). One page, refreshed
  every second: the request's phase (queued, loading the model, reading the
  prompt, generating) with live output, tokens per second, time to first token
  and progress against the output ceiling; GPU utilization, VRAM, shared memory
  with the edge's paging verdict, CPU, RAM, commit and disk with two-minute
  sparklines; a context gauge with cache reuse and the compaction threshold;
  the recent requests with totals; the model roster; and the client base URLs.
  It listens on a literal loopback address (`127.0.0.1:18095` canary, `:8095`
  final), answers only its own Host names, emits a strict
  Content-Security-Policy and holds no credential.
- Model controls in the monitor: load the chosen model (the pipe's `switch`)
  and unload the loaded one, from the Monitor tab or a model's card. Requests go
  over the ADR 0015 administrative pipe, answered only by the installed
  `cia-edge.exe`, and only after four checks: the request comes from the
  monitor's own page (exact `Origin`, `Sec-Fetch-Site`, custom header, JSON);
  the connection's owning process runs as the monitor's user, read from the
  kernel's TCP table; the operator approves a native dialog that names the
  operation and model, defaults to Cancel and expires after 45 s; and the model
  is one the edge lists, with one operation at a time and none while inference
  holds the gate. `-admin-pipe off` removes the buttons. Exercised on the
  reference workstation: a load confirmed in the dialog had the model serving
  in five seconds.
- `Build-V2Binaries.ps1` builds, tests and stages `cia-monitor.exe` with the
  other components. It is not yet part of the approved release set, so
  `Complete-V2Deployment.ps1` does not install it.
  The page is hand-written HTML, CSS and JavaScript compiled in with
  `go:embed`, with no framework or npm tree; tests fail on any HTML sink in the
  script or inline script and style in the page. Machine counters come from PDH
  through `PdhAddEnglishCounterW` (GPU utilization as Task Manager defines it),
  `GlobalMemoryStatusEx`, the llama-server process, and D3DKMT for the
  adapter's name and size. Measured cost: about 0.5% of one core and 28 MiB.
- `GET /api/v1/inference` on the edge's control listener: the requests holding
  an admission slot and the last 64 finished ones, as numbers only — prompt,
  cached and output tokens, prompt and decode rates, time to first token,
  duration, status and finish class — plus totals since start. The counts are
  llama-server's own `usage` or `timings`, read from the response on its way to
  the client without altering a byte; a streamed answer with neither is counted
  by token events and marked `output_estimated`. Successful reads are not
  recorded in `recent_events`, so polling does not evict the event log.
- `model_statuses[].process_state` in `/api/v1/status`: the router's state for
  each model's process, restricted to its known words, so a model being loaded
  can be told from a long prompt.
- `benchmarks/agentic-reuse-b10549-20260928/`: the agentic incremental-reuse
  gate run against the pinned upstream runtime (b10549) with the
  `qwen38-27b-agent-128k` and `qwen36-35b-a3b-huge-256k` manifest entries. All
  six cells pass Gates B, C and D (~55k to ~257k tokens, 98% of the Huge
  window) with zero full re-prefills: a turn processes its increment, or about one `ubatch` when the
  harness rewrites the last assistant turn — the result ADR 0010 assumed
  upstream could not produce. `Run-AgenticReuse.ps1` in the same directory
  starts a manifest profile through the production argument builder, refuses to
  run beside any existing `llama-server`, stops only the process it started,
  and rebuilds a summary from saved evidence with `-SummarizeOnly`.
- Second llama.cpp runtime for Qwen3.8 agentic long context, built from a pinned
  `spiritbuun/buun-llama-cpp` commit (ADR 0010). The upstream build is untouched
  and remains the baseline and the fallback; the fork is a `candidate`,
  experimental, and initially exclusive to Qwen3.8-27B. `engine` stays
  `llama.cpp` because the fork preserves the `llama-server` interface, so
  llama-swap remains the only lifecycle authority and no runtime abstraction was
  introduced. Retiring it is a manifest edit.
- Typed runtime provenance in `config/models.schema.json`: `variant`
  (`upstream`/`fork`) and a closed `provenance` object carrying source
  repository, a full 40-hex `source_revision`, optional upstream ancestry,
  checkpoint-fix evidence with the gate-report hash, and the build configuration
  (backend, GPU targets, Release, `llama-server` only). Branch names, tags and
  `HEAD` cannot be expressed; `additionalProperties: false` stays closed
  throughout and no `extra_args` or metadata map was added.
- `cia-fork-gate` (`cmd/cia-fork-gate`, `internal/forkgate`): refuses to accept a
  fork commit on the strength of a patch being present. It compiles the fork's
  own checkpoint-selection predicate out of the pinned tree and asserts a
  semantic invariant — for recurrent and hybrid models the verdict must not vary
  with `pos_min` or the position threshold anywhere in their range, must turn on
  the recurrent frontier instead, and must leave transformer selection unchanged
  — which is the correction discussed in `ggml-org/llama.cpp#22384`. Structural
  checks cover short-prompt capture, frontier-accurate capture, retention of
  generation checkpoints, the option set the profile needs, and the fork's
  shipped defaults. The gate fails closed, including when no compiler is
  available, and its report hash is recorded in the manifest.
- `Build-V2ForkRuntime.ps1`: pins the commit, verifies the checkout, runs the
  provenance gate before compiling anything, builds Release/ROCm/`gfx1201`/
  `llama-server` only, installs into a directory carrying the commit, refuses to
  write where an existing manifest runtime lives, hashes the artifact, re-checks
  the binary's own `--help`, and prints the manifest entry for review.
- `Measure-V2AgenticReuse.ps1`: the agentic incremental-reuse regression from
  `BENCHMARKS.md` as an executable gate. It grows a synthetic, seeded context by
  small increments interleaved with tool calls and records per turn the context
  size, new versus processed prompt tokens, reuse ratio, prefill and decode
  throughput, turn latency, MTP acceptance and memory — from the server's own
  `cache_n`/`prompt_n` counters, never from a rate. Emits
  `incremental_reuse_pass` or `incremental_reuse_fail` and a non-zero exit,
  plus `agentic_turn_efficiency` as supporting evidence.
- `Compare-V2Runtimes.ps1`: upstream-versus-fork A/B that refuses two reports
  whose fixture hash, seed, context, increment, turn count, output cap or
  threshold differ, so a table can only be produced from a real comparison.
- `Test-V2AgenticHarness.ps1`: exercises the measurement and comparison scripts
  against scripted servers in the reusing and re-prefilling states, with no GPU
  and no model, because a gate that cannot fail is not a gate.
- Runtime observability in `/api/v1/status`: a `runtimes` block and per-model
  runtime identity (id, state, engine, variant, backend, commit, abbreviated
  artifact hash, checkpoint capability), configured context, and checkpoint
  configuration. Installation paths, credentials, prompts and responses are
  deliberately absent, and `/v1/models` is unchanged.
- Buun qualification profiles and sweeps in `model-test-matrix.json` (gates A
  through D, plus an upstream control at identical settings), with the checkpoint
  count/spacing, `spec_draft_n_max` and near-256k context sweeps recorded as
  sweeps rather than as settled values.
- `Resolve-V2QualificationRequestBudget` in `Common.ps1`: one source of truth for
  the HTTP `max_tokens` a qualification run may request. Explicit `-MaxTokens`
  wins, otherwise a positive `n_predict` -- the profile's own generation contract
  -- becomes the ceiling, otherwise each suite keeps its fixture default. It
  shares the answer-reserve invariant with `Assert-V2ManifestSemantics` through a
  new `Test-V2AnswerReserve`, so a profile the manifest accepts cannot become a
  benchmark that is impossible to run.
- `-DryRun` on `Invoke-V2ProfileQualification.ps1`: resolves the budget, builds
  both the llama-server and `qualify.py` command lines, prints them and stops
  without loading anything. A multi-hour cell can be reviewed -- and asserted on
  by a fast test -- before the night it costs hours.
- `-ConstrainedRequestBudgetDiagnostic`: the named way to measure a request cap
  below the profile's answer reserve on purpose. Without it the combination is
  refused before the model loads; with it the report is stamped as a diagnostic.
- `request_budget` in every qualification report (effective ceiling, its origin,
  reasoning budget, answer reserve) and `policy_profile` (`baseline` or
  `diagnostic`) in `qualify.py` output, so a future `NO_ANSWER` is attributable
  to either the deployed contract or a named benchmark cap.
- `scripts/v2/eval/test_tool_grading.py` and `scripts/v2/eval/test_qualify_budget.py`:
  pure-Python self-tests, no server and no toolchain, wired into CI. They pin the
  budget arithmetic, the retention context clamp, the failure taxonomy, nested
  and literal tool-argument grading, and -- the regression that matters -- that
  every literal a fixture grades byte-exactly is supplied byte-exactly in its
  prompt.
- Named `unity_impl` regressions in `test_verifiers.py`: a known-good
  `ProjectilePool` compiles against `UNITY_SHIM`; the answer
  `qwen38-27b-deep-32k` produced on 2026-08-23 does not, and the toolchain output
  must name `CS0136`; the same answer with the scope repaired compiles again.
  The 2026-08-23 verdict is now falsifiable by running something rather than by
  re-reading a report.
- Argv-quoting regression in `Test-V2ConfigGeneration.ps1`: a multi-word
  `reasoning_budget_message` must survive command construction as one argv token,
  through both the benchmark and the production path. A regression that
  re-introduces the raw-array pattern makes `budget` a token of its own again,
  which is what killed the first Huge-256k launch.
- `internal/panel/capability_contract_test.go`: pins what
  `capabilities.function_calling` means -- required rather than defaulted,
  carried verbatim into the projection, and deliberately not a launch gate --
  and `Test-V2HarnessConfig.ps1` now asserts the Codex catalog's
  `supports_parallel_tool_calls` tracks it exactly in both directions.
- `docs/history/reports/HARDENING-post-qualification-20260823.md`: the harness changes,
  a staged and explicitly unqualified Gemma reasoning-budget candidate, the
  preserved Qwen3.6-35B-A3B status, and the exact commands for the physical
  re-run. Nothing in it has been run.
- `Get-V2EffectiveGenerationCeiling` / `effective_generation_ceiling`: the
  tokens a run can actually generate, `min(request_max_tokens, n_predict)`.
  llama-server stops at `n_predict` whatever `max_tokens` asks for, so a request
  above it is arithmetic and not headroom, and every budget rule now reads this
  number instead of the request.
- `Get-V2BudgetProfile` / `budget_profile`: `deployment`, `constrained` or
  `expanded`, recorded in every plan and every qualification report. Only
  `deployment` -- the profile measured exactly as it is served -- is a baseline.
- `INSUFFICIENT_CONTEXT_RESERVE`, a canonical failure name for a retention probe
  whose prefill leaves no room for even a floor-sized answer.
- `qualify.py --n-predict`, so the verifier is told the profile's own generation
  contract rather than inferring it from a request the server is about to
  truncate. `Invoke-V2ProfileQualification.ps1` forwards it whenever `-NPredict`
  is set.
- Deterministic regressions for all of the above, in the existing fast gate:
  `CEILING_TABLE`, `BUDGET_PROFILE_TABLE`,
  `test_impossible_expanded_budget_is_refused`, `test_policy_profile` and
  `test_retention_insufficient_context_reserve` in
  `scripts/v2/eval/test_qualify_budget.py`, mirrored by `Assert-EffectiveCeiling`
  and `Assert-BudgetProfile` in `Test-V2ConfigGeneration.ps1`.

### Changed

- The v1 Python stack is removed: `control/` (the HTTP panel), `mcp/` (the
  Python MCP server and its client registrations) and the scripts that started
  or registered them (`local-llama-tray`, `start-local-llama-panel`,
  `install-`/`uninstall-local-llama-startup`, `register-unsloth-mcp`). It was
  already stopped, its Startup shortcut disabled and no client registered it;
  `cia-tray`, `cia-monitor` and `cia-mcp` replace it. The profile benchmark
  scripts and `model-test-matrix.json` stay: they are independent of the panel.
- The roster shown by the monitor, Codex and OpenCode is four models. The
  Ornith 1.5 35B-A3B profile is removed from `config/models.yaml` together with
  its chat templates, their CI contract test and its weights; its campaign
  evidence under `benchmarks/` stays as history. The 128k
  `gemma4-12b-qat-ud-q4xl` alias (the same GGUF as the 256k entry) is `retired`
  with no deployments. Display names now state the model, its
  weights quantization and its context window
  (`Qwen 3.8 27B | UD-Q3_K_XL | 128k context`) instead of role slogans and
  "candidate". The first manifest entry is the 256k Gemma so the semantic tests,
  which mutate `models[0]`, keep exercising an active model. Client catalogs
  were regenerated; an installed edge shows the change after the next release.
- ADR 0019 supersedes the direction of ADR 0018. `cia-console.exe` and its
  React frontend were frozen, not developed and not deployed, until the
  operator removed them (see Removed). `cia-tray.exe` keeps every
  administrative operation except the monitor's two confirmed model controls
  (ADR 0019, section 4).
- `config/models.yaml` declares `cache_ram_mib: 8192`, `ctx_checkpoints: 32`,
  `checkpoint_min_step: 8192` and `cache_idle_slots: true` on five of the six
  active profiles. These are the runtimes' own defaults, so the served
  behaviour is unchanged, but admission now charges the 8 GiB host prompt cache
  it previously never saw: the Huge profile needs 32.6 GiB of available commit
  instead of 24.6. `gemma4-12b-qat-ud-q4xl` stays undeclared by operator
  decision.
- `provider.public_model` is `gemma4-12b-qat-ud-q4xl-256k`: the same GGUF with
  a 262,144-token window and the reasoning budget that took it from 26/34 to
  31/34 (ADR 0016, addendum). `New-V2ClientCatalogs.ps1` regenerated both
  OpenCode providers, and the Codex catalog did not change. Both Codex
  profile TOMLs pinned the new id until they moved to
  `qwen38-27b-agent-128k`, which qualifies the tools Codex needs (see the
  Codex profiles entry under Changed above). The public model now needs
  26.9 GiB of available commit at admission (17.5 before), and a prompt that
  fills its window pays up to 12.7 minutes to first token.
- `cia-mcp-inference` no longer has a built-in model: without
  `CIA_MCP_INFERENCE_MODEL` it fails at startup and names the installer. The
  compiled fallback was `local-coding`, removed from the roster on 2026-08-22,
  and the Codex, Claude Code and OpenCode registrations still pinned it — a
  model the edge's allowlist no longer admits. `Install-V2McpInferenceIntegrations.ps1`
  now pins the installed manifest's `provider.public_model` when `-Model` is
  omitted and refuses any model that manifest does not list as active; it can
  restate the delegate's limits (`-MaxOutputTokens`, `-Timeout`,
  `-Temperature`) instead of resetting them to 4096 tokens and the defaults;
  and it accepts a Codex config whose END marker Codex itself dropped on
  rewrite, while duplicate markers still fail. `cia-mcp-smoke` requires
  `-model`. The integration README states the new pin and marks its
  measurements as taken on the removed model.
- `Test-V2ConfigGeneration.ps1` proves byte stability on a copy of every
  manifest entry stripped of its tuning fields, instead of requiring an untuned
  real entry, and derives its cases from a stripped template.
  `Test-V2Manifest.ps1`'s semantic cases start from a copy whose `models[0]`
  carries no tuning fields. Both used to break as soon as the first entry
  declared a field a case adds (`MemberAlreadyExists`), or every entry declared
  one; verified against a scratch manifest in which all twelve entries do.
- `TUNING.md` §1.4 no longer states that context checkpoints fail on hybrid
  models: it carries the b10549 measurement, keeps #24055/#22384 as history,
  and records that leaving `cache_ram_mib` undeclared does not disable b10549's
  default 8 GiB host prompt cache, which admission therefore never charged.
  §1.2, §1.5, §2 and §3, `BENCHMARKS.md`, ADRs 0009 and 0010 (addenda; statuses
  unchanged) and the `model-test-matrix.json` notes follow it.
- Tool-argument strings are compared byte-for-byte instead of through `norm()`,
  which folded case and stripped whitespace. `Vendor/**` matched `vendor/**` and
  `FOO[0-9]+` matched `foo[0-9]+`, so `literal_identifier` could not see the case
  it asks a model to preserve. Re-graded against all 44 tool rows in the raw
  2026-08-23 arguments this changes no historical verdict. Retention probes keep
  the lenient comparison, where `"Go" == "go"` is correct.
- Three tool fixtures now state every literal the grader demands.
  `tool_pick_search_many_nested` and `literal_regex` said "excluding vendor" while
  grading against `vendor/**`; `literal_cs_glob` demanded `case_sensitive: true`
  -- a required schema field -- from a prompt that never mentioned case. **No
  expected value changed and no verifier was loosened**: `vendor`, `vendor/`,
  `vendor/*` and `vendor/**` remain four different arguments. The 2026-08-23
  scores stand as measured.
- The coding-fixture output cap is the named `coding_tasks.DEFAULT_MAX_TOKENS`
  rather than a literal, and is documented as a floor for a fixture that a
  profile ceiling overrides -- never something to raise to suit one profile.
- Failure taxonomy extended so a transport failure can no longer be read as a
  model result: `REQUEST_TIMEOUT`, `REQUEST_ERROR`, `MODEL_OUTPUT_FAILURE`,
  `TOOL_ARGUMENT_ERROR` and `STRUCTURED_OUTPUT_ERROR` join the existing
  `NO_ANSWER` / `OUTPUT_LENGTH` / `REASONING_EXHAUSTED` set, every suite tags its
  exception rows, and the toolchain-level `TIMEOUT` is renamed `VERIFIER_TIMEOUT`
  to keep it distinct from an HTTP timeout. `COMPILE_ERROR` now also matches
  `dotnet` output in pt-BR, the host locale. Output exhaustion is still never
  converted into a compile failure.
- The retention suite receives the resolved profile ceiling, clamped to the room
  left in the context window and never below its 4096-token floor, and reports
  which of `fixture` / `profile` / `context-clamped` applied.
- An explicit `-MaxTokens` above the profile's `n_predict` no longer resolves as
  though those tokens existed. `-NPredict 8192 -MaxTokens 32768
  -ReasoningBudget 24576` used to compute a reserve of `32768 - 24576 = 8192`
  and pass; the server would have stopped at 8192 with 24576 already spent
  thinking, a reserve of **-16384**. The effective ceiling is now `min()` of the
  two and the combination is refused before the model loads, exactly as
  `-MaxTokens 8192` already was. The operator's request is still recorded
  verbatim beside it -- both numbers are kept.
- `policy_profile` reads `baseline` only when the generation budget was the
  served one too. An explicit ceiling unlike the profile's contract, or
  `--allow-constrained-request-budget`, now makes the cell `diagnostic` the same
  way a non-default system or tool policy always did. The runner warns at plan
  time rather than leaving it to be noticed in the report.
- `resolve_retention_reserve` returns `(0, INSUFFICIENT_CONTEXT_RESERVE)` when
  the prefill leaves less than the 4096-token floor, and `run_retention` sends no
  request at all: the row records the window arithmetic and its taxonomy. It
  previously returned 4096 regardless -- including on the path that never
  consulted the window -- and sent a request the server had to reject for
  exceeding `n_ctx`, which reads like a model failure. The corpus is never
  silently shrunk; a probe at 240k that quietly becomes one at 220k is a
  different measurement wearing the same label.
- `docs/history/reports/HARDENING-post-qualification-20260823.md` step 5 splits the Gemma
  cell in two. It previously A/B-tested the candidate at 16384/8192 in step 4 and
  then ran the full qualification against the profile *as served today*, which
  qualifies nothing. `gemma4-12b-control-full` stays as the control and
  `gemma4-12b-candidate-full` carries `-NPredict 16384 -ReasoningBudget 8192` in
  every suite; only the latter can qualify the candidate.
- Two wrong claims in the same document are corrected: 8192 is the minimum
  **answer reserve** the output contract chose, not "the smallest default any
  suite uses" (`tools`, `literal_tools`, `json` and `retention` all default to
  4096); and step 3 does not issue 4096-token requests, because a profile's
  `n_predict` raises the request ceiling to 8192 or 32768.
- `capabilities.function_calling` is documented in the schema and in
  `MODEL_PROMOTION.md` as a per-artifact deployment guarantee proven through
  `internal/edge/namespace.go`, not a description of what a chat template can do.
  `gemma4-12b-qat-ud-q4xl` scoring 6/7 on the tool suite against llama-server's
  own endpoint is a different measurement and the flag stays `false`.
- `docs/history/reports/QUALIFICATION-CAMPAIGN-20260823.md` carries an appended errata
  section. The measured tables above it, and every file in
  `benchmarks/campaign-20260823-full/`, are unchanged.
- `cache_idle_slots` is three-valued in the generator. Absent still emits
  nothing, so every model generated before the field existed keeps a
  byte-identical command line; a declared value now emits `--cache-idle-slots`
  or `--no-cache-idle-slots`. Silence cannot disable a runtime default that is
  on, which is the case on the fork.
- `Assert-V2ManifestSemantics` refuses a model on a fork runtime that leaves
  `context_shift`, `kv_unified`, `cache_ram_mib`, `cache_idle_slots`,
  `ctx_checkpoints` or `checkpoint_min_step` to the runtime's own defaults; a
  fork runtime without provenance or pinned to a moving reference; provenance
  declared without `variant: fork`; and a `provider.public_model` served by a
  fork runtime that is not qualified or enabled.

### Unchanged, deliberately

- The upstream llama.cpp runtime entries, their hashes, paths, environments, and
  every model bound to them, including all 4B/9B/12B behaviour and
  `provider.public_model`. `Test-V2ConfigGeneration.ps1` still proves the
  generated command line is byte-identical for all six existing models.
- Admission control. The fork profile offloads tensors, so it fails closed with
  `resource_profile_incomplete` until its VRAM, RAM and commit peaks are measured
  on the target GPU; there is no fork branch in `capacity.go`.
- `provider.max_loaded_models = 1`, `parallel = 1`, the loopback-only boundary,
  the credential and ACL model, llama-swap as lifecycle authority, and the
  absence of any cloud fallback.
- The prompt cache and `/slots` persistence stay out of scope: `cache_ram_mib` is
  pinned to `0` and `cache_idle_slots` to `false` on the fork profile. Context
  checkpoints and prompt caching are different mechanisms, and only the first is
  being qualified. VBR, TurboQuant, TCQ and the fork's own KV types stay off.

### Added

- Go-based v2 edge, MCP, and Windows Credential Manager helper foundations.
- Single provenance- and checksum-based model/runtime manifest with JSON Schema.
- llama-swap v240 template with lazy loading, 900-second TTL, router authentication, no aliases, one active model, and no retained log buffer.
- Canary/final configuration generator and hidden scheduled-task launchers, all preview-only by default.
- Installation, artifact, listener, side-effect, and secret-pattern verification scripts.
- Architecture, threat model, runbook, promotion, benchmark, security, contribution, licensing, and ADR documentation.
- Windows CI for Go quality gates, PowerShell parsing, manifest validation, vulnerability analysis, and secret scanning.
- Native Win32 `cia-tray` operator panel with live status, explicit lifecycle
  operations, atomic selected-model state, capability-aware harness launchers,
  single-instance protection, and no new listener or UI framework dependency.
- Supported Unsloth canary/final launchers that leave private Studio state
  untouched and never restore the retired external connection.
- Approved-hash, atomic installers for staged Edge/MCP/tray binaries and an
  approved-plan transactional harness installer.
- Separate `cia-mcp-inference` bridge with one bounded `local_ai_delegate`
  tool, direct Credential Manager authentication, and provider-preserving
  global integrations for SOTA Codex, Claude, and OpenCode sessions.
- Metadata-only MCP live probe, DPAPI-backed transactional client registration,
  and an idempotent current-user Startup shortcut for the native panel.
- Python quality-eval and long-context/tool-call stress-eval scripts
  (`scripts/run-profile-quality-eval.py`, `scripts/run-profile-stress-eval.py`),
  mirroring the existing PowerShell quality harness for cross-language reuse
  and adding a needle-in-haystack plus forced-tool-call test the PowerShell
  suite did not have.

- Manifest support for models too large to fit entirely in VRAM: optional typed
  fields `context_shift`, `kv_unified`, `cache_ram_mib`, `ctx_checkpoints`,
  `checkpoint_min_step`, `cache_idle_slots`, `spec_decoding`, and
  `tensor_overrides`, plus `runtimes[].device.vram_mib`. `additionalProperties`
  stays closed; a generic `extra_args` escape hatch was deliberately rejected
  (ADR 0009).
- `Test-V2ConfigGeneration.ps1`, run in CI, proving that a model declaring none
  of the new fields still generates a byte-identical `llama-server` command line,
  so growing the schema never rewrites a published deployment.
- VRAM dimension in edge admission control: a measured `peak_vram_gib` plus the
  documented 1 GiB reserve is checked against the runtime's declared device
  budget, reported as `insufficient_vram_budget`.
- Physical-RAM dimension in edge admission control, reported as
  `insufficient_physical_memory`. `GlobalMemoryStatusEx` was already being called
  and `AvailablePhysical` already sat in the struct, discarded; `peak_ram_gib`
  likewise already existed in the schema and was never read. Commit bounds what
  may be reserved, physical bounds what may stay resident — for a model with
  weights offloaded to system RAM, only the second predicts throughput.
- Measurement rules for the resource envelope in `docs/MODEL_PROMOTION.md` and
  `docs/BENCHMARKS.md`: `peak_commit_gib` is a delta and must be recorded with
  its idle baseline (`idle_commit_gib`) and with a **cold prompt cache**, since
  admission adds `cache_ram_mib` separately as its full ceiling. Without that
  rule the same gibibytes were charged twice.
- `docs/TUNING.md`: bottleneck diagnosis and tuning. Gives the memory-bandwidth
  ceiling as arithmetic so a measured rate can be judged against its hardware
  limit instead of intuition, a symptom-ordered decision tree, and the tuning
  levers ranked by effect. Quantifies what offload actually costs on this
  platform: the first gibibyte moved off the GPU costs ~37% of decode
  throughput, and a fully resident smaller quant can be ~4.7x faster than an
  offloaded larger one. Section 1.1 works through speculative decoding: MTP
  amortizes weight reads but not arithmetic, so on a CPU-resident portion the
  optimal draft depth collapses to 2-3 and a depth of 7 can be *slower* than not
  speculating at all. Includes a sensitivity table over CPU GEMM throughput, the
  one constant this repository has never measured.
- `docs/TUNING.md` §1.2: how to estimate the VRAM/RAM/commit envelope from the
  model card plus the one measured anchor, before downloading anything. Surfaces
  that Windows commit tracks **VRAM**, not RAM — the 9B consumed 8.06 GiB of
  commit against 6.66 GiB of VRAM with zero CPU-resident weights, so a 27B costs
  ~16 GiB of commit even with no offload and no prompt cache. Also shows the
  template's 96k / KV `q8_0` split needs ~5.1 GiB offloaded rather than 4.4, and
  that 128k with `q4_0` KV needs *less* offload than 96k with `q8_0`.
- `docs/TUNING.md` §1.3: the quality/speed frontier for choosing a quantization.
  Community IQ4_XS builds of this model span roughly a gibibyte, which on this
  hardware is ~60% of decode throughput, so build selection outweighs every
  serving flag. Records that `Q3_K_XL` on 27B-class Qwen measures above 0.1 KLD
  with 85-90% top-token agreement, against a 0.08 "quality drops" threshold, so
  dropping a level is a real cost rather than a free win. Also documents two
  silent MTP killers: quantization tooling dropping the `nextn` head entirely,
  and draft acceptance collapsing at particular `--ctx-size` values on a
  ~2048-token period (llama.cpp #23658).
- The `blk.64` rule, the most consequential per-tensor fact about this model: the
  MTP head must be quantized to Q5_K or higher. Reported measurements put a
  Q4_K MTP block at **0% draft acceptance** — speculation fails completely and
  silently — against 73-74% for builds keeping it at Q5_K-Q8_0. The nominal
  quantization label does not reveal which you have, so `gguf-dump` verification
  is now a precondition in `RUNBOOK.md` §11.0b and `BENCHMARKS.md`. This also
  reverses earlier guidance to prefer the most compact build: compact builds are
  precisely the ones likely to have quantized `blk.64` down.
- `Qwen/Qwen3.8-27B` (Alibaba, Apache-2.0) recorded as the authoritative
  reference for the family across `TUNING.md`, `RUNBOOK.md`, and
  `model-test-matrix.json`. Every GGUF is a derived artifact whose publisher,
  revision, and per-tensor choices are recorded and verified separately; the
  matrix no longer names a GGUF publisher until one passes the `blk.64` check.
- `docs/RUNBOOK.md` §11.0b: choose the build and verify the MTP head survived
  quantization before downloading or benchmarking anything.
- `docs/TUNING.md` §1.4: context checkpoints are upstream-reported non-functional
  on hybrid/recurrent models (llama.cpp #24055, #22384 — created then immediately
  invalidated, fix unmerged). `cache_ram_mib` therefore buys nothing on Qwen3.8
  today and is worse than neutral, since admission charges it to commit in full
  and commit is the binding constraint. The RUNBOOK template omits the cache and
  checkpoint fields until the new agentic profile demonstrates real restoration.
- Agentic context-restoration benchmark (`qwen38-27b-iq4xs-agentic-restore`):
  60k base context grown by small increments interleaved with tool calls,
  recording prompt tokens processed against tokens new per turn. It is a
  regression gate — a turn after the first that reprocesses near the full context
  fails — and doubles as the acceptance test for whether a build fixed the
  upstream checkpoint defect.
- Evidence labels in `docs/BENCHMARKS.md` (`measured`, `modelled`,
  `upstream-reported`, `unverified on gfx1201`), and their application: the
  bandwidth and MTP tables are modelled, the kernel and `blk.64` figures are
  upstream-reported, and nothing about Qwen3.8-27B is measured here yet.
- `docs/ARCHITECTURE.md`: concurrency is enforced in four independent places,
  and the edge refuses a `CIA_EDGE_MAX_ACTIVE` other than `1` (see the entry
  under Changed above; the note first said that raising it alone only
  converts queue waiting into upstream contention). Records what a real
  concurrency change would have to move together, and why the single-slot
  invariant is what the static VRAM budget depends on.
- Gate zero judges prefill as well as decode (`pp512`, `pp8192`, cold TTFT
  alongside `tg128`): a hybrid model can decode acceptably while prompt
  processing is severely degraded, which for a large standing context is the
  more expensive failure. Comparison is against saved baselines and the modelled
  ceiling rather than an invented threshold.
- `docs/RUNBOOK.md` §11.0: reclaim the idle commit baseline before measuring
  anything else. The 2026-07-20 validation recorded 31.82 GiB committed with no
  model loaded against a 42.30 GiB limit, which constrains a 27B more than the
  choice of quantization does.
- Hybrid Gated DeltaNet benchmark protocol in `docs/BENCHMARKS.md`, including the
  kernel go/no-go gate, the sweep matrix, and a cache-restoration measurement;
  matching `qwen38-27b-*` profiles in `model-test-matrix.json`.
- `docs/RUNBOOK.md` section 11: onboarding procedure for a partially offloaded
  hybrid model, and a capacity-`reason` interpretation table.

### Changed

- `--parallel` is now emitted from `model.parallel` instead of a hardcoded `1`.
  The schema still pins the value to `1`, so generated output is unchanged.
- `--context-shift` is no longer emitted unconditionally. Models with a recurrent
  state cannot be shifted, and a model that sets `context_shift: false` now gets
  an explicit `--no-context-shift`.
- Required commit for admission now includes `cache_ram_mib`. llama-server's
  host-RAM prompt cache is charged against the Windows commit limit, and the gate
  previously could not see it at all.
- The `canary_resource_measurement_pending` escape hatch no longer covers models
  that declare `tensor_overrides` or a non-zero `cache_ram_mib`; those fail closed
  with `resource_measurement_required` until measured.
- `healthCheckTimeout` 180s to 600s and Codex `stream_idle_timeout_ms` 300s to
  900s. Both were sized for models that load and prefill entirely in VRAM.
- `systemCommitHeadroomGiB` becomes `systemMemoryStatus`, returning a
  `memorySnapshot` with both host memory axes; the `Server.commitHeadroom` hook
  becomes `Server.memoryStatus`. Signature change only — the injection point the
  tests use is unchanged.
- The `cache_ram_mib` starting value in the RUNBOOK §11.3 template drops from
  6144 to 2048. It was chosen against the nominal 10 GB RAM budget rather than
  against the 10.48 GiB of commit headroom actually measured, and the gate adds
  it in full on top of the model's own peak.
- `scripts/bench-llama.ps1` accepts `-RuntimeRoot`, `-NGpuLayers`, `-Label`, and
  `-RocBlasUseHipBlasLt`, and refuses `-UBatchSize` in the 65..256 band that
  collapses throughput on hybrid models.
- MTP draft depth for offloaded profiles drops from 5 to 3, in the RUNBOOK
  template and the `qwen38-27b-*` test-matrix profiles. 5 was carried over from
  resident-model guidance; speculation amortizes weight reads but not
  arithmetic, so a CPU-resident portion is compute-bound and each extra drafted
  token past a shallow depth costs more than it returns. `--threads` becomes a
  tuning variable for the same reason and is now part of the sweep matrix.

### Fixed

- Tray dashboard `Abrir Codex`/`Abrir OpenCode` only enabled for the model with
  the *persisted* selection (`Selecionar`) instead of whichever model was
  highlighted in the list; launch now targets the highlighted row.
- Codex canary launcher's console closed instantly on completion or error,
  hiding any output, because `powershell.exe` ran without `-NoExit`. Confirmed
  `codex.exe` is a genuine CLI that needs a real console (not a packaged-app
  shim) and restored `CREATE_NEW_CONSOLE` for it.

### Changed

- Removed `Abrir Codex` from the tray dashboard and tray context menu: the
  unified ChatGPT desktop app's bundled Codex mode has no GUI provider picker
  for custom/local providers (tracked upstream as `openai/codex#29156`); the
  CLI-only path remains available via `Start-CodexLocalCanary.ps1`.
- Registered the five non-Ornith canary models with validated
  `chat_completions` support (Qwen 3.5 ×3, Gemma 4 12B ×2) in the Codex and
  OpenCode local-only catalogs, with per-model `reasoning`/`tool_call`
  capability flags; left the two unvalidated Gemma 4 31B variants out
  (`chat_completions`/`streaming` not yet confirmed for them).
- Added the local provider to the personal default OpenCode configuration
  alongside existing cloud providers, previously reachable only through the
  isolated canary launcher; the OpenCode Start Menu shortcut now routes
  through the credential helper so the local provider authenticates without a
  standing plaintext environment variable.
- Raised `cia-mcp-inference` output-token ceiling (4096 → 65536 tokens) and
  the edge's upstream response timeout (2 min → 30 min), which were silently
  truncating and timing out ordinary delegate responses; added a configurable
  `temperature` (default 0.2, previously unset).
- Raised `local-coding` KV cache precision (`q4_0` → `q8_0`) and weight
  quantization (`Q4_K_M` → `Q8_0`, 9.53 GB); ~10.8 GiB VRAM measured with the
  full 131072-token context resident (within the operator's stated headroom).
- Lowered `local-coding` weight quantization again in the source manifest
  (`Q8_0` → `Q5_K_M`, 6.47 GB) to recover memory headroom, keeping KV cache at
  `q8_0`/`q8_0`; publication to the installed canary is staged and still
  awaits an elevated `New-V2Config.ps1 -Apply` run. llama.cpp's own
  device-memory fit dropped from 10764 MiB to 8210 MiB (~2.5 GiB recovered) at
  the full 131072-token context. A same-conditions A/B against the prior
  `Q8_0`/`q8_0` config (identical port, context, and quality-eval battery)
  showed no regression: 4/4 on the instruction-following/arithmetic/
  list-reasoning/config-recall suite with reasoning enabled, and a matching
  pass on a new long-context stress test (106745-token haystack, a fact
  planted at ~50% depth, correctly retrieved and reused as a forced
  tool-call argument).
- Removed the two never-validated Gemma 4 31B candidates (`gemma4-31b-q4km`,
  `gemma4-31b-ud-q4xl`; `chat_completions`/`streaming` had never been
  confirmed for either) and the superseded `Ornith 1.0 9B Q4_K_M` long-context
  test profiles from the manifest and test matrix after deleting their weight
  files (~39.8 GiB reclaimed); regenerated the Codex/OpenCode local-only
  catalogs from the cleaned manifest and updated canary validation/hash state
  to match.
- Documented the pinned executor model's demonstrated limitations and a
  capability rating directly in the `local_ai_delegate` tool description and
  `integrations/mcp-inference/README.md`, based on repeated canary testing.

### Security

- `frontend/package-lock.json` patches the three development dependencies
  that `npm audit` reported as high severity, `brace-expansion` 5.0.9 to
  5.0.12, `fast-uri` 3.1.6 to 3.1.8 and `undici` 8.10.0 to 8.11.2, without
  updating the rest of the tree.
- `npm audit` in CI reports instead of blocking. `frontend/` now holds only
  the monitor's check tooling, none of which is built or shipped, and a
  high or critical finding becomes a warning on the run. The trigger was
  GHSA-vfj7-8cjw-p6xm, a high-severity `braces` advisory with no fixed
  release that reached the tree only through the console's `stylelint` and
  `jscpd`; it left with the console.
- The monitor's action endpoint and the administrative pipe accept exactly
  one JSON object. A trailing `}` or `]` used to pass, because
  `decoder.More()` reports no further value before a closing delimiter, and
  the monitor read its 1 KiB limit through a `LimitReader`, which accepted a
  valid object followed by padding and anything past the limit. Both now
  require end of input after the object, and the monitor refuses a body over
  the limit instead of truncating it.
- Removed cloud fallback and client-authorization forwarding from the v2 design.
- Separated inference, administration, and router credentials.
- Established metadata-only logging, fail-closed routing, loopback-only listeners, decompression limits, and explicit incident handling.
- Removed administrative credentials from status polling and default read-only
  MCP registrations; mutations read the admin secret only on demand.
- Added bounded switch completion after client cancellation, Explorer tray-icon
  recovery, idempotent panel startup, and rollback-safe elevated publication.
- Kept inference delegation isolated from the read-only and administrative MCP
  surfaces; endpoint/model are pinned, redirects/proxies are rejected, and no
  client configuration contains an inference credential.

### Migration

- Deploy the new edge together with this manifest, through
  `Complete-V2Deployment.ps1`, or run `New-V2Config.ps1 -Apply` before
  `Install-V2Harness.ps1 -Apply`. The previously installed manifest has
  `responses: false` on every model, so under it the new edge refuses every
  `/v1/responses` request and the Codex launchers refuse every model; and
  the installer refuses until the deployment marker certifies that the
  installed manifest matches the source one.
- An edge started with `CIA_EDGE_MAX_ACTIVE` set to anything but `1` no
  longer starts; unset the variable or set it to `1`.
- A client of the OpenAI routes that asks for a feature its model's
  `capabilities` do not qualify now receives `400 unsupported_feature`
  instead of a forwarded request. With this manifest that covers tools sent
  to Gemma or the Huge profile, `/v1/responses` on the Huge profile and
  structured output on any active model; pick a model qualified for the
  feature or drop it. A named tool choice is refused on every model and on
  every route, and on `/v1/messages` so is a `tool_choice` of type `any` for
  a model without function calling.
- The Codex launchers take their default model from the installed profile
  and their gate from the installed manifest. A profile installed from the
  previous templates names Gemma, which the gate refuses, so a launch without
  `-Model` needs the new profiles (the sequence in the first entry); any
  launch needs an installed manifest that qualifies the chosen model for
  `responses`, `streaming` and `function_calling`.
- v1 remains untouched and is not a v2 dependency.
- `local-coding` and `local-fast` are no longer in the manifest, and no
  launcher defaults to `local-coding` any more; pass `-Model` or rely on the
  defaults described under Changed.

[Unreleased]: https://github.com/Sitr3n01/Local_AI/compare/server-v2.0.0-canary.2...HEAD
[2.0.0-canary.2]: https://github.com/Sitr3n01/Local_AI/releases/tag/server-v2.0.0-canary.2
[2.0.0-canary.1]: https://github.com/Sitr3n01/local-ai-provider/releases/tag/v2.0.0-canary.1
