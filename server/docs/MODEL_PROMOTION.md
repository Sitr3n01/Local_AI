# Model promotion policy

Unsloth is an offline training, quantization, export, and evaluation tool. An Unsloth database entry or successful UI load does not qualify a model for production.

## Required manifest evidence

Every candidate records:

- Stable public ID and display name.
- Exact GGUF path, byte size, SHA-256, upstream repository, immutable revision, filename, and license.
- Exact runtime path, byte size, SHA-256, reported version/build, backend, device selector, and environment.
- Context/output limits, KV types, batch values, Jinja/reasoning policy, concurrency, and tested capabilities.
- Peak VRAM, RAM, and system commit measured under the target context profile.

Missing resource values or untested capabilities remain `null`/`false`; they must not be inferred from a model card.

## The Gemma 12B Uncensored in the agent (2026-12-10)

The owner asked for the Uncensored in the agent as well. `edge_contract.py`
straight on `llama-server`, on the `amd-rocm-b13042-mix` runtime at 32k, gave
9/9, and the three informational probes passed too (the app's
[`RESULTADOS-FASE-3.md`](../../app/docs/historico/RESULTADOS-FASE-3.md)).
That is the Qwen 4's evidence, not yet the round trip the table below asks for,
and that round trip cannot run while the flag is false: the edge refuses tools
first. So this change raises `function_calling` ahead of it, and the round trip
through `internal/edge/namespace.go` runs right after the deployment, before
the agent uses the model; a failure turns the flag back off. The model's card
did not test tool calls, and its refusals are trained out: with it, the agent
should run in the Ask permission mode.

## Roster changes from the night of 2026-12-09

The validation night of the definitive roster (below) ran outside the edge, on
`llama-server` directly with the router's own arguments, because the roster
deployment needs an elevated shell. The project owner approved its proposals;
this change applies them. Evidence: the app's
[`RESULTADOS-FASE-3.md`](../../app/docs/historico/RESULTADOS-FASE-3.md), section "Noite 3".

- **One runtime for the three models.** Gemma and gpt-oss move to
  `amd-rocm-b13042-mix`, where the Qwen 4 already runs. On the same night and
  machine, the mix matched the old runtimes in every suite, in 16k retention
  (12/12) and in memory (within 60 MiB), and was faster: Gemma prefill 1,865 →
  2,342 t/s and decode 58.8 → 65.5 t/s at 16k occupancy; gpt-oss 2,471 → 2,740
  and 75.1 → 80.6. It serves a window above the trained context without capping
  (the b10225 capped Gemma's 1024k tier at 262,144, llama.cpp #17459), so the
  gpt-oss 256k tier needs no `--override-kv`. A runtime change returns an artifact
  to `candidate`, so **Gemma is `candidate` again** until the live app run through
  the edge repeats on the deployed runtime.
- **Gemma tiers.** The 1024k tier is gone: the old runtime served 262,144 of it,
  and on the mix its load alone reached 13.8 GiB in the process and paged 1.65 GiB
  into shared memory. A 512k experimental tier (YaRN factor 2 over 262,144)
  replaces it: retention 12/12 with 469,951 tokens, `contract_pass` with 524,288
  served. A second run with the profile's own arguments (the 4 GiB host prompt
  cache, cached idle slots, context shift, `n_predict` 20480) repeated 12/12 and
  measured the envelope the tier declares: 10.57 GiB process VRAM, 12.18 GiB
  commit, and 8.15 GiB private bytes as `peak_ram_gib`, above the working set
  (2.53 GiB) even with the prompt cache full. It is `measured`, so the catalog
  offers it as an admissible experimental window.
- **gpt-oss tiers.** The 32k peak is 10.14 GiB, not 9.29: the 2026-12-03 figure was
  taken after about 1 GiB had paged into shared memory. The 128k tier keeps 8
  expert layers on the CPU, not 7 (retention 12/12 with 114,917 tokens, 9.94 GiB).
  A new experimental 256k tier uses YaRN 64 over 4,096, KV q4_0 and 10 expert
  layers on the CPU: retention 11/12 with 229,829 tokens, `contract_pass` with
  262,144 served, 9.83 GiB. With the file's own YaRN (factor 32) the model produced
  incoherent reasoning at that depth and never answered.
