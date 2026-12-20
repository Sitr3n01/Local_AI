# Browser monitor

`cia-monitor` serves a read-only page on loopback that shows, every second, what
the local AI server is doing and what the machine under it is doing. It holds no
credential and listens on `127.0.0.1` only. The page's text is in Portuguese.

![The monitor tab, idle, replaying a sample snapshot](images/monitor-overview.png)

Decision records: [ADR 0019](adr/0019-browser-monitor.md) (the monitor replaces
the console direction), [ADR 0020](adr/0020-monitor-describes-the-machine.md)
(it describes the machine, not only the edge) and
[ADR 0023](adr/0023-monitor-explains-and-follows.md) (it explains what it shows
and follows what happens).

## What it shows

The page has four tabs.

**Monitor** — what is happening now.

- **The state.** Idle, a confirmation waiting in the Windows dialog (with its
  countdown), a model loading (its stages, how much of its memory is on the card,
  the elapsed time and the usual load time of that model), a request being read
  or generated (tokens per second, output against its limit, time to first
  token), the queue, maintenance, another tool at work, or the edge down.
- **The lens.** The VRAM, RAM, commit and GPU cards describe one model and name
  it: the one loading, else the loaded one, else the one picked in the list, and
  only then the public model. Before a load they show what the model would add
  and whether it fits; a refusal says by how much, in GiB, and which programs
  hold the RAM. The VRAM card projects the card with the model on it from what
  the other programs hold now. The edge checks the static budget and,
  when enabled, live headroom. Counters can show pressure without proving
  that the driver moved any particular allocation over PCIe.
- **Advisories.** A process on the GPU's video engine (screen recording, Instant
  Replay), other programs' VRAM over the reserve the edge keeps for them (with the
  largest holders), possible VRAM paging, a hot GPU, a stale status. Each
  notice is informational and can be dismissed for an hour.
- **Sensors.** Speed, context of the last measured request (fill, cache reuse,
  compaction point), power and session energy, temperature, CPU, disk, shared
  memory. The shared tile shows the adapter total. When Windows reports
  exactly one `llama-server.exe`, the caption shows its separate shared
  counter on the selected adapter. The signed change during inference
  compares with the last idle reading for that PID, model and adapter.
  Multiple processes, a reload, or a missing reading clear the comparison.
  A first request may have no baseline. The counters can include allocations
  shared between processes. Do not add them together or infer paging from
  a single value. Compare the change with occupancy and prompt throughput.
- **Requests and timeline.** The last requests from every measured source, and
  the latest events: loads with their duration, operations, failures, the edge
  going down or coming back.

**Modelos** — what fits and what to do about it. Every model in the manifest
with its verdict ("cabe · margem 1,0 GiB", "faltam 2,3 GiB de RAM física"); the
selected model's action (load, switch, unload, or why not), capabilities and
profile; and the machine's VRAM and RAM by owner, the GPU processes and the
programs holding the most memory. Other tools' loaded and installed models are
listed at the bottom.

**Rodada** — a run, start to end. A preflight checklist, totals since a mark
(requests, failures, prompt, cache, output, speed per model, board energy), one
time axis for the loaded model, the requests, the board's power, the VRAM and the
events, a filterable request list, and CSV or JSON export. The mark is kept in the
browser; without one the run is everything the monitor holds (up to an hour of
series and 512 requests).

**Conexão** — endpoints, the installed release, runtimes and the security model.

## Other model servers on the machine

The monitor does not depend on the edge to see the machine. It shows which
processes use the GPU and which other tools are serving a model — LM Studio /
Bionic, Ollama, standalone llama.cpp and OpenAI-compatible servers — with model,
quantization and context window when the tool's API reports them, and it flags
activity even while the edge is down.

Per-request speed for traffic through the edge comes from the edge's telemetry.
For other tools' llama.cpp servers (LM Studio / Bionic, or a `llama-server`
started with `--log-file`) the monitor reads the counters the server itself
writes to its log — prompt, cache, output, tokens per second, time to first
token — without reading any text, and shows everything in the same table, with
the serving source named under each model. Tools without a per-request log
(Ollama, for example) appear as *externa* (external: duration, peak GPU and
power, board energy), and the source's card explains why.

## The snapshot API

`/api/snapshot` includes `requests[]`, a bounded list of recent records with
per-request metrics from both origins, and `coverage`, which distinguishes
measured external sources from those that show activity only. Each record states
where each number came from in `measurements`; prompt and cache computed from the
log and estimated speeds are labeled, and missing values stay `null`. That
coverage refers to the detected sources: a tool that neither goes through the
edge nor publishes per-response metrics or a log cannot be counted exactly from
the GPU alone.

Per-request numbers come from the edge's `/api/v1/inference`; against an edge
that predates the route, the page keeps working and says telemetry is
unavailable.

