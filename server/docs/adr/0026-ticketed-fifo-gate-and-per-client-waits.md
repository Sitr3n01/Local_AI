# ADR 0026: A ticketed FIFO gate with per-client waits and an honest Retry-After

## Status

Proposed, 2026-11-28. Pending the owner's review and deployment. Refines the bounded
queue described in ADR 0001 and the single-slot invariant in
`docs/ARCHITECTURE.md`; it does not change either. The inference token, the
Claude gateway token and every route contract are unchanged.

## Context

The edge admits one inference at a time and queues up to sixteen more. Until
now the queue was a Go channel: whoever the scheduler woke first when the slot
freed got it, so arrival order was not service order, and every client waited
the same 120 seconds for its turn before a `429` with `Retry-After: 1`.

That broke three real situations on this workstation:

- **Eigent.** Its agent turns run up to about 530 seconds. A second agent
  queued behind one turn plus anything else in front of it always outlived 120
  seconds and was refused, then retried at once because the refusal said to wait
  one second.
- **Claude Desktop's start-up check.** Desktop sends
  `GET /v1/models?limit=1000` (never gated), then a one-token
  `POST /v1/messages` with the text `.` and gives it ten seconds and one retry
  (`docs/CLAUDE_DESKTOP.md`). The second request is real inference, so with the
  slot busy it was queued, refused with `429`, or abandoned as a `499`, and
  Desktop reported the gateway unreachable although it was serving someone.
- **A second application that needs to know the server is busy.** The status
  said how many were active and waiting, not who held the slot or for how long.

`/v1/models` also did not say how large each model's context is, so clients
sized prompts by guessing.

## Decision

### 1. The gate is a ticketed FIFO queue

A request that cannot run at once takes a ticket at the back of a list. A
release hands the slot directly to the ticket at the front; a new arrival never
takes a free slot while anyone is queued. A ticket that times out or whose
client leaves is removed without moving anyone else, and a ticket cancelled in
the instant it was granted passes the slot on instead of stranding it. Still one
active request (`CIA_EDGE_MAX_ACTIVE` other than 1 is still rejected) and the
same queue bound (`CIA_EDGE_MAX_QUEUE`, 16).

### 2. Each client has its own maximum wait

| Client label | Default wait | Knob |
|---|---|---|
| interactive (everything not listed below) | 120 s | `CIA_EDGE_QUEUE_WAIT` (unchanged) |
| `eigent`, `openai-python` | 900 s | `CIA_EDGE_QUEUE_WAIT_AGENT` |
| any label | as above | `CIA_EDGE_QUEUE_WAIT_CLIENTS=label=duration,...` |

The per-label list wins over both defaults, for example
`CIA_EDGE_QUEUE_WAIT_CLIENTS=opencode=5m,eigent=25m`.

**What identifies a client.** The edge has two data-plane credentials, and a
credential is the only authenticated identity it has: the Claude gateway token
(Claude Local and Claude Code) and the inference token, which Eigent, OpenCode,
Codex, the delegation MCP and the central application all share. Nothing else
the edge stores tells them apart, and its event log is metadata-only, so
headers are not in it. The label is therefore chosen in this order:

1. `X-CIA-Client: <label>` when the client sends it: a lowercase token of at
   most 32 characters (`[a-z0-9]` first, then `[a-z0-9._-]`). Anything else is
   ignored.
2. The `User-Agent`, matched on the product it names: `eigent` (also the
   "(Eigent)" suffix of its Codex-subscription path), `codex`, `opencode`,
   `cia-mcp-inference`, `cia-monitor`, `ia-sh`, `claude-cli`/`claude-code`, and
   the OpenAI Python SDK (`openai-python`).
3. On `/v1/messages`, which only the Claude gateway credential reaches:
   `claude-local`. A stray SDK User-Agent does not reclassify it.
4. Otherwise `unknown`, which waits the interactive time.