- **`vision`** for Gemma and both Qwen 4 files: `contract_pass` with the image
  check at 32k, with the projector declared. `mmproj` is per model, not per tier,
  so the projector sits on the GPU only for the IQ3_XXS (its largest tier is 512k);
  on the IQ1_M it stays in host memory (`offload: false`), because on the GPU
  (+1.33 GiB, measured at 32k on 2026-12-08) its 1M tier could not fit. Gemma's
  stays in host memory, as chosen from the 2026-12-08 measurements (about 0.5 GiB
  less on the GPU). The IQ3_XXS tiers add the 1.33 GiB to their measured peaks and
  are `estimated` until measured with the projector loaded.
- **`structured_output`** for the four profiles: `response_format` `json_schema`
  (strict) and `json_object` both passed against each `llama-server`.
- **Still false:** `function_calling` for the Qwen 4 and gpt-oss. Directly on
  `llama-server`, `edge_contract.py` gave 9/9 on both Qwen 4 files and 8/9 on
  gpt-oss, whose only failure, `developer_role`, comes from its GGUF template (it
  keeps only `messages[0]` as instructions) and disappears when the system and
  developer messages arrive coalesced, as `normalizeChatAuthorityMessages` sends
  them (6 of 6). The flag still needs the round trip through
  `internal/edge/namespace.go`, after the deployment.
- **Not in this change:** the Qwen 4 MTP (`spec_decoding`; about 35% faster
  decode with the same suites, +0.8 GiB, but the field is per model and was not
  measured at the long tiers), the admission ceiling (`usable_vram_mib`: the
  adapter held 14.3 GiB with a quiet desktop, still to be measured with a busy
  one), and "dedicated" expert placements.
- **Outside the roster,** the owner kept only the Gemma 12B Uncensored, a
  chat-only candidate, and moved it to the mix too, so every deployable profile
  runs on one runtime; its contract on the mix is still to run. Coding-Monkey is
  `retired`. The two runtimes no model referenced (`amd-rocm-baseline` and
  `amd-rocm-b12973`) left the manifest, and the Unsloth b10225 runtime is
  `retired`.
- **Retired entries stay** as provenance and as fixtures: the edge's tests
  revive them to exercise behaviour the active roster does not cover (untiered
  profiles, agent-only roles, the Qwen3.8 sampling sets).
- **Every deployable file now records where it comes from:** the runtime's
  release archive (`source`) and each part of a split GGUF (`artifact.parts`),
  so `scripts/v2/Get-V2Prerequisites.ps1` can download and verify a whole
  installation.

## Definitive roster (2026-12-08)

The project owner fixed the product roster to the Gemma 4 12B QAT, the Qwen 4
35B-A3B and gpt-oss 20B. It supersedes the 2026-10-01 scope below, whose four
profiles are retired. As then, "definitive" names the roster; `state` and the
capabilities still record the evidence of each profile.

| Profile | Role | State | Evidence |
|---|---|---|---|
| `gemma4-12b-qat-ud-q4xl-256k` | public model, default for chat and agent | `enabled` | live app run through the edge on 2026-12-08 (chat, and the agent in OpenCode, Claude Agent and Codex): 22 passed, 0 failed, 6 inconclusive on the model's own choices; quality 16/16 at 32k (2026-12-03) |
| `qwen4-35b-a3b-iq3xxs-512k` | long context, quality | `candidate` | contracts 9/9, quality 14/16, retention 12/12 at 512k, measured envelopes (2026-12-08); the agent run through the edge waits for this runtime to be deployed |
| `qwen4-35b-a3b-iq1m-512k` | long context, faster, the only 1M tier | `candidate` | contracts 9/9, quality 13/16, retention 12/12 at 256k, 512k and 1M (2026-12-08) |
| `gptoss-20b-mxfp4-128k` | alternative for chat and agent | `candidate` | contracts 8/8, quality 12/16 and retention at 16k (2026-12-03); its 128k tier paged into shared memory and is experimental until measured |

- **Runtime:** both Qwen 4 files move to `amd-rocm-b13042-mix`, the Unsloth
  `b13042-mix-4eb7550` ROCm gfx120X release (build 13042, commit `68f578885`).
  The official b12973 ROCm 10.0 zip ships without `hipblas.dll` and lists no GPU,
  so `amd-rocm-b12973` is retired. Gemma and gpt-oss keep the runtimes they were
  measured on.
