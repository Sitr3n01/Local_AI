# Operations runbook

All commands below assume PowerShell in the repository's `server/` folder. A first installation, end to end, is the [installation guide](../../docs/guide/INSTALL.md); this runbook is the reference for each step and for updates. Scripts are non-destructive by default. `-Apply`, `-Run`, starting tasks, firewall changes, ACL changes, and log deletion are explicit operator actions. Preview firewall targets with `scripts\v2\Set-V2Firewall.ps1` and ACL targets with `scripts\v2\Set-V2Acl.ps1`; apply either only from an elevated PowerShell with `-Apply`.

## 1. Preflight

```powershell
git status --short
.\scripts\v2\Test-V2Manifest.ps1 -VerifyArtifacts
.\scripts\v2\Test-V2HarnessConfig.ps1
.\scripts\v2\Test-V2Installation.ps1 -Environment Canary
```

The installation check is expected to report missing v2 files before the first deployment. It must not report model/runtime hash mismatches or non-loopback listeners.


## 2. Install pinned artifacts

The canary with Qwen 4 requires both Unsloth ROCm gfx120X releases in
separate directories. Keep b13042 for the base windows and b13171 for
selected 32k alternatives. Both must see the same GPU. The archive name
and both SHA-256 pins for each release are in `config/models.yaml`.

To reuse previously downloaded archives, point `-DownloadRoot` at the
directory holding the original ZIP files. With `-Offline` the prerequisite
script cannot download a replacement. A preview lists the requirements.
On apply it checks every required cached archive before extraction. Use
`-SkipModels` only if the model files and projectors are already present.

```powershell
.\scripts\v2\Get-V2Prerequisites.ps1 -Environment Canary -SkipModels -Offline -DownloadRoot $archiveDirectory
```

The preview writes nothing. Adding `-Apply` places missing dependencies.
It does not activate a release. Configuration generation requires each
executable and checks its hash before reading its options. Never copy
DLLs between the two builds or point a deployment at a laboratory folder.

Build from tracked source. Never build an elevated process directly into the
protected `bin` directory. `Build-V2Binaries.ps1` runs the complete Go test
suite and atomically publishes exactly eight application artifacts to the
user-writable staging directory: Edge, credential helper, supervisor, read-only
MCP, administrative MCP, inference MCP, monitor, and the Windows-GUI tray. Their independently reviewed hashes
authorize the later elevated cutover. Run `Test-V2Manifest.ps1`; it requires
the already installed `cia-manifest.exe` and applies
`config/models.schema.json` before semantic and artifact checks.

```powershell
$version = 'v2-canary-YYYYMMDD.N' # replace with one immutable reviewed release label
.\scripts\v2\Build-V2Binaries.ps1 -Environment Canary -Version $version
.\scripts\v2\Build-V2Binaries.ps1 -Environment Canary -Version $version -Apply
```

The apply result must say `tests_passed: true` and list hashes for
`cia-edge.exe`, `cia-credential.exe`, `cia-supervisor.exe`, `cia-mcp.exe`,
`cia-mcp-admin.exe`, `cia-mcp-inference.exe`, `cia-monitor.exe`, and `cia-tray.exe`. Record and independently review
all eight SHA-256 values. Do not calculate or substitute them inline in a later
`-Apply` command: each literal reviewed value is an approval boundary. The
script uses a private build directory and rolls back all staging publications
if any of the eight cannot be published and reverified.

Obtain `llama-swap_240_windows_amd64.zip` from the official v240 release and verify it before extraction:

```powershell
Get-FileHash .\llama-swap_240_windows_amd64.zip -Algorithm SHA256
```

Expected archive SHA-256:

```text
EBDC3465809923ACACF0064FCAB7DBD1B745CFAE239BE72590C8CD94B172177D
```

After extraction, the expected `llama-swap.exe` SHA-256 is:

```text
60362E63EBAF97CF0DEC791986479022AB87FE7D1350A64D55B256821A437BAA
```

