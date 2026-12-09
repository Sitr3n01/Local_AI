The second canary of v2, and the first from the Local_AI repository: the
December roster on one runtime, context tiers and live VRAM admission in the
edge, vision, and a scripted first installation. This is a **canary
pre-release**: production promotion stays blocked by the gates in
[`docs/MODEL_PROMOTION.md`](https://github.com/Sitr3n01/Local_AI/blob/main/server/docs/MODEL_PROMOTION.md).

## The roster

Gemma 4 12B QAT (the public model), Qwen 4 35B-A3B in two quantizations and
gpt-oss 20B, all on one runtime, the Unsloth `b13042-mix` ROCm build.

| Model | Context tiers | Measured |
|---|---|---|
| Gemma 4 12B QAT | 32k, 256k; 512k experimental | retention 12/12 with ~470k tokens at 10.6 GiB; tools 9/9; images and JSON |
| Qwen 4 35B-A3B UD-IQ3_XXS | 32k to 512k | retention 12/12 at 512k; contracts 9/9; images and JSON |
| Qwen 4 35B-A3B UD-IQ1_M | 32k to 512k; 1M experimental | retention 12/12 at 256k, 512k and 1M |
| gpt-oss 20B | 32k; 128k and 256k experimental | retention 12/12 at 128k, 11/12 at 256k; JSON |

## What changed since 2.0.0-canary.1

- **Context tiers and request shaping** (ADRs 0024, 0027): the edge picks the
  smallest tier that fits, with per-model sampling and reasoning profiles.
- **A ticketed FIFO gate** (ADR 0026): one active request, sixteen waiting, an
  honest `Retry-After`, and who holds the slot in the status.
- **Live VRAM admission**: a tier loads only if it fits the VRAM measured free
  at that moment; otherwise the edge refuses with the numbers and the tier that
  fits, instead of paging into shared memory.
- **Vision** (ADR 0029): a profile declares its projector, and the edge gates
  image input on `capabilities.vision`.
- **First installation, scripted:** `Get-V2Prerequisites.ps1` downloads and
  verifies llama-swap, the runtime and the models from the manifest.
- **The repository:** the server joined the desktop app in `Sitr3n01/Local_AI`
  under `server/`; the tray window is gone (ADR 0030), the desktop app is the
  tray; the fork tooling, the v1 scripts and dead code are removed; the raw
  benchmarks are the
  [`evidence-2026-12`](https://github.com/Sitr3n01/Local_AI/releases/tag/evidence-2026-12)
  archive.
- **Fixes:** `Set-V2Acl.ps1` grants the installation to the account the
  serving tasks run as, not a fixed user name; Go 1.26.11.

The full list is in
[`server/CHANGELOG.md`](https://github.com/Sitr3n01/Local_AI/blob/main/server/CHANGELOG.md),
and the installation, end to end, in the
[installation guide](https://github.com/Sitr3n01/Local_AI/blob/main/docs/guide/INSTALL.md).

## Still open

- The live app run through the edge on the new runtime; after it, Gemma can go
  back to `enabled` and tools can turn on for Qwen 4 and gpt-oss.
- Production artifact qualification and the Final deployment.