- **Envelopes:** the Qwen 4 tiers carry the worst process VRAM, working set and
  commit increase measured on 2026-12-08 with a quiet desktop (about 1.5 GiB of
  dedicated memory at idle). Each 32k tier, and the IQ3_XXS 256k tier, is
  `estimated` from the larger measured tier with the same placement, which bounds
  it from above. The measured 1M tier (12.75 GiB) is above the live budget that
  `usable_vram_mib` grants today, so admission refuses it until that ceiling is
  remeasured: in the expert-split campaign the adapter reached 13.7 GiB
  dedicated without paging.
- **Expert placement:** at 32k and 128k the IQ1_M keeps 24 of 40 expert layers
  on the CPU (35 t/s, against 25 with all of them) and the IQ3_XXS keeps 30
  (28 t/s against 24), with KV q8_0; from 256k every expert layer is on the CPU.
  Differing KV types forfeit a future slot restore across those tier changes
  (ADR 0024); today a tier change reloads either way.
- **Capabilities declared from evidence on this date:** `reasoning` for both
  Qwen 4 files (`reasoning_content` in 14 of 14 and 11 of 14 qualification
  requests) and for gpt-oss (15 of 15 on 2026-12-03, and at the low and medium
  efforts of the reasoning probe). gpt-oss's `high` effort is experimental: in
  that probe it spent the whole 8192-token budget reasoning and gave no answer.
- **Still false:** `structured_output` (the `json` suite asks for JSON in the
  prompt and does not exercise `response_format`), `function_calling` (needs the
  round trip through `internal/edge/namespace.go`), `vision` (needs the
  projector contract) and `responses`.
- The Gemma 12B Uncensored and Coding-Monkey stay canary candidates outside the
  roster (on 2026-12-09 Coding-Monkey was retired; see above).

The measurements are in the app's
[`RESULTADOS-FASE-3.md`](../../app/docs/historico/RESULTADOS-FASE-3.md) and
[`RESULTADOS-G1-20261203.md`](../../app/docs/historico/RESULTADOS-G1-20261203.md).

## Definitive roster and acceptance decision (2026-10-01)

Superseded by the roster of 2026-12-08 above; kept as the record of that review.

The project owner fixed the scope to the four deployed canary profiles:
`gemma4-12b-qat-ud-q4xl-256k`, `qwen38-27b-deep-32k`,
`qwen38-27b-agent-128k`, and `qwen36-35b-a3b-huge-256k`. No replacement
model is required for this readiness review. "Definitive" identifies the product
roster; `candidate`, `qualified`, and the `final` deployment still describe the
evidence and installation status of each artifact.

The owner explicitly waived the 72-hour soak for this review. It is not a
blocking acceptance criterion for these four profiles, and must be recorded as
`waived`, never as a successful soak. Contract, cancellation, bounded queue,
recovery, artifact identity, and resource-admission checks remain required.
This exception does not waive measured resource reserves or authorize inferred
capabilities. Historical soak requirements below apply to other promotion work.

Candidates added after that decision (2026-11-28: `gptoss-20b-mxfp4-128k`,
`qwen38-27b-swift15-iq3s-128k`, `qwen38-27b-byteshape-iq3s-128k`,
`gemma4-26b-a4b-agentic-iq3m-128k`, `gemma4-12b-uncensored-q4km-256k`) follow
the ordinary gates below from the first step: `candidate`, every
inference-dependent capability `false`, resources recorded as estimates until
a cold-cache measurement replaces them. See
[ROSTER-CANDIDATES-20261128](history/reports/ROSTER-CANDIDATES-20261128.md).

## Promotion gates

### Candidate

1. Export/download occurs outside the provider and is never triggered by a request.
2. Verify source license and immutable upstream revision.
3. Compute the local GGUF hash and byte size.
4. Add the model with `state: candidate` and `deployments: [canary]` only.
5. Validate the manifest and generate canary configuration.

### Qualified

All of the following evidence is required:

- Responses and/or Chat Completions schema matches each declared capability.
- True SSE streaming, cancellation, function calls, tool selection, structured output, and long-context behavior are tested where declared.
- No broken reasoning markers or template leakage appears.
- Quality suite passes representative coding, repair, tool-use, and retrieval tasks.
- Resource envelope includes worst observed VRAM/RAM/commit plus the admission reserves.
- Edge overhead p95 is below 50 ms and throughput regression is below 5% versus direct runtime.
- A 72-hour, 500-request, 20-load/unload soak succeeds at 99% or better, excluding deliberate policy rejections.
- Secret scan is clean and no duplicate/orphan server remains.

Record benchmark artifacts and reviewer/date in the promotion change. Then set `state: qualified`; do not add `final` yet.

### Enabled

