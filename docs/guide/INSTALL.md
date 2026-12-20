# Install Local AI

*[Português](INSTALL.pt-BR.md)*

Local AI has two parts that install separately: the **server** (a Go control plane in front of `llama.cpp`, with the models) and the **desktop app** (chat, agents and memory). The app needs the server; the server works without the app.

This guide reproduces the reference setup. The server's scripts are written for it, and its manifest pins every file by path, size and SHA-256, so a machine either matches it or is adjusted on purpose (step 3).

## What you need

| | Reference machine | Why |
|---|---|---|
| Windows | 11, 64-bit | Named pipes, Job Objects, Credential Manager, scheduled tasks |
| GPU | AMD Radeon RX 9070 XT, 16 GB (RDNA4, gfx1201), current Adrenalin driver | The runtime is a ROCm build for gfx120X; the memory envelopes were measured on this card |
| RAM | 32 GB | Large tiers keep expert layers and the prompt cache in system memory |
| Disk | about 80 GB free on `C:` | All the roster's model files; about 8 GB for the default model alone |
| Go | 1.26.12 on `PATH` | Builds the server binaries (`server/go.mod`) |
| Node.js | 22 or newer on `PATH` | Only for the app's agent mode (OpenCode, Claude, Codex) |
| PowerShell | Windows PowerShell 5.1 (built in) | Every script runs in it; some steps need an elevated window |

Other GPUs are not supported: another card needs another runtime build and its own measurements.

The server lives in fixed folders: models in `C:\IA\models`, runtimes in `C:\IA\runtimes`, the installation in `C:\IA\local-ai-v2`. The repository itself can be anywhere.

## The server

Every script previews by default and changes nothing until it is run again with `-Apply`. Run them from the repository's `server/` folder.

### 1. Get the code

```powershell
git clone https://github.com/Sitr3n01/Local_AI.git
cd Local_AI\server
```

### 2. Download what the manifest pins

[`Get-V2Prerequisites.ps1`](../../server/scripts/v2/Get-V2Prerequisites.ps1) checks llama-swap, all referenced runtimes and every model file in the roster. It verifies sizes and SHA-256 hashes on apply and skips files that already match.

```powershell
.\scripts\v2\Get-V2Prerequisites.ps1          # what is missing, the URLs and the disk space
.\scripts\v2\Get-V2Prerequisites.ps1 -Apply   # download and verify (about 80 GB)
```

The deployment serves every model of the canary roster, so all of them must be present. To install fewer, remove a model from `deployments` in the manifest first; it is then neither downloaded nor served.

