<#
.SYNOPSIS
Previews or runs the isolated Inkling 2 Mini campaign on the RX 9070 XT.

.EXAMPLE
.\Run-InklingCampaign.ps1

.EXAMPLE
.\Run-InklingCampaign.ps1 -Profile 32k -Test Qualification

.EXAMPLE
.\Run-InklingCampaign.ps1 -Profile 256k -Test Reuse -BaseContextTokens 230000

.DESCRIPTION
The default Plan only builds the commands. Qualification uses the existing
coding/tool or retention suites. Reuse exercises successive tool turns on
one live slot. Explicit tests use synthetic fixtures and close their server
afterward. The profile is local to this campaign.
#>
[CmdletBinding()]
param(
    [ValidateSet('32k','64k','128k','192k','256k')]
    [string]$Profile = '32k',
    [ValidateSet('Plan','Qualification','Reuse')]
    [string]$Test = 'Plan',
    [ValidateRange(0,6)]
    [int]$CpuMoeLayers,
    [ValidateRange(1024,400000)]
    [int]$BaseContextTokens,
    [ValidateRange(1024,65535)]
    [int]$Port = 19398
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$v2 = Join-Path $repoRoot 'scripts\v2'
. (Join-Path $v2 'Common.ps1')

$manifestPath = Join-Path $PSScriptRoot 'models.lab.yaml'
$manifest = Read-V2Manifest -Path $manifestPath
Assert-V2ManifestSemantics -Manifest $manifest
$model = $manifest.models | Where-Object id -eq "inkling2-mini-iq3-$Profile"
$runtime = $manifest.runtimes | Where-Object id -eq $model.runtime

if (!$PSBoundParameters.ContainsKey('CpuMoeLayers')) {
    # Keep the Inkling loop blocks (6-17) on the GPU. The 64k and 256k
    # presets use the six outer blocks measured on the workstation.
    $CpuMoeLayers = @{ '32k' = 0; '64k' = 6; '128k' = 2; '192k' = 4; '256k' = 6 }[$Profile]
}
if (!$PSBoundParameters.ContainsKey('BaseContextTokens')) {
    # The runner measures actual token counts. Use conservative initial values
    # until the Inkling tokenizer establishes the right starting size.
    $BaseContextTokens = @{ '32k' = 18000; '64k' = 48000; '128k' = 103000; '192k' = 159000; '256k' = 220000 }[$Profile]
}

$outputRoot = Join-Path (Join-Path (Split-Path -Parent $repoRoot) 'tmp\inkling2-mini-tests') (
    (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + '-' + $Profile + '-' + $Test.ToLowerInvariant())
$label = "$($model.id)-cpu$CpuMoeLayers"

$qualifyArgs = @{
    ModelPath = $model.artifact.path
    Label = $label
    OutputRoot = $outputRoot
    RuntimeRoot = Split-Path -Parent $runtime.artifact.path
    ContextTokens = [int]$model.context_tokens
    CacheTypeK = $model.cache_type_k
    CacheTypeV = $model.cache_type_v
    UBatchSize = [int]$model.ubatch_size
    BatchSize = [int]$model.batch_size
    NGpuLayers = [int]$model.gpu_layers
    Threads = [int]$model.threads
    Parallel = [int]$model.parallel
    DeviceVramMib = [int]$runtime.device.vram_mib
    Port = $Port
    NPredict = [int]$model.n_predict
    Temperature = 1.0
    SystemPolicy = 'agentic'
}

if ($CpuMoeLayers -gt 0) { $qualifyArgs.NCpuMoe = $CpuMoeLayers }

if ($Profile -eq '32k') {
    $qualifyArgs.Suites = 'chat,coding,tools,literal_tools,json'
}
else {
    $qualifyArgs.Suites = 'retention'
    $qualifyArgs.RetentionTokens = @{
        '64k' = @(56000); '128k' = @(120000); '192k' = @(180000); '256k' = @(240000)
    }[$Profile]
}

$serverArgs = @(New-V2LlamaServerArguments -Model $model -Port "$Port" -IncludeJinja -IncludeWarmup -IncludeMetrics -IncludeNoWebui)
$placementArgs = if ($CpuMoeLayers -gt 0) { @('--n-cpu-moe', [string]$CpuMoeLayers) }
$reuseArgs = @{
    ModelId = $model.id
    Label = $label
    ManifestPath = $manifestPath
    OutputRoot = $outputRoot
    Port = $Port
    BaseContextTokens = $BaseContextTokens
    IncrementTokens = 2000
    Turns = 6
    MaxOutputTokens = 1024
    RequestTimeoutSeconds = 3600
    ExtraArguments = @($placementArgs | Where-Object { $_ })
}

$qualifier = Join-Path $v2 'Invoke-V2ProfileQualification.ps1'
$reuseRunner = Join-Path $repoRoot 'benchmarks\agentic-reuse-b10549-20260928\Run-AgenticReuse.ps1'
if ($Test -eq 'Plan') {
    $qualification = & $qualifier @qualifyArgs -DryRun
    [pscustomobject]@{
        model = $model.id
        qualification = $qualification
        reuse_server_command = ConvertTo-V2CommandLine -Arguments (
            @($runtime.artifact.path) + $serverArgs + $reuseArgs.ExtraArguments)
        reuse_base_context_tokens_approximate = $BaseContextTokens
        reuse_max_output_tokens = $reuseArgs.MaxOutputTokens
        runtime_environment = $runtime.environment
        artifacts_present = (Test-Path -LiteralPath $model.artifact.path -PathType Leaf) -and
            (Test-Path -LiteralPath $runtime.artifact.path -PathType Leaf)
        started = $false
    }
    return
}

Assert-V2Artifact -Artifact $runtime.artifact -Label 'Inkling runtime' -VerifyHash
Assert-V2Artifact -Artifact $model.artifact -Label 'Inkling GGUF'
if (Get-CimInstance Win32_Process -Filter "Name = 'llama-server.exe'") {
    throw 'A llama-server process already owns GPU resources; retry after it unloads.'
}
if (Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue) {
    throw "Port $Port is already in use."
}

if ($Test -eq 'Reuse') {
    & $reuseRunner @reuseArgs
    return
}

# The generic qualifier sets the executable path and HIP device itself. Supply
# the remaining pinned runtime defaults through the same process-scoped env.
$savedEnvironment = @{}
try {
    foreach ($setting in $runtime.environment.PSObject.Properties) {
        $savedEnvironment[$setting.Name] = [Environment]::GetEnvironmentVariable($setting.Name, 'Process')
        [Environment]::SetEnvironmentVariable($setting.Name, [string]$setting.Value, 'Process')
    }
    & $qualifier @qualifyArgs
}
finally {
    foreach ($name in $savedEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($name, $savedEnvironment[$name], 'Process')
    }
}
