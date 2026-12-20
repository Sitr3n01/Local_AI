[CmdletBinding()]
param(
    [string]$ManifestPath,
    [string]$SchemaPath,
    [string]$SchemaValidatorPath = 'C:\IA\local-ai-v2\bin\cia-manifest.exe',
    [switch]$VerifyArtifacts,
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if ([string]::IsNullOrWhiteSpace($ManifestPath)) {
    $ManifestPath = Join-Path $repoRoot 'config\models.yaml'
}
if ([string]::IsNullOrWhiteSpace($SchemaPath)) {
    $SchemaPath = Join-Path $repoRoot 'config\models.schema.json'
}
. (Join-Path $PSScriptRoot 'Common.ps1')

Assert-V2ManifestSchema -ManifestPath $ManifestPath -SchemaPath $SchemaPath -ValidatorPath $SchemaValidatorPath
$manifest = Read-V2Manifest -Path $ManifestPath
# Assert-V2ManifestSemantics warns about inert presets (reasoning presets on a
# model whose capabilities.reasoning is false) and about tiers whose KV types
# differ. Both are expected on this manifest and repeat for every copy below, so
# the stream is silenced here; the warning tests read it through -WarningVariable,
# which still captures a silenced warning.
$WarningPreference = 'SilentlyContinue'
Assert-V2ManifestSemantics -Manifest $manifest

# The semantic tests below mutate models[0] of a copy of the real manifest and
# assume it starts without the optional tuning fields they add or reason about.
# The real first entry may legitimately declare its runtime's defaults, so a
# manifest copy removes those fields from models[0] rather than letting every
# test inherit them. A single-model copy is returned unchanged.
$script:SemanticTuningFields = @(
    'context_shift', 'kv_unified', 'threads', 'threads_batch', 'cache_ram_mib', 'ctx_checkpoints',
    'checkpoint_min_step', 'cache_idle_slots', 'spec_decoding', 'moe_offload', 'tensor_overrides',
    'n_predict', 'reasoning_budget', 'reasoning_budget_message', 'chat_template_file',
    'compact_threshold_tokens',
    # Context tiers and the sampling profile describe the first real model. A test
    # that mutates models[0] would otherwise fight them (the tiers must agree with
    # the model-level context and resources); the tier tests below build their own.
    'placements', 'preload_tier', 'sampling_profile', 'reasoning_control', 'effort_policy', 'weight_class'
)

function Copy-V2ManifestForSemanticTest {
    param([Parameter(Mandatory = $true)][object]$Value)
    $copy = ($Value | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
    if ($null -ne $copy.PSObject.Properties['models'] -and @($copy.models).Count -gt 0) {
        $first = @($copy.models)[0]
        foreach ($field in $script:SemanticTuningFields) {
            [void]$first.PSObject.Properties.Remove($field)
        }
    }
    return $copy
}

function Assert-V2SemanticRejection {
    param(
        [Parameter(Mandatory = $true)][object]$Candidate,
        [Parameter(Mandatory = $true)][string]$ExpectedMessage
    )

    try {
        Assert-V2ManifestSemantics -Manifest $Candidate
    }
    catch {
        if ($_.Exception.Message -notmatch $ExpectedMessage) {
            throw "Semantic policy rejected a test manifest for the wrong reason. Expected '$ExpectedMessage'; found '$($_.Exception.Message)'."
        }
        return
    }
    throw "Semantic policy accepted a manifest expected to fail with '$ExpectedMessage'."
}

function Set-V2FirstModelRuntimeState {
    param(
        [Parameter(Mandatory = $true)][object]$Candidate,
        [Parameter(Mandatory = $true)][string]$State
    )

    $runtimeId = [string]$Candidate.models[0].runtime
    $matches = @($Candidate.runtimes | Where-Object { $_.id -eq $runtimeId })
    if ($matches.Count -ne 1) {
        throw "Semantic fixture expected one runtime '$runtimeId'; found $($matches.Count)."
    }
    $matches[0].state = $State
}

# Keep the promotion invariants executable instead of relying only on the
# current manifest snapshot to happen to exercise them.
$retiredModel = Copy-V2ManifestForSemanticTest -Value $manifest
$retiredModel.models[0].state = 'retired'
Assert-V2SemanticRejection -Candidate $retiredModel -ExpectedMessage 'Retired model'

$retiredRuntime = Copy-V2ManifestForSemanticTest -Value $manifest
Set-V2FirstModelRuntimeState -Candidate $retiredRuntime -State 'retired'
Assert-V2SemanticRejection -Candidate $retiredRuntime -ExpectedMessage 'retired runtime'

$invalidArtifactHash = Copy-V2ManifestForSemanticTest -Value $manifest
$invalidArtifactHash.models[0].artifact.sha256 = 'invalid'
Assert-V2SemanticRejection -Candidate $invalidArtifactHash -ExpectedMessage 'invalid SHA-256'

$candidateFinalModel = Copy-V2ManifestForSemanticTest -Value $manifest
$candidateFinalModel.models[0].deployments = @('final')
# The fixture states the model state it tests instead of inheriting it from
# whichever profile happens to be first: the public model became 'enabled' when
# the Eigent roster was added, and this assertion silently stopped exercising
# the candidate-to-final refusal it is named for.
$candidateFinalModel.models[0].state = 'candidate'
Set-V2FirstModelRuntimeState -Candidate $candidateFinalModel -State 'qualified'
Assert-V2SemanticRejection -Candidate $candidateFinalModel -ExpectedMessage "while state is 'candidate'"

$candidateFinalRuntime = Copy-V2ManifestForSemanticTest -Value $manifest
$candidateFinalRuntime.models[0].deployments = @('final')
$candidateFinalRuntime.models[0].state = 'qualified'
Set-V2FirstModelRuntimeState -Candidate $candidateFinalRuntime -State 'candidate'
Assert-V2SemanticRejection -Candidate $candidateFinalRuntime -ExpectedMessage 'cannot enter final deployment with runtime'

$incompleteFinalResources = Copy-V2ManifestForSemanticTest -Value $manifest
$incompleteFinalResources.models[0].deployments = @('final')
$incompleteFinalResources.models[0].state = 'qualified'
Set-V2FirstModelRuntimeState -Candidate $incompleteFinalResources -State 'qualified'
$incompleteFinalResources.models[0].resources.peak_vram_gib = 9.5
$incompleteFinalResources.models[0].resources.peak_commit_gib = $null
Assert-V2SemanticRejection -Candidate $incompleteFinalResources -ExpectedMessage 'resources\.peak_commit_gib'

# Hybrid-model tuning rules. These are relationships between fields, which the
# JSON Schema cannot express; the per-field ranges (including the 65..256 ubatch
# dead band) stay declarative in models.schema.json.
$specWithContextShift = Copy-V2ManifestForSemanticTest -Value $manifest
$specWithContextShift.models[0] | Add-Member -NotePropertyName 'spec_decoding' -NotePropertyValue ([pscustomobject]@{ type = 'draft-mtp'; draft_n_max = 5 })
Assert-V2SemanticRejection -Candidate $specWithContextShift -ExpectedMessage 'must set context_shift=false'

$moeWithBothModes = Copy-V2ManifestForSemanticTest -Value $manifest
$moeWithBothModes.models[0] | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_all = $true; cpu_layers = 4 })
Assert-V2SemanticRejection -Candidate $moeWithBothModes -ExpectedMessage 'moe_offload\.cpu_all and moe_offload\.cpu_layers'

$moeWithoutMeasurement = Copy-V2ManifestForSemanticTest -Value $manifest
$moeWithoutMeasurement.models[0].resources.peak_vram_gib = $null
$moeWithoutMeasurement.models[0] | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_layers = 4 })
Assert-V2SemanticRejection -Candidate $moeWithoutMeasurement -ExpectedMessage 'resources\.peak_vram_gib'

