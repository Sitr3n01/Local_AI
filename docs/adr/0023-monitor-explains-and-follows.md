# ADR 0023: The monitor explains what it shows and follows what happens

## Status

Accepted, 2026-11-27. Extends ADR 0019 and ADR 0020; nothing in them is
reversed. The page's controls and trust boundary are unchanged.

## Context

A review of the monitor on 2026-11-27, live and in code, found that the page
answered "what is the machine doing" well and "what should I do" poorly:

- Every admission figure came from `status.capacity`, which the edge computes
  for the **public** model only. With another model loaded, the pill could read
  "Não pronto", a notice could say the public model "cannot be admitted", and
  the RAM and commit tiles showed the public model's requirement — all while a
  different model was serving.
- A refusal was one phrase ("sem capacidade") although the snapshot already
  carried the required and available gibibytes for every model.
- The Models grid was rebuilt every two seconds because its change key included
  headroom figures that move with every browser tab, so a click on *Carregar*
  could land on a node that no longer existed.
- An operation's result disappeared after fifteen seconds, and the monitor kept
  only the last operation; the operator, who confirms in a Windows dialog away
  from the page, often missed it.
- Loading showed an indeterminate bar with no elapsed time and no estimate.
- Conditions that silently degrade a run — a screen recorder holding the video
  engine and 1.5 GiB of VRAM, a desktop using twice the VRAM the edge reserves
  for it — were visible only to someone reading the process table.
- Two minutes of history and the edge's 64-request ring were too little to read
  a night's test run.

## Decision

### 1. A lens, not the public model

Every capacity figure on the page belongs to one model, named on the card: the
model being loaded, else the one an operation targets, else the loaded one, else
the one the operator picked, and only with nothing else to say the public model.
The per-model verdicts already in `model_statuses[].capacity` are used; the edge
is not asked for anything new. A refusal reads in numbers ("faltam 2,3 GiB de
RAM física — pede 15,3, há 12,9 livres") and, for physical memory, names the
programs holding the most of it.

The page also projects the card with the lens model on it: what every other
process holds now plus the model's measured marginal VRAM. The edge's VRAM test
is a static budget; this live projection is what says whether the driver will
page.

### 2. The monitor keeps what happened

- **Operation history.** The controller keeps its last 32 finished operations
  with `requested_at`, `expires_at` (the confirmation dialog's deadline, in the
  monitor's clock), `confirmed_at`, `finished_at` and `duration_ms`. The page
  shows a result until the next operation or ten minutes.
- **Timeline.** The collector compares each sample with the one before and
  records events — a model loading, loaded (with its load time) or unloaded, an
  operation's every state, a failed request, the edge going down or coming back,
  VRAM pressure changing, a model's admission verdict changing (only after it
  has held for fifteen seconds), another tool taking or releasing a model, an
  advisory raised or cleared. Events are codes with typed fields (`model`,
  `source`, `detail`, `value`); the page writes the sentence. No event carries
  free text. The last 200 are kept in memory.
- **Load progress.** While a model loads, `activity.progress` carries the stage
  (unloading the previous model, loading), the elapsed time, the median of that
  model's last loads, and the model process's VRAM (and, for a model that keeps
  experts on the CPU, its private bytes) against the manifest's measured peak
  less the edge's reserve. The ratio is held below one until the router reports
  the model ready.
- **Advisories.** Conditions with codes and numbers, raised after they hold and
  cleared after they have been gone for ten seconds: a non-inference process on
  the video engine, other programs' VRAM over the edge's reserve (with the three
  largest holders), VRAM paging, a hot GPU, a stale edge status.
- **An hour of history.** Every series at ten-second resolution (mean and peak),
  served by `GET /api/history`.
- **A run's requests.** Up to 512 measured requests accumulated across the
  edge's ring, served with the whole timeline by `GET /api/requests`. The page
  marks the start of a run locally and exports it as CSV or JSON in the browser.

Both new routes are GET-only, carry the same host check, CSP and `no-store`, and
expose nothing the snapshot did not already: numbers, model IDs, discovery
labels and image names.

### 3. The machine as the operator needs it

The sampler reports the adapter's busiest engine of each kind (compute, 3D,
copy, video) and each GPU process's video-engine use, and, every five seconds,
the programs holding the most physical memory, grouped by image name (names and
sizes only; no command line, no path).

### 4. The page

The page is rebuilt in the "Cockpit" direction with four tabs: **Monitor** (the
state, its stages and progress, the four resource cards for the lens, sensors,
requests and a short timeline), **Modelos** (a verdict per model, a selected
model's action panel, the machine's VRAM and RAM by owner), **Rodada** (a
preflight checklist, totals since a mark, one time axis for model spans,
requests, power, VRAM and events, export) and **Conexão**. Lists are reconciled
by key: a node is created once and updated in place.

The script is split into `core.js` (DOM and formats), `domain.js` (lens,
verdicts, sentences) and `app.js` (rendering and wiring). The rule that no
script parses data as markup now covers every script, not only `app.js`.

### 5. Fixtures for development only

A binary built with `-tags monitorfixtures` can replay recorded snapshots from
`CIA_MONITOR_FIXTURES` (switched with `GET /api/fixture?name=`) and serve the page
from `CIA_MONITOR_ASSETS`, so every state can be checked without loading a model.
A release build does not compile that file; the hooks it sets are nil there.
Recorded fixtures name the recording machine's programs and are not committed.

### 6. The edge

Two small changes: the status reports each model's declared artifact size, and
successful reads of `/api/v1/status` no longer enter the hundred-entry event
ring, which the monitor's two-second polling had filled.

## Consequences

- The snapshot grows by the timeline (50 events), the advisories, the load
  statistics and the memory consumers; every addition is a new field, so an
  older page and a newer monitor, or the reverse, keep working during a release.
- Reading every process's memory every five seconds opens each process for
  limited query access; measured cost is negligible beside the existing sample.
- The advisories encode judgements (thresholds, hold times). They inform and
  never gate: nothing the monitor raises stops a load or a request.

## Not done

- Switching "when the current request finishes" would need a new pending state
  and a cancel mutation; it is left for a later record.
- Server-sent events instead of the one-second poll were not needed at loopback
  cost.