Do not use `latest`, a branch archive, Winget, or an unverified replacement during qualification.

## 3. Initialize credentials

Preview, then initialize only missing `inference`, `admin`, `router`, and `claude-gateway` credentials:

```powershell
.\scripts\v2\Initialize-V2Secrets.ps1
.\scripts\v2\Initialize-V2Secrets.ps1 -Apply
```

The helper stores values in Windows Credential Manager and never prints them during initialization. To rotate one credential, provide a freshly generated value on standard input to `cia-credential.exe set NAME`, then restart affected components in this order:

1. Router token: stop edge, stop router, set token, start router, start edge.
2. Inference token: stop edge, set token, start edge, update harness credential/profile.
3. Admin token: stop edge, set token, start edge, restart admin clients only.

Never paste secret values into shell history, issue trackers, logs, Git, or documentation.

## 4. Generate the canary installation

```powershell
.\scripts\v2\New-V2Config.ps1 -Environment Canary
.\scripts\v2\New-V2Config.ps1 -Environment Canary -Apply
```

Generation verifies the selected runtime and model hashes before writing. It
creates serving configuration, `panel.canary.json`, and hidden launchers under
`C:\IA\local-ai-v2`; it does not download software, start a process, alter a
user config, create a task, or change firewall/ACL rules.

Run the preview normally and the `-Apply` command from an elevated PowerShell;
the script deliberately refuses a non-elevated write to protected
configuration and launcher directories. `Complete-V2Canary.ps1` re-runs this
generation transaction during cutover. The separate apply here is needed on a
first installation so the launchers exist before scheduled-task registration.

Inspect generated files. They must contain `${env.CIA_ROUTER_TOKEN}`, never a literal secret.

## 5. Register startup tasks

```powershell
.\scripts\v2\Install-V2ScheduledTasks.ps1 -Environment Canary
.\scripts\v2\Install-V2ScheduledTasks.ps1 -Environment Canary -Apply
```

The installer creates two hidden, limited, per-user tasks whose direct action is `cia-supervisor.exe`; it does not start them. The supervisor owns a kill-on-close Job Object, so `Stop-ScheduledTask` must remove the corresponding listener and all descendants. If a task already exists, inspect it first; replacement requires the additional `-Replace` switch.

The tasks must exist before `Complete-V2Canary.ps1` is used. On an existing
canary update, retain the reviewed tasks; completion will stop and restart them
in the safe order. Do not manually start them during a completion run, and do
not enable the final tasks while canary validation is in progress.

## 6. Complete the reviewed canary

First preview the harness transaction using the exact target user. Its
`plan_sha256` binds sources, destinations, existing destination hashes, and
replacement actions:

```powershell
$codexHome = 'C:\Users\<user>\.codex'
.\scripts\v2\Install-V2Harness.ps1 -Environment Canary -TargetCodexHome $codexHome -Replace
```

After independently recording that plan hash and the eight hashes emitted by
`Build-V2Binaries.ps1`, place only the literal reviewed values in the approval
map. Open an elevated PowerShell, define the map there, and run the first
command as a non-mutating preview. Run the second command in the same shell
only after that preview is identical to the intended cutover:

```powershell
$canaryApproval = @{
    TargetCodexHome               = 'C:\Users\<user>\.codex'
    Version                       = 'v2-canary-YYYYMMDD.N'
    ExpectedHarnessPlanSha256     = '<reviewed 64-hex harness plan SHA-256>'
    ExpectedEdgeSha256            = '<reviewed 64-hex cia-edge.exe SHA-256>'
	ExpectedCredentialSha256      = '<reviewed 64-hex cia-credential.exe SHA-256>'
    ExpectedSupervisorSha256      = '<reviewed 64-hex cia-supervisor.exe SHA-256>'
    ExpectedMcpSha256             = '<reviewed 64-hex cia-mcp.exe SHA-256>'
    ExpectedMcpAdminSha256        = '<reviewed 64-hex cia-mcp-admin.exe SHA-256>'
    ExpectedMcpInferenceSha256    = '<reviewed 64-hex cia-mcp-inference.exe SHA-256>'
    ExpectedMonitorSha256         = '<reviewed 64-hex cia-monitor.exe SHA-256>'
    ExpectedTraySha256            = '<reviewed 64-hex cia-tray.exe SHA-256>'
    Replace                       = $true
}

.\scripts\v2\Complete-V2Canary.ps1 @canaryApproval
.\scripts\v2\Complete-V2Canary.ps1 @canaryApproval -Apply
```

