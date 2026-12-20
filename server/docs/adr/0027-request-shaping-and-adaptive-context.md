# ADR 0027: Request shaping and adaptive context selection in the edge

## Status

[ADR 0031](0031-measured-placements-within-a-window.md) proposes measured alternatives
within one window and a separate preference for cold administrative loads.

Proposed, 2026-11-29. Pending the owner's review, the GPU night and deployment.
It is the second and third slice of [ADR 0024](0024-context-tiers-and-per-model-profiles.md)
(the edge now acts on the tiers and the profiles the manifest declares) and
amends it. It refines [ADR 0026](0026-ticketed-fifo-gate-and-per-client-waits.md):
a reload happens inside the slot a request already holds, so the gate's order is
untouched. The wire contract it implements is `docs/CONTRATO-PERFIS.md` in
IA_SH_2, which is the common source of truth for the headers, the `cia` block,
the precedence table and the overflow formats; this record explains how the edge
carries it out and what it costs.

Nothing here promotes a model. The tier figures that were not measured are still
`estimated`, and the facts about llama.cpp it relies on were read in the 10225
source tree on this machine, not yet observed on b10549 (see "Verified, and not").

## Context

ADR 0024 made the manifest able to say that a model has several context windows,
each its own router process (`<id>--<tier>`), and how its thinking and effort
reach its chat template. The edge ignored all of it: it still sent the public ID,
loaded one process per model, and forwarded whatever sampling the client sent.

Three things force the next step:

1. **Every model loads at its largest window**, which is the memory pressure on a
   16 GiB card that also drives the desktop. A prompt of a few thousand tokens
   does not need 256k of KV cache.
2. **A prompt that does not fit is refused by the runtime before prefill**, with a
   400 that carries `n_prompt_tokens` and `n_ctx`; with streaming, the headers
   are written only when the first result is ready, so the 400 arrives before any
   SSE byte. That makes an automatic retry on a larger tier invisible to the
   client. The three engines the app launches react differently to the error they
   see: Claude compacts on "prompt is too long", Codex recovers, and OpenCode
   retries forever on `context_length_exceeded` unless the app guards it.
3. **Nothing sets sampling.** Temperature, top_p, top_k and the penalties differ
   per family and per mode, `reasoning_effort` only acts on llama.cpp when it is
   `none`, and Qwen 3.8, gpt-oss, Gemma 4 and Qwen 3.6 each read thinking and
   effort through a different key, or through none.

## Decision

### 1. A model is a list of tiers, and the router key is the only thing that changes

A model without `placements` has one implicit tier keyed by its own ID, so every
path below degenerates to what it was: the body is forwarded byte for byte, no
health call is made, the router sees the same names. A model with placements has
tiers sorted by window; the **ceiling** is the largest non-experimental tier that
passes static admission (a complete resource profile that fits the declared device
budget). The ceiling is what the model-level fields describe, what
`context_length` publishes, and what `CIA_EDGE_CONTEXT_AUTO=off` always loads.

Admission, reclaim and unload work **per router key**. `/running` is read once
into the public model and the tier it is loaded at. Capacity is judged on a view
of the model at one tier (its own commit, VRAM, RAM, host cache and offload flag),
and what an outgoing process releases is credited at the tier it is loaded at,
including the target's own smaller tier when it grows. As before, capacity is
decided **before** anything is unloaded, with the projected reclaim; only fresh
host measurements after the unload can admit the incoming tier.

### 2. Selection (`internal/edge/context.go`)

`X-CIA-Context` is `auto` or a tier name; a name that is not one of the model's
tiers is served as `auto` and counted in the status (`context.unknown_tier_requests`).

The edge has no tokenizer and does not invent one. The prompt estimate is the
body's bytes over a per-model moving average of bytes per token learned from the
runtime's own `usage.prompt_tokens` (seed 3.0, clamped 2 to 5, weight 0.3), taken
as a band: low 0.7 and high 1.3 of the central figure. The completion reserve is
the smaller of the request's `max_tokens` and the tier's `max_output_tokens`.

- **Auto.** A loaded tier is kept while it holds `low + reserve`; it never shrinks.
  Otherwise the target is the smallest non-experimental tier at or above
  `(high + reserve)`, times 1.25 when a load is paid for anyway (nothing loaded, or
  another model), at or above the loaded tier, up to the ceiling. If even the
  ceiling cannot hold `low + reserve`, the request is answered with the overflow
  error and nothing is loaded. When the ceiling is the largest tier the model has,
  that answer is given before the request waits for the slot.
