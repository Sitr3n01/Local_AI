# Security policy

## Supported code

Security fixes target the `main` branch and the latest release: the desktop app, the `central-mcp` memory bridge, the engine launcher, the installer and the scripts in this repository. The inference server is a separate project; report its issues to [Local AI Provider](https://github.com/Sitr3n01/local-ai-provider/security).

## Reporting a vulnerability

Report it privately through GitHub's private vulnerability reporting: open the repository's **Security** tab and choose **Report a vulnerability**, or go straight to <https://github.com/Sitr3n01/IA_SH_2/security/advisories/new>. Only you and the maintainer see the report until an advisory is published.

Do not open a public issue with credentials, prompts, answers, memory contents, private source code or exploit details. Include:

- a sanitized description and the affected version or commit;
- a reproduction with synthetic data (the `IA_SH_DEMO=1` backend and `mock-llm` help here);
- the impact and the local privileges it needs.

## Security model

These are the rules the code is built and tested around:

- **Inference stays on the machine.** The app talks to the inference server on `127.0.0.1:18090` and serves its chat UI on `127.0.0.1:18120`; nothing listens on another interface. The one feature that reaches the internet is the chat's web search: when the model calls that tool, Llama Chat sends the query to Exa's MCP server (`mcp.exa.ai`). It is on by default and can be turned off in Settings → Chat.
- **One GPU slot.** Chat and agent turns share one first-come, first-served lease, so an agent can't run behind the user's back while a chat is open.
- **Permissions fail closed.** An agent session opens in the permission mode the user picked (Ask, Accept edits, Plan or Full control). If an engine doesn't offer that mode, the turn fails instead of running in a looser one, and outside the chosen mode no code path approves an action by itself. Full control is the user's explicit choice; in it, the engine could also open the memory database directly, outside the grants.
- **Memory reads need a grant, every time.** Agents reach the personal memory only through `central-mcp`, which asks the app over a named pipe on each call. The pipe has a protected DACL for the current user only and rejects remote clients. An error, a 120-second timeout or a wrong session token all count as "deny", and every read is written to the audit log.
- **Engines run isolated.** OpenCode, Claude Agent and Codex each get their own config home (`XDG_*`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`) inside the app's folder, so they never read the user's credentials or the rest of the user's config. The one import is for Claude Agent: the user's skills, the `hooks` section of `settings.json` and `CLAUDE.md` are copied in. It is on by default and can be turned off in Settings → Models and agents. Inherited Anthropic keys and the claude.ai login are blanked; the app never uses a claude.ai login. Codex runs with web search off.
- **Secrets stay in Windows Credential Manager.** The server keys are read from it when needed and are never printed, logged, passed on a command line or written to disk. Tests use fake keys.
- **The app's UI treats model output as text.** The app's own windows run under a strict CSP (`script-src 'self'; style-src 'self'`). Text goes in through `textContent`, and agent answers are built as DOM elements from parsed Markdown, so HTML in an answer shows up as text.
- **Tests never touch the GPU or the real server.** Engine and memory tests run against `mock-llm`; the live test is ignored by default and only the maintainer runs it.

Any credential found in a log, a process command line, a tracked file, an issue or a chat counts as compromised and must be rotated.