`Complete-V2Canary.ps1` is a thin wrapper over
`Complete-V2Deployment.ps1 -Environment Canary`; the two are interchangeable and
Final uses the same transaction. Do not replace either with a hand-written
sequence of individual binary installers.

The transaction runs in four phases:

1. **Preflight.** Every staged hash is revalidated against its independently
   reviewed value, and the environment's directories, generated configuration,
   and scheduled tasks must already exist. A preview stops here.
2. **Preparation.** Configuration generation and harness installation. Both are
   individually transactional and neither interrupts the running provider.
   Before either runs, the release transaction records the current bytes of
   every file and the definition of every task the cutover will replace, under
   `state\releases\<release-id>\backup`.
3. **Drain and cutover.** The provider is asked to stop admitting new inference
   and to finish what it already had. Requests already running or queued are
   never cancelled. Only once `active` and `queued` reach zero are the tasks
   stopped and the binaries, tasks, ACLs, and firewall policy replaced. If the
   drain does not complete within `-DrainTimeoutSeconds` (300 by default), the
   provider is resumed and the deployment aborts **before any binary is
   touched**.
4. **Restart and verification.** Router then Edge, health, ACL audit, and the
   independent installation check. The restart is attempted even if the cutover
   failed.

The very first deployment of this build faces an edge that has no drain API. It
refuses to proceed until you accept that explicitly:

```powershell
.\scripts\v2\Complete-V2Canary.ps1 @canaryApproval -Apply -AllowUndrainableProvider
```

Use that switch once. Every later deployment drains first, and the run is
recorded in the release journal.

On failure after the cutover begins, the recorded backup drives a restore to the
previous release. If the restore also fails the script reports **DEGRADED**,
names the recovery record, and leaves the release manifest absent so every
consumer stays fail-closed. The script does not load a model; first inference
remains lazy.

Completion writes `config\release.<environment>.json`. `/api/v1/status` then
reports the installed release:

```powershell
(Invoke-RestMethod http://127.0.0.1:18091/api/v1/status).deployment
```

## 7. Install the separate inference MCP integration

`cia-mcp-inference.exe` is separate from the read-only and administrative MCP
servers. It exposes only `local_ai_delegate`, pins the canary Edge and model,
has no tools, files, history, model selection, or administrative access, and
reads the inference credential from Windows Credential Manager only when a
delegation is actually requested. Its tool description instructs harnesses to
invoke it only when the user explicitly asks to use or consult the local
model.

Close the harness applications that will be changed. Run preview and apply as
your normal user, not from an elevated account: encrypted backups use
DPAPI `CurrentUser`. With no `-Clients`, the script changes only detected
clients. To require a specific subset, pass the same explicit list to both
commands, choosing only installed clients:

```powershell
$mcpClients = @('Codex', 'ClaudeDesktop', 'ClaudeCode', 'OpenCode')
.\scripts\v2\Install-V2McpInferenceIntegrations.ps1 -Clients $mcpClients

# Copy the literal plan_sha256 from the reviewed preview. Do not derive it inline.
.\scripts\v2\Install-V2McpInferenceIntegrations.ps1 `
    -Clients $mcpClients `
    -ExpectedPlanSha256 '<reviewed 64-hex MCP integration plan SHA-256>' `
    -Apply