`openai-python` is in the long-wait class because Eigent reaches the edge
through the OpenAI Python SDK and, unless it sets a header, that is all the edge
can see of it. The honest limit of this: any other script using the OpenAI
Python SDK also gets 900 s. Eigent can name itself exactly by adding
`X-CIA-Client: eigent` to its provider's `default_headers`, which its provider
settings already accept.

The label is client-asserted on a loopback endpoint behind a shared token. It
chooses how long a request may wait and what the status calls it. It is never
an authorization input and never reaches a log line or an upstream request.

### 3. `Retry-After` is an estimate, not a constant

A refusal advertises `ceil(position x mean service time)` seconds, clamped to
1..300. Position counts the running request as one: a request refused with
three waiting is fourth. The mean is over the last eight admitted requests'
slot hold times; before any has finished, 20 s per position is assumed. For a
timeout the position is the one the ticket held when it gave up. Both
`/v1/chat/completions`/`/v1/responses` and `/v1/messages` now send it (the
Anthropic route sent none).

### 4. The health probe does not need the slot while someone else has it

When the gate has a running or queued request and the arriving request is
exactly Desktop's probe (one user message that is `.`, `max_tokens` 1, not
streamed, no system prompt, no tools), the edge answers `200` with a
well-formed empty one-token message and runs no inference. When the gate is
idle the probe is served normally, so an idle server still proves the model
loads and generates. This is the one place the edge replies without the model,
which is why the match is exact, the counter
`cia_edge_health_probes_answered_total` exists, a `claude.health_probe.answered`
event is logged, and `CIA_EDGE_HEALTH_PROBE_SHORTCUT=false` removes it. It
cannot hide a dead model: a busy gate means a model is loaded and serving.

Not gated, verified by test with the slot held and no queue: `GET /v1/models`
(both credentials), `/livez`, `/readyz`, `/api/v1/status`, `/api/v1/inference`
and `/metrics`. `/v1/messages/count_tokens` is still not served (404);
`docs/CLAUDE_DESKTOP.md` records why a tokenizer is not invented.

### 5. The status says who holds the slot

`gate` in `/api/v1/status` and `/api/v1/inference` gains, additively:
`active_client`, `active_model` (omitted while idle), `active_for_ms`,
`oldest_wait_ms` (the front of the queue, 0 when empty), `mean_service_ms` and
`agent_wait_timeout_seconds`. `queued` is the waiting count and is unchanged.
Labels are drawn from the alphabet above and model IDs from the manifest, so
neither can carry a credential or a prompt.

### 6. `/v1/models` publishes `context_length`

Each OpenAI-catalog model carries `context_length` (the manifest's
`context_tokens`), omitted when unknown, never `0`. The Claude gateway catalog
carries the same field next to its existing `max_input_tokens`. No other field
changed or was added to `/v1/models`; `status.models` repeats the field because
it serializes the same model type.

## Consequences

- Two Eigent agents and an interactive request now run in arrival order, and
  the second agent waits up to fifteen minutes instead of being refused at
  two. A queued request still holds a connection and one of the seventeen body
  reservations for that long, so a long wait is paid for in those slots; the
  queue bound did not grow.
- A client that honors `Retry-After` is told something it can use. The OpenAI
  and Anthropic SDKs are generally written to honor it only up to about a
  minute and otherwise use their own backoff, which is harmless.
- Desktop's start-up check can pass while an agent runs, and it is no longer a
  check of the model in that moment. It still is on an idle server.
- The label heuristics rest on User-Agent strings read from client code and
  documentation, not captured traffic: the edge has never logged headers. The
  status now shows the label of the active request, so the first agent run after
  deployment verifies it. Clients that must be exact should send
  `X-CIA-Client`.
- Service time is a mean over hold times that include a one-token probe and a
  530-second agent turn, so a queue mixing both gives a middling estimate.
  Retry-After is advice, not a promise.
- The monitor and the tray ignore the new fields until they are taught them.