- **Manual.** "At least this tier": a larger tier of the same model that is
  already loaded is used as it is, so two clients do not reload the model against
  each other; a smaller one loads the named tier. An experimental tier is reachable
  only this way, and an automatic request keeps one that is loaded.
- **Admission fallback.** If the selected tier is refused in auto, the next
  smaller tiers that still hold `high + reserve` are tried, largest first; the
  refusal returned is the first one.
- **Kill switch.** `CIA_EDGE_CONTEXT_AUTO=off` always loads the ceiling, ignores
  `X-CIA-Context`, and never retries: the behaviour before this record.

A reload (cold, switch, grow) runs inside the admitted slot, so the FIFO order
and the per-client waits are unchanged. For a model with tiers the edge performs
it itself, by asking llama-swap for the tier's health endpoint (which starts the
process), so `gate.reloading` ends when the model is ready and not when the first
token arrives; a model without tiers loads on its first forwarded byte and is
marked only while it streams.

### 3. The overflow, and the one retry

A 400 from the runtime that is a context overflow is detected before a byte is
written to the client. In **auto**, once, the edge picks the smallest tier above
the current one that holds `n_prompt_tokens + reserve` (no larger than the
ceiling), unloads, admits it, reloads inside the same slot and retries; the
response reports `X-CIA-Context-Event: retry-grow`. If nothing larger can hold the
prompt, if admission refuses it, in **manual**, with the kill switch, or after the
one retry, the overflow is answered in the route's own format:

- OpenAI routes: `400`, `code: context_length_exceeded`, `n_prompt_tokens`, `n_ctx`
  and `tier` in the error object.
- `/v1/messages`: `400 invalid_request_error` with `prompt is too long: N tokens >
  M maximum`, replacing the generic `api_error` the route used for every upstream
  rejection, so Claude compacts instead of retrying.

Any other upstream rejection, including a 400 that is not an overflow, is passed
through byte for byte (the bytes read to classify it are put back in front of the
rest). The message of the OpenAI error is the contract's Portuguese sentence; only
`code`, `n_prompt_tokens`, `n_ctx` and `tier` are for machines.

### 4. Shaping (`internal/edge/sampling.go`)

