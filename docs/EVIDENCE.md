# Evidence

*[Português](EVIDENCE.pt-BR.md)*

Every figure the [README](../README.md#results-at-a-glance) cites, with its date, the document that records how it was measured, and where the raw data is. All of it was measured on the [reference machine](../README.md#hardware-baseline): Ryzen 7 7700X, 32 GB DDR5, Radeon RX 9070 XT 16 GB.

Raw data from July to December 2026 is the `benchmarks-2026.zip` asset of the [evidence archive release](https://github.com/Sitr3n01/Local_AI/releases/tag/evidence-2026-12), indexed in [`server/benchmarks/`](../server/benchmarks/README.md). The validation nights of December recorded their figures in the reports themselves; their working files stayed outside the repository.

## The current roster

| Figure | Date | Source |
|---|---|---|
| Live app round: Gemma 4 12B QAT on chat and agent through the edge, OpenCode, Claude Agent and Codex: 22 passed, 0 failed, 6 inconclusive on the model's own choices; no security failure | 2026-12-08 | [App phase 3](../app/docs/historico/RESULTADOS-FASE-3.md) (Portuguese) |
| Qwen 4 35B-A3B planted-fact retention 12/12 at 512k (UD-IQ3_XXS) and at 256k, 512k and 1M (UD-IQ1_M) | 2026-12-08 | [Model promotion, definitive roster](../server/docs/MODEL_PROMOTION.md#definitive-roster-2026-12-08) |
| Gemma 4 12B QAT retention 12/12 with about 470k tokens in its 512k tier, in two runs; 10.57 GiB of VRAM | 2026-12-09 | [Model promotion, night of 2026-12-09](../server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| Gemma 4 12B retention 59/60 up to 240k tokens in the 256k window | 2026-08-25 | [Final roster](../server/docs/history/reports/FINAL-ROSTER-20260825.md#retention-up-the-ramp) |
| gpt-oss 20B retention 12/12 at 128k (8 expert layers on the CPU) and 11/12 at 256k (YaRN 64) | 2026-12-09 | [Model promotion, night of 2026-12-09](../server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| One runtime (`b13042-mix`) for the three models: Gemma decode 58.8 → 65.5 tok/s, gpt-oss 75.1 → 80.6 tok/s at 16k occupancy, same suites as the older runtimes | 2026-12-09 | [Model promotion, night of 2026-12-09](../server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| Qwen 4 decode: 35 tok/s (UD-IQ1_M) and 28 tok/s (UD-IQ3_XXS) at 32k and 128k, with part of the experts on the CPU | 2026-12-08 | [Model promotion, definitive roster](../server/docs/MODEL_PROMOTION.md#definitive-roster-2026-12-08) |
| Tool contracts directly on `llama-server`: 9/9 for Gemma and each Qwen 4 file, 8/9 for gpt-oss (its one miss comes from the GGUF template and disappears through the edge); images and JSON schema output pass on the three | 2026-12-09 | [Model promotion, night of 2026-12-09](../server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) · [App phase 3, night 3](../app/docs/historico/RESULTADOS-FASE-3.md) |

Measured on the same nights but not deployed (Qwen 4 MTP, the adapter's real VRAM ceiling, "dedicated" profiles): [Measured, not deployed](../server/docs/experimental/MEASURED-NOT-DEPLOYED.md).

## The server

| Figure | Date | Source |
|---|---|---|
| Edge overhead: p95 18.2 ms over 30 short, warm request pairs against a 50 ms gate; throughput difference −0.085% | 2026-10-01 | [Readiness review](../server/docs/history/reports/2026-10-01-deploy-readiness.md#evidence-completed-in-this-review) |
| Reproducible builds: edge and administrative MCP rebuilt with identical SHA-256 | 2026-10-01 | [Readiness review](../server/docs/history/reports/2026-10-01-deploy-readiness.md#evidence-completed-in-this-review) |
| Canary validation: native Responses, SSE streaming, Chat Completions, zstd, function calling, queue overflow, cancellation, TTL and unload, MCP discovery, restarts, Job Object containment | 2026-07 to 2026-10 | [Canary validation](../server/docs/history/reports/2026-07-20-canary-validation.md) · [Readiness review](../server/docs/history/reports/2026-10-01-deploy-readiness.md) |

## Tests

| Figure | Date | Source |
|---|---|---|
| Server: 915 Go tests and subtests on Windows, the race detector on Linux, eleven PowerShell self-test suites (under pwsh and Windows PowerShell 5.1) and seven Python self-tests | 2026-12-12 | [server-ci](../.github/workflows/server-ci.yml) |
| App: 592 tests, including the engine and permission-mode tests against `mock-llm` with the pinned engines installed; `clippy -D warnings`, `rustfmt`, `cargo-deny` | 2026-12-12 | [app-ci](../.github/workflows/app-ci.yml) |

## Earlier rosters (retired)

| Figure | Date | Source |
|---|---|---|
| Qwen3.6 35B-A3B: 120/120 recall checks across ten fill levels up to 240k tokens; decode 50.4 tok/s at 120k and 32.9 tok/s at 240k | 2026-08-25 | [Final roster §C and §D](../server/docs/history/reports/FINAL-ROSTER-20260825.md#c-retention) |
| Codex on the October Agent profile ran a failing Go test, fixed the code and got the suite passing in 114 s, original tests untouched | 2026-10-01 | [Readiness review](../server/docs/history/reports/2026-10-01-deploy-readiness.md#real-model-contracts) |
| 27 and 28 protocol contract checks on the October profiles (native Responses, namespaced tools, SSE, cancellation, recovery) | 2026-10-01 | [Readiness review](../server/docs/history/reports/2026-10-01-deploy-readiness.md#real-model-contracts) |

The method and the evidence format are in [Benchmarks](../server/docs/BENCHMARKS.md); what each campaign concluded is in the [reports](../server/docs/history/reports/).
