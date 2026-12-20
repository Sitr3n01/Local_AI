# ADR 0024: Context tiers (placements) and per-model sampling and reasoning profiles

## Status

[ADR 0031](0031-measured-placements-within-a-window.md) proposes measured alternatives
within one window and a separate preference for cold administrative loads.

Proposed, 2026-11-29. First slice: the manifest, the schema, the generator and
the data. **Amended by [ADR 0027](0027-request-shaping-and-adaptive-context.md):**
the edge now acts on all of it (tier selection, admission per tier, the overflow
retry, the `cia` block and request shaping), while the GPU measurements that
replace the estimates are still pending.

Nothing here promotes a model. Every tier figure that was not measured is
declared `estimated`, and an estimate is never promotion evidence under
[the promotion policy](../MODEL_PROMOTION.md).

## Context

Every profile loads at its largest window, 128k to 256k tokens, whatever the
request needs. The KV cache for that window is reserved on the GPU for the whole
life of the process, which is most of the pressure on a 16 GiB card that also
drives the desktop. The window is a property of the process: llama-server fixes
`--ctx-size` at start, so a smaller window is a different process, not a setting.

Nothing in the manifest describes sampling either. Temperature, top_p, top_k and
the penalties come from the publisher cards, differ per family and per mode
(chat against agent, thinking against not), and today live in no file. How
thinking and reasoning effort reach each model also differs: the Qwen 3.8
template reads `reasoning_effort` (low, medium, xhigh) from
`chat_template_kwargs`; gpt-oss reads the same key with low, medium, high; Gemma
and Qwen 3.6 have no such key, so an effort level has to become a reasoning
token budget. The shared contract with the app is `CONTRATO-PERFIS.md` in
IA_SH_2.

## Decision

### `placements[]`: one process per context tier

A model may declare two or more placements. Each has a `name`
(`context_tokens / 1024` followed by `k`: `32k`, `64k`, `128k`, `256k`,
`1024k`), a `context_tokens`, optional overrides of the fields that change with
the window (`cache_type_k/v`, `ubatch_size`, `tensor_overrides`, `moe_offload`,
`threads`, `n_predict`, `reasoning_budget`, `compact_threshold_tokens`,
`cache_ram_mib`, `ctx_checkpoints`, and the YaRN triple `rope_scaling`,
`rope_scale`, `yarn_orig_ctx`), an `experimental` flag, and a required
`resources` envelope with `provenance: estimated|measured`.

- **The model-level fields keep describing the largest non-experimental tier.**
  `context_tokens` must equal it and `resources` must agree with it. Catalogs,
  the panel, the monitor and the edge's present behaviour read the model level
  and do not change; a model that declares no placements generates exactly the
  configuration it always did, which a golden test pins line for line.
- **An experimental tier is served only when asked for by name.** It never
  defines the model-level window and automatic selection never picks it. A tier
  above the GGUF's trained context (262144 for every model in the roster) must
  set `rope_scaling: yarn` with `rope_scale` and `yarn_orig_ctx`, emitted as
  `--rope-scaling yarn --rope-scale N --yarn-orig-ctx N`.
- **Semantic rules** (`Assert-V2ManifestSemantics`): at least two tiers, unique
  names that match their windows, ascending, at least one non-experimental; per
  tier, `n_predict` at least `max_output_tokens`, the answer-reserve rule for the
  tier's `reasoning_budget` and for every effort budget,
  `compact_threshold_tokens` below the window with the output reserve intact, an
  envelope for any tier that offloads weights or reserves host cache, and the
  YaRN rules. Differing KV types between tiers is a warning: it is legal but
  forfeits restoring a saved slot across a tier change.

### Router keys

The generator emits one llama-swap model per tier, keyed `<model id>--<tier>`,
each with `useModelName: <public id>` and `--alias <public id>`. Clients, the
catalogs and the edge's public allowlist keep seeing one id. The separator is
reserved: no model id may contain `--`, a key must satisfy the model id pattern
(64 characters at most), and `testdata/router-keys.json` is read by both
`Test-V2Manifest.ps1` and `internal/edge/placements_test.go`, so the PowerShell
generator and the Go edge cannot disagree on a key. The deployment marker gains
`router_keys`, the map from public id to its tiers and keys, for tiered models
only.

### Profiles

A top-level `sampling_profiles` map holds named profiles from the publisher
cards: named `sets` of the six sampling fields (ranges from the contract,
checked by the schema and by the semantic policy) and, per mode, which set
applies, which applies when thinking is off, the default thinking state, the
effort lists (`default`, `selectable`, `experimental`) and `max_tokens`. A model
names one (`sampling_profile`), declares how thinking and effort reach it
(`reasoning_control`: `chat_template_kwargs` with the key read from the GGUF
template, `reasoning_budget` with a token budget per level, or `none`), carries
an informative `weight_class` (`light|heavy`), and may override the profile's
effort lists and thinking default per mode with `effort_policy`.

Heavy models lock the free levels to the mode's default and park the rest behind
the app's experimental switch; light models choose freely. Presets on a model
whose `capabilities.reasoning` is false are legal and inert, and the policy
warns about them.

## Estimated resources

A tier's figures are derived from the model's own envelope and the architecture
read from the GGUF header, and recorded as `estimated`. Dedicated VRAM moves
with the KV bytes per token times the token difference, plus the weight bytes of
any MoE layers a tier moves between GPU and CPU. Commit and RAM never drop with
the window (the KV cache is VRAM, and the measured commit of the reference tiers
does not contain it); they move only with weights placed on the CPU, and the
experimental 1024k tiers add their extra KV to commit as a conservative
allowance for the KV landing in shared GPU memory. The first GPU night replaces
the estimates with measurements; until then a larger-than-expected result is a
finding, not a defect of this change.

## Consequences

- One process per tier means a tier change is a reload and loses the prompt
  cache. Keeping KV types equal across tiers is what would let a future slot
  restore bring a tier change back to seconds.
- The `display_name` of a model with a window in its name (`... 256k context`)
  now understates what is served. Ids stay stable because catalogs, roles and
  Eigent depend on them; renaming display names is a separate decision.
- A deployment generates one process definition per tier, so the generated
  llama-swap file grows with the tiers. Each tier is checked against the
  runtime's option list at generation time, so a runtime without YaRN cannot
  receive the experimental tier by accident. Both runtimes in the manifest list
  `--rope-scaling`, `--rope-scale` and `--yarn-orig-ctx` in their option tables,
  and llama-swap v240 reads `useModelName`.
- `n_predict` was raised so every effort budget leaves the minimum 8192 answer
  tokens: to 20480 on the Gemma profiles (their high level is 12288 tokens) and
  to 32768 on Qwen 3.6 (its max level is 24576). Both are server-side ceilings,
  so requests that were cut at 16384 can now run longer.

## Not decided here

Tier selection (`X-CIA-Context`), admission per tier, the `cia` block of
`/v1/models`, request shaping from `X-CIA-Sampling`, the context-overflow retry
and the status fields were the following slices; they are decided in
[ADR 0027](0027-request-shaping-and-adaptive-context.md).