1. Review manifest diff and re-run artifact hashing.
2. Add `final` to each qualified model selected for that environment.
3. Generate and inspect final configuration.
4. Migrate OpenCode, then Codex.
5. After a successful seven-day observation, set `state: enabled`.

### Retired or regressed

Remove the model from every deployment before setting `retired`. A runtime, template, context, quantization, model revision, or serving-flag change invalidates qualification and returns the artifact to `candidate`.

## Capacity rule

The edge requires the profile peak plus a 3 GiB static dedicated VRAM reserve
and a 4 GiB system commit reserve. An unknown resource envelope is never
eligible for final deployment.

Both reserves are enforced in `internal/edge/capacity.go`. The commit requirement includes any `cache_ram_mib` the model declares, because llama-server's host-RAM prompt cache is charged against the Windows commit limit exactly like the process working set. The VRAM requirement is compared against `runtimes[].device.vram_mib`; a static device budget is valid only because `provider.max_loaded_models` is pinned to `1`.

A third axis, physical RAM, is enforced separately against `resources.peak_ram_gib` with a 2 GiB reserve. It is deliberately smaller than the 4 GiB commit reserve because the two axes overlap — every allocation charged to commit is charged here too once it is touched — and charging 4 GiB twice would refuse configurations that actually fit. The physical check exists for a failure the commit check cannot see: a model whose weights are partially resident in system RAM can satisfy commit and still have those weights paged out, which turns every token into an SSD read. A model with no measured `peak_ram_gib` is not subject to the check.

## Resources per context tier

A model that declares `placements` (ADR 0024) carries a resource envelope per
tier, each with `provenance: estimated|measured`. The edge admits each tier
on its own envelope and, when it swaps one tier for another, credits only what
the tier that is loaded releases (ADR 0027). The model-level `resources`
describe the largest non-experimental tier and must agree with it. Measure every
tier the way the model-level envelope is measured, below; until a tier is
measured it stays `estimated`, and an estimated envelope is neither promotion
evidence nor a substitute for the measurement a final deployment needs. A tier
that offloads weights or reserves host cache must state its envelope even while
it is an estimate, because capacity admission refuses an unknown one. An
experimental tier (served only when asked for by name) is not part of the
promotion decision and becomes admissible only after it has been measured and a
long-context retrieval check has passed at its depth.

### Alternatives within one tier

[ADR 0031](adr/0031-measured-placements-within-a-window.md) describes ordered
`placements[].variants`. Only stable tiers can declare them. Each alternative
must have its own three positive measured peaks. Copying estimates from a
different split, microbatch, projector placement or speculative depth can
understate either host or device costs. Include the effective CPU thread
count, host cache setting and any separate draft microbatch in that identity.
The base window uses the model's runtime. A measured variant may specify
`runtime` to bind its measurements to a different pinned release on the
same device. A source-built fork still needs its own model and promotion
path. A change of build requires new evidence for that variant. For each
alternative record the runtime,
weights, launch arguments, idle desktop, working set, cold commit, dedicated
and shared GPU peaks, cache behavior, retention and capability checks. Keep the
original process as a fallback. A `prefer_for` rule needs measured short and
long completions on the same inputs, text retrieval probes and a check that
a working prefix wins over a cold speed preference. Verify launch and admission
separately from a direct engine benchmark.

Live admission checks the process peak plus current dedicated usage against
`device.usable_vram_mib`. For a variant, a lower `variant_vram_limit_mib`
also applies, without the 0.5 GiB tolerance used for base processes. Both
live admission and automatic context must be enabled. A faster cold
placement changes neither the advertised window nor promotion status. See
the [32k candidate results](experimental/32k-inference-2026-12-18.md) for the
limits of the reference evidence.

## Measuring the resource envelope

The three peaks are not interchangeable and are not all read from the same place:

| Field | What to record | Where |
|---|---|---|
| `peak_vram_gib` | Worst observed dedicated VRAM for the model process | GPU counters |
| `peak_commit_gib` | Worst observed **increase** in system committed bytes, not the absolute total | Peak commit charge during startup and the first request minus the idle baseline |
| `peak_ram_gib` | Worst observed process working set | Process counters |

Two rules make these numbers usable:

1. **Record the idle baseline alongside them.** `peak_commit_gib` is a delta, so a measurement taken on a machine already holding 30 GiB of commit is not comparable to one taken on a quiet machine. Close other GPU and harness workloads first, note the idle committed bytes in the report, and only then load the model.

