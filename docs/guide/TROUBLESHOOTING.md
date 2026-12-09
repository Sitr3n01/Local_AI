# Troubleshooting

*[Português](TROUBLESHOOTING.pt-BR.md)*

Start with **Configurações → Modelos e agentes** (Settings → Models and agents) in the app: the diagnostic at the top lists the server, its tasks and keys, Node.js, the agent engines, the memory bridge and the default folder, each with what is wrong and, where there is one, the fix.

| What you see | Why | What to do |
|---|---|---|
| **Servidor de IA: Não encontrado em C:\IA\local-ai-v2** | The server is not installed there | Install it ([Install](INSTALL.md#the-server)). For another folder, set `IA_SH_SERVER_ROOT` before opening the app |
| **Servidor desligado** (server off) in the panel | The router and edge tasks are not running | Tray icon → **Iniciar o servidor**, or turn on **Iniciar o servidor junto** in **Configurações → Preferências** |
| **Não cabe agora** (does not fit right now) in an answer | The tier needs more VRAM, RAM or commit than is free now; the server refuses rather than page to shared memory and slow the whole PC | Close what holds GPU memory (browsers with hardware acceleration, games, video editors) and retry, or use **Tentar com** a smaller tier |
| **Na fila** (queued) for a long time | Another client (Claude Desktop, Codex, another chat) holds the one inference slot | Wait, or stop the other run; the queue serves in arrival order |
| **Lendo o contexto** (reading the context) for minutes | A very long conversation or file is being read; hundreds of thousands of tokens take many minutes | Wait, or press Esc and start a shorter conversation |
| **Motores do agente: Faltam…** (engines missing) | OpenCode or the Claude and Codex adapters are not installed in the pinned versions | **Instalar** in the diagnostic; it needs Node.js 22 on `PATH` and access to the npm registry |
| An agent run fails right away naming a permission mode | The engine does not offer the chosen mode, and the app never falls back to a freer one | Choose another mode for that engine |
| Windows SmartScreen blocks the installer | It is not code-signed | Check the file against `SHA256SUMS` from the release, then "More info" → "Run anyway" |
| The server starts but no model loads on the GPU | The runtime does not see the card | Check the AMD driver; run the runtime's `--list-devices` and fix `HIP_VISIBLE_DEVICES` in the manifest ([Install, step 3](INSTALL.md#3-point-the-runtime-at-your-gpu)) |

## Where to look

- **The server's state:** the app's server panel, or `http://127.0.0.1:18091/api/v1/status` (read-only, no key).
- **The browser monitor** (`http://127.0.0.1:18095`): what the server is doing every second, which process holds the GPU, recent requests ([Monitor](../../server/docs/MONITOR.md)).
- **Server logs:** `C:\IA\local-ai-v2\logs` (metadata only: no prompts or answers are logged).
- **Installation check:** `.\scripts\v2\Test-V2Installation.ps1 -Environment Canary -Online` in the repository's `server/` folder.

## Going back

- **The server:** `scripts\v2\Rollback-V2Deployment.ps1` restores the previous release ([runbook](../../server/docs/RUNBOOK.md)).
- **The app:** uninstall it in Windows Settings → Apps and install the previous version from the releases. The uninstaller turns off "open with Windows" and keeps your data.

Found a bug? Open an issue; for a security problem, follow [SECURITY.md](../../SECURITY.md) instead.
