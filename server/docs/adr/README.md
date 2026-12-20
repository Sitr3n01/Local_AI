# Architecture decision records

Each record states a decision, the context that forced it, and what it costs.
Records are never deleted: when a decision changes, a newer record amends or
supersedes it, and the older record says so in its status.

## Status vocabulary

| Status | Meaning |
|---|---|
| **Accepted** | The decision is in force. *Amended by* names a later record that changed part of it. |
| **Proposed** | The work runs on the canary deployment, but the models or runtime it introduces are still `candidate` under the [promotion gate](../MODEL_PROMOTION.md). Each record's status says what it leaves unpromoted. |
| **Superseded** | Replaced by the record (or the roster of record) named in its status, and kept as the history of the decision. |
| **Withdrawn** | Not in force and not replaced: the work it proposed was set aside. Kept as history; its status says where the removed code lives. |

## Index

| ADR | Decision | Status |
|---|---|---|
| [0001](0001-thin-edge-and-llama-swap.md) | Thin Go edge with llama-swap lifecycle | Accepted |
| [0002](0002-fail-closed-autonomy.md) | Fail closed and leave agent autonomy to harnesses | Accepted |
| [0003](0003-manifest-and-promotion.md) | One versioned manifest and evidence-gated promotion | Accepted |
| [0004](0004-interactive-windows-startup.md) | Hidden per-user scheduled tasks | Accepted; amended by 0021 |
| [0005](0005-native-operator-panel.md) | Native, thin Windows operator panel | Superseded by 0030 |
| [0006](0006-explicit-stateless-inference-mcp.md) | Explicit stateless inference MCP | Accepted |
| [0007](0007-multimodel-discovery-and-hidden-unsloth.md) | Multimodel discovery and hidden Unsloth boundary | Accepted; the Unsloth launcher left the harness on 2026-12-09 |
| [0008](0008-external-artifact-acl-boundary.md) | ACL boundary for external runtime and GGUF paths | Superseded by 0013 |
| [0009](0009-hybrid-model-offload-and-context-cache.md) | Partial weight offload and host-RAM context cache for hybrid models | Proposed; its second addendum measures context reuse working on upstream b10549 |
| [0010](0010-buun-fork-runtime-for-agentic-context-reuse.md) | A pinned buun-llama-cpp runtime for Qwen3.8 agentic context reuse | Withdrawn (2026-12-09); the defect is not reproduced upstream, and the gate's tooling is under the tag `archive/server/fork-gate` |
| [0011](0011-workstation-memory-profiles-and-live-adapter-telemetry.md) | Workstation memory profiles and live adapter telemetry | Proposed |
| [0012](0012-three-qwen38-profile-classes-and-the-output-contract.md) | Three Qwen3.8 profile classes, and an output contract that belongs to the model | Superseded by the roster of 2026-12-04 (profiles retired) |
| [0013](0013-production-artifact-boundary.md) | Production artifact boundary | Accepted |
| [0014](0014-release-transaction-and-drain.md) | Release transaction, drain, and rollback | Accepted |
| [0015](0015-named-pipe-administrative-transport.md) | Windows named-pipe administrative transport | Accepted |
| [0016](0016-one-moe-and-the-four-function-roster.md) | Four functions, four artifacts, and one MoE | Superseded by the roster of 2026-12-04 (profiles retired) |
| [0017](0017-claude-desktop-native-3p-gateway.md) | Claude Desktop uses a direct CIA gateway | Accepted; amended by 0022 |
| [0018](0018-webview-operator-console.md) | WebView operator console alongside the native tray | Superseded by 0019 |
| [0019](0019-browser-monitor.md) | A browser monitor replaces the console direction | Accepted; extended by 0020, 0023 |
| [0020](0020-monitor-describes-the-machine.md) | The monitor describes the machine, not only the edge | Accepted; extended by 0023 |
| [0021](0021-ia-local-tray-owns-startup.md) | IA Local: one startup entry and a flyout in the monitor's design | Accepted; amended by 0022, 0028 and 0030 |
| [0022](0022-claude-local-beside-the-signed-in-instance.md) | Claude Local runs beside the signed-in instance; harnesses reach the server only on request | Accepted |
| [0023](0023-monitor-explains-and-follows.md) | The monitor explains what it shows and follows what happens | Accepted |
| [0024](0024-context-tiers-and-per-model-profiles.md) | Context tiers (placements) and per-model sampling and reasoning profiles | Proposed; manifest and generator slice, amended by 0027 |
| [0026](0026-ticketed-fifo-gate-and-per-client-waits.md) | A ticketed FIFO gate with per-client waits and an honest Retry-After | Proposed, pending deployment; refines 0001 |
| [0027](0027-request-shaping-and-adaptive-context.md) | Request shaping and adaptive context selection in the edge | Proposed, pending GPU measurement; amends 0024, refines 0026 |
| [0028](0028-ia-sh-2-owns-the-logon-entry.md) | The IA_SH_2 app owns the logon entry in place of `cia-tray` | Accepted; amends 0021 |
| [0029](0029-vision-projector-and-capability.md) | Vision is a projector in the profile and a capability the edge enforces | Proposed, pending GPU qualification |
| [0030](0030-the-desktop-app-is-the-only-tray.md) | The desktop app is the only tray; `cia-tray` keeps only its headless part | Accepted; amends 0021 and 0028 |
| [0031](0031-measured-placements-within-a-window.md) | Measured placements within a context window | Proposed, amends 0024 and 0027 |

Number 0025 was never used.

## Writing a new record

Number it after the last one, keep the `## Status` section first, and name any
record it amends or supersedes in both places. A change to a trust boundary,
public API, autonomy rule, deployment mechanism, or compatibility promise needs a
record — see [Contributing](../../../CONTRIBUTING.md).
