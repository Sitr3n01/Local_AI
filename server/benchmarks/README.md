# Benchmarks

The raw evidence of the qualification campaigns (July to December 2026) left the
source tree on 2026-12-09. It is published as `benchmarks-2026.zip` in the
[evidence archive release](https://github.com/Sitr3n01/Local_AI/releases/tag/evidence-2026-12) (1,953 files, 32.8 MiB uncompressed,
SHA-256 `D658EB65C8DDE4CFEC5A27136CDAF08879037D8308974F54AAECF57F941FF124`), and
every file stays in the git history. Paths inside the archive are the paths this
folder had, so a report that cites `benchmarks/<campaign>/...` finds it under the
same name.

Two kinds of file stay here, because code and tests read them:

| File | Read by |
|---|---|
| [`REPORT-qwen38-27b-gfx1201-20260821.md`](REPORT-qwen38-27b-gfx1201-20260821.md) | The measurements behind the capacity and GPU-memory constants (`internal/edge/capacity.go`, `gpumemory.go`, `scripts/v2/Telemetry.ps1`) |
| [`campaign-gemma4-26b/tensor-census-*.jsonl`](campaign-gemma4-26b/) | The GGUF probe's control (`scripts/v2/eval/test_gguf_probe.py`) |

New evidence follows the same rule as before: generated from the synthetic
fixtures of [`scripts/v2/eval`](../scripts/v2/eval/), never from a real user
prompt. The method and the format are in [Benchmarks](../docs/BENCHMARKS.md);
what each campaign concluded is in the [reports](../docs/history/reports/).