$moeZeroWithoutRam = Copy-V2ManifestForSemanticTest -Value $manifest
$moeZeroWithoutRam.models[0].resources.peak_commit_gib = 12
$moeZeroWithoutRam.models[0] | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_layers = 0 })
Assert-V2ManifestSemantics -Manifest $moeZeroWithoutRam

$offloadWithoutMeasurement = Copy-V2ManifestForSemanticTest -Value $manifest
$offloadWithoutMeasurement.models[0].resources.peak_vram_gib = $null
$offloadWithoutMeasurement.models[0] | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @([pscustomobject]@{ pattern = 'blk\.(4[4-9])\.ffn_.*'; buffer = 'CPU' })
Assert-V2SemanticRejection -Candidate $offloadWithoutMeasurement -ExpectedMessage 'resources\.peak_vram_gib'

$offloadWithWhitespace = Copy-V2ManifestForSemanticTest -Value $manifest
$offloadWithWhitespace.models[0].resources.peak_vram_gib = 14.5
$offloadWithWhitespace.models[0].resources.peak_commit_gib = 26
$offloadWithWhitespace.models[0].resources.peak_ram_gib = 18
$offloadWithWhitespace.models[0] | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @([pscustomobject]@{ pattern = 'blk\.4 4\.ffn_.*'; buffer = 'CPU' })
Assert-V2SemanticRejection -Candidate $offloadWithWhitespace -ExpectedMessage 'containing whitespace'

$offloadWithBadRegex = Copy-V2ManifestForSemanticTest -Value $manifest
$offloadWithBadRegex.models[0].resources.peak_vram_gib = 14.5
$offloadWithBadRegex.models[0].resources.peak_commit_gib = 26
$offloadWithBadRegex.models[0].resources.peak_ram_gib = 18
$offloadWithBadRegex.models[0] | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @([pscustomobject]@{ pattern = 'blk\.(4[4-9\.ffn_.*'; buffer = 'CPU' })
Assert-V2SemanticRejection -Candidate $offloadWithBadRegex -ExpectedMessage 'invalid tensor_overrides regex'

$cacheWithoutCommitMeasurement = Copy-V2ManifestForSemanticTest -Value $manifest
$cacheWithoutCommitMeasurement.models[0].resources.peak_commit_gib = $null
$cacheWithoutCommitMeasurement.models[0] | Add-Member -NotePropertyName 'cache_ram_mib' -NotePropertyValue 6144
Assert-V2SemanticRejection -Candidate $cacheWithoutCommitMeasurement -ExpectedMessage 'cannot account for the prompt cache'

# The whole tuning surface together, measured, must be accepted.
$tunedHybrid = Copy-V2ManifestForSemanticTest -Value $manifest
$tunedHybrid.models[0].resources.peak_vram_gib = 14.5
$tunedHybrid.models[0].resources.peak_commit_gib = 26
$tunedHybrid.models[0].resources.peak_ram_gib = 18
$tunedHybrid.models[0] | Add-Member -NotePropertyName 'context_shift' -NotePropertyValue $false
$tunedHybrid.models[0] | Add-Member -NotePropertyName 'kv_unified' -NotePropertyValue $true
$tunedHybrid.models[0] | Add-Member -NotePropertyName 'cache_ram_mib' -NotePropertyValue 6144
$tunedHybrid.models[0] | Add-Member -NotePropertyName 'spec_decoding' -NotePropertyValue ([pscustomobject]@{ type = 'draft-mtp'; draft_n_max = 5 })
$tunedHybrid.models[0] | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_layers = 4 })
$tunedHybrid.models[0] | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @([pscustomobject]@{ pattern = 'blk\.(4[4-9]|5[0-9]|6[0-3])\.ffn_.*'; buffer = 'CPU' })
Assert-V2ManifestSemantics -Manifest $tunedHybrid

$allMoeAccepted = Copy-V2ManifestForSemanticTest -Value $manifest
$allMoeAccepted.models[0].resources.peak_vram_gib = 14.5
$allMoeAccepted.models[0].resources.peak_commit_gib = 26
$allMoeAccepted.models[0].resources.peak_ram_gib = 18
$allMoeAccepted.models[0] | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_all = $true })
Assert-V2ManifestSemantics -Manifest $allMoeAccepted

$nPredictBelowOutput = Copy-V2ManifestForSemanticTest -Value $manifest
$nPredictBelowOutput.models[0] | Add-Member -NotePropertyName 'n_predict' -NotePropertyValue 1024
$nPredictBelowOutput.models[0].max_output_tokens = 2048
Assert-V2SemanticRejection -Candidate $nPredictBelowOutput -ExpectedMessage 'n_predict lower than max_output_tokens'

$reasoningAbovePredict = Copy-V2ManifestForSemanticTest -Value $manifest
$reasoningAbovePredict.models[0].max_output_tokens = 8192
$reasoningAbovePredict.models[0] | Add-Member -NotePropertyName 'n_predict' -NotePropertyValue 8192
$reasoningAbovePredict.models[0] | Add-Member -NotePropertyName 'reasoning_budget' -NotePropertyValue 32768
Assert-V2SemanticRejection -Candidate $reasoningAbovePredict -ExpectedMessage 'reasoning_budget greater than n_predict'

$messageWithoutBudget = Copy-V2ManifestForSemanticTest -Value $manifest
$messageWithoutBudget.models[0] | Add-Member -NotePropertyName 'reasoning_budget_message' -NotePropertyValue 'write the answer'
Assert-V2SemanticRejection -Candidate $messageWithoutBudget -ExpectedMessage 'reasoning_budget_message without a positive reasoning_budget'

$reasoningCrowdsAnswer = Copy-V2ManifestForSemanticTest -Value $manifest
$reasoningCrowdsAnswer.models[0].max_output_tokens = 32768
$reasoningCrowdsAnswer.models[0] | Add-Member -NotePropertyName 'n_predict' -NotePropertyValue 32768
$reasoningCrowdsAnswer.models[0] | Add-Member -NotePropertyName 'reasoning_budget' -NotePropertyValue 32767
Assert-V2SemanticRejection -Candidate $reasoningCrowdsAnswer -ExpectedMessage 'reserve at least 8192 answer tokens'

$compactInvadesOutput = Copy-V2ManifestForSemanticTest -Value $manifest
$compactInvadesOutput.models[0].context_tokens = 32768
$compactInvadesOutput.models[0].max_output_tokens = 8192
$compactInvadesOutput.models[0] | Add-Member -NotePropertyName 'compact_threshold_tokens' -NotePropertyValue 24576
Assert-V2SemanticRejection -Candidate $compactInvadesOutput -ExpectedMessage 'invade the max_output_tokens reserve'

$compactAtContext = Copy-V2ManifestForSemanticTest -Value $manifest
$compactAtContext.models[0].context_tokens = 32768
$compactAtContext.models[0].max_output_tokens = 8192
$compactAtContext.models[0] | Add-Member -NotePropertyName 'compact_threshold_tokens' -NotePropertyValue 32768
Assert-V2SemanticRejection -Candidate $compactAtContext -ExpectedMessage 'greater than or equal to context_tokens'

foreach ($profileId in @('qwen38-27b-deep-32k', 'qwen38-27b-agent-128k', 'qwen38-27b-huge-256k')) {
    $profileManifest = Copy-V2ManifestForSemanticTest -Value $manifest
    $profileManifest.models = @($profileManifest.models | Where-Object { $_.id -eq $profileId })
    $profileManifest.provider.public_model = $profileId
    Assert-V2ManifestSemantics -Manifest $profileManifest
}

