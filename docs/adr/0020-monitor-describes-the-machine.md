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

### 6. A protected server's model is read from its launch arguments

LM Studio and Bionic start their model process with an HTTP API behind a key of
their own, so the probes of section 3 are answered with a refusal and the page
knew nothing about the model. The launch arguments still name it.

The first version of this record rejected reading command lines on the ground
that it requires opening a process for memory reads. That was wrong:
`NtQueryInformationProcess` with `ProcessCommandLineInformation` (Windows 8.1
and later) needs only `PROCESS_QUERY_LIMITED_INFORMATION`, the same access the
monitor already uses for a process's image path, and the kernel copies the string
out.

What makes it acceptable is what is done with the line, because it is also where
such a tool puts its key. It is decomposed and reduced inside one function to an
allowlist (`--model`/`-m`, `--alias`, `--ctx-size`/`-c`, `--parallel`/`-np`,
`--n-gpu-layers`/`-ngl`), the file to its base name, and only that struct leaves.
The raw line is never stored, logged, sent to the page or used to call the API;
the key is not read into any field. It is used only for a source with no model
from an API, and shown with a note that says where the name came from. The
monitor also reports the working set and start time of the process holding the
model.

### 7. Ending the process that holds another tool's model

The edge cannot unload a model it did not load, and the monitor holds no
credential for the tool that did. So the page can ask the monitor to end the
process that holds it, with the same guards as the edge's own actions: the same
origin and peer checks, one operation at a time, and a native confirmation that
defaults to Cancel and expires. Beyond them:

- the page names a source and never a process: the monitor resolves the
  process from its own last discovery, which is the process holding the most
  dedicated GPU memory among the source's, and never one that descends from the
  edge;
- just before the dialog it re-identifies the process (same user, same program
  name) and again through the handle it ends, where it also compares the
  creation time, so a pid reused by another program is not ended;
- a fixed list of system, desktop and deployment programs, the monitor's own pid
  and pids up to 4 are never ended;
- the dialog says that the action does not go through the edge and what will
  happen to the tool; it follows `-admin-pipe off`, which removes every control.

### 8. Other tools' activity is written down

A tool the monitor cannot see inside leaves no request record, so the monitor
records what it did see: a stretch of time in which a source was working, its
peak GPU use and board power, the board's energy in that period (the whole
board's, desktop baseline included) and, for a server that reports slots, the
mean token rate. These appear in the requests table marked "externa". They are
not requests: there is no prompt and no token count.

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
