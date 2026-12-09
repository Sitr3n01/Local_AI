# Security policy

## Supported code

Security fixes target the `main` branch and the latest releases of both parts:

- **The server** (`server/`): the Go edge, the credential helper, the MCP servers, the headless `cia-tray` helper, the monitor, the tracked manifests and the operational scripts. The v1 Python panel and MCP bridge are no longer part of this repository and are not supported.
- **The app** (`app/`): the desktop app, the `central-mcp` memory bridge, the engine launcher, the installer and its scripts.

Today that means the app 1.1.x and the server's v2 canary line (`server-v2.0.0-canary.2`).

## Reporting a vulnerability

Report it privately through GitHub's private vulnerability reporting: open the repository's **Security** tab and choose **Report a vulnerability**, or go straight to <https://github.com/Sitr3n01/Local_AI/security/advisories/new>. Only you and the maintainer see the report until an advisory is published.

Do not open a public issue with credentials, prompts, answers, memory contents, private source code, filesystem captures or exploit details. Include:

- a sanitized description and the affected version or commit;
- a reproduction with synthetic data (for the app, the `IA_SH_DEMO=1` backend and `mock-llm` help here);
- the impact and the local privileges it needs;
- request IDs, timestamps, hashes and redacted stack signatures, when you have them.

Never attach raw v1 panel/Unsloth logs or `last-bad-body.bin`; they may contain compromised bearer material.

Any credential found in a log, a process command line, a tracked file, an issue or a chat counts as compromised and must be rotated.

## Server: security invariants

- All listeners bind to loopback.
- Client inference, control administration, and router credentials are distinct.
- Client authorization is stripped before forwarding.
- Unknown models/routes fail locally and no cloud fallback exists.
- Logs contain metadata only and rotate at 10 MiB with seven backups and a 14-day maximum retention.
- No prompt, response, header, cookie, credential, GGUF, runtime binary, or generated secret-bearing config belongs in Git.
- Dependencies, release assets, runtimes, and models are fixed by immutable version/revision and SHA-256.
- Administrative MCP is not registered by default.
- Administrative mutations travel over a DACL-protected Windows named pipe that
  transmits no credential. The bearer-authenticated HTTP mutation API is
  retained for compatibility and is deprecated; a client falls back to it only
  when no pipe is listening.
- A production deployment runs only from model and runtime bytes inside the
  protected installation root, verified by size and SHA-256 before and after
  publication. Candidate artifacts are never modified, moved, or deleted by a
  deployment.
- A deployment drains the provider and waits for it to finish in-flight work
  before stopping anything. It never cancels an admitted or queued request to
  make a cutover faster, and a drain that does not complete aborts the
  deployment before any binary is replaced.
- A failed cutover restores the previous release from a record written before
  any mutation. A restore that cannot complete is reported as DEGRADED, never
  hidden, and the release manifest is withdrawn so consumers stay fail-closed.
- Inference MCP is a separate, stateless, text-only executable with a pinned
  literal-loopback endpoint/model and no filesystem, tool, or administrative
  access. It may be invoked only for an explicit user-requested delegation.

## App: security model

These are the rules the code is built and tested around:

- **Inference stays on the machine.** The app talks to the inference server on `127.0.0.1:18090` and serves its chat UI on `127.0.0.1:18120`; nothing listens on another interface. The one feature that reaches the internet is the chat's web search: when the model calls that tool, Llama Chat sends the query to Exa's MCP server (`mcp.exa.ai`). It is on by default and can be turned off in Settings → Chat.
- **One GPU slot.** Chat and agent turns share one first-come, first-served lease, so an agent can't run behind the user's back while a chat is open.
- **Permissions fail closed.** An agent session opens in the permission mode the user picked (Ask, Accept edits, Plan or Full control). If an engine doesn't offer that mode, the turn fails instead of running in a looser one, and outside the chosen mode no code path approves an action by itself. Full control is the user's explicit choice; in it, the engine could also open the memory database directly, outside the grants.
- **Memory reads need a grant, every time.** Agents reach the personal memory only through `central-mcp`, which asks the app over a named pipe on each call. The pipe has a protected DACL for the current user only and rejects remote clients. An error, a 120-second timeout or a wrong session token all count as "deny", and every read is written to the audit log.
- **Engines run isolated.** OpenCode, Claude Agent and Codex each get their own config home (`XDG_*`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`) inside the app's folder, so they never read the user's credentials or the rest of the user's config. The one import is for Claude Agent: the user's skills, the `hooks` section of `settings.json` and `CLAUDE.md` are copied in. It is on by default and can be turned off in Settings → Models and agents. Inherited Anthropic keys and the claude.ai login are blanked; the app never uses a claude.ai login. Codex runs with web search off.
- **Secrets stay in Windows Credential Manager.** The server keys are read from it when needed and are never printed, logged, passed on a command line or written to disk. Tests use fake keys.
- **The app's UI treats model output as text.** The app's own windows run under a strict CSP (`script-src 'self'; style-src 'self'`). Text goes in through `textContent`, and agent answers are built as DOM elements from parsed Markdown, so HTML in an answer shows up as text.
- **Tests never touch the GPU or the real server.** Engine and memory tests run against `mock-llm`; the live test is ignored by default and only the maintainer runs it.

## Server: credential handling

`cia-credential.exe init` creates missing `inference`, `admin`, and `router` values in Windows Credential Manager. `get` is used only by launchers/clients that need the value. Rotation uses `set NAME` over standard input followed by coordinated component restarts. Values must never be passed on a command line or printed.


## Incident response

1. Stop new ingress to the affected component.
2. Preserve sanitized metadata and hashes; do not duplicate secret-bearing evidence.
3. Rotate affected credentials before restarting service.
4. Search by fingerprint without displaying matching content.
5. Correct the root cause and add a regression test.
6. Delete contaminated artifacts only after explicit operator confirmation.
7. Re-run contract, secret, listener, and egress tests before service restoration.

## Server release distribution

`.github/workflows/release.yml` (tags `server-v*`) packages Windows binaries, schemas, an SBOM,
`SHA256SUMS`, and release metadata. It never deploys: there is no runner with
access to the workstation, no update channel, and no downloader. An operator
moves the files and approves every SHA-256 by hand, which is the boundary the
deployment transaction depends on.

Model weights, private configuration, local state, and logs are refused by an
explicit check before packaging. Code signing is not performed because no
certificate exists for this project; `SHA256SUMS` and the release metadata are
the integrity evidence, and signing remains a documented future capability.

See `server/docs/THREAT_MODEL.md` and `server/docs/RUNBOOK.md` for the complete controls and operational sequence.