```

The integration transaction preserves unrelated configuration, never changes
a provider or primary model, sets prompt/ask approval for the delegated tool,
and stores verified encrypted backups below
`C:\IA\local-ai-v2\state\integration-backups`. A client configuration change
between preview and apply invalidates the plan instead of being overwritten.

Fully exit and restart Claude Desktop after apply; start a new Claude Code,
Codex, or OpenCode session rather than reusing an existing one. These normal
sessions keep their selected cloud or other primary model. When the user says,
for example, "use o modelo local para revisar este trecho", the harness may ask
approval and call `local_ai_delegate`; the result returns to the primary
session. A prompt that does not explicitly request the local model must not
trigger delegation. No provider restart is required merely for a client MCP
configuration change.

Run the SDK-based live probe against the installed stdio server. It reports
only model/finish/usage metadata, output length and SHA-256; it never prints
the prompt, response or credential:

```powershell
go run .\cmd\cia-mcp-smoke `
    -server C:\IA\local-ai-v2\bin\cia-mcp-inference.exe `
    -data-url http://127.0.0.1:18090 `
    -model local-coding `
    -expected CIA_LOCAL_MCP_SMOKE_OK
```

## 8. Restart and verify canary

`Complete-V2Canary.ps1` already restarts Router then Edge and runs the online
check. After it reports success, independently verify the installed hashes,
live state, and ACL boundary:

```powershell
.\scripts\v2\Test-V2Installation.ps1 -Environment Canary -VerifyHashes
.\scripts\v2\Test-V2Installation.ps1 -Environment Canary -Online
.\scripts\v2\Set-V2Acl.ps1 -Audit
```

Then verify manually:

- Router, data, and control listeners are loopback-only.
- `GET /v1/models` does not change the `llama-server` process count.
- An authenticated first inference lazily starts exactly one server.
- An unknown model returns `404` without DNS or external traffic.
- Five concurrent waits are bounded and served in arrival order; overflow returns `429` with a `Retry-After` derived from queue position and recent service time.
- Killing `llama-server` yields a visible failed request and recoverable subsequent start.
- Killing a verified edge/router child removes its listener and the supervisor recreates it after the one-minute initial backoff without creating a duplicate.
- Fifteen idle minutes unload the model.

### Harness, MCP, and panel smoke tests

The completion transaction adds
`%CODEX_HOME%\cia-local-canary.config.toml`, copies the
OpenCode canary override and local-only catalog, and installs the two
manual launcher scripts below `C:\IA\local-ai-v2\integrations`. Since ADR 0022
the tray no longer offers them: Codex and OpenCode reach this server only
through `/local` or these scripts, run by hand. It never
edits `~/.codex/config.toml`, an OpenCode global/project config, or any cloud
credential. A differing existing canary file is preserved
unless the operator inspects it and supplies `-Replace`.

With Router and Edge canary already healthy, test in this order:

```powershell
.\integrations\opencode\Start-OpenCodeLocalCanary.ps1
.\integrations\codex\Start-CodexLocalCanary.ps1
```

Since ADR 0030 the server has no window of its own: the desktop app in `app/`
is the tray, opens at logon when its owner turns that on, and starts the
server with it. `cia-tray.exe` stays as a headless helper. Started with no
flags, as the legacy logon entry does, it starts the Router and Edge tasks and
exits; the app and the Claude Local shortcuts call its `-diagnose`,
`-claude-open` and `-claude-local` flags.

To run the server at logon without the app, register the headless entry. It
writes one current-user `Run` value and starts nothing:

```powershell
.\scripts\v2\Install-V2PanelStartup.ps1
.\scripts\v2\Install-V2PanelStartup.ps1 -Apply
```

Disabling it in Task Manager's Startup apps means nothing starts at logon,
because the Router and Edge tasks have no trigger of their own. The app's
"Open Local AI with Windows" option disables this entry, so the two never both
run. If the preview reports `blocked-existing`, inspect the existing value and
use `-Replace` only for the reviewed conflict.

1. Complete streaming and tool-call tests in OpenCode. Its launcher sets a
   process-only config and pins the canary provider's public model; the normal cloud
   default remains untouched.