2. **Measure `peak_commit_gib` with a cold prompt cache** — the first request after the process starts. The gate adds `cache_ram_mib` separately, in full, because `--cache-ram` is a ceiling that fills over the life of a session rather than an allocation made at load; a measurement that already contains a warm cache would charge the same gibibytes twice and reserve headroom that does not need reserving.

## Models that use host memory

A model that uses host memory must present a *complete* resource profile before admission, and the required set is a property of how it runs rather than of its size:

| Execution mode | Required measurements |
|---|---|
| Fully GPU-resident, no prompt cache | `peak_commit_gib` |
| Host-RAM prompt cache (`cache_ram_mib > 0`) | `peak_commit_gib`, `peak_ram_gib` |
| Partial weight offload (`tensor_overrides`) | `peak_commit_gib`, `peak_vram_gib`, `peak_ram_gib`, `runtimes[].device.vram_mib` |

Anything missing fails closed with `resource_profile_incomplete`, and `/api/v1/status` names the absent fields in `missing_profile_fields`. A partial profile is worse than no profile because each missing field silently disables the check that consumes it — so `measured: true` now requires the whole set for that mode, not merely a known commit figure. `null` is never read as zero: an absent measurement means unknown, which is stricter than any number. Measurement is a precondition for offload, not a follow-up task.

Adding such a model touches four files that CI checks against each other, and they must land together or `Test-V2HarnessConfig.ps1` fails:

1. `config/models.yaml` — the runtime entry (with `device.vram_mib`) and the model entry, with real `artifact.bytes` and `artifact.sha256`.
2. `integrations/codex/codex-model-catalog.json` — one entry per non-retired canary model.
3. `integrations/opencode/opencode.local-provider.jsonc` and `opencode.canary-provider.jsonc` — the model lists must have the same cardinality and IDs as the canary manifest.

Declare each capability as `false` until its own contract has passed.
`responses` requires complete native Responses and SSE output, cancellation and
recovery; it does not imply tools. `function_calling` additionally requires
forced calls with exact arguments and namespace round-trips through
`internal/edge/namespace.go`. A model family's serialization is not evidence
for a specific quantization.

The supported tool-choice modes are `auto`, `none`, and `required` (Anthropic
`any`). A named object choice is refused with a clear client error: b10549
ignored that constraint in
`benchmarks/campaign-qwen36-35b-a3b/contract/edge-contract-direct.json`.
The adapter must not return a successful response that silently discarded the
requested selection. Supporting named selection requires a new runtime
contract test, not just a JSON translation.

### `capabilities.reasoning` is an observation, not a guarantee

`reasoning` records that the served artifact emits `reasoning_content` before
its answer. The edge rejects an explicit reasoning request when this capability
is false, just as it rejects other unqualified features. It does not promise the
quality of the reasoning. Declare it `true` only from a
qualification run against that artifact in which the field was present; the
2026-08-23 and 2026-08-25 campaigns are the evidence for the four active
models. It is optional and absent means `false`.

### `capabilities.vision` needs the projector and an image check

`vision` says the served model reads images (ADR 0029). It requires the profile
to declare its `mmproj`, and it is turned on only after
`Test-V2ProfileContracts.ps1`, run with that projector, passes its image check:
`/props` reports the vision modality and the model names the colours of a red
disc on a blue background. Declaring the projector changes the runtime command,
so the profile's other contracts run again in the same pass, and with
`offload: true` the tier resources are measured with the projector loaded. While
it is false the edge refuses image content parts with `400 unsupported_feature`.
It is optional and absent means `false`.

### What `capabilities.function_calling` does and does not mean

The flag is a **deployment guarantee for one artifact**, not a description of what a chat template is capable of. Reading it the other way is easy and has happened: the 2026-08-23 campaign scored `gemma4-12b-qat-ud-q4xl` at 6/7 on the tool suite while its manifest declares `function_calling: false`, and the campaign report recorded the flag as looking over-conservative. It was not wrong — the two are measuring different things.

| | Measures | Sets the flag? |
|---|---|---|
| `scripts/v2/eval/qualify.py` tool suites | Whether the model picks the right function with the right arguments, over HTTP straight to `llama-server`'s `/v1/chat/completions` | **No.** The edge is not in the path. |
| `scripts/v2/Test-V2WorkstationSmoke.ps1` | The same question against the real chat template, as part of an end-to-end profile smoke | No, on its own |
| Stress evaluation through `internal/edge/namespace.go` | Whether a **forced** tool call survives the serving path this deployment actually exposes, for this exact quantization | **Yes.** This is the evidence. |

