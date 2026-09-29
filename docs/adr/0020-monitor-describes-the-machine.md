# ADR 0020: The monitor describes the machine, not only the edge

## Status

Accepted, 2026-09-29. Extends ADR 0019; nothing in it is reversed.

## Context

The operator ran a model in LM Studio's new Bionic app while the monitor was
open. The page showed nothing about the model and nothing useful about what the
machine was doing. The GPU, VRAM, CPU and memory cards were machine-wide and did
read the hardware, but every card that says what is being served - the phase,
the speed, the context, the request list - came from the cia-edge, which never
saw that traffic, and the only process the monitor could name was
`llama-server.exe`. Bionic runs its models through LM Studio's own daemon, so
the page read "Ocioso" while the GPU was at ninety percent.

The operator's goal is a monitor that reports what is happening on the PC
whatever tool is using the model, and that also reports what the GPU draws.

## Decision

### 1. Power comes from the GPU driver

Windows' performance counters carry no power. On AMD hardware the driver ships
`atiadlxx.dll`, whose power-management log returns power, temperatures and
clocks per adapter. The monitor loads it from System32, matches the adapter to
the one the counters describe by name, and reads the log once a second.

Which log index is the board's power was found by measurement rather than
assumed: on the reference workstation (Radeon RX 9070 XT) index 73 read 55 to
70 W at the desktop and 270 to 285 W while a model generated, tracking the
card's clock and activity, while index 23, the ASIC power of earlier
generations, was unsupported. D3DKMT's adapter performance query answered for
the integrated GPU and returned zero for the discrete one, so it is not used.
Values outside plausible ranges are dropped, and the page says which interface
produced a figure. Energy is the integral of those readings since the monitor
started; a pause longer than five seconds is not integrated.

NVIDIA and Intel are not implemented. The interface is `sensorReader`, and a
machine without the AMD library reports no power, which the page shows as
unavailable and never as zero.

### 2. Who is using the GPU is answered for every process

The per-process GPU counters (dedicated memory and engine utilization) are
joined with the process table, so the page lists the programs holding the
adapter whatever they are. Known inference tools are labelled. Only the image
name is sent to the page; paths are used for recognising a tool and stay in the
process.

### 3. Other servers are found by asking, read-only

A discovery pass runs every two seconds. It looks at the sockets that listen on
loopback, keeps those owned by a process of this user that is a known inference
tool, holds at least 512 MiB of GPU memory, or is the endpoint LM Studio's
daemon recorded for itself in `~/.lmstudio/.internal/http-server.json`, and
asks each, with GET only, what it serves:

| Tool | Route | Reveals |
|---|---|---|
| LM Studio / Bionic | `/api/v0/models` | loaded models: architecture, quantization, loaded and maximum context |
| Ollama | `/api/ps` | models in memory: family, size, quantization, VRAM, context |
| llama.cpp | `/props`, `/slots` | model file name, window, quantization; whether a slot is working and how many tokens it has decoded |
| Anything OpenAI-compatible | `/v1/models` | the model names |

The first route that answers with the expected shape decides the kind.

The rules that keep this safe: loopback only; the edge's own ports, its model
processes (anything below `llama-swap`, `cia-edge` or the supervisor) and the
monitor itself are never probed; no credential is sent, and an API that asks for
one is reported as protected; redirects are not followed; a body over 1 MiB is
discarded; responses are decoded into small fixed shapes; at most sixteen
probes a pass, six at a time. A known tool that holds GPU memory but offers no
API is still listed, with its VRAM and utilization and a note saying the model
could not be read.

### 4. Activity is derived from the evidence there is

A new pair of phases, `external` and `external_ready`, describes a machine on
which another tool is working or holds a model while the edge has nothing to
say. The edge still leads whenever it is doing something, with the other tool
noted beside it. Whether a source is generating comes from its own report when
it gives one (llama.cpp's slots, which also give a token rate from the change in
decoded tokens between looks) and from the tool's share of the adapter when it
does not, and the page says which. When the edge does not answer, the page no
longer says "Edge indisponível" and stops: it says so in a notice and keeps
describing the machine.

### 5. The models list follows the disk

The edge reports whether each model's weights file is still where the manifest
says and whether it has the deployed size, from `stat` alone, so a deleted or
truncated file shows on the next read instead of after the next release. A file
the edge cannot stat is unknown, never missing. The paths stay out of the
status. The Modelos tab also lists, from each tool's own API, what other tools
hold: loaded models and, for LM Studio / Bionic (`/api/v0/models` lists every
downloaded model) and Ollama (`/api/tags`), the installed library.

## Consequences

- **Per-request numbers stay exclusive to traffic through the edge.** LM Studio
  and Ollama do not expose live token rates or request lists, so for them the
  page shows the model, its window and the GPU, and says the speed is not
  reported. Pointing the tool at the edge's OpenAI-compatible URL is what buys
  the full view, and the Connection tab shows that URL.
- **LM Studio's API must be on.** If the local server is off, the tool is still
  listed from its GPU use, without the model.
- **The snapshot discloses more.** Any local process that can read the monitor's
  loopback port now learns which programs use the GPU and which models other
  tools have loaded. The threat model records this.
- **Off Windows** discovery and the GPU list are empty; the edge's view is
  unchanged.

## Alternatives considered

- **Reading command lines** to learn the model file. It requires opening a
  process for memory reads, which the monitor's design forbids; the tool's own
  API gives the same fact without it.
- **A proxy in front of every tool** for exact per-request numbers. It would
  make the monitor a component in the data path, which ADR 0019 rejected.
- **ETW or WMI for power.** Neither exposes board power for this hardware.