2. Run one real repository edit/test cycle with the separate Codex
   `cia-local-canary` profile. The launcher pins the provider URL and wire API at
   CLI precedence so a project config cannot redirect the canary session.
3. Confirm both clients use data `18090`, control `18091`, and the public
   model (`provider.public_model` in the manifest).
4. In a normal cloud/other-model session, explicitly request the local model,
   approve `local_ai_delegate`, and confirm the structured result reports
   the public model; then confirm an ordinary prompt does not call it.
5. Confirm `cia-mcp.exe` remains the read-only operational server,
   `cia-mcp-inference.exe` is registered separately for explicit delegation,
   and `cia-mcp-admin.exe` is absent from normal harness configurations.
6. Confirm cloud configurations, sessions, primary models, and defaults remain
   unchanged.

The provider must never compensate for a harness failure by routing to another model or service.

## 9. Audit or recover the installed ACL boundary

`Complete-V2Canary.ps1` already applies the ACL policy and performs its
independent audit. After normal completion, use audit mode only:

```powershell
.\scripts\v2\Set-V2Acl.ps1 -Audit
```

For standalone recovery or a first installation that has not used completion,
preview the exact targets before any ACL mutation:

```powershell
.\scripts\v2\Set-V2Acl.ps1
```

The policy removes inherited access from every item under the exact
`C:\IA\local-ai-v2` root, assigns ownership to the built-in Administrators
group, grants the serving user (the account the serving tasks run as) read/execute
access to the installation, and grants that user `Modify` only under `state` and `logs`. `Administrators` and `SYSTEM`
retain `FullControl` for elevated recovery. Reparse points, relative paths,
filesystem roots, and any root other than `C:\IA\local-ai-v2` are rejected.

Apply only from an elevated PowerShell when the standalone preview is the
intended policy, then run the independent read-only audit:

```powershell
.\scripts\v2\Set-V2Acl.ps1 -Apply
.\scripts\v2\Set-V2Acl.ps1 -Audit
```

Apply writes a timestamped pre-change SDDL recovery record beneath
`state\acl-backups` before changing exact child items. Subsequent deployment
changes must run from a reviewed elevated maintenance session. The script never
changes ACLs outside the v2 installation.

Production model and runtime artifacts live under `artifacts` and are covered by
the same immutable class: the serving user reads and executes them and cannot
replace them. Candidate artifacts outside the installation root are deliberately
left writable — qualification campaigns rewrite them — and a final deployment
does not read them (ADR 0013).

## 10. Promotion and final cutover

Complete the checklist in `MODEL_PROMOTION.md` and applicable acceptance gates in `BENCHMARKS.md`. The owner waived the 72-hour soak for the four definitive models on 2026-10-01; record the exception, without calling it a pass. Only supported evidence permits changing the model to `qualified`/`enabled` and adding `final` to its deployments.

### 10.1 Publish the production artifacts

Final never runs from a candidate file. Publish each deployed model and each
runtime it references into the protected artifact store first. Preview, review
the manifest hash, then apply from an elevated shell:

```powershell
.\scripts\v2\Publish-V2Artifact.ps1 -Kind Runtime -Id '<runtime-id>'
.\scripts\v2\Publish-V2Artifact.ps1 -Kind Runtime -Id '<runtime-id>' -ExpectedSha256 '<reviewed 64-hex>' -Apply
.\scripts\v2\Publish-V2Artifact.ps1 -Kind Model -Id '<model-id>'
.\scripts\v2\Publish-V2Artifact.ps1 -Kind Model -Id '<model-id>' -ExpectedSha256 '<reviewed 64-hex>' -Apply
```

Publication copies; it never moves or deletes. The candidate stays exactly where
it was, byte for byte, and the script verifies that afterwards. A runtime is
published as its whole directory because `llama-server.exe` cannot load without
the backend libraries beside it, so expect the copy to take as long as the
artifact is large. Hashing a 14 GB GGUF twice is minutes, not seconds.