# Fork runtime policy. A fork build has no release identity, so the manifest has
# to carry one: an exact commit, and every setting whose fork default differs
# from the upstream baseline stated rather than inherited.
function New-V2ForkManifestForTest {
    param([Parameter(Mandatory = $true)][object]$Manifest)

    $candidate = Copy-V2ManifestForSemanticTest -Value $Manifest
    $forkRuntime = [pscustomobject]@{
        id            = 'amd-rocm-qwen38-buun'
        state         = 'candidate'
        engine        = 'llama.cpp'
        variant       = 'fork'
        version_label = 'buun-llama-cpp 799e3995cd4f (agentic canary)'
        build_commit  = '799e3995cd4f'
        provenance    = [pscustomobject]@{
            source_repository = 'https://github.com/spiritbuun/buun-llama-cpp'
            source_revision   = '799e3995cd4f19aa9f6a3fa9fb5b4674422bf0ee'
            checkpoint_fix    = [pscustomobject]@{
                reference          = 'https://github.com/ggml-org/llama.cpp/pull/22384'
                evidence           = 'semantic-equivalent'
                verified_utc       = '2026-08-17T00:00:00Z'
                gate_report_sha256 = ('1' * 64)
            }
            build             = [pscustomobject]@{
                backend       = 'ROCm'
                gpu_targets   = @('gfx1201')
                configuration = 'Release'
                targets       = @('llama-server')
            }
        }
        artifact      = [pscustomobject]@{
            path   = 'C:\IA\local-llama\amd\llama_cpp_buun_799e3995cd4f_rocm_gfx1201\llama-server.exe'
            bytes  = 10305536
            sha256 = ('2' * 64)
        }
        device        = [pscustomobject]@{
            backend  = 'ROCm'
            selector = 'ROCm0'
            gpu      = 'AMD Radeon RX 9070 XT (gfx1201)'
            vram_mib = 16304
        }
        environment   = [pscustomobject]@{ ROCBLAS_USE_HIPBLASLT = '0' }
    }

    $forkModel = Copy-V2ManifestForSemanticTest -Value $candidate.models[0]
    $forkModel.id = 'qwen38-27b-buun'
    $forkModel.runtime = 'amd-rocm-qwen38-buun'
    $forkModel.deployments = @('canary')
    $forkModel.resources.peak_vram_gib = 14.5
    $forkModel.resources.peak_commit_gib = 23.3
    $forkModel.resources.peak_ram_gib = 7.4
    foreach ($setting in @(
            @{ Name = 'context_shift'; Value = $false },
            @{ Name = 'kv_unified'; Value = $true },
            @{ Name = 'cache_ram_mib'; Value = 0 },
            @{ Name = 'cache_idle_slots'; Value = $false },
            @{ Name = 'ctx_checkpoints'; Value = 64 },
            @{ Name = 'checkpoint_min_step'; Value = 512 })) {
        $forkModel | Add-Member -NotePropertyName $setting.Name -NotePropertyValue $setting.Value
    }
    $forkModel | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @(
        [pscustomobject]@{ pattern = 'blk\.(4[4-9]|5[0-9]|6[0-3])\.ffn_.*'; buffer = 'CPU' })

    $candidate.runtimes = @($candidate.runtimes) + @($forkRuntime)
    $candidate.models = @($candidate.models) + @($forkModel)
    return $candidate
}

# The complete shape must be accepted, or every rejection below proves nothing.
# It is checked against the JSON Schema as well as the semantic policy, because
# the two enforce different halves of the contract, and this is the entry a
# source-built fork runtime has to carry.
$forkAccepted = New-V2ForkManifestForTest -Manifest $manifest
Assert-V2ManifestSemantics -Manifest $forkAccepted

$forkManifestPath = Join-Path ([IO.Path]::GetTempPath()) ("cia-fork-manifest-{0}.json" -f [Guid]::NewGuid().ToString('N'))
try {
    # Not Set-Content -Encoding UTF8: that writes a byte-order mark under Windows
    # PowerShell 5.1 and no mark under pwsh 7. cia-manifest decodes with Go's
    # encoding/json, which rejects a BOM outright, so the same test passed on the
    # CI runner and could not pass locally. Writing the encoding explicitly makes
    # the two hosts agree.
    [IO.File]::WriteAllText($forkManifestPath, ($forkAccepted | ConvertTo-Json -Depth 20), [Text.UTF8Encoding]::new($false))
    Assert-V2ManifestSchema -ManifestPath $forkManifestPath -SchemaPath $SchemaPath -ValidatorPath $SchemaValidatorPath
}
finally {
    if (Test-Path -LiteralPath $forkManifestPath) { Remove-Item -LiteralPath $forkManifestPath -Force }
}

$forkWithoutProvenance = New-V2ForkManifestForTest -Manifest $manifest
$forkWithoutProvenance.runtimes[-1].PSObject.Properties.Remove('provenance')
Assert-V2SemanticRejection -Candidate $forkWithoutProvenance -ExpectedMessage 'is a fork and must declare provenance'

$forkOnABranch = New-V2ForkManifestForTest -Manifest $manifest
$forkOnABranch.runtimes[-1].provenance.source_revision = 'master'
Assert-V2SemanticRejection -Candidate $forkOnABranch -ExpectedMessage 'never by master, main, latest, HEAD'

$forkWithMismatchedCommit = New-V2ForkManifestForTest -Manifest $manifest
$forkWithMismatchedCommit.runtimes[-1].build_commit = 'deadbeef'
Assert-V2SemanticRejection -Candidate $forkWithMismatchedCommit -ExpectedMessage 'does not begin the pinned source_revision'

$provenanceWithoutFork = New-V2ForkManifestForTest -Manifest $manifest
$provenanceWithoutFork.runtimes[-1].variant = 'upstream'
Assert-V2SemanticRejection -Candidate $provenanceWithoutFork -ExpectedMessage 'declares provenance without variant'

# Each of these is a setting the fork ships enabled and the upstream baseline does
# not. Leaving one absent silently changes a variable the A/B is meant to hold.
foreach ($pinned in @('context_shift', 'kv_unified', 'cache_ram_mib', 'cache_idle_slots', 'ctx_checkpoints', 'checkpoint_min_step')) {
    $unpinned = New-V2ForkManifestForTest -Manifest $manifest
    $unpinned.models[-1].PSObject.Properties.Remove($pinned)
    Assert-V2SemanticRejection -Candidate $unpinned -ExpectedMessage "leaves $pinned"
}

# The public model is what every harness resolves to. An experimental runtime
# cannot reach it by being selected for some other entry.
$forkServingPublicModel = New-V2ForkManifestForTest -Manifest $manifest
$forkServingPublicModel.provider.public_model = 'qwen38-27b-buun'
Assert-V2SemanticRejection -Candidate $forkServingPublicModel -ExpectedMessage 'Qualify the fork before it can serve the public model'

# Adopting the fork must leave every other model on the runtime it already had.
$forkSeparation = New-V2ForkManifestForTest -Manifest $manifest
foreach ($existing in @($forkSeparation.models | Where-Object { $_.id -ne 'qwen38-27b-buun' })) {
    $original = @($manifest.models | Where-Object { $_.id -eq $existing.id })[0]
    if ($existing.runtime -ne $original.runtime) {
        throw "Adding the fork runtime moved model '$($existing.id)' from '$($original.runtime)' to '$($existing.runtime)'."
    }
}
if ($forkSeparation.provider.public_model -ne $manifest.provider.public_model) {
    throw 'Adding the fork runtime changed provider.public_model.'
}

$qualifiedFinal = Copy-V2ManifestForSemanticTest -Value $manifest
$qualifiedFinal.models[0].deployments = @('final')
$qualifiedFinal.models[0].state = 'qualified'
Set-V2FirstModelRuntimeState -Candidate $qualifiedFinal -State 'qualified'
$qualifiedFinal.models[0].resources.peak_vram_gib = 9.5
$qualifiedFinal.models[0].resources.peak_commit_gib = 12
$qualifiedFinal.models[0].resources.peak_ram_gib = 4
Assert-V2ManifestSemantics -Manifest $qualifiedFinal