The Qwen 4 canary uses b13042 and b13171 in separate directories. The second ZIP is about 507 MiB. To reuse cached ZIPs with downloads disabled, see the [offline instructions](../../server/docs/RUNBOOK.md#2-install-pinned-artifacts).

### 3. Point both runtimes at your GPU

The manifest (`config/models.yaml`) sets `HIP_VISIBLE_DEVICES=1` for both builds because the reference machine has an integrated GPU at index 0. Check that both list the same adapter.

```powershell
& 'C:\IA\runtimes\llama.cpp\b13042-mix-4eb7550-rocm-gfx120X\llama-server.exe' --list-devices
& 'C:\IA\runtimes\llama.cpp\b13171-mix-b01aa90-rocm-gfx120X\llama-server.exe' --list-devices
```

If your card uses another index, set `runtimes[].environment.HIP_VISIBLE_DEVICES` to that index for both builds.

### 4. Build the binaries

```powershell
$version = 'v2-local-1'
.\scripts\v2\Build-V2Binaries.ps1 -Version $version
.\scripts\v2\Build-V2Binaries.ps1 -Version $version -Apply
```

The apply runs the Go test suite and stages eight binaries in `C:\IA\local-ai-v2\state\staging`. Keep the eight SHA-256 values it prints: step 7 asks for them.

### 5. Create the keys

```powershell
.\scripts\v2\Initialize-V2Secrets.ps1
.\scripts\v2\Initialize-V2Secrets.ps1 -Apply
```

The keys go to Windows Credential Manager (targets `CIA Local AI/...`) and are never printed.

### 6. Generate the configuration and the tasks (elevated)

In a PowerShell opened as administrator, in the same folder:

```powershell
.\scripts\v2\New-V2Config.ps1 -Environment Canary -Apply
.\scripts\v2\Install-V2ScheduledTasks.ps1 -Environment Canary -Apply
```

### 7. Install

Preview the harness plan as your normal user and keep its `plan_sha256`:

```powershell
.\scripts\v2\Install-V2Harness.ps1 -Environment Canary -TargetCodexHome "$env:USERPROFILE\.codex" -Replace
```

Then, elevated, fill the approval map with the reviewed values from steps 4 and 7 and run the transaction: first as a preview, then for real. A first installation has no running edge to drain, which `-AllowUndrainableProvider` acknowledges once:

```powershell
$approval = @{
    TargetCodexHome            = "$env:USERPROFILE\.codex"
    Version                    = 'v2-local-1'
    ExpectedHarnessPlanSha256  = '<plan_sha256>'
    ExpectedEdgeSha256         = '<cia-edge.exe>'
    ExpectedCredentialSha256   = '<cia-credential.exe>'
    ExpectedSupervisorSha256   = '<cia-supervisor.exe>'
    ExpectedMcpSha256          = '<cia-mcp.exe>'
    ExpectedMcpAdminSha256     = '<cia-mcp-admin.exe>'
    ExpectedMcpInferenceSha256 = '<cia-mcp-inference.exe>'
    ExpectedMonitorSha256      = '<cia-monitor.exe>'
    ExpectedTraySha256         = '<cia-tray.exe>'
    Replace                    = $true
}
.\scripts\v2\Complete-V2Canary.ps1 @approval
.\scripts\v2\Complete-V2Canary.ps1 @approval -Apply -AllowUndrainableProvider
```

The transaction installs the binaries, the tasks, the ACLs and the outbound firewall policy, starts the router and the edge, and checks the installation. It does not load a model: the first request does.

### 8. Check it

```powershell
(Invoke-RestMethod http://127.0.0.1:18091/api/v1/status).deployment
.\scripts\v2\Test-V2Installation.ps1 -Environment Canary -Online
```

The [runbook](../../server/docs/RUNBOOK.md) explains each step in depth, the updates and the rollback.

## The app

1. Download `Local.AI_<version>_x64-setup.exe` and `SHA256SUMS` from the [releases](https://github.com/Sitr3n01/Local_AI/releases), and check the hash:

   ```powershell
   Get-FileHash '.\Local.AI_*_x64-setup.exe' -Algorithm SHA256
   ```

   The installer is not code-signed, so Windows SmartScreen may warn on first run ("More info" → "Run anyway"). Its build provenance is attested on GitHub.
2. Install. It is per user (no administrator) and goes to `%LOCALAPPDATA%\Local AI`.
3. Open **Local AI**. The interface is in Portuguese. With **Iniciar o servidor junto** (start the server with the app) on, the default, it starts the server's tasks; chat works as soon as the server answers.
4. For agent mode, open **Configurações → Modelos e agentes** (Settings → Models and agents) and select **Instalar** (install) on **Motores do agente** (agent engines). The app installs the pinned OpenCode and the Claude and Codex adapters (about 1.3 GB from npm; Node.js 22 must be on `PATH`).
5. Optional: **Configurações → Geral → Abrir o Local AI com o Windows** (open with Windows) puts the app in the tray at logon, in place of the server's own startup entry.

Your conversations, memory and settings live in `%APPDATA%\app.local-ai.desktop`; uninstalling the app keeps them.

Next: [Use Local AI](USE.md) · [Troubleshooting](TROUBLESHOOTING.md)