Before capability validation, on all three routes (chat completions, Responses,
Anthropic Messages after conversion), the edge reads `X-CIA-Sampling` and
`X-CIA-Mode` and shapes the body. `apply` is `fill` (the default: header, then
body, then the model's card), `override` (header, then card, then body) or `none`
(header, then body). The mode is the sampling header's, else `X-CIA-Mode`, else
agent when tools are present or the route is Responses, else chat. A per-client
default for `apply` is `CIA_EDGE_SAMPLING_POLICY=label:apply,...` (for example
`eigent:override`); an explicit `apply` wins.

- **Sampling.** The six fields are resolved independently. A header value outside
  the contract's range is dropped and counted, never answered with an error.
  Thinking off switches the card to its `set_when_thinking_off`. `max_tokens` is the
  smallest of the header, the body and the card, never above the model's output
  ceiling; this cap applies to every request, including `apply=none`, because it
  is the contract's, and it is the one place a client that sent a larger value is
  changed without having asked.
- **Thinking and effort** reach the model through its `reasoning_control`:
  `chat_template_kwargs` keys (`enable_thinking` always a boolean, `reasoning_effort`
  with the template's accepted value), or `reasoning_budget_tokens` levels. The edge
  merges into the client's `chat_template_kwargs` and never drops a key; a client
  that wrote the template's own key under `fill` keeps it. An effort the model does
  not express maps to the nearest level below it, else the lowest above: an effort
  is never made more expensive than it was asked to be, and the edge never refuses
  a level (the app enforces its free and experimental lists).
- **Capabilities.** On a model whose `capabilities.reasoning` is false, thinking
  can only be turned off, the card never injects thinking or effort and uses the
  non-thinking set, and a body effort other than `none` is still refused by the
  existing capability check, unless the header said `thinking=off`, which rewrites
  the body's effort to the OpenAI spelling of "none" first.
- **Anthropic.** `thinking.type` and `output_config.effort`, which the route used
  to drop, are read from the original request. A body with neither expresses no
  intent, and then neither the header nor the card turns reasoning on: Claude's
  small calls (titles) do not start reasoning at the highest effort. An explicit
  off is honoured.
- **What is reported.** `X-CIA-Sampling-Applied: mode=<m>, set=<set>,
  header=<names>, body=<names>, preset=<names>`, names joined with `+`, `-` when
  empty, never values. The header's value is parsed and dropped: it is not logged,
  stored in the event ring, or forwarded.

### 5. What the edge reports

Responses carry `X-CIA-Context-Tier`, `-Window` and `-Event` (`none`, `cold`,
`switch`, `grow`, `retry-grow`). `GET /api/v1/status` adds `models[].loaded_tier`,
`gate.reloading` (`{model, tier, reason, since_ms}` or null) and a `context`
object of counters. `/metrics` adds `cia_edge_context_reloads_total{reason,tier}`,
`cia_edge_context_reload_seconds`, `cia_edge_context_overflows_total`,
`cia_edge_context_retries_total`, `cia_edge_context_unknown_requests_total` and
`cia_edge_sampling_dropped_total`.

`GET /v1/models` on the OpenAI catalog gives `context_length` the ceiling and adds
the `cia` block, derived from the manifest alone (no router call, no live memory:
`admissible` is static admission, and an experimental tier is admissible only once
measured). The Claude gateway catalog changes only its `context_length`; its
`max_input_tokens` is still the model-level window.

## Verified, and not

Read in the llama.cpp 10225 tree on this machine, not observed running:

- a prompt that does not fit fails before prefill with a 400 whose body has
  `n_prompt_tokens` and `n_ctx` (`type: exceed_context_size_error`), before any SSE
  byte;
- `chat_template_kwargs` reaches the template, and `enable_thinking` must be a
  JSON boolean (a string is an error);
- `reasoning_budget_tokens` and `thinking_budget_tokens` are read per request;
  `reasoning_effort` acts only when it is `none`;
- the Qwen 3.8 and gpt-oss templates read `reasoning_effort` from
  `chat_template_kwargs`, Gemma 4 and Qwen 3.6 read `enable_thinking` only.

Not verified: b10549 (the runtime the Qwen profiles use) behaves the same; the
Responses route passes `chat_template_kwargs`, `top_k` and the budget through
llama.cpp's conversion; the load time and prompt-cache loss of every tier change;
`/upstream/<key>/health` starting a process in llama-swap v240 for a key that is
not running (the control plane already relies on it for `load`). The GPU night
checks all of these.

## Consequences

- **A tier change is a reload and loses the prompt cache.** Growing from 32k to
  64k pays a load and a full prefill. The cold margin of 1.25 and the sticky rule
  exist to make that rare; the cost shows in `cia_edge_context_reload_seconds`.
- **The estimate can be wrong, in both directions.** Too high sizes a tier larger
  than needed; too low is caught by the runtime's own refusal and the one retry.
  The only decision made on the estimate alone is refusing a prompt whose low
  bound cannot fit the ceiling, and its figure reaches the client as
  `n_prompt_tokens`; an agent that trims by it may trim a little too much until the
  ratio has been learned from one answered request. The ratio is per model and is
  lost when the edge restarts.
- **Clamping `max_tokens` changes what third parties get.** A client that asked
  for more than the model's output ceiling is lowered to it, and a card with a
  `max_tokens` default gives one to a client that sent none. Both are in the
  contract; both change what Eigent receives.
- **`fill` changes defaults for clients that send nothing**: min_p 0 instead of
  0.05, presence 1.5 for Qwen 3.6 chat, and a real effort for Eigent. The
  per-client policy is how to opt a client out (`label:none`).
- **OpenCode needs the app's guard.** It retries forever on
  `context_length_exceeded`; the server cannot change that, and a retry that grew
  a tier once is not going to help a prompt that no tier holds.
- **The `reloading` mark is shorter than a buffered generation.** For a model
  without tiers it is shown only for streamed requests; a buffered answer reaches
  the edge only when it is complete.
- **Monitor and tray** ignore the new status fields and the tier keys until they
  are taught them.

## Not decided here

The per-mode ceiling for convivência and dedicated modes (S4), the optional
`CIA_EDGE_EFFORT_GUARD`, a tokenizer or a `/tokenize` call for an exact count,
slot save and restore across a tier change, and an integration test against the
real llama-swap (`CIA_LLAMA_SWAP_IT`), which needs a process this slice was not
allowed to start.