# ---------------------------------------------------------------------------
# Context tiers (placements) and per-model sampling/reasoning profiles
# (docs/adr/0024). Every rule Assert-V2ManifestSemantics gained has an accepted
# shape and at least one manifest that must be refused for exactly that rule.
# ---------------------------------------------------------------------------

# A self-contained tiered model: the first manifest model with its tuning fields
# stripped, three tiers (32k, 256k, an experimental YaRN 1024k), a profile with two
# sampling sets, and a budget-based effort translation. The 256k tier is the model
# itself, so its context and resources agree with the model-level fields.
function New-V2TieredManifestForTest {
    param([Parameter(Mandatory = $true)][object]$Manifest)

    $candidate = Copy-V2ManifestForSemanticTest -Value $Manifest
    $model = $candidate.models[0]
    $model.context_tokens = 262144
    $model.max_output_tokens = 8192
    Set-V2ObjectProperty -Object $model -Name 'n_predict' -Value 20480
    $model.capabilities.reasoning = $true
    $model.resources.peak_vram_gib = 9.67
    $model.resources.peak_commit_gib = 14.91
    $model.resources.peak_ram_gib = 9.94

    $tierResources = {
        param($vram, $provenance)
        [pscustomobject]@{ peak_vram_gib = $vram; peak_commit_gib = 14.91; peak_ram_gib = 9.94; provenance = $provenance }
    }
    Set-V2ObjectProperty -Object $model -Name 'weight_class' -Value 'light'
    Set-V2ObjectProperty -Object $model -Name 'sampling_profile' -Value 'test_profile'
    Set-V2ObjectProperty -Object $model -Name 'reasoning_control' -Value ([pscustomobject]@{
            thinking = [pscustomobject]@{ via = 'chat_template_kwargs'; key = 'enable_thinking' }
            effort   = [pscustomobject]@{
                via    = 'reasoning_budget'
                levels = [pscustomobject]@{ low = 2048; medium = 6144; high = 12288 }
            }
        })
    Set-V2ObjectProperty -Object $model -Name 'placements' -Value @(
        [pscustomobject]@{ name = '32k'; context_tokens = 32768; compact_threshold_tokens = 23552; resources = (& $tierResources 8.69 'estimated') },
        [pscustomobject]@{ name = '256k'; context_tokens = 262144; resources = (& $tierResources 9.67 'measured') },
        [pscustomobject]@{
            name = '1024k'; context_tokens = 1048576; experimental = $true; compact_threshold_tokens = 1015808
            rope_scaling = 'yarn'; rope_scale = 4; yarn_orig_ctx = 262144
            resources = (& $tierResources 13.05 'estimated')
        })

    # Added next to the real profiles: the other models of the copy still refer to them.
    Set-V2ObjectProperty -Object $candidate.sampling_profiles -Name 'test_profile' -Value (
        [pscustomobject]@{
                source = 'unit test'
                sets   = [pscustomobject]@{
                    default  = [pscustomobject]@{ temperature = 1.0; top_p = 0.95; top_k = 64 }
                    instruct = [pscustomobject]@{ temperature = 0.7; presence_penalty = 1.5 }
                }
                modes  = [pscustomobject]@{
                    chat  = [pscustomobject]@{
                        set = 'default'; set_when_thinking_off = 'instruct'; thinking = 'on'; max_tokens = 8192
                        effort = [pscustomobject]@{ default = 'low'; selectable = @('low', 'medium'); experimental = @('high') }
                    }
                    agent = [pscustomobject]@{
                        set = 'default'; thinking = 'on'
                        effort = [pscustomobject]@{ default = 'medium'; selectable = @('low', 'medium', 'high') }
                    }
                }
            })
    return $candidate
}

# The accepted shape comes first, or every rejection below proves nothing.
$tiered = New-V2TieredManifestForTest -Manifest $manifest
Assert-V2ManifestSemantics -Manifest $tiered

