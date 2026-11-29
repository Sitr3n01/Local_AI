# Roster candidates added for later GPU testing

Date: 2026-11-28, America/Sao_Paulo.

The owner approved five new GGUFs as **untested candidates**. Nothing was
loaded, served or benchmarked to produce this change: no GPU was used, no
`llama-server` was started, and the downloads under `C:\IA\models` were only
read for headers (and, for the hash and size, taken from the owner's list).
Every resource figure below is an **estimate**, not a measurement, and every
capability that needs inference evidence is declared `false`.

Inkling 2 Mini stays in the roster but its profile lives on
`feat/inkling2-mini-profile`; it is intentionally not duplicated here.
`gemma4-12b-qat-ud-q4xl-256k` remains `provider.public_model`.

## What was added

All five are `state: candidate`, `deployments: [canary]` (the state
`docs/MODEL_PROMOTION.md` prescribes for a candidate), `parallel: 1`,
`gpu_layers: 99`, `context_shift: false`, prompt cache 4096 MiB with 32
checkpoints, matching the cache defaults of the four active profiles.

| Id | Role | Runtime | Context | KV | Placement | Est. VRAM / commit / RAM (GiB) |
|---|---|---|---:|---|---|---|
| `gptoss-20b-mxfp4-128k` | chat + agent | `amd-rocm-qwen38` (b10549) | 131072 | q8_0/q8_0 | `--n-cpu-moe 7`, ubatch 512 | 11.12 / 20.31 / 15.97 |
| `qwen38-27b-swift15-iq3s-128k` | chat + agent | `amd-rocm-qwen38` | 131072 | q4_0/q4_0 | FFN of blocks 60-63 on CPU, ubatch 288 | 11.39 / 13.38 / 13.27 |
| `qwen38-27b-byteshape-iq3s-128k` | chat + agent | `amd-rocm-qwen38` | 131072 | q4_0/q4_0 | FFN of blocks 60-63 on CPU, ubatch 288 | 11.39 / 13.38 / 13.27 |
| `gemma4-26b-a4b-agentic-iq3m-128k` | agent | `amd-rocm-qwen38` | 131072 | q8_0/q8_0 | `--n-cpu-moe 9`, ubatch 288 | 11.05 / 18.03 / 13.03 |
| `gemma4-12b-uncensored-q4km-256k` | chat only | `unsloth-runtime-candidate` (b10225) | 262144 | q4_0/q4_0 | fully on GPU, ubatch 512 | 10.29 / 15.53 / 10.56 |

Pinned sources, byte sizes and SHA-256 values are exactly the ones the owner
supplied; they are in `config/models.yaml`. The files are expected under
`C:\IA\models\<repository folder>\` (see the manifest paths) once the
downloads finish and are verified.

## Architecture facts (read from the GGUF headers)

Headers were read with HTTP `Range` requests against the pinned commits and a
bounds-checked, stdlib-only parser; the bytes were treated as untrusted data.
For `gpt-oss-20b` the header and tensor table were also cross-checked against
the local copy, and the `PROVENANCE.json` written next to the Swift and
ByteShape files agrees with the manifest on repository, commit, size and
SHA-256 (hashes were not recomputed here).

| Model | Architecture | Layers | Attention layout | KV bytes/token (q8_0) | Notes |
|---|---|---:|---|---:|---|
| gpt-oss-20b | `gpt-oss` MoE, 32 experts, 4 used | 24 | 64 heads, 8 KV heads, head dim 64; sliding window 128 on alternate layers (12 SWA + 12 full); attention sinks | 13,056 (full layers only) | MXFP4 experts (4.25 bpw, 0.394 GiB/layer, 9.46 GiB total); embeddings/output Q8_0; context 131072 |
| Gemma 4 26B-A4B agentic | `gemma4` MoE, 128 experts, 8 used | 30 | 25 SWA layers (window 1024, 8 KV heads x 256) + 5 global layers (2 KV heads x 512) | 10,880 (global) | experts about 0.366 GiB/layer; tensor layout identical to the unsloth 26B file that b10549 served in the 2026-08-22 campaign |
| Gemma 4 12B Uncensored | `gemma4` dense | 48 | 40 SWA (window 1024, 8 KV x 256) + 8 global (1 KV x 512) | 8,704 (global) | same shape as the QAT public model; context 262144 |
| Swift 1.5 GSQ-RCO | `qwen35` hybrid | 64 | 48 Gated DeltaNet + 16 full-attention layers (4 KV heads x 256) | 34,816 (full layers only) | no MTP head (851 tensors, `block_count` 64); recurrent state about 0.15 GiB |
| ByteShape IQ3_S 3.23bpw | `qwen35` hybrid | 64 + 1 MTP | as Swift | 34,816 | `block_count` 65 and `nextn_predict_layers` 1: the same 866-tensor layout as the existing `Qwen3.8-27B-UD-Q3_K_XL.gguf`; the MTP block is not used (no `spec_decoding`) and the mmproj is not loaded |

## Estimate arithmetic (GiB, estimates)

Rule from the owner: GPU weights + KV + about 1 GiB compute, target at most
11.5 GiB of VRAM in the dedicated mode.

- **gpt-oss-20b**: 11.28 weights - 7 x 0.394 on CPU = 8.52; KV q8_0 at 131072:
  12 x 8 x 64 x 2 x 1.0625 B x 131072 = 1.59, plus 0.01 for the 128-token
  SWA window; + 1.0 compute = **11.12**. Six CPU layers would give 11.52, so
  seven is the smallest count under the limit. RAM and commit have no
  same-architecture measurement; they scale the only measured MoE-offload
  entry on this runtime (`qwen36-35b-a3b-huge-256k`: RAM 16.2 and commit 20.61
  for an 11.45 GiB file), giving 15.97 and 20.31. That is a high-side figure.
- **Gemma 4 26B-A4B agentic**: 11.88 weights - 9 x 0.366 = 8.59; KV q8_0 at
  131072: global 5 x 2 x 512 x 2 x 1.0625 B x 131072 = 1.33, SWA
  25 x 8 x 256 x 2 x 1.0625 B x 1536 cells = 0.13; + 1.0 = **11.05**. q8_0
  costs only 0.7 GiB more than q4_0 here because Gemma has five global layers,
  so that saving was spent on precision (the 2026-08-22 campaign's recurring
  failure was exact nested tool arguments) and on two more CPU layers. RAM
  13.03 is the measured process working set at 115k tokens for the larger
  UD-Q3_K_XL file in the same campaign; commit adds the 4.97 GiB commit-over-RAM
  gap the Gemma 12B sibling measured.
- **Gemma 4 12B Uncensored**: raw sum 6.87 + 1.125 (global KV q4_0, 262144)
  + 0.13 (SWA) + 1.0 = 9.13. The sibling `gemma4-12b-qat-ud-q4xl-256k`, at
  the same shape, measured 9.67 with a 6.25 GiB file, i.e. about 2.2 GiB of
  non-weight, non-KV overhead instead of 1.0. The manifest therefore uses the
  sibling's measurements plus the 0.62 GiB size difference, as the Eigent
  HauhauCS entry did: **10.29** / 15.53 / 10.56.
- **Swift 1.5 and ByteShape (dense Qwen3.8)**: shape copied from
  `qwen38-27b-agent-128k` so the file is the only variable. Raw sum for Swift:
  10.96 - 4 x 0.105 (FFN blocks on CPU) = 10.54; KV q4_0 at 131072:
  16 x 4 x 256 x 2 x 0.5625 B x 131072 = 2.25; recurrent state 0.15;
  + 1.0 = **13.94**, and 13.26 for ByteShape. That is above 11.5. The same
  arithmetic applied to the measured sibling gives 15.22 against a measured
  **11.39**, so the raw sum over-predicts this family on this runtime by about
  3.8 GiB (the 2026-11-27 diagnosis suspected KV in shared GPU memory; not
  confirmed). The manifest carries the sibling's measured 11.39 / 13.38 /
  13.27, not reduced for the smaller files. If the first measured load shows
  more than 11.5 GiB, the next step is more FFN blocks on CPU or a 64k window,
  not a bigger estimate.

## Runtime support (read-only checks)

No runtime was started. Evidence:

- `llama.dll` of both `amd-rocm-qwen38` (b10549) and
  `unsloth-runtime-candidate` (b10225) contains the architecture names
  `gpt-oss`, `gemma4`, `qwen35` and `qwen35moe`, plus the `attn_sinks` and
  `ffn_gate_up_exps` tensor names. Both `llama-common.dll` files contain every
  flag the new profiles emit (`--n-cpu-moe`, `--no-context-shift`,
  `--cache-idle-slots`, `--checkpoint-min-step`, `--ctx-checkpoints`,
  `--reasoning-budget-message`).
- b10549 already served a Gemma 4 26B-A4B GGUF with the same 658-tensor layout
  (fused `ffn_gate_up_exps`, `ffn_down_exps.scale`) in
  `benchmarks/REPORT-gemma4-26b-a4b-gfx1201-20260821.md`, and Qwen3.8 files
  with the 866-tensor MTP layout in the existing profiles. gpt-oss has been in
  llama.cpp since 2025, long before b8407. MXFP4 on the ROCm backend and
  gpt-oss attention sinks with quantized KV are **not demonstrated on this
  GPU**: that is the first thing the first load must show.
- The Gemma 12B Uncensored file uses the same `gemma4` dense layout as the
  QAT file that b10225 serves, so it stays on that runtime to keep the
  comparison against the public model like for like.

Every declared runtime supports every architecture, so no profile is left
unservable. The Gemma 4 chat template in the two new Gemma files is dated
2026-07-09 ("Fixed tool-calling loops, turn closures and thinking
content-ordering"); whether the minja engine in b10225/b10549 renders it
identically to the older template is also for the first load to show.

## Capabilities declared

`chat_completions` and `streaming` are `true`; `responses`, `function_calling`,
`structured_output` and `reasoning` are `false`. `docs/MODEL_PROMOTION.md`
requires each to stay `false` until its own contract has passed for that exact
artifact, and a model card is not that evidence. Consequences the owner will see:

- The edge refuses tools, forced tool choices and explicit reasoning requests
  for these ids until the flags are flipped, so an agent harness cannot use
  them through the edge yet. Flip `function_calling` after the namespace
  round-trip passes, `responses` after the native Responses contract, and
  `reasoning` after `reasoning_content` is observed.
- `reasoning` is written as an explicit `false` rather than omitted because
  `New-V2ClientCatalogs.ps1` reads the property under strict mode and fails on
  a missing one.
- Codex/OpenCode catalogs list the five ids with `tool_call: false` and
  `supported_in_api: false`.
- `gptoss-20b-mxfp4-128k` has no `reasoning_budget`: it uses the harmony
  format, whose effort (low, medium, high) is a template/system-prompt control
  rather than a `<think>` block the server-side budget can cut.

## Flags for the owner

- **Deployment side effect.** A canary deployment publishes the artifact of
  every model that lists `canary`, so deploying this branch needs all five
  GGUFs (about 55 GB) verified on disk first. `Assert-V2ProductionArtifact`
  and the release transaction fail otherwise. Set `deployments: []` on any
  profile that should not travel with the next release.
- **Capacity admission** stays on. The gpt-oss estimates (RAM 15.97, commit
  20.31) and the Gemma ones are deliberately high; if the gate refuses a load
  that physically fits, measure and replace them rather than relaxing the gate.
- **Uncensored.** The abacusai model has its refusals trained out (4.1% on
  241 harmful prompts versus 91.7% for stock Gemma 4 12B-it, per its card).
  It is chat only, `function_calling` is not claimed, and it must not be
  selected by an agent harness. The card states that tool-call accuracy, the
  full 262,144-token context and Windows were not tested.
- **License.** Swift 1.5 uses the custom Swift Open License v1.0: Commercial
  Use is limited at or above US$1,000,000 of gross revenue over the last
  fiscal year (the LICENSE "Threshold" definition and section 5), with enterprise
  licensing above it;
  the Qwen components stay Apache-2.0. The card says the repository was private
  when written. The other four are Apache-2.0 (the Gemma ones cite the Gemma 4
  license link as well).
- **ByteShape** is an alternative file for the Qwen 3.8 line, intended to be
  compared at equal bytes against the existing UD-Q3_K_XL/IQ4_XS files; it is a
  new id rather than a replacement.

## Validation scope

Manifest schema, semantics, generated llama-swap/launch arguments, harness
catalog agreement and the Go tests are checked. No model inference, tool
benchmark, memory measurement or quality qualification is performed.
