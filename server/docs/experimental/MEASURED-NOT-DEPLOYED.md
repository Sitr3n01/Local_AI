# Measured, not deployed

Results from the validation night of 2026-12-09 that are not in the manifest
yet. Each one was measured on the reference machine (RX 9070 XT, 16 GB, quiet
desktop) directly on `llama-server`, with the profile's own arguments, and each
waits for a decision or a second measurement before it changes what the server
serves. The full record, in Portuguese, is the app's
[phase 3 results](../../../app/docs/historico/RESULTADOS-FASE-3.md), section "Noite 3".

## Multi-token prediction (MTP) for Qwen 4

Qwen 4 35B-A3B ships an MTP head. With draft depth 1, at 32k and the roster's
expert split, T=0:

| File | Suites without MTP | Suites with MTP | Decode without | Decode with |
|---|---|---|---:|---:|
| UD-IQ3_XXS | 14/16 | 14/16 | 23.7 tok/s | 32.5 tok/s (+37%) |
| UD-IQ1_M | 13/16 | 13/16 | 25.3 tok/s | 33.8 tok/s (+34%) |

- The same cases fail with and without it; draft acceptance is about 88%.
- The output is not byte-identical to the run without MTP: batched draft
  verification rounds differently from single-token steps, so the text forks
  at a fixed point into another coherent answer. Without MTP the output is
  deterministic across loads.
- Cost: about +0.8 GiB in the process.
- **Scope of the December 9 test.** The setting was model-wide at the time.
  Long windows from 256k to 1M were untested. [ADR 0031](../adr/0031-measured-placements-within-a-window.md)
  proposes limiting MTP to individually measured variants at 32k. The earlier
  figures remain historical and do not qualify other windows or runtimes.

## The adapter's real ceiling

The edge admits a tier only if its peak fits under `usable_vram_mib`
(12,990 MiB, 12.69 GiB) minus what the card already holds. Returning gpt-oss
expert layers to the GPU at 128k, with the desktop at rest (~1.25 GiB):

| Expert layers on the CPU | Process | Whole card | Shared memory above rest | Short decode |
|---:|---:|---:|---:|---:|
| 4 (the profile) | 11.52 GiB | 12.75 GiB | +233 MiB | 79.4 tok/s |
| 0 (all on the GPU) | 13.10 GiB | 14.32 GiB | +234 MiB | 134.3 tok/s |

- Nothing paged: shared memory stayed at the desktop's own level.
- With the Qwen 4 UD-IQ3_XXS at 14.62 GiB on the card, shared memory rose by
  757 MiB and prompt reading halved: the practical ceiling is about
  **14.3 to 14.4 GiB** on the whole card, 1.6 GiB above the admission limit.
- **Why it is not deployed:** the same test with a busy desktop is still to
  run. The ceiling may depend on what other programs reserve, not only on the
  total.

## "Dedicated" profiles

With the desktop at rest, putting every expert layer back on the GPU:

| Profile | Expert layers on the CPU | Process | Decode | Prompt reading |
|---|---:|---:|---:|---:|
| gpt-oss at 32k (the profile) | 4 | 10.14 GiB | 79.1 tok/s | 2,398 tok/s |
| gpt-oss at 32k, dedicated | 0 | 11.62 GiB | 135.5 tok/s | 4,928 tok/s |
| Qwen 4 UD-IQ1_M at 128k (the profile) | 24 | 7.52 GiB | 34.7 tok/s | 723 tok/s |
| Qwen 4 UD-IQ1_M at 128k, dedicated | 0 | 12.18 GiB | 98.2 tok/s | 3,391 tok/s |

- At 128k with about 115k tokens in context, both dedicated profiles kept
  retention at 12/12 and halved the time to first token.
- The dedicated gpt-oss at 128k reached 14.37 GiB on the card: any other open
  program would make it page. Its safe dedicated tier is 32k.
- **Why it is not deployed:** it needs a mode the edge chooses only when the
  measured free VRAM allows it, and the ceiling above settled first.

## Stopping the reasoning mid-stream (S16)

The control that lets Llama Chat end a model's reasoning early was confirmed on
both runtimes: the chat request carries `"reasoning_control": true`, and
`POST /v1/chat/completions/control` with
`{"action": "reasoning_end", "id": "<stream id>"}` returns `{"success": true}`.
A request without the flag or with an unknown id is refused with HTTP 200 and
`"success": false`, so whoever relays it must read `success`, not the status.
The edge side is implemented on the branch snapshot kept under the tag
`archive/server/s16-snapshot`, never deployed.