Consumers must advertise and enforce the same promise:

- `scripts/v2/New-V2ClientCatalogs.ps1` maps it to the Codex catalog's `supports_parallel_tool_calls`, so a harness reads it before issuing parallel tool calls. `Test-V2HarnessConfig.ps1` asserts the mapping stays exact in both directions.
- `internal/panel` requires the field to be present and carries it verbatim; availability deliberately ignores it, so a weaker model stays selectable by operator choice. Pinned by `internal/panel/capability_contract_test.go`.
- `internal/edge` checks it before reserving an inference slot or contacting the runtime. When it is false, the OpenAI routes reject tools, required tool choices, and tool history with `400 unsupported_feature`; `/v1/messages` rejects a required tool choice or tool history with `invalid_request_error` and omits optional tools (see `docs/CLAUDE_DESKTOP.md`).

So a benchmark score, however good, is not grounds for flipping it. Raising `function_calling` to `true` requires the forced-tool-call evidence above, recorded for that artifact.

## Runtimes that are not upstream release builds

A runtime built from source is qualified as an artifact in its own right, and it
is identified by repository + commit + artifact SHA-256 + backend + GPU target.
A directory name is never identity, and a branch or tag is never a pin — the
schema constrains `provenance.source_revision` to a full 40-hex commit, so
`master`, `main`, `latest` and `HEAD` cannot be written at all.

Such a runtime declares `variant: fork` and a typed `provenance` block: source
repository, source revision, upstream ancestry where the fork publishes one,
evidence for the behaviour it is being adopted for, and the build configuration
(backend, GPU targets, Release, and `llama-server` as the only target).

**Evidence has to be produced, not asserted.** For `spiritbuun/buun-llama-cpp`
the claim is the hybrid/recurrent context-checkpoint correction, and
`cia-fork-gate` established it (its tooling was retired on 2026-12-09, with no
fork in the manifest, and is kept under the tag `archive/server/fork-gate`) by
compiling the fork's own checkpoint predicate
and interrogating its behaviour — the presence of a patch, a commit subject, or a
flag in `--help` is explicitly not evidence, because llama.cpp accepts
`--ctx-checkpoints` on builds where checkpoints are created and discarded. The
gate's report is hashed into `provenance.checkpoint_fix.gate_report_sha256`.

Additional promotion gates apply before such a runtime may leave `candidate`:

1. Artifact and gate-report hash validation.
2. ROCm and GPU-target validation, and no severe kernel fallback to the CPU.
3. The agentic incremental-reuse regression at 60k, 128k, 192k and ~256k, each
   passing `incremental_reuse_pass` with its supporting per-turn counts.
4. An A/B against an upstream build over an identical fixture, produced by
   `Compare-V2Runtimes.ps1`, which refuses reports whose controls differ.
5. A complete measured resource profile for its execution mode, and the ordinary
   soak, tool-calling, streaming and end-to-end harness gates.

A fork runtime may not serve `provider.public_model` while it is `candidate`, and
adopting one must leave every other model on the runtime it already had. Both are
enforced by `Assert-V2ManifestSemantics` rather than left to review.

**Control variables are part of the contract.** A fork whose defaults differ from
the upstream baseline makes an omitted manifest field a changed variable rather
than a neutral one, so a model on a fork runtime must state `context_shift`,
`kv_unified`, `cache_ram_mib`, `cache_idle_slots`, `ctx_checkpoints` and
`checkpoint_min_step` explicitly. Qualification measures one difference — the
runtime — or it measures nothing.

## Current status

- The profiles of the 2026-12-08 roster above are the active roster. Retired entries
  retain provenance and are excluded from deployment and generated client lists.
  Each active profile remains subject to its declared capabilities and live
  capacity; a fixed roster does not authorize a silent model substitution.
- Unsloth runtime `10225 (d2a74a4a3)`: retired on 2026-12-09; no deployable model uses it.
- `spiritbuun/buun-llama-cpp` (ADR 0010): experimental and on hold. The
  provenance gate passed on commit `799e3995cd4f19aa9f6a3fa9fb5b4674422bf0ee` at
  source level. No runtime entry is in the manifest, because the artifact has not
  been built on the target machine — every figure about it on gfx1201 is
  `unverified on gfx1201`, and no `measured` value may be recorded until it runs
  on the RX 9070 XT.