Replacing an already published artifact requires `-Replace` and a second
reviewed hash. Nothing reclaims the previous copy automatically.

### 10.2 Generate and register the final environment

```powershell
.\scripts\v2\New-V2Config.ps1 -Environment Final
.\scripts\v2\New-V2Config.ps1 -Environment Final -Apply
.\scripts\v2\Install-V2ScheduledTasks.ps1 -Environment Final
.\scripts\v2\Install-V2ScheduledTasks.ps1 -Environment Final -Apply
```

Final generation resolves every artifact from the protected store and proves it
holds the manifest's exact bytes. If an artifact was not published, generation
fails with the identifier that is missing. The generated deployment marker
records `artifact_source: production`.

### 10.3 Complete the final deployment

Final is a first-class deployment environment with exactly the canary
transaction — same approvals, drain, release record, rollback, and verification:

```powershell
$finalApproval = @{
    TargetCodexHome               = 'C:\Users\<user>\.codex'
    Version                       = 'v2-final-YYYYMMDD.N'
    ExpectedHarnessPlanSha256     = '<reviewed 64-hex final harness plan SHA-256>'
    ExpectedEdgeSha256            = '<reviewed 64-hex cia-edge.exe SHA-256>'
	ExpectedCredentialSha256      = '<reviewed 64-hex cia-credential.exe SHA-256>'
    ExpectedSupervisorSha256      = '<reviewed 64-hex cia-supervisor.exe SHA-256>'
    ExpectedMcpSha256             = '<reviewed 64-hex cia-mcp.exe SHA-256>'
    ExpectedMcpAdminSha256        = '<reviewed 64-hex cia-mcp-admin.exe SHA-256>'
    ExpectedMcpInferenceSha256    = '<reviewed 64-hex cia-mcp-inference.exe SHA-256>'
    ExpectedMonitorSha256         = '<reviewed 64-hex cia-monitor.exe SHA-256>'
    ExpectedTraySha256            = '<reviewed 64-hex cia-tray.exe SHA-256>'
    Replace                       = $true
}

.\scripts\v2\Complete-V2Final.ps1 @finalApproval
.\scripts\v2\Complete-V2Final.ps1 @finalApproval -Apply
```

Migrate OpenCode first, then Codex. Observe final operation for seven days before archiving v1.

### 10.4 Roll a deployment back

Use this when a deployment succeeded technically but must be undone. It drains
first, for the same reason the deployment does:

```powershell
.\scripts\v2\Rollback-V2Deployment.ps1 -Environment Final
.\scripts\v2\Rollback-V2Deployment.ps1 -Environment Final -Apply
```

Without `-ReleaseId` it undoes the release named by the installed release
manifest. It restores exactly what that deployment replaced: configuration,
launchers, application binaries, and scheduled task definitions. It does not
touch candidate models, published production artifacts, benchmark results, user
data, or any configuration the deployment did not replace.

An incomplete restore is reported as **DEGRADED** with the recovery record path.
It is never silent.

### 10.5 Read the maintenance and release state

```powershell
$status = Invoke-RestMethod http://127.0.0.1:8091/api/v1/status
$status.deployment      # environment, release, commit, previous release, status
$status.maintenance     # running | draining | maintenance, with active and queued
```

Both are public, sanitized, and free of credentials and paths.

## Health interpretation