The model details distinguish the public ceiling from the selected window.
When available they show the variant, target and draft microbatches, expert
split, MTP depth, CPU thread count, host prompt cache limit and projector
location. When the runtime's generation limit exceeds the standard output
reserve, the panel shows both. The reserve affects automatic context sizing.
The configured limit still shares the window with the input and reasoning.
The planned process can change before a cold start. Use the request row or
the CSV export to check which tier and variant ran. The model details show
the selected runtime ID. The request title and the `runtime_id` column
record the build used for that answer, even after an overflow retry. A
missing ID on older data stays empty. The inventory lists all builds
available to the deployment, including ones used only by private variants.

For streaming chat and Responses requests, `ttft_ms` starts at the beginning
of inference tracking and includes reasoning and tool deltas. For tiered
models this clock starts after the initial load and queue wait. A subsequent
overflow retry stays on the original clock. `first_text_ms`
records the first content delta visible to the edge, before client rendering.
It can be absent on a tools-only response or a stream that ends during
reasoning. When provided by the runtime, `draft_n_accepted` and `draft_n`
give the number of accepted and proposed tokens. The rate tooltip divides
accepted tokens by proposals and, when an exact positive output count is
available, by the tokens generated. A stricter threshold can accept a higher
fraction of proposals while supplying less of the output. Compare elapsed time
and answer quality for the same task. The second ratio is hidden for estimates
based on stream events or if the counters disagree.
The table exposes these details in the row tooltips. Older records can lack
the additional fields.

The snapshot also carries `timeline[]` (the last 50 events, each a code with
typed fields — the page writes the sentence), `advisories[]`, `load_stats` (the
median and last load time per model), `activity.progress` while a model loads,
`control.history[]` (the last ten finished operations, with `expires_at`,
`confirmed_at` and `duration_ms`), `hardware.gpu_engines`, each GPU process's
`video_util`, and `hardware.memory_consumers` (the programs holding the most
physical memory, by image name). Every field was added; none changed meaning.

Two more read-only routes serve a run:

- `GET /api/history` — an hour of every series at ten-second resolution, mean
  and peak.
- `GET /api/requests` — up to 512 measured requests accumulated across the
  edge's own 64-entry ring, and the whole 200-event timeline.

## Controls

The page can do three things: load (or switch to) a chosen model, unload the
loaded one, and end the process that holds another tool's model. Loading and
unloading go over the edge's administrative pipe, with no credential; every one
of the three runs only after you confirm it in a Windows dialog the page cannot
reach (Cancel is the default; with no answer in 45 s, nothing happens). The page
counts that window down and keeps each result on screen until the next operation
or ten minutes, and the timeline keeps it after that. The monitor accepts these
requests only from its own page, from a process of the same user that runs the
server. `-admin-pipe off` removes the load and unload buttons.

For a model another tool loaded, each source has an *Encerrar processo do
modelo* (end the model's process) button.

Starting and stopping the server belong to the desktop app (ADR 0030); drain
and resume belong to `cia-mcp-admin` and the release transaction.

## Running it

```powershell
go build -trimpath -o bin/cia-monitor.exe ./cmd/cia-monitor
.\bin\cia-monitor.exe -open                      # canary: http://127.0.0.1:18095
.\bin\cia-monitor.exe -environment final -open   # final:  http://127.0.0.1:8095
```

Running `-open` while a monitor is already up just opens the existing page.
`-listen` serves the page on another loopback address, and `-control-url` points
it at a different edge control plane; both refuse anything that is not a literal
loopback address.

The page's lint and DOM tests live in [`frontend/`](../frontend/) and run in CI.

## Developing the page

The page is three scripts loaded in order — `core.js` (DOM helpers, formats, the
keyed list), `domain.js` (the lens, the fit verdicts, the sentence for each event
and advisory code) and `app.js` (rendering, polling, actions) — and the same CSP
as before: no inline script or style, no outside origin, nothing parsed as
markup.

To see every state without loading a model, build with the `monitorfixtures` tag
(never used for a release) and point it at a folder of recorded snapshots:

```powershell
go build -tags monitorfixtures -o $env:TEMP\cia-monitor-dev.exe ./cmd/cia-monitor
$env:CIA_MONITOR_FIXTURES = "C:\path\to\fixtures"           # <name>.json, optional <name>.history.json / <name>.requests.json
$env:CIA_MONITOR_ASSETS   = "$PWD\internal\monitor\web"      # serve the page from disk: edits show on reload
& $env:TEMP\cia-monitor-dev.exe -listen 127.0.0.1:18195 -admin-pipe off
```

`GET /api/fixture` lists the snapshots and `GET /api/fixture?name=<name>` switches
to one (`live` returns to the real collector). Timestamps in a fixture move with
the time since it was recorded. A recorded snapshot names the programs running on
the machine it came from; keep fixtures out of the repository.