# The same manifest has to satisfy the JSON Schema too: the two enforce different
# halves of one contract.
function Assert-V2CandidateSchema {
    param(
        [Parameter(Mandatory = $true)][object]$Candidate,
        [Parameter(Mandatory = $true)][bool]$ExpectValid,
        [Parameter(Mandatory = $true)][string]$Label
    )
    $path = Join-Path ([IO.Path]::GetTempPath()) ("cia-tier-manifest-{0}.json" -f [Guid]::NewGuid().ToString('N'))
    $accepted = $true
    $previousPreference = $ErrorActionPreference
    try {
        # Explicit encoding for the same reason as the fork manifest above.
        [IO.File]::WriteAllText($path, ($Candidate | ConvertTo-Json -Depth 20), [Text.UTF8Encoding]::new($false))
        # The validator reports a refusal on stderr. Windows PowerShell 5.1 turns
        # that into a terminating error under 'Stop', so the exit code is read
        # under 'Continue' and the diagnostic is discarded: only the verdict matters here.
        $ErrorActionPreference = 'Continue'
        & $SchemaValidatorPath --schema $SchemaPath --manifest $path 2>$null | Out-Null
        $accepted = ($LASTEXITCODE -eq 0)
    }
    finally {
        $ErrorActionPreference = $previousPreference
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
    if ($accepted -ne $ExpectValid) {
        throw "The JSON Schema $(if ($accepted) { 'accepted' } else { 'rejected' }) a manifest expected to be $(if ($ExpectValid) { 'valid' } else { 'invalid' }): $Label"
    }
}
Assert-V2CandidateSchema -Candidate $tiered -ExpectValid $true -Label 'the tiered fixture'

# Variants produce extra launch targets for one public window.
$withVariant = New-V2TieredManifestForTest -Manifest $manifest
$target = $withVariant.models[0]
Set-V2ObjectProperty -Object $withVariant.runtimes[0].device -Name 'usable_vram_mib' -Value 12990
Set-V2ObjectProperty -Object $withVariant.runtimes[0].device -Name 'variant_vram_limit_mib' -Value 12544
$invalidLimit = $withVariant | ConvertTo-Json -Depth 20 | ConvertFrom-Json
$invalidLimit.runtimes[0].device.variant_vram_limit_mib = 12991
Assert-V2SemanticRejection -Candidate $invalidLimit -ExpectedMessage 'variant_vram_limit_mib'
$invalidLimit.runtimes[0].device.PSObject.Properties.Remove('usable_vram_mib')
Assert-V2SemanticRejection -Candidate $invalidLimit -ExpectedMessage 'variant_vram_limit_mib'
Set-V2ObjectProperty -Object $target -Name 'preload_tier' -Value '32k'
Set-V2ObjectProperty -Object $target -Name 'context_shift' -Value $false
Set-V2ObjectProperty -Object $target.placements[0] -Name 'variants' -Value @([pscustomobject]@{
        prefer_for = [pscustomobject]@{ min_prompt_tokens = 6144; max_output_tokens = 256 }
        name = 'speed'; ubatch_size = 512; threads = 12; cache_ram_mib = 512; moe_offload = [pscustomobject]@{ cpu_layers = 3 }
        spec_decoding = [pscustomobject]@{ type = 'draft-mtp'; draft_n_max = 1; draft_n_ubatch = 64 }
        resources = [pscustomobject]@{ peak_vram_gib = 10; peak_commit_gib = 11; peak_ram_gib = 12; provenance = 'measured' }
    })
Assert-V2CandidateSchema -Candidate $withVariant -ExpectValid $true -Label 'a measured variant'
Assert-V2ManifestSemantics -Manifest $withVariant
$processes = @(Get-V2RouterPlacements -Model $target)
if ($processes.Count -ne 4 -or @(Get-V2ModelPlacements -Model $target).Count -ne 3 -or
    $processes[1].RouterKey -cne "$($target.id)--32k--speed" -or $processes[1].Model.resources.peak_ram_gib -ne 12 -or
    $processes[0].Model.resources.peak_ram_gib -eq 12 -or (Test-V2ModelSettingDeclared -Model $processes[0].Model -Name 'spec_decoding')) {
    throw 'A variant changed a public window or lost the measured resources.'
}
foreach ($case in @(
        @{ Expect = 'preload_tier'; Mutate = { param($m) $m.preload_tier = '1024k' } },
        @{ Expect = 'preload_tier'; Mutate = { param($m) $m.preload_tier = '64k' } },
        @{ Expect = 'duplicate variant'; Mutate = { param($m) $m.placements[0].variants += $m.placements[0].variants[0] } },
        @{ Expect = 'requires a stable tier'; Mutate = { param($m) Set-V2ObjectProperty -Object $m.placements[2] -Name 'variants' -Value $m.placements[0].variants } },
        @{ Expect = 'invalid prefer_for'; Schema = $true; Mutate = { param($m) $m.placements[0].variants[0].prefer_for.min_prompt_tokens = 0 } },
        @{ Expect = 'invalid prefer_for'; Schema = $true; Mutate = { param($m) $m.placements[0].variants[0].prefer_for.PSObject.Properties.Remove('max_output_tokens') } },
        @{ Expect = 'invalid prefer_for'; Mutate = { param($m) $m.placements[0].variants[0].prefer_for.max_output_tokens = 32768 } },
        @{ Expect = 'invalid threads'; Schema = $true; Mutate = { param($m) $m.placements[0].variants[0].threads = 0 } },
        @{ Expect = 'invalid cache_ram_mib'; Schema = $true; Mutate = { param($m) $m.placements[0].variants[0].cache_ram_mib = -1 } },
        @{ Expect = 'invalid draft_n_ubatch'; Schema = $true; Mutate = { param($m) $m.placements[0].variants[0].spec_decoding.draft_n_ubatch = 128 } },
        @{ Expect = 'invalid draft_n_ubatch'; Mutate = { param($m) $m.placements[0].variants[0].spec_decoding.draft_n_ubatch = 262144 } },
        @{ Expect = 'invalid ubatch'; Mutate = { param($m) $m.placements[0].variants[0].ubatch_size = 262144 } },
        @{ Expect = 'context_shift'; Mutate = { param($m) $m.context_shift = $true } },
        @{ Expect = 'Invalid placement variant'; Schema = $true; Mutate = { param($m) $m.placements[0].variants[0].name = 'bad--key' } },
        @{ Expect = 'measured resources'; Schema = $true; Mutate = { param($m) $m.placements[0].variants[0].resources.provenance = 'estimated' } },
        @{ Expect = 'positive resources'; Schema = $true; Mutate = { param($m) $m.placements[0].variants[0].resources.peak_vram_gib = $null } },
        @{ Expect = 'invalid ubatch'; Schema = $true; Mutate = { param($m) $m.placements[0].variants[0].ubatch_size = 128 } }
    )) {
    $copy = $withVariant | ConvertTo-Json -Depth 20 | ConvertFrom-Json
    & $case.Mutate $copy.models[0]
    Assert-V2SemanticRejection -Candidate $copy -ExpectedMessage $case.Expect
    if ($case.ContainsKey('Schema')) { Assert-V2CandidateSchema -Candidate $copy -ExpectValid $false -Label $case.Expect }
}


# The same public model may run a second pinned build only on the same GPU.
foreach ($case in @(
        @{ Expect = 'unknown runtime'; Mutate = { param($v, $r) $v.runtime = 'not-registered' } },
        @{ Expect = 'in state.*retired'; Mutate = { param($v, $r) $r.state = 'retired' } },
        @{ Expect = 'match the base device'; Mutate = { param($v, $r) $r.device.variant_vram_limit_mib -= 1 } },
        @{ Expect = 'match the base HIP_VISIBLE_DEVICES'; Mutate = { param($v, $r) $r.environment.HIP_VISIBLE_DEVICES = '0' } },
        @{ Expect = 'separately pinned release'; Mutate = { param($v, $r) $r.PSObject.Properties.Remove('source') } }
    )) {
    $copy = $manifest | ConvertTo-Json -Depth 30 | ConvertFrom-Json
    $qwen = @($copy.models | Where-Object { $_.id -eq 'qwen4-35b-a3b-iq3xxs-512k' })[0]
    $alt = $qwen.placements[0].variants[0]
    $otherRuntime = @($copy.runtimes | Where-Object { $_.id -eq $alt.runtime })[0]
    & $case.Mutate $alt $otherRuntime
    Assert-V2SemanticRejection -Candidate $copy -ExpectedMessage $case.Expect
}

# Mutations are applied to a fresh tiered manifest each time. Each case names the
# rule it exercises and the text its refusal must carry, so a manifest refused for
# some other reason fails the test instead of passing it.
$tierRejections = @(
    @{ Name = 'one placement'; Expect = 'need at least 2'
        Mutate = { param($c) $c.models[0].placements = @($c.models[0].placements[1]) } },
    @{ Name = 'duplicate tier name'; Expect = "placement name '32k' twice"
        Mutate = { param($c) $c.models[0].placements[1].name = '32k' } },
    @{ Name = 'tier name that is not context/1024 + k'; Expect = 'does not match its context_tokens'
        Mutate = { param($c) $c.models[0].placements[0].name = '33k' } },
    @{ Name = 'tiers not ascending'; Expect = 'sorted by ascending context_tokens'
        Mutate = { param($c) $p = $c.models[0].placements; $c.models[0].placements = @($p[1], $p[0], $p[2]) } },
    @{ Name = 'model context is not the largest non-experimental tier'; Expect = 'must equal its largest non-experimental placement'
        Mutate = { param($c) $c.models[0].context_tokens = 131072 } },
    @{ Name = 'only experimental tiers'; Expect = 'only experimental placements'
        Mutate = { param($c) foreach ($i in 0, 1) { Set-V2ObjectProperty -Object $c.models[0].placements[$i] -Name 'experimental' -Value $true } } },
    @{ Name = 'model resources disagree with the top tier'; Expect = 'disagrees with its largest non-experimental placement'
        Mutate = { param($c) $c.models[0].placements[1].resources.peak_vram_gib = 1.5 } },
    @{ Name = 'model id containing the separator'; Expect = "contains '--'"
        Mutate = { param($c) $c.models[0].id = 'gemma--tiered' } },
    @{ Name = 'router key longer than 64 characters'; Expect = 'allows 64'
        Mutate = { param($c) $c.models[0].id = ('a' * 62) } },
    @{ Name = 'model id that cannot form a router key'; Expect = 'cannot form a router key'
        Mutate = { param($c) $c.models[0].id = 'Gemma4-Tiered' } },
    @{ Name = 'tier n_predict below max_output_tokens'; Expect = "placement '32k' declares n_predict lower than max_output_tokens"
        Mutate = { param($c) Set-V2ObjectProperty -Object $c.models[0].placements[0] -Name 'n_predict' -Value 4096 } },
    @{ Name = 'tier reasoning_budget above n_predict'; Expect = "placement '32k' declares reasoning_budget greater than n_predict"
        Mutate = { param($c) Set-V2ObjectProperty -Object $c.models[0].placements[0] -Name 'reasoning_budget' -Value 30000 } },
    @{ Name = 'tier reasoning_budget leaves no answer reserve'; Expect = "placement '32k' leaves only"
        Mutate = { param($c) Set-V2ObjectProperty -Object $c.models[0].placements[0] -Name 'reasoning_budget' -Value 16000 } },
    @{ Name = 'effort budget that crowds out the answer in a tier'; Expect = "placement '32k' leaves only \d+ answer tokens after the '\w+' effort budget"
        Mutate = { param($c) Set-V2ObjectProperty -Object $c.models[0].placements[0] -Name 'n_predict' -Value 14000 } },
    @{ Name = 'effort budget that crowds out the answer at model level'; Expect = "Model 'gemma4-12b-qat-ud-q4xl-256k' leaves only \d+ answer tokens after the '\w+' effort budget"
        Mutate = { param($c) [void]$c.models[0].PSObject.Properties.Remove('placements'); $c.models[0].n_predict = 8192 } },
    @{ Name = 'tier compact threshold at the context'; Expect = "placement '32k' declares compact_threshold_tokens greater than or equal to its context_tokens"
        Mutate = { param($c) $c.models[0].placements[0].compact_threshold_tokens = 32768 } },
    @{ Name = 'tier compact threshold invading the output reserve'; Expect = "placement '32k' lets compact_threshold_tokens invade the max_output_tokens reserve"
        Mutate = { param($c) $c.models[0].placements[0].compact_threshold_tokens = 24576 } },
    @{ Name = 'tier inheriting a compact threshold from a larger window'; Expect = "placement '32k' declares compact_threshold_tokens greater than or equal"
        Mutate = { param($c) [void]$c.models[0].placements[0].PSObject.Properties.Remove('compact_threshold_tokens'); Set-V2ObjectProperty -Object $c.models[0] -Name 'compact_threshold_tokens' -Value 245760 } },
    @{ Name = 'tier that offloads without a stated envelope'; Expect = "placement '32k' offloads weights to the CPU without resources.peak_vram_gib"
        Mutate = { param($c)
            Set-V2ObjectProperty -Object $c.models[0].placements[0] -Name 'moe_offload' -Value ([pscustomobject]@{ cpu_layers = 4 })
            $c.models[0].placements[0].resources.peak_vram_gib = $null } },
    @{ Name = 'tier cache without commit estimate'; Expect = "placement '32k' declares cache_ram_mib without resources.peak_commit_gib"
        Mutate = { param($c)
            Set-V2ObjectProperty -Object $c.models[0].placements[0] -Name 'cache_ram_mib' -Value 4096
            $c.models[0].placements[0].resources.peak_commit_gib = $null } },
    @{ Name = 'experimental tier above the trained context without YaRN'; Expect = 'must set rope_scaling'
        Mutate = { param($c) foreach ($f in 'rope_scaling', 'rope_scale', 'yarn_orig_ctx') { [void]$c.models[0].placements[2].PSObject.Properties.Remove($f) } } },
    @{ Name = 'rope_scaling without rope_scale'; Expect = 'without both rope_scale and yarn_orig_ctx'
        Mutate = { param($c) [void]$c.models[0].placements[2].PSObject.Properties.Remove('rope_scale') } },
    @{ Name = 'rope_scale without rope_scaling'; Expect = 'without rope_scaling'
        Mutate = { param($c) [void]$c.models[0].placements[2].PSObject.Properties.Remove('rope_scaling') } },
    @{ Name = 'unknown sampling profile'; Expect = "unknown sampling_profile 'nope'"
        Mutate = { param($c) $c.models[0].sampling_profile = 'nope' } },
    @{ Name = 'mode set that does not exist'; Expect = "unknown set 'nope'"
        Mutate = { param($c) $c.sampling_profiles.test_profile.modes.chat.set = 'nope' } },
    @{ Name = 'set_when_thinking_off that does not exist'; Expect = "unknown set 'nope' in set_when_thinking_off"
        Mutate = { param($c) $c.sampling_profiles.test_profile.modes.chat.set_when_thinking_off = 'nope' } },
    @{ Name = 'effort default outside the selectable levels'; Expect = "outside its selectable levels"
        Mutate = { param($c) $c.sampling_profiles.test_profile.modes.chat.effort.default = 'high' } },
    @{ Name = 'effort level both selectable and experimental'; Expect = "both selectable and experimental"
        Mutate = { param($c) $c.sampling_profiles.test_profile.modes.chat.effort.experimental = @('low') } },
    @{ Name = 'effort level outside the vocabulary'; Expect = "effort level 'turbo'"
        Mutate = { param($c) $c.sampling_profiles.test_profile.modes.chat.effort.selectable = @('low', 'turbo') } },
    @{ Name = 'effort level the model does not declare'; Expect = "offers effort level 'high', which reasoning_control.effort does not declare"
        Mutate = { param($c) [void]$c.models[0].reasoning_control.effort.levels.PSObject.Properties.Remove('high') } },
    @{ Name = 'effort_policy naming a level the model does not declare'; Expect = "offers effort level 'max'"
        Mutate = { param($c) Set-V2ObjectProperty -Object $c.models[0] -Name 'effort_policy' -Value ([pscustomobject]@{
                    agent = [pscustomobject]@{ default = 'max'; selectable = @('max') } }) } },
    @{ Name = 'effort_policy without a sampling profile'; Expect = 'effort_policy without a sampling_profile'
        Mutate = { param($c)
            [void]$c.models[0].PSObject.Properties.Remove('sampling_profile')
            Set-V2ObjectProperty -Object $c.models[0] -Name 'effort_policy' -Value ([pscustomobject]@{
                    chat = [pscustomobject]@{ default = 'low'; selectable = @('low') } }) } },
    @{ Name = 'effort_policy for a mode the profile does not define'; Expect = "overrides mode 'chat', which sampling_profile 'test_profile' does not define"
        Mutate = { param($c)
            [void]$c.sampling_profiles.test_profile.modes.PSObject.Properties.Remove('chat')
            Set-V2ObjectProperty -Object $c.models[0] -Name 'effort_policy' -Value ([pscustomobject]@{
                    chat = [pscustomobject]@{ default = 'low'; selectable = @('low') } }) } },
    @{ Name = 'mode max_tokens above the model output ceiling'; Expect = "max_tokens 16384 above the model's max_output_tokens 8192"
        Mutate = { param($c) $c.sampling_profiles.test_profile.modes.chat.max_tokens = 16384 } },
    @{ Name = 'profile without reasoning_control'; Expect = 'without reasoning_control'
        Mutate = { param($c) [void]$c.models[0].PSObject.Properties.Remove('reasoning_control') } },
    @{ Name = 'thinking via kwargs without a key'; Expect = 'chat_template_kwargs without a key'
        Mutate = { param($c) [void]$c.models[0].reasoning_control.thinking.PSObject.Properties.Remove('key') } },
    @{ Name = 'effort via budget with a template value'; Expect = "level 'low' must be a positive token budget"
        Mutate = { param($c) $c.models[0].reasoning_control.effort.levels.low = 'low' } },
    @{ Name = 'effort via kwargs with a token budget'; Expect = "level 'low' must be a template value"
        Mutate = { param($c)
            $e = $c.models[0].reasoning_control.effort
            $e.via = 'chat_template_kwargs'
            Set-V2ObjectProperty -Object $e -Name 'key' -Value 'reasoning_effort' } },
    @{ Name = 'effort via budget naming a key'; Expect = 'must not name a key'
        Mutate = { param($c) Set-V2ObjectProperty -Object $c.models[0].reasoning_control.effort -Name 'key' -Value 'reasoning_effort' } },
    @{ Name = 'effort via none with levels'; Expect = 'is none but declares a key or levels'
        Mutate = { param($c) $c.models[0].reasoning_control.effort.via = 'none' } },
    @{ Name = 'thinking default off on a model that cannot be switched'; Expect = 'reasoning_control.thinking is none'
        Mutate = { param($c)
            $c.models[0].reasoning_control.thinking = [pscustomobject]@{ via = 'none' }
            Set-V2ObjectProperty -Object $c.models[0] -Name 'effort_policy' -Value ([pscustomobject]@{
                    chat = [pscustomobject]@{ default = 'low'; selectable = @('low'); thinking = 'off' } }) } }
)
foreach ($case in $tierRejections) {
    $candidate = New-V2TieredManifestForTest -Manifest $manifest
    & $case.Mutate $candidate
    try { Assert-V2SemanticRejection -Candidate $candidate -ExpectedMessage $case.Expect }
    catch { throw "Tier rule '$($case.Name)': $($_.Exception.Message)" }
}

# Sampling values are held to the contract ranges.
foreach ($bad in @(
        @{ Field = 'temperature'; Value = 3 }, @{ Field = 'temperature'; Value = -0.5 },
        @{ Field = 'top_p'; Value = 0 }, @{ Field = 'top_p'; Value = 1.5 },
        @{ Field = 'top_k'; Value = 201 }, @{ Field = 'top_k'; Value = 1.5 },
        @{ Field = 'min_p'; Value = -0.1 }, @{ Field = 'min_p'; Value = 1.1 },
        @{ Field = 'presence_penalty'; Value = 2.5 }, @{ Field = 'presence_penalty'; Value = -2.5 },
        @{ Field = 'repeat_penalty'; Value = 0.4 }, @{ Field = 'repeat_penalty'; Value = 2.1 })) {
    $candidate = New-V2TieredManifestForTest -Manifest $manifest
    Set-V2ObjectProperty -Object $candidate.sampling_profiles.test_profile.sets.default -Name $bad.Field -Value $bad.Value
    Assert-V2SemanticRejection -Candidate $candidate -ExpectedMessage "set 'default': $($bad.Field) must"
}
# The edges of every range are legal.
$edges = New-V2TieredManifestForTest -Manifest $manifest
$edgeSet = $edges.sampling_profiles.test_profile.sets.default
foreach ($pair in @(@('temperature', 0), @('temperature', 2), @('top_p', 1), @('top_k', 0), @('top_k', 200), @('min_p', 0), @('min_p', 1),
        @('presence_penalty', -2), @('presence_penalty', 2), @('repeat_penalty', 0.5), @('repeat_penalty', 2))) {
    Set-V2ObjectProperty -Object $edgeSet -Name $pair[0] -Value $pair[1]
}
Assert-V2ManifestSemantics -Manifest $edges

# A model may override the profile's effort lists, and the override is what is
# checked. A heavy model that locks chat to its default and parks the rest behind
# the experimental switch is the intended use.
$heavy = New-V2TieredManifestForTest -Manifest $manifest
Set-V2ObjectProperty -Object $heavy.models[0] -Name 'weight_class' -Value 'heavy'
Set-V2ObjectProperty -Object $heavy.models[0] -Name 'effort_policy' -Value ([pscustomobject]@{
        chat  = [pscustomobject]@{ default = 'low'; selectable = @('low'); experimental = @('medium', 'high') }
        agent = [pscustomobject]@{ default = 'medium'; selectable = @('medium'); experimental = @('high'); thinking = 'off' }
    })
Assert-V2ManifestSemantics -Manifest $heavy

# A model with a profile and no tiers, and a model with tiers and no profile, are
# both legal: each half is optional.
$profileOnly = New-V2TieredManifestForTest -Manifest $manifest
[void]$profileOnly.models[0].PSObject.Properties.Remove('placements')
Assert-V2ManifestSemantics -Manifest $profileOnly
$tiersOnly = New-V2TieredManifestForTest -Manifest $manifest
foreach ($field in 'sampling_profile', 'reasoning_control', 'weight_class') { [void]$tiersOnly.models[0].PSObject.Properties.Remove($field) }
Assert-V2ManifestSemantics -Manifest $tiersOnly

# Warnings, not failures. The rest of the real manifest warns about its own
# inert presets too, so only the warnings that name the fixture model count.
$inert = New-V2TieredManifestForTest -Manifest $manifest
$fixtureId = [string]$inert.models[0].id
$inert.models[0].capabilities.reasoning = $false
$warned = $null
Assert-V2ManifestSemantics -Manifest $inert -WarningVariable warned
if (@($warned | Where-Object { "$_" -match "Model '$fixtureId' declares reasoning presets but capabilities\.reasoning is false" }).Count -ne 1) {
    throw 'A reasoning preset on a model without capabilities.reasoning did not produce exactly one warning.'
}
$kvDiffers = New-V2TieredManifestForTest -Manifest $manifest
Set-V2ObjectProperty -Object $kvDiffers.models[0].placements[0] -Name 'cache_type_k' -Value 'q8_0'
$warned = $null
Assert-V2ManifestSemantics -Manifest $kvDiffers -WarningVariable warned
if (@($warned | Where-Object { "$_" -match "placement '32k' uses KV cache types q8_0/q4_0" }).Count -ne 1) {
    throw 'A tier whose KV cache types differ from the model-level tier did not produce a warning.'
}
$cleanTiered = New-V2TieredManifestForTest -Manifest $manifest
$warned = $null
Assert-V2ManifestSemantics -Manifest $cleanTiered -WarningVariable warned
if (@($warned | Where-Object { "$_" -match "'$fixtureId'" }).Count -ne 0) {
    throw "A clean tiered model produced warnings: $(@($warned | Where-Object { "$_" -match "'$fixtureId'" }) -join '; ')"
}

# Schema: shapes the semantic policy never sees because the validator refuses
# them first.
$schemaRefusals = @(
    @{ Name = 'a single placement'; Mutate = { param($c) $c.models[0].placements = @($c.models[0].placements[1]) } },
    @{ Name = 'a tier name in capitals'; Mutate = { param($c) $c.models[0].placements[0].name = '32K' } },
    @{ Name = 'an unknown placement field'; Mutate = { param($c) Set-V2ObjectProperty -Object $c.models[0].placements[0] -Name 'cpu_threads' -Value 4 } },
    @{ Name = 'a placement without resources provenance'; Mutate = { param($c) [void]$c.models[0].placements[0].resources.PSObject.Properties.Remove('provenance') } },
    @{ Name = 'a provenance that is neither estimated nor measured'; Mutate = { param($c) $c.models[0].placements[0].resources.provenance = 'guessed' } },
    @{ Name = 'rope_scaling other than yarn'; Mutate = { param($c) $c.models[0].placements[2].rope_scaling = 'linear' } },
    @{ Name = 'a ubatch size in the dead band'; Mutate = { param($c) Set-V2ObjectProperty -Object $c.models[0].placements[0] -Name 'ubatch_size' -Value 128 } },
    @{ Name = 'a weight class that is not light or heavy'; Mutate = { param($c) $c.models[0].weight_class = 'medium' } },
    @{ Name = 'a sampling temperature above 2'; Mutate = { param($c) $c.sampling_profiles.test_profile.sets.default.temperature = 3 } },
    @{ Name = 'an unknown sampling field'; Mutate = { param($c) Set-V2ObjectProperty -Object $c.sampling_profiles.test_profile.sets.default -Name 'typical_p' -Value 0.9 } },
    @{ Name = 'an effort level outside the vocabulary'; Mutate = { param($c) $c.sampling_profiles.test_profile.modes.chat.effort.default = 'turbo' } },
    @{ Name = 'a thinking mode that is not on or off'; Mutate = { param($c) $c.sampling_profiles.test_profile.modes.chat.thinking = 'auto' } },
    @{ Name = 'a mode that is neither chat nor agent'; Mutate = { param($c) Set-V2ObjectProperty -Object $c.sampling_profiles.test_profile.modes -Name 'batch' -Value $c.sampling_profiles.test_profile.modes.chat } },
    @{ Name = 'a reasoning_control.effort.via that does not exist'; Mutate = { param($c) $c.models[0].reasoning_control.effort.via = 'magic' } },
    @{ Name = 'kwargs effort without a key'; Mutate = { param($c) $c.models[0].reasoning_control.effort.via = 'chat_template_kwargs' } },
    @{ Name = 'a budget effort that names a key'; Mutate = { param($c) Set-V2ObjectProperty -Object $c.models[0].reasoning_control.effort -Name 'key' -Value 'x' } }
)
foreach ($case in $schemaRefusals) {
    $candidate = New-V2TieredManifestForTest -Manifest $manifest
    & $case.Mutate $candidate
    Assert-V2CandidateSchema -Candidate $candidate -ExpectValid $false -Label $case.Name
}

# The router key rule is shared with the edge: internal/edge/placements_test.go
# reads the same file, so a row that one side accepts and the other refuses fails
# in both suites.
$routerKeyFixture = Get-Content -LiteralPath (Join-Path $repoRoot 'testdata\router-keys.json') -Raw -Encoding UTF8 | ConvertFrom-Json
if (@($routerKeyFixture.valid).Count -lt 1 -or @($routerKeyFixture.invalid).Count -lt 1) {
    throw 'testdata/router-keys.json lost its valid or invalid rows.'
}
foreach ($row in @($routerKeyFixture.valid)) {
    $key = Get-V2PlacementRouterKey -Id ([string]$row.id) -Name ([string]$row.tier) -Variant (Get-V2ModelSetting -Model $row -Name 'variant' -Default '')
    if ($key -cne [string]$row.key) {
        throw "Get-V2PlacementRouterKey('$($row.id)', '$($row.tier)') returned '$key'; the shared fixture says '$($row.key)'."
    }
}
foreach ($row in @($routerKeyFixture.invalid)) {
    $refused = $false
    try { [void](Get-V2PlacementRouterKey -Id ([string]$row.id) -Name ([string]$row.tier) -Variant (Get-V2ModelSetting -Model $row -Name 'variant' -Default '')) }
    catch { $refused = $true }
    if (-not $refused) {
        throw "Get-V2PlacementRouterKey accepted ('$($row.id)', '$($row.tier)'), which the shared fixture refuses ($($row.why))."
    }
}

# The repository manifest: every tiered model keeps its largest non-experimental
# tier equal to the model-level window, and no tier is both experimental and
# the model-level one. (The semantic policy already asserts it; this names the
# models so a later edit that drops a tier is visible here.)
$tieredIds = @($manifest.models | Where-Object { $null -ne $_.PSObject.Properties['placements'] } | ForEach-Object { $_.id })
foreach ($expected in @('qwen38-27b-agent-128k', 'qwen38-27b-hauhaucs-agent-128k', 'qwen38-27b-swift15-iq3s-128k', 'qwen38-27b-byteshape-iq3s-128k',
        'qwen36-35b-a3b-huge-256k', 'gptoss-20b-mxfp4-128k', 'gemma4-26b-a4b-agentic-iq3m-128k', 'gemma4-12b-qat-ud-q4xl-256k',
        'gemma4-12b-uncensored-q4km-256k', 'gemma4-12b-coding-monkey-q4km')) {
    if ($tieredIds -cnotcontains $expected) { throw "Model '$expected' lost its context tiers." }
}
if ($tieredIds -ccontains 'qwen38-27b-deep-32k') { throw 'qwen38-27b-deep-32k is a fixed 32k profile and must not declare tiers.' }

# ADR 0029: a model that claims vision must load the projector that reads images,
# and the projector is identified like the weights.
$visionWithoutProjector = Copy-V2ManifestForSemanticTest -Value $manifest
# The first model may declare its projector already (the Gemma does since 2026-12-09); remove it so the
# rejection is about the missing projector and not about this manifest's content.
[void]$visionWithoutProjector.models[0].PSObject.Properties.Remove('mmproj')
$visionWithoutProjector.models[0].capabilities | Add-Member -NotePropertyName 'vision' -NotePropertyValue $true -Force
Assert-V2SemanticRejection -Candidate $visionWithoutProjector -ExpectedMessage 'capabilities.vision without mmproj'

$projectorFixture = [pscustomobject]@{
    artifact = [pscustomobject]@{ path = 'C:\IA\models\example-GGUF\mmproj-F16.gguf'; bytes = 899283200; sha256 = ('A' * 64) }
    source   = [pscustomobject]@{ repository = 'unsloth/example-GGUF'; revision = ('a' * 40); filename = 'mmproj-F16.gguf'; license = 'Apache-2.0' }
    offload  = $false
}
$visionWithProjector = Copy-V2ManifestForSemanticTest -Value $manifest
$visionWithProjector.models[0] | Add-Member -NotePropertyName 'mmproj' -NotePropertyValue $projectorFixture -Force
$visionWithProjector.models[0].capabilities | Add-Member -NotePropertyName 'vision' -NotePropertyValue $true -Force
Assert-V2ManifestSemantics -Manifest $visionWithProjector
Assert-V2CandidateSchema -Candidate $visionWithProjector -ExpectValid $true -Label 'a model with its vision projector'

$badProjectorHash = ($visionWithProjector | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$badProjectorHash.models[0].mmproj.artifact.sha256 = 'invalid'
Assert-V2SemanticRejection -Candidate $badProjectorHash -ExpectedMessage 'mmproj with an invalid SHA-256'

$strayProjectorField = ($visionWithProjector | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$strayProjectorField.models[0].mmproj | Add-Member -NotePropertyName 'gpu_layers' -NotePropertyValue 99
Assert-V2CandidateSchema -Candidate $strayProjectorField -ExpectValid $false -Label 'an mmproj with a field the schema does not know'

$projectorWithoutSource = ($visionWithProjector | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
[void]$projectorWithoutSource.models[0].mmproj.PSObject.Properties.Remove('source')
Assert-V2CandidateSchema -Candidate $projectorWithoutSource -ExpectValid $false -Label 'an mmproj without its source'

if ($VerifyArtifacts) {
    foreach ($runtime in @($manifest.runtimes)) {
        Assert-V2Artifact -Artifact $runtime.artifact -Label "Runtime '$($runtime.id)'" -VerifyHash
    }
    # Retired model entries are retained as provenance/history after their
    # bytes have intentionally left the machine. Active/candidate/qualified
    # artifacts remain mandatory and hash-verified.
    foreach ($model in @($manifest.models | Where-Object { $_.state -ne 'retired' })) {
        Assert-V2Artifact -Artifact $model.artifact -Label "Model '$($model.id)'" -VerifyHash
        $mmproj = Get-V2ModelSetting -Model $model -Name 'mmproj'
        if ($null -ne $mmproj) {
            Assert-V2Artifact -Artifact $mmproj.artifact -Label "Vision projector of model '$($model.id)'" -VerifyHash
        }
    }
}

if (-not $Quiet) {
    [pscustomobject]@{
        manifest          = (Resolve-Path -LiteralPath $ManifestPath).Path
        schema_version    = $manifest.schema_version
        runtimes          = @($manifest.runtimes).Count
        models            = @($manifest.models).Count
        canary_models     = @($manifest.models | Where-Object { $_.deployments -contains 'canary' }).Count
        final_models      = @($manifest.models | Where-Object { $_.deployments -contains 'final' }).Count
        artifacts_hashed  = [bool]$VerifyArtifacts
        semantic_policy_tests = 39 + $tierRejections.Count + 12 + 1 + 3 + 3 + 3
        tier_schema_tests = $schemaRefusals.Count + 1
        vision_schema_tests = 3
        router_key_rows   = @($routerKeyFixture.valid).Count + @($routerKeyFixture.invalid).Count
        fork_runtimes     = @($manifest.runtimes | Where-Object { (Get-V2RuntimeVariant -Runtime $_) -eq 'fork' }).Count
        valid             = $true
    } | ConvertTo-Json -Depth 3
}

# Reaching here means every check passed (errors stop the script). The last native call above is
# an expected-to-fail negative test, so without this its exit code would become the script's under
# CI's pwsh wrapper, which exits with $LASTEXITCODE.
exit 0