| Observation | Meaning | Action |
|---|---|---|
| `/livez` fails | Edge process unavailable | Inspect task state and metadata-only events |
| `/livez` passes, `/readyz` fails | Router/config/model admission unavailable | Check router task, hashes, credentials, capacity |
| `429` | Queue or wait policy intentionally enforced. `Retry-After` is the gate's own estimate; `gate.active_client`, `active_for_ms` and `oldest_wait_ms` in `/api/v1/status` say who holds the slot and how long the front request has waited | Harness retries with backoff or operator reduces load. Long agent clients wait up to `CIA_EDGE_QUEUE_WAIT_AGENT` (900 s); override one client with `CIA_EDGE_QUEUE_WAIT_CLIENTS` |
| `400 context_length_exceeded` (OpenAI routes) or `prompt is too long` (`/v1/messages`) | The prompt does not fit the tier that served it (`n_ctx`, `tier` in the body), and in `auto` a larger tier was tried once first or none holds it | The client trims or compacts; a manual `X-CIA-Context` is never grown. See section 14 |
| `gate.reloading` not null in `/api/v1/status` | A model load, switch or tier growth is running inside the slot of the request at the front | Wait; the reason and tier are in the object. A reload that does not end is a stuck load: check the router task |
| `503` | Local provider cannot serve safely | Fix local dependency; do not enable fallback |
| `400 invalid_request_error` on `/v1/messages` naming GiB | Admission refused the model (memory, commit or VRAM) | Close what the message names or choose a smaller model; do not bypass admission |
| Model process absent while idle | Expected lazy state | No action |
| Model starts after `/v1/models` | Contract regression | Stop cutover and file a blocking defect |

Capacity `reason` values from `/api/v1/status` (for slowness rather than refusal, see `TUNING.md`):

| Reason | Meaning | Action |
|---|---|---|
| `commit_headroom_available` | Measured profile fits, including any declared prompt cache | No action |
| `insufficient_commit_headroom` | Measured commit plus `cache_ram_mib` plus the 4 GiB reserve exceeds free commit | Free commit (step 11.0), lower `cache_ram_mib`, or raise the pagefile |
| `insufficient_physical_memory` | Measured `peak_ram_gib` plus the 2 GiB reserve exceeds free physical RAM | Free RAM or offload less; raising the pagefile does **not** fix this and makes it slower |
| `insufficient_vram_budget` | Measured `peak_vram_gib` plus the 3 GiB reserve exceeds `device.vram_mib` | Shrink context, drop the KV type, or offload more weight |
| `resource_profile_incomplete` | Model uses host memory and at least one required measurement is missing; `missing_profile_fields` names them | Measure and record the named fields; this never resolves on its own |
| `canary_resource_measurement_pending` | Unmeasured canary candidate that uses no host memory | Acceptable for small candidates; measure before qualifying |
| `resource_measurement_required` | Unmeasured model outside the canary escape hatch | Measure and record `resources.peak_*` |

## 11. Context tiers and request shaping

ADR 0027. A model that declares `placements` is served at the smallest tier that
holds the prompt and grows when it must; every model's card (sampling,
thinking, effort) can be applied to a request. Nothing here needs an operator
unless the roster changes or a client misbehaves.

### Knobs

| Knob | Default | Effect |
|---|---|---|
| `CIA_EDGE_CONTEXT_AUTO=off` | on | Use the ceiling for inference and ignore `X-CIA-Context`. Disable new variants and cold preload preferences. The live admission check can still prevent a load. |
| `CIA_EDGE_VRAM_ADMISSION=off` | on | Disable the live GPU check and new variant selection. Keep this check on for normal use. With the check enabled the reference runtime declares a 12,990 MiB usable ceiling. See the placement rules below. |
| `CIA_EDGE_SAMPLING_POLICY=eigent:override,opencode:none` | none | Default `apply` mode per client label for requests that do not state one in `X-CIA-Sampling`. `label:none` opts a client out of the card |
| `X-CIA-Context: auto\|<tier>` | auto | Per request. A named tier means "at least this"; an unknown name is served as auto and counted |
| `X-CIA-Sampling` / `X-CIA-Mode` | fill | Per request; the contract is `CONTRATO-PERFIS.md` in IA_SH_2 |

### Choosing the first process

For a cold administrative load, check `preload_tier`. The two Qwen 4 profiles
start at 32k in automatic mode. A client that submits a larger prompt can
start at a larger stable tier or grow into one. On a cold manual request the
edge checks the named tier. A larger resident window can still serve it.
Only a manual request can start an experimental tier.

