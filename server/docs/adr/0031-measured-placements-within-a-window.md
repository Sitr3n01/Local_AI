# ADR 0031. Measured placements within a context window

## Status

Proposed on 2026-12-18. Amends [ADR 0024](0024-context-tiers-and-per-model-profiles.md)
and [ADR 0027](0027-request-shaping-and-adaptive-context.md). The direct GPU
measurements and simulated routing tests cover different parts of the change.
Deployment and end-to-end qualification through the installed edge remain pending.
The same-day revision adds a second pinned runtime for measured variants.
The earlier routing tests predate that revision.

## Context

A 32k request can run under several CPU and GPU splits. Moving expert weights
to the GPU can speed up generation until other applications compete for local
memory. Moving weights to the CPU can let a larger window fit when a smaller
one fails the live VRAM check. Treating the largest window as the initial load
also makes a short Qwen conversation pay for a long context and then keeps
that process hot. Free memory changes between status, authorization and launch.

## Decision

Keep one public model ID and one published entry per window. The manifest can
name a stable `preload_tier` for a cold administrative load in automatic mode.
Other models still start from their ceiling. Prompt sizing, output reservation,
manual requests and the single retry after a measured overflow retain their
existing contracts.

A stable placement may contain up to nine ordered `variants`. Each variant fixes
a microbatch, an expert split and a measured envelope for dedicated GPU memory,
physical RAM and cold commit. A variant may set the CPU thread count, host
prompt cache limit and projector location. It can enable the embedded MTP
head and specify a separate draft microbatch. This separates the work of
reading a long input from the scratch space needed to propose a few tokens.
It inherits the model artifact, window, output limits, KV precision,
sampling and capabilities. It uses the model runtime unless the variant
names another pinned release. The base remains the
fallback. Each alternative has a private router key
`<id>--<tier>--<variant>` and launches with `--fit off`. The deployment marker
lists each key. Clients still ask for `32k` and receive the public ID. A suffix
in a request header cannot select a private process.

1. Keep the resident process when it serves the request. Never reload to chase
   a faster split or discard a prefix because memory became free. For
   models with alternatives, inability to read the running list or resolve
   a bare resident ID, stale private key or conflicting slots returns
   `upstream_unavailable` for that model before touching a process. This
   is separate from a missing GPU reading.
2. For a new process, assess alternatives in manifest order and then the base.
   For text-only inference an optional `prefer_for` rule puts matching
   alternatives first, preserving the relative order within both groups.
   The low estimated input must reach `min_prompt_tokens`. The effective
   output cap after request shaping must be present and at most
   `max_output_tokens`. This changes neither the cap nor the window. Preload,
   ordinary chat, requests without a cap and images use the original order.
   Use one memory sample across all windows and splits. Status may use cached
   GPU counters. A cold admission reads fresh counters. Both automatic context
   and live VRAM admission must be on to start a variant. Missing counters,
   unknown capacity, or a shared GPU reading of at least 1 GiB disqualify new
   variants. Base admission retains its existing counter policy.
3. Enforce the 3 GiB static GPU reserve and the live runtime ceiling separately.
   The optional `device.variant_vram_limit_mib` can only tighten the runtime's
   `usable_vram_mib`. The reference mix uses 12,544 MiB for alternatives
   and 12,990 MiB for base processes. Only the base can use the existing
   half-GiB live tolerance. Charge physical RAM plus 2 GiB, and cold commit
   plus 4 GiB plus the effective prompt cache limit of the selected process.
   One resident process remains the limit.
4. Automatic inference can try a larger stable tier up to the ceiling after
   the sized window and all smaller windows that still hold the prompt fail.
   A manual request never silently moves to another cold window. An already
   loaded larger tier can serve it. Only explicit requests can start an
   experimental window.
5. For a swap, projected reclaim only permits the unload. Verify that the
   router is empty, measure again and choose again before starting the next
   process. A refusal cannot spend the projected reclaim.

## Runtime identity

The same executable does not have to serve every split. An upgrade can
change memory residency, the set of accepted flags and the generated text.
Only a measured variant can name a different build. Keep the base, long
contexts and unrelated models on their existing build. Never transfer the
resource envelope between builds or retry a private key on another binary.

The two builds must use the same engine, GPU, selector, HIP device index,
backend and memory limits. Both must be release builds. The override needs
its own archive and executable pins. A retired runtime is ineligible and
Final requires a qualified or enabled runtime. A private key has no way
to bypass the separate source-build policy.

Resolve every referenced executable before generation, including private
variants. Check the options against the selected executable's SHA-256.
Missing files or options stop generation. Prerequisite planning, protected
artifact resolution, firewall rules, installation checks and release records
use the same set of runtime IDs. Only one process runs at a time.

## Observation and compatibility

`model_statuses[].capacity.tier` and `variant` describe the loaded or planned
preload process. A cold request with a matching input preference can pick
another eligible process for that same tier before anything is loaded. `profile` reports its effective settings. `context_tokens` on the
model stays the catalog value. The optional `capacity.tier_reasons` maps
each explicit window to `available` or its refusal reason on that same sample.
This distinguishes a fast preload from the maximum window that would fit.
The desktop uses these verdicts for ambiguous engine errors and retry
suggestions. It still understands older status replies.

The status inventory includes both builds even when the current desktop
prevents one of them from loading. Each model's `runtime` describes the
resident process or the process planned for preload. The per-request
`runtime_id` follows the actual variant, including cold text preferences.
The inference log attributes a retry to the final process and preserves the
original start time. For streams, `ttft_ms` includes reasoning and tool events.
`first_text_ms` measures the first content delta seen upstream. Draft and accepted
counts are optional. These fields contain no prompt, completion or tool arguments.

## Alternatives and consequences

Two GPT-OSS trials hit the shared memory stop near the original ceiling.
A 12,544 MiB target gives alternatives another 446 MiB of headroom. This
is an empirical guard on this driver and machine. A Windows memory budget
can change between measurements and the whole adapter is shared.

A single global MTP switch would affect long contexts that have different
memory costs. A separate public model per split would duplicate client choices.
Changing the VRAM ceiling for all workloads would apply a quiet desktop's
result to busy desktops. Instead, every enabled alternative requires its own
evidence and introduces an additional router configuration block.

The deadline for a given request still includes loading, input processing and
generation. An available placement cannot guarantee throughput if another
application allocates memory after admission. Changing a microbatch or MTP
depth can change the generated text. Record quality, retention and time to
visible content along with the speed and memory figures.

To revert, use the previous coherent release. For a future release, removing
the variants and preload preference restores base-only selection with
ceiling-first administrative loads. Rebuild both the router configuration and
the edge from the matching manifest. No client catalog IDs need migration.
