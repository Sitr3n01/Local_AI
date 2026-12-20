# Documentation

Long-form documentation is written in English. Start with the
[project README](../README.md) for the overview and the results.

The documents come in three kinds: **current** ones describe the server as it
is built and deployed today; **experimental** ones record what was measured but
is not in the manifest; **history** keeps dated reports and superseded
procedures, corrected by errata rather than rewritten.

## Current

| Document | Read it for |
|---|---|
| [Architecture](ARCHITECTURE.md) | Component contracts, state machine, failure behavior, architectural invariants |
| [Threat model](THREAT_MODEL.md) | Assets, trust boundaries, the threat/control/verification matrix, residual risks |
| [Runbook](RUNBOOK.md) | Installing, deploying, verifying and rolling back, step by step |
| [Model promotion](MODEL_PROMOTION.md) | The roster, what a model must prove to leave `candidate`, and how the gate enforces it |
| [Benchmarks](BENCHMARKS.md) | Measurement methodology and the evidence format |
| [Tuning](TUNING.md) | Bottleneck diagnosis, the memory-bandwidth ceiling, profile selection |
| [Monitor](MONITOR.md) | What the browser monitor shows, where each number comes from, and its controls |
| [Claude Desktop](CLAUDE_DESKTOP.md) | Claude Desktop as a third-party-inference client, and Claude Local beside the signed-in instance |
| [Release notes](releases/) | What each `server-v*` release contains |

The [architecture decision records](adr/README.md) explain why the system is
built the way it is; the index there gives each record's status (accepted,
proposed, superseded or withdrawn).

## Experimental

| Document | Subject |
|---|---|
| [32k inference candidates](experimental/32k-inference-2026-12-18.md) | Direct ROCm and Vulkan measurements, admission limits and pending checks (2026-12-18) |
| [Measured, not deployed](experimental/MEASURED-NOT-DEPLOYED.md) | Qwen 4 MTP, the adapter's real VRAM ceiling, "dedicated" profiles and the reasoning stop (2026-12-09) |

## History

Dated records of validations, campaigns and reviews, most about rosters that
are now `retired`. Corrections are added as errata or addenda rather than by
rewriting what was measured.

| Report | Subject |
|---|---|
| [2026-07-20 canary validation](history/reports/2026-07-20-canary-validation.md) | First end-to-end validation of the v2 canary |
| [2026-07-21 canary completion](history/reports/2026-07-21-v2-canary-completion.md) | v2 canary completion |
| [2026-07-27 preservation checkpoint](history/reports/2026-07-27-local-ai-v2-preservation.md) | Source-state checkpoint of the v2 canary |
| [Qwen3.8 profile consolidation](history/reports/CONSOLIDATION-qwen38-profiles-20260821.md) | Consolidating the Qwen3.8 profiles (2026-08-21) |
| [MoE and Gemma readiness hardening](history/reports/HARDENING-moe-and-gemma-readiness-20260821.md) | Hardening before the MoE and Gemma campaigns (2026-08-21) |
| [Gemma 4 26B physical qualification](history/reports/GEMMA4-26B-PHYSICAL-QUALIFICATION-20260822.md) | Physical qualification of the Gemma 4 26B candidate (2026-08-22) |
| [Qualification campaign](history/reports/QUALIFICATION-CAMPAIGN-20260823.md) | Full quality and retention battery across the profiles (2026-08-23) |
| [Post-qualification hardening](history/reports/HARDENING-post-qualification-20260823.md) | Fixes that came out of the campaign (2026-08-23) |
| [Final roster](history/reports/FINAL-ROSTER-20260825.md) | The MoE head-to-head and the roster it produced (2026-08-25) |
| [2026-08-29 frontend sprint closure](history/reports/2026-08-29-frontend-sprint-closure.md) | Closure of the WebView console sprint (console since removed) |
| [2026-09-02 sprint 9 documentation](history/reports/2026-09-02-frontend-sprint9-documentation.md) | Documentation and stabilization of the console (since removed) |
| [Gemma 4 agentic qualification](history/reports/GEMMA4-AGENTIC-QUALIFICATION-20260929.md) | Gemma 4 12B agentic variant at 256k (2026-09-29) |
| [2026-10-01 technical audit fixes](history/reports/2026-10-01-senior-audit-fixes.md) | Defects found by the audit and how they were fixed |
| [2026-10-01 deployment readiness](history/reports/2026-10-01-deploy-readiness.md) | Readiness review: evidence, contracts and open gates |
| [2026-10-02 Claude instance choice](history/reports/2026-10-02-claude-instance-choice.md) | Native Claude and the local gateway side by side |
| [Inkling 2 Mini E1 to E4](history/reports/INKLING2-MINI-E1-E4-20261126.md) | The Inkling 2 Mini campaign (2026-11-26, in Portuguese) |
| [Qwen3.8 at 64k](history/reports/QWEN38-64K-20261126.md) | The Qwen3.8 64k measurements (2026-11-26, in Portuguese) |
| [Eigent model roster](history/reports/EIGENT-MODEL-ROSTER-20261127.md) | The roster offered to the Eigent agent client (2026-11-27) |
| [Roster candidates](history/reports/ROSTER-CANDIDATES-20261128.md) | Five untested candidates: gpt-oss-20b, Swift 1.5, ByteShape, Gemma 4 26B-A4B agentic, Gemma 4 12B Uncensored (2026-11-28) |
| [Runbook: Qwen3.8 and the fork](history/RUNBOOK-QWEN38-AND-FORK.md) | Former runbook sections 11 to 13: Qwen3.8 onboarding, the buun fork, profile choice |

Raw evidence behind the reports is in the [evidence archive](https://github.com/Sitr3n01/Local_AI/releases/tag/evidence-2026-12),
indexed in [`benchmarks/`](../benchmarks/README.md). Its inputs are the
synthetic fixtures of the evaluation harness in
[`scripts/v2/eval`](../scripts/v2/eval/); no real user prompt is committed.

## Incidents

[2026-07-20 panel zstd credential exposure](../incident-reports/2026-07-20-panel-zstd-credential-exposure.md)
— the v1 failure that shaped the logging invariant, with its sanitized timeline.