The edge tries the measured variants in order, followed by the base process.
Each new variant needs reliable host and adapter readings, less than 1 GiB of
shared GPU memory, a complete measured resource envelope, and enough free
dedicated VRAM under the runtime ceiling. Both reference builds cap the sum of
the desktop and the new process at 12,544 MiB for variants
(`device.variant_vram_limit_mib`). The 12,990 MiB base ceiling and its
0.5 GiB tolerance apply only to the original placements. The live check
credits an outgoing process only in the decision to unload. After unloading,
the edge verifies the router state and takes fresh readings. If another
application claimed the freed memory, the choice can change or the load can
be refused.

If the router cannot report which process is running for a model with
alternatives, the edge returns `upstream_unavailable`. Check router health
and confirm that the router and edge use matching manifests. A bare model
ID does not identify the resident split. No unload or replacement is
issued on an ambiguous response.

During automatic selection a larger stable tier can fit because it offloads
more weights. Check the affected tier before closing other applications.
An active process stays put while its context suffices. To assess a different
split, wait until the current work is finished and compare cold loads under
the same desktop conditions. See [ADR 0031](adr/0031-measured-placements-within-a-window.md).

### Reading what happened

- `/api/v1/status`: `models[].loaded_tier` (null when not loaded), `gate.reloading`
  (`model`, `tier`, `reason` cold, switch, grow or retry-grow, `since_ms`) and
  `context` (`auto`, `overflows`, `retries`, `unknown_tier_requests`,
  `sampling_values_dropped`).
- In `model_statuses[]`, `capacity.tier` and optional `capacity.variant` describe
  the selected process. `capacity.tier_reasons` gives a verdict for each named
  window when automatic context is enabled. `profile` is the effective profile.
  Status is a projection. Only the request's admission authorizes a launch.
- In `/api/v1/inference`, compare `ttft_ms` with `first_text_ms` on streams,
  then compare wall time and generated tokens. See [the monitor](MONITOR.md).
- Response headers on every inference route: `X-CIA-Context-Tier`, `-Window` and
  `-Event`; `X-CIA-Sampling-Applied` names the fields each source supplied.
- `/metrics`: `cia_edge_context_reloads_total{reason,tier}` and
  `cia_edge_context_reload_seconds` say how often and how long tier changes cost.
  Many `grow` reloads in a session mean the first tier is too small for the work:
  start it with `X-CIA-Context` or raise the cold margin's inputs (the
  per-model ratio is learned from the first answered request).
- `GET /v1/models` (OpenAI catalog): `context_length` is the ceiling and `cia` the
  tiers and the card's defaults; compare it with the manifest before blaming a
  client.

### Known client behaviour

- **OpenCode retries forever on `context_length_exceeded`.** The server cannot
  change that. It needs the app's guard (the app trims or compacts before
  re-sending); no server change is required, and a retry the edge made once on a
  larger tier does not help a prompt that no tier holds.
- Claude compacts on `prompt is too long`; Codex recovers on its own.

### Before trusting a tier

Check the resource `provenance` at the exact window and split. For an
`estimated` base tier, record the missing measurement before considering a
change in reserves. A `measured` resource envelope does not qualify a model
for production. See [model promotion](MODEL_PROMOTION.md).

## Safe rollback

To undo a v2 deployment, use `Rollback-V2Deployment.ps1` (section 10.4). It
drains first, restores the previous release from its recorded transaction, and
reports DEGRADED rather than hiding a restore it could not complete.

To leave v2 entirely:

- Stop/disable v2 Edge, then Router.
- Restore harnesses to their prior explicit cloud profile or temporarily use direct `llama-server` on loopback for local work.
- Preserve v2 configs, release records under `state\releases`, sanitized logs, hashes, and failure timestamps for diagnosis.
- Do not reactivate the v1 panel/proxy or its cloud fallback.

## Incident evidence and cleanup

Never print a secret during investigation. Record event time, request ID, process identity, listener, exit code, artifact hash, and redacted stack signature. Deleting contaminated v1 artifacts, adding firewall rules, or tightening ACLs requires separate confirmation with exact resolved targets.
