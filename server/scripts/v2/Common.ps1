Set-StrictMode -Version Latest

# Production artifact boundary helpers. Kept in their own file so Common.ps1
# stays about manifests and command generation, and dot-sourced here so every
# script that already loads Common.ps1 gets them without a second include.
. (Join-Path $PSScriptRoot 'Artifacts.ps1')
. (Join-Path $PSScriptRoot 'Release.ps1')
. (Join-Path $PSScriptRoot 'Deployment.ps1')

function Get-V2RepoRoot {
    return (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
}

function Read-V2Manifest {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Path
    )

    $resolved = (Resolve-Path -LiteralPath $Path -ErrorAction Stop).Path
    try {
        # models.yaml deliberately uses JSON serialization. JSON is valid YAML 1.2 and
        # gives Windows/PowerShell a dependency-free, deterministic parser.
        $manifest = Get-Content -LiteralPath $resolved -Raw -Encoding UTF8 | ConvertFrom-Json
    }
    catch {
        throw "Manifest is not valid JSON-compatible YAML: $resolved. $($_.Exception.Message)"
    }

    return $manifest
}

# Reads an optional manifest property without tripping Set-StrictMode. Every
# tuning field added after schema_version 1 shipped is optional, so absence must
# be indistinguishable from the historical default at the call site.
function Get-V2ModelSetting {
    param(
        [Parameter(Mandatory = $true)]
        [object]$Model,

        [Parameter(Mandatory = $true)]
        [string]$Name,

        $Default = $null
    )

    $property = $Model.PSObject.Properties[$Name]
    if ($null -eq $property -or $null -eq $property.Value) {
        return $Default
    }
    return $property.Value
}

# Distinguishes "the manifest declared this" from "the manifest left it to the
# runtime". For a boolean the difference is invisible to Get-V2ModelSetting - a
# declared $false and an absent field both read as $false - and it is exactly the
# difference that matters for a runtime whose shipped default is $true.
function Test-V2ModelSettingDeclared {
    param(
        [Parameter(Mandatory = $true)]
        [object]$Model,

        [Parameter(Mandatory = $true)]
        [string]$Name
    )

    $property = $Model.PSObject.Properties[$Name]
    return ($null -ne $property -and $null -ne $property.Value)
}

# Runtimes without an explicit variant are upstream release builds, which is what
# every entry predating fork support is. Reading the default here keeps the two
# pinned baseline runtimes untouched.
function Get-V2RuntimeVariant {
    param(
        [Parameter(Mandatory = $true)]
        [object]$Runtime
    )

    $property = $Runtime.PSObject.Properties['variant']
    if ($null -eq $property -or [string]::IsNullOrWhiteSpace([string]$property.Value)) {
        return 'upstream'
    }
    return [string]$property.Value
}

# Prerequisites, firewall policy, generated commands and the release inventory
# must cover the same executables, including those used only by private keys.
function Get-V2RuntimeIds {
    param([Parameter(Mandatory = $true)][AllowEmptyCollection()][object[]]$Models)

    $ids = foreach ($entry in $Models) {
        [string]$entry.runtime
        foreach ($placement in @(Get-V2ModelSetting -Model $entry -Name 'placements' -Default @())) {
            foreach ($variant in @(Get-V2ModelSetting -Model $placement -Name 'variants' -Default @())) {
                if (Test-V2ModelSettingDeclared -Model $variant -Name 'runtime') {
                    [string]$variant.runtime
                }
            }
        }
    }
    $ids | Sort-Object -Unique
}

function Assert-V2PlacementRuntimes {
    param(
        [Parameter(Mandatory = $true)][object]$Model,
        [Parameter(Mandatory = $true)][hashtable]$Runtimes
    )

    $base = $Runtimes[$Model.runtime]
    foreach ($tier in @(Get-V2ModelSetting -Model $Model -Name 'placements' -Default @())) {
        foreach ($variant in @(Get-V2ModelSetting -Model $tier -Name 'variants' -Default @())) {
            if (-not (Test-V2ModelSettingDeclared -Model $variant -Name 'runtime')) { continue }
            $key = Get-V2PlacementRouterKey -Id $Model.id -Name $tier.name -Variant $variant.name
            $id = [string]$variant.runtime
            $other = $Runtimes[$id]
            if ($null -eq $other -or $other.id -cne $id) { throw "$key references unknown runtime '$id'." }
            if ($other.state -notin @('candidate', 'qualified', 'enabled') -or
                ($Model.deployments -contains 'final' -and $other.state -eq 'candidate')) {
                throw "$key cannot use runtime '$id' in state '$($other.state)' in this deployment."
            }
            # A private key must never bypass the provenance and qualification
            # rules for source builds or silently inherit another GPU's budget.
            if ((Get-V2RuntimeVariant -Runtime $base) -ne 'upstream' -or
                (Get-V2RuntimeVariant -Runtime $other) -ne 'upstream' -or
                $other.engine -cne $base.engine -or $other.artifact.path -eq $base.artifact.path -or
                -not (Test-V2ModelSettingDeclared -Model $other -Name 'source') -or
                $other.source.archive_sha256 -notmatch '^[A-Fa-f0-9]{64}$') {
                throw "$key requires a separately pinned release runtime."
            }
            foreach ($field in @('backend', 'gpu', 'selector', 'vram_mib', 'usable_vram_mib', 'variant_vram_limit_mib')) {
                $expected = Get-V2ModelSetting -Model $base.device -Name $field
                if ($null -eq $expected -or (Get-V2ModelSetting -Model $other.device -Name $field) -cne $expected) {
                    throw "$key runtime '$id' must match the base device.$field."
                }
            }
            $hip = [string](Get-V2ModelSetting -Model $base.environment -Name 'HIP_VISIBLE_DEVICES')
            if (-not $hip -or (Get-V2ModelSetting -Model $other.environment -Name 'HIP_VISIBLE_DEVICES') -cne $hip) {
                throw "$key runtime '$id' must match the base HIP_VISIBLE_DEVICES."
            }
        }
    }
}

# Settings a fork runtime ships with a different default than the upstream
# baseline. Leaving any of them absent does not reproduce the baseline - it
# silently enables a fork behaviour - so a fork profile has to state each one and
# a comparison against upstream stays a comparison of one variable.
#
# The list is not guesswork: the fork provenance gate read these defaults out of
# the pinned commit. Its tooling was retired on 2026-12-09, with no fork runtime
# left in the manifest; it is kept in the history under archive/server/fork-gate.
$script:V2ForkPinnedSettings = @(
    'context_shift',
    'kv_unified',
    'cache_ram_mib',
    'cache_idle_slots',
    'ctx_checkpoints',
    'checkpoint_min_step'
)

# --------------------------------------------------------------------------
# Generation budget contract
# --------------------------------------------------------------------------
# One rule, three callers: the manifest validator, the qualification runner, and
# any diagnostic that wants to know what a profile will actually be allowed to
# emit. A profile states a generation ceiling (n_predict) and, optionally, how
# much of that ceiling thinking may consume (reasoning_budget). What is left is
# the answer reserve, and an answer reserve that is too small produces an empty
# `content` field that a grader reads as broken code rather than as an
# exhausted budget.
#
# The floor is deliberately not a fraction of the ceiling. A profile that
# reserves 8192 answer tokens can write any fixture in this repository; one that
# reserves 10% of 32768 cannot, and would pass a proportional rule.
$script:V2MinimumAnswerReserve = 8192

function Get-V2MinimumAnswerReserve {
    <#
    .SYNOPSIS
    Answer tokens a profile with a positive reasoning budget must keep for the answer.

    .DESCRIPTION
    Min() rather than a constant so a profile whose whole ceiling is below the
    floor is judged against its own ceiling instead of an unreachable target.
    #>
    param(
        [Parameter(Mandatory = $true)][int]$RequestCeiling
    )
    return [Math]::Min($script:V2MinimumAnswerReserve, $RequestCeiling)
}

function Test-V2AnswerReserve {
    <#
    .SYNOPSIS
    Reports whether a generation ceiling leaves a usable answer reserve after reasoning.

    .DESCRIPTION
    Returns a verdict object rather than throwing, so the manifest validator can
    phrase a manifest error and the qualification runner can phrase a
    command-line error from the same arithmetic.
    #>
    param(
        [Parameter(Mandatory = $true)][int]$RequestCeiling,
        [int]$ReasoningBudget = -1
    )

    $applies = ($ReasoningBudget -gt 0)
    $reserve = if ($applies) { $RequestCeiling - $ReasoningBudget } else { $null }
    $minimum = if ($applies) { Get-V2MinimumAnswerReserve -RequestCeiling $RequestCeiling } else { $null }
    return [pscustomobject]@{
        applies         = $applies
        request_ceiling = $RequestCeiling
        reasoning_budget = $(if ($applies) { $ReasoningBudget } else { $null })
        answer_reserve  = $reserve
        minimum_reserve = $minimum
        ok              = (-not $applies) -or ($reserve -ge $minimum)
    }
}

# The widest per-suite request default in scripts/v2/eval/qualify.py: the coding
# and hard suites ask for 8192, while tools, literal_tools, json and retention
# ask for 4096. A profile that declares no n_predict is benchmarked through those
# per-suite defaults, so a uniform explicit ceiling is classified against the
# widest of them -- the only one it can match without changing a suite's contract.
$script:V2WidestFixtureCeiling = 8192

function Get-V2EffectiveGenerationCeiling {
    <#
    .SYNOPSIS
    Tokens a run can actually generate, given what it requests and what the server serves.

    .DESCRIPTION
    llama-server stops at `n_predict` whatever `max_tokens` asks for, so a request
    ceiling above `n_predict` buys nothing. The number every budget rule has to be
    evaluated against is therefore the smaller of the two:

        effective_generation_ceiling = min(request_max_tokens, n_predict)

    0 on either side means "not stated": a request of 0 leaves the suites their
    own fixture defaults, and an `n_predict` of 0 means the profile declares none
    and the runtime's own unbounded default applies.
    #>
    param(
        [int]$RequestMaxTokens = 0,
        [int]$NPredict = 0
    )

    if ($NPredict -le 0) { return [Math]::Max($RequestMaxTokens, 0) }
    if ($RequestMaxTokens -le 0) { return $NPredict }
    return [Math]::Min($RequestMaxTokens, $NPredict)
}

function Get-V2BudgetProfile {
    <#
    .SYNOPSIS
    Names how a run's request ceiling relates to the contract the profile is served under.

    .DESCRIPTION
    A benchmark score is only a baseline when the run asked for what the
    deployment actually serves. Three states, and only the first is a baseline:

      deployment   the request is the served contract -- no override at all, a
                   ceiling derived from n_predict, or an explicit ceiling that
                   restates it exactly
      constrained  an explicit ceiling below the contract; a NO_ANSWER here may
                   be the benchmark cap rather than the model
      expanded     an explicit ceiling above the contract; the server still stops
                   at n_predict, so the surplus is not headroom, and a pass here
                   is not evidence about the deployed profile

    Classified on the ceiling that was *requested*, not on the effective one: an
    explicit 32768 against an n_predict of 8192 generates exactly what the
    deployment generates and is still not the deployment's own contract.
    #>
    param(
        [Parameter(Mandatory = $true)][ValidateSet('explicit', 'profile', 'fixture')][string]$Source,
        [int]$RequestMaxTokens = 0,
        [int]$NPredict = 0
    )

    if ($Source -ne 'explicit') { return 'deployment' }
    $contract = if ($NPredict -gt 0) { $NPredict } else { $script:V2WidestFixtureCeiling }
    if ($RequestMaxTokens -eq $contract) { return 'deployment' }
    if ($RequestMaxTokens -lt $contract) { return 'constrained' }
    return 'expanded'
}

function Resolve-V2QualificationRequestBudget {
    <#
    .SYNOPSIS
    Resolves the HTTP `max_tokens` one qualification run requests, and what it can actually generate.

    .DESCRIPTION
    The defect this exists to prevent: a profile can tell llama-server to spend
    up to `reasoning_budget` tokens thinking inside an `n_predict` ceiling, while
    the benchmark's own HTTP request caps generation far below that ceiling. The
    server then never gets the chance to honour the contract being measured, and
    the run reports NO_ANSWER for a budget the deployment would never impose.

    Precedence for the requested ceiling, highest first:

      explicit   an operator passed -MaxTokens; the operator wins, always
      profile    the profile declares a positive n_predict, which IS the
                 generation contract the deployment serves
      fixture    neither; each suite keeps the per-fixture default it has
                 always used, and this function returns 0 to say so

    The requested ceiling is not the ceiling that applies. The server stops at
    `n_predict` regardless, so every budget rule is evaluated against

        effective_generation_ceiling = min(request_max_tokens, n_predict)

    and an explicit -MaxTokens above the profile's n_predict is arithmetic rather
    than headroom: -NPredict 8192 -MaxTokens 32768 -ReasoningBudget 24576 leaves
    the answer -16384 tokens and is refused, exactly as -MaxTokens 8192 would be.

    `budget_profile` states, separately from the arithmetic, whether the run
    represents the profile as served (`deployment`) or measures something else
    (`constrained` / `expanded`). Only `deployment` is a baseline.

    `Diagnostic` names the one legitimate reason to run a ceiling that cannot
    hold the profile's own answer reserve -- deliberately measuring a constrained
    request -- and it must be asked for by name. Without it an impossible
    combination is refused here, before a model is loaded.
    #>
    param(
        [int]$ExplicitMaxTokens = 0,
        [int]$NPredict = 0,
        [int]$ReasoningBudget = -1,
        [switch]$Diagnostic
    )

    if ($ExplicitMaxTokens -gt 0) {
        $requested = $ExplicitMaxTokens
        $source = 'explicit'
    }
    elseif ($NPredict -gt 0) {
        $requested = $NPredict
        $source = 'profile'
    }
    else {
        $requested = 0
        $source = 'fixture'
    }

    $effective = Get-V2EffectiveGenerationCeiling -RequestMaxTokens $requested -NPredict $NPredict
    $budgetProfile = Get-V2BudgetProfile -Source $source -RequestMaxTokens $requested -NPredict $NPredict

    # A fixture default is per-suite and not known here, so the invariant cannot
    # be evaluated against it. It is still worth refusing the one shape that is
    # wrong regardless of which fixture default applies: a reasoning budget that
    # leaves less than the minimum answer reserve the contract requires.
    $ceilingForCheck = if ($effective -gt 0) { $effective } else { $script:V2MinimumAnswerReserve }
    $verdict = Test-V2AnswerReserve -RequestCeiling $ceilingForCheck -ReasoningBudget $ReasoningBudget

    if (-not $verdict.ok -and -not $Diagnostic) {
        $where = if ($source -eq 'fixture') {
            "the fixture default ceiling of $ceilingForCheck tokens"
        }
        elseif ($effective -lt $requested) {
            "an effective generation ceiling of $effective tokens (the request asks for $requested, " +
            "but the profile's n_predict of $NPredict is all the server will emit)"
        }
        else {
            "the $source request ceiling of $effective tokens"
        }
        throw ("A reasoning_budget of $ReasoningBudget leaves $($verdict.answer_reserve) answer tokens under $where; " +
            "at least $($verdict.minimum_reserve) are required. Raise the request ceiling, lower the reasoning budget, " +
            'or pass -ConstrainedRequestBudgetDiagnostic to measure the constrained cap on purpose.')
    }

    return [pscustomobject]@{
        max_tokens                   = $requested
        request_max_tokens           = $(if ($requested -gt 0) { $requested } else { $null })
        n_predict                    = $(if ($NPredict -gt 0) { $NPredict } else { $null })
        effective_generation_ceiling = $(if ($effective -gt 0) { $effective } else { $null })
        budget_profile               = $budgetProfile
        source                       = $source
        reasoning_budget             = $(if ($ReasoningBudget -gt 0) { $ReasoningBudget } else { $null })
        answer_reserve               = $verdict.answer_reserve
        minimum_answer_reserve       = $verdict.minimum_reserve
        reserve_ok                   = [bool]$verdict.ok
        diagnostic                   = [bool]$Diagnostic
    }
}

function Assert-V2ManifestSemantics {
    param(
        [Parameter(Mandatory = $true)]
        [object]$Manifest
    )

    if ($Manifest.schema_version -ne 1) {
        throw "Unsupported manifest schema_version '$($Manifest.schema_version)'. Expected 1."
    }
    if ($Manifest.provider.max_loaded_models -ne 1) {
        throw "provider.max_loaded_models must remain 1 for v2."
    }
    foreach ($field in @('archive_sha256', 'executable_sha256')) {
        if ($Manifest.dependencies.llama_swap.$field -notmatch '^[A-Fa-f0-9]{64}$') {
            throw "dependencies.llama_swap.$field is not a valid SHA-256."
        }
    }

    $runtimeIds = @{}
    foreach ($runtime in @($Manifest.runtimes)) {
        if ($runtimeIds.ContainsKey($runtime.id)) {
            throw "Duplicate runtime id '$($runtime.id)'."
        }
        $runtimeIds[$runtime.id] = $runtime
        if ($runtime.artifact.sha256 -notmatch '^[A-Fa-f0-9]{64}$') {
            throw "Runtime '$($runtime.id)' has an invalid SHA-256."
        }

        $device = Get-V2ModelSetting -Model $runtime -Name 'device'
        if ($null -ne $device) {
            $variantLimit = Get-V2ModelSetting -Model $device -Name 'variant_vram_limit_mib'
            $usable = Get-V2ModelSetting -Model $device -Name 'usable_vram_mib'
            if ($null -ne $variantLimit -and ([int]$variantLimit -le 0 -or [int]$variantLimit -gt [int]$usable)) {
                throw "Runtime '$($runtime.id)' variant_vram_limit_mib must be positive and within usable_vram_mib."
            }
        }

        # Provenance rules. The JSON Schema already refuses a fork without
        # provenance and a revision that is not a full commit; these restate the
        # two invariants that decide whether a runtime is identifiable at all,
        # with an error an operator can act on.
        $variant = Get-V2RuntimeVariant -Runtime $runtime
        $provenance = $runtime.PSObject.Properties['provenance']
        if ($variant -eq 'fork') {
            if ($null -eq $provenance -or $null -eq $provenance.Value) {
                throw "Runtime '$($runtime.id)' is a fork and must declare provenance; a fork build has no release identity to fall back on."
            }
            $revision = [string]$provenance.Value.source_revision
            if ($revision -notmatch '^[0-9a-f]{40}$') {
                throw "Runtime '$($runtime.id)' pins source_revision '$revision'; a runtime is identified by an exact commit, never by master, main, latest, HEAD, or an abbreviation."
            }
            if ([string]$runtime.build_commit -notlike "$($revision.Substring(0, 8))*") {
                throw "Runtime '$($runtime.id)' reports build_commit '$($runtime.build_commit)', which does not begin the pinned source_revision '$revision'."
            }
        }
        elseif ($null -ne $provenance -and $null -ne $provenance.Value) {
            throw "Runtime '$($runtime.id)' declares provenance without variant 'fork'; provenance is what distinguishes a source build from an upstream release."
        }
    }

    # Sampling profiles are validated once, before any model refers to them, so a
    # bad range is reported against the profile that carries it.
    Assert-V2SamplingProfiles -Manifest $Manifest

    $modelIds = @{}
    foreach ($model in @($Manifest.models)) {
        if ($modelIds.ContainsKey($model.id)) {
            throw "Duplicate model id '$($model.id)'."
        }
        $modelIds[$model.id] = $model
        # <id>--<tier> is a llama-swap router key. A model id that already
        # contains the separator could collide with another model's tier key.
        if (([string]$model.id).Contains('--')) {
            throw "Model id '$($model.id)' contains '--', which is reserved as the separator in router keys (<id>--<tier>)."
        }
        if (-not $runtimeIds.ContainsKey($model.runtime)) {
            throw "Model '$($model.id)' references unknown runtime '$($model.runtime)'."
        }
        if ($model.artifact.sha256 -notmatch '^[A-Fa-f0-9]{64}$') {
            throw "Model '$($model.id)' has an invalid SHA-256."
        }
        if ($model.parallel -ne 1) {
            throw "Model '$($model.id)' must use parallel=1 in v2."
        }

        # Cross-field tuning rules. The JSON Schema owns everything expressible
        # per-field (types, ranges, the ubatch dead band); only relationships
        # between fields live here.
        $contextShift = [bool](Get-V2ModelSetting -Model $model -Name 'context_shift' -Default $true)
        $specDecoding = Get-V2ModelSetting -Model $model -Name 'spec_decoding'
        $moeOffload = Get-V2ModelSetting -Model $model -Name 'moe_offload'
        $tensorOverrides = @(Get-V2ModelSetting -Model $model -Name 'tensor_overrides' -Default @())
        $cacheRamMib = Get-V2ModelSetting -Model $model -Name 'cache_ram_mib'
        $peakVramGib = Get-V2ModelSetting -Model $model.resources -Name 'peak_vram_gib'
        $peakCommitGib = Get-V2ModelSetting -Model $model.resources -Name 'peak_commit_gib'
        $peakRamGib = Get-V2ModelSetting -Model $model.resources -Name 'peak_ram_gib'
        $maxOutputTokens = Get-V2ModelSetting -Model $model -Name 'max_output_tokens'
        $nPredict = Get-V2ModelSetting -Model $model -Name 'n_predict'
        $reasoningBudget = Get-V2ModelSetting -Model $model -Name 'reasoning_budget'
        $reasoningBudgetMessage = Get-V2ModelSetting -Model $model -Name 'reasoning_budget_message'
        $compactThresholdTokens = Get-V2ModelSetting -Model $model -Name 'compact_threshold_tokens'

        if ($null -ne $specDecoding -and $contextShift) {
            # llama.cpp asserts in the sampler when a speculative draft is
            # reconciled against a shifted context, and every model that ships an
            # MTP head is a recurrent hybrid that cannot be shifted anyway.
            throw "Model '$($model.id)' enables spec_decoding and must set context_shift=false."
        }

        if ($null -ne $specDecoding) {
            Assert-V2DraftMicrobatch -Spec $specDecoding -Batch $model.batch_size -Label $model.id
        }

        # --lazy-mode on reads table rows from the mapped file on demand; with the
        # weights copied into memory (none) or read through DirectIO (dio) there is no
        # mapping to read from, and llama.cpp refuses the combination at load.
        $lazyMode = [string](Get-V2ModelSetting -Model $model -Name 'lazy_mode' -Default '')
        $loadMode = [string](Get-V2ModelSetting -Model $model -Name 'load_mode' -Default '')
        if ($lazyMode -eq 'on' -and $loadMode -in @('none', 'dio')) {
            throw "Model '$($model.id)' sets lazy_mode=on with load_mode=$loadMode; on-demand reading needs load_mode mmap or auto."
        }

        # A model that claims to read images must load the projector that encodes
        # them: without --mmproj, llama-server answers every image with a 500, and
        # the edge would have let the request through (ADR 0029).
        $mmproj = Get-V2ModelSetting -Model $model -Name 'mmproj'
        $vision = [bool](Get-V2ModelSetting -Model $model.capabilities -Name 'vision' -Default $false)
        if ($vision -and $null -eq $mmproj) {
            throw "Model '$($model.id)' declares capabilities.vision without mmproj; the runtime cannot read images without the projector."
        }
        if ($null -ne $mmproj -and $mmproj.artifact.sha256 -notmatch '^[A-Fa-f0-9]{64}$') {
            throw "Model '$($model.id)' has an mmproj with an invalid SHA-256."
        }

        if ($null -ne $moeOffload) {
            $hasCpuAll = Test-V2ModelSettingDeclared -Model $moeOffload -Name 'cpu_all'
            $hasCpuLayers = Test-V2ModelSettingDeclared -Model $moeOffload -Name 'cpu_layers'
            if ($hasCpuAll -and $hasCpuLayers) {
                throw "Model '$($model.id)' declares moe_offload.cpu_all and moe_offload.cpu_layers; choose one MoE CPU placement mode."
            }
            if (-not $hasCpuAll -and -not $hasCpuLayers) {
                throw "Model '$($model.id)' declares moe_offload without cpu_all or cpu_layers."
            }
            if ($hasCpuLayers -and [int]$moeOffload.cpu_layers -lt 0) {
                throw "Model '$($model.id)' declares a negative moe_offload.cpu_layers."
            }
            $realMoeOffload = ($hasCpuAll -and [bool]$moeOffload.cpu_all) -or ($hasCpuLayers -and [int]$moeOffload.cpu_layers -gt 0)
            if ($realMoeOffload) {
                foreach ($field in @(
                        @{ Name = 'peak_vram_gib'; Value = $peakVramGib },
                        @{ Name = 'peak_commit_gib'; Value = $peakCommitGib },
                        @{ Name = 'peak_ram_gib'; Value = $peakRamGib })) {
                    if ($null -eq $field.Value) {
                        throw "Model '$($model.id)' declares real moe_offload without resources.$($field.Name); measure the MoE placement before offloading."
                    }
                }
            }
        }

        if ($tensorOverrides.Count -gt 0) {
            foreach ($field in @(
                    @{ Name = 'peak_vram_gib'; Value = $peakVramGib },
                    @{ Name = 'peak_commit_gib'; Value = $peakCommitGib },
                    @{ Name = 'peak_ram_gib'; Value = $peakRamGib })) {
                if ($null -eq $field.Value) {
                    throw "Model '$($model.id)' declares tensor_overrides without resources.$($field.Name); measure the split before offloading."
                }
            }
            foreach ($override in $tensorOverrides) {
                if ([string]$override.pattern -match '\s') {
                    throw "Model '$($model.id)' has a tensor_overrides pattern containing whitespace, which would split into separate llama-server arguments."
                }
                try {
                    [void][regex]::new([string]$override.pattern)
                }
                catch {
                    throw "Model '$($model.id)' has an invalid tensor_overrides regex '$($override.pattern)': $($_.Exception.Message)"
                }
            }
        }

        # Fork runtimes ship different defaults than the upstream baseline, so a
        # field left absent does not mean "behave like upstream" - it means
        # "behave like the fork". Requiring each one to be stated keeps the
        # upstream-versus-fork comparison a comparison of the runtime, which is
        # the only variable it is supposed to isolate.
        if ((Get-V2RuntimeVariant -Runtime $runtimeIds[$model.runtime]) -eq 'fork') {
            $unpinned = @($script:V2ForkPinnedSettings | Where-Object { -not (Test-V2ModelSettingDeclared -Model $model -Name $_) })
            if ($unpinned.Count -gt 0) {
                throw "Model '$($model.id)' runs on fork runtime '$($model.runtime)' and leaves $($unpinned -join ', ') to the fork's own defaults. State every one of them so the run differs from the upstream baseline only by the runtime."
            }
        }

        if ($null -ne $cacheRamMib -and [int]$cacheRamMib -gt 0 -and $null -eq $peakCommitGib) {
            # --cache-ram is charged against the Windows commit limit. Without a
            # measured peak the edge admission gate cannot see it at all.
            throw "Model '$($model.id)' declares cache_ram_mib without resources.peak_commit_gib; admission control cannot account for the prompt cache."
        }

        if ($null -ne $nPredict -and $null -ne $maxOutputTokens -and [int]$nPredict -lt [int]$maxOutputTokens) {
            throw "Model '$($model.id)' declares n_predict lower than max_output_tokens."
        }
        if ($null -ne $reasoningBudget -and $null -ne $nPredict -and [int]$reasoningBudget -gt 0 -and [int]$reasoningBudget -gt [int]$nPredict) {
            throw "Model '$($model.id)' declares reasoning_budget greater than n_predict."
        }
        if ($null -ne $reasoningBudgetMessage -and ($null -eq $reasoningBudget -or [int]$reasoningBudget -le 0)) {
            throw "Model '$($model.id)' declares reasoning_budget_message without a positive reasoning_budget."
        }
        if ($null -ne $reasoningBudget -and $null -ne $nPredict -and [int]$reasoningBudget -gt 0) {
            # Same arithmetic the qualification runner applies to its HTTP
            # request ceiling. Two copies of this rule would let a profile be
            # legal in the manifest and impossible on the wire, which is exactly
            # what the 2026-08-23 campaign measured on qwen38-27b-huge-256k.
            $verdict = Test-V2AnswerReserve -RequestCeiling ([int]$nPredict) -ReasoningBudget ([int]$reasoningBudget)
            if (-not $verdict.ok) {
                throw "Model '$($model.id)' leaves only $($verdict.answer_reserve) tokens after reasoning_budget; profiles with reasoning must reserve at least $($verdict.minimum_reserve) answer tokens."
            }
        }
        if ($null -ne $compactThresholdTokens -and $null -ne $maxOutputTokens) {
            if ([int]$compactThresholdTokens -ge [int]$model.context_tokens) {
                throw "Model '$($model.id)' declares compact_threshold_tokens greater than or equal to context_tokens."
            }
            if ([int]$compactThresholdTokens + [int]$maxOutputTokens -ge [int]$model.context_tokens) {
                throw "Model '$($model.id)' lets compact_threshold_tokens invade the max_output_tokens reserve."
            }
        }

        # Context tiers and the sampling/reasoning profile. Both are optional, and
        # a model that declares neither is not looked at again below.
        Assert-V2ModelPlacements -Model $model
        Assert-V2PlacementRuntimes -Model $model -Runtimes $runtimeIds
        Assert-V2ModelSamplingConfiguration -Manifest $Manifest -Model $model

        $deployments = @($model.deployments)
        if ($deployments.Count -gt 0) {
            if ($model.state -eq 'retired') {
                throw "Retired model '$($model.id)' cannot belong to a deployment."
            }

            $runtime = $runtimeIds[$model.runtime]
            if ($runtime.state -eq 'retired') {
                throw "Model '$($model.id)' cannot use retired runtime '$($runtime.id)' in a deployment."
            }
        }

        if ($deployments -contains 'final') {
            if ($model.state -notin @('qualified', 'enabled')) {
                throw "Model '$($model.id)' cannot enter final deployment while state is '$($model.state)'."
            }

            $runtime = $runtimeIds[$model.runtime]
            if ($runtime.state -notin @('qualified', 'enabled')) {
                throw "Model '$($model.id)' cannot enter final deployment with runtime '$($runtime.id)' in state '$($runtime.state)'."
            }

            # The JSON Schema permits null resource measurements while an
            # artifact is only a candidate. Promotion to final is stricter: all
            # three measured peaks must be present so admission control cannot
            # silently operate without a qualified capacity profile.
            foreach ($field in @('peak_vram_gib', 'peak_commit_gib', 'peak_ram_gib')) {
                $property = $model.resources.PSObject.Properties[$field]
                if ($null -eq $property -or $null -eq $property.Value) {
                    throw "Model '$($model.id)' cannot enter final deployment without resources.$field."
                }
            }
        }
    }

    if (-not $modelIds.ContainsKey($Manifest.provider.public_model)) {
        throw "provider.public_model references unknown model '$($Manifest.provider.public_model)'."
    }

    # The public model is what every harness resolves to, so an experimental
    # runtime cannot reach it by being selected for some other model. Adopting a
    # fork is deliberately a decision about one canary entry until the fork has
    # been through the promotion gates in docs/MODEL_PROMOTION.md.
    $publicModel = $modelIds[$Manifest.provider.public_model]
    $publicRuntime = $runtimeIds[$publicModel.runtime]
    if ((Get-V2RuntimeVariant -Runtime $publicRuntime) -eq 'fork' -and
        $publicRuntime.state -notin @('qualified', 'enabled')) {
        throw "provider.public_model '$($publicModel.id)' is served by fork runtime '$($publicRuntime.id)' in state '$($publicRuntime.state)'. Qualify the fork before it can serve the public model."
    }
}

# --------------------------------------------------------------------------
# Context tiers (placements) and per-model sampling/reasoning profiles
# --------------------------------------------------------------------------
# A model may declare placements[]: context tiers that all serve the same public
# model id. The model-level fields keep describing the largest non-experimental
# tier, so every consumer that predates tiers reads the same values it always
# did. A tier overrides only what it states. Each tier has a base key
# <id>--<name> (ADR 0024) and may add private variant keys (ADR 0031).

# Public tiers inherit the model runtime. Only a measured variant can select
# another pinned build of the same engine on the same physical adapter.
$script:V2PlacementOverlayFields = @(
    'cache_type_k', 'cache_type_v', 'ubatch_size', 'tensor_overrides', 'moe_offload', 'threads',
    'n_predict', 'reasoning_budget', 'compact_threshold_tokens', 'cache_ram_mib', 'ctx_checkpoints',
    'rope_scaling', 'rope_scale', 'yarn_orig_ctx'
)

# The widest window every GGUF in the roster was trained for (a 262144-token
# ceiling for gemma4, qwen35 and qwen35moe; gpt-oss is 131072 and is not served
# above it). Kept as one number on purpose: it is the simple form of the rule
# "serving above the trained context needs YaRN", not a per-file reading of the
# GGUF header.
$script:V2NativeContextTokens = 262144

$script:V2EffortLevels = @('low', 'medium', 'high', 'xhigh', 'max')

function Get-V2PlacementRouterKey {
    <#
    .SYNOPSIS
    The llama-swap model key for one context tier: <model id>--<tier name>.

    .DESCRIPTION
    Mirrored by internal/edge/placements.go and pinned by testdata/router-keys.json,
    which both test suites read. The key is itself a model id as far as llama-swap
    and the edge are concerned, so it has to satisfy the id pattern, and the
    separator is reserved: a model id that contains it is refused by
    Assert-V2ManifestSemantics, so two different (id, tier) pairs can never share
    a key.
    #>
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Id,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Name,
        [string]$Variant = ''
    )

    if ($Id -cnotmatch '^[a-z0-9][a-z0-9._-]{1,63}\z') {
        throw "Model id '$Id' is not a valid model id, so it cannot form a router key."
    }
    if ($Id.Contains('--')) {
        throw "Model id '$Id' contains '--', which is reserved as the separator in router keys (<id>--<tier>)."
    }
    if ($Name -cnotmatch '^[0-9]+k\z') {
        throw "Tier name '$Name' of model '$Id' is not a tier name (digits followed by k, for example 32k)."
    }
    $key = '{0}--{1}' -f $Id, $Name
    if ($Variant -cne '') {
        if ($Variant -cnotmatch '^[a-z][a-z0-9]{0,15}\z') { throw "Invalid placement variant '$Variant' for '$key'." }
        $key = "$key--$Variant"
    }
    if ($key.Length -gt 64) {
        throw "Router key '$key' is $($key.Length) characters; the id pattern allows 64."
    }
    if ($key -cnotmatch '^[a-z0-9][a-z0-9._-]{1,63}\z') {
        throw "Router key '$key' does not match the model id pattern."
    }
    return $key
}

function Set-V2ObjectProperty {
    param(
        [Parameter(Mandatory = $true)][object]$Object,
        [Parameter(Mandatory = $true)][string]$Name,
        [AllowNull()]$Value
    )

    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property) {
        $Object | Add-Member -NotePropertyName $Name -NotePropertyValue $Value
    }
    else {
        $property.Value = $Value
    }
}

function Get-V2ModelPlacements {
    <#
    .SYNOPSIS
    Overlays each declared placement on the model, one effective model per context tier.

    .DESCRIPTION
    Returns an empty array for a model without placements. This function
    enumerates public windows. Use Get-V2RouterPlacements for launch commands.
    Each result carries the tier name, its router key, whether it is experimental,
    and Model: a copy of the model whose context_tokens, resources and any
    overridden field are the tier's. Model.id stays the public id, so
    New-V2LlamaServerArguments emits --alias <public id> for every tier.

    The model is cloned through JSON, so a caller may mutate a result freely.
    #>
    param(
        [Parameter(Mandatory = $true)][object]$Model
    )

    $declared = Get-V2ModelSetting -Model $Model -Name 'placements'
    if ($null -eq $declared) {
        return @()
    }

    $result = [System.Collections.Generic.List[object]]::new()
    foreach ($placement in @($declared)) {
        $effective = $Model | ConvertTo-Json -Depth 20 | ConvertFrom-Json
        [void]$effective.PSObject.Properties.Remove('placements')
        [void]$effective.PSObject.Properties.Remove('preload_tier')
        Set-V2ObjectProperty -Object $effective -Name 'context_tokens' -Value ([int]$placement.context_tokens)
        foreach ($field in $script:V2PlacementOverlayFields) {
            if (Test-V2ModelSettingDeclared -Model $placement -Name $field) {
                $copy = ConvertTo-Json -InputObject $placement.$field -Depth 20 -Compress | ConvertFrom-Json
                Set-V2ObjectProperty -Object $effective -Name $field -Value $copy
            }
        }
        Set-V2ObjectProperty -Object $effective -Name 'resources' -Value $placement.resources
        $result.Add([pscustomobject]@{
                Name          = [string]$placement.name
                Variant       = ''
                RouterKey     = Get-V2PlacementRouterKey -Id ([string]$Model.id) -Name ([string]$placement.name)
                Experimental  = [bool](Get-V2ModelSetting -Model $placement -Name 'experimental' -Default $false)
                ContextTokens = [int]$placement.context_tokens
                Model         = $effective
            })
    }
    return $result.ToArray()
}

function Get-V2RouterPlacements {
    # Only the router needs multiple processes for the same public window.
    # Keep Get-V2ModelPlacements one-to-one with the public context tiers.
    param([Parameter(Mandatory = $true)][object]$Model)

    foreach ($tier in @(Get-V2ModelPlacements -Model $Model)) {
        $tier
        $raw = @($Model.placements | Where-Object { $_.name -ceq $tier.Name })[0]
        foreach ($variant in @(Get-V2ModelSetting -Model $raw -Name 'variants' -Default @())) {
            $effective = $tier.Model | ConvertTo-Json -Depth 20 | ConvertFrom-Json
            foreach ($field in @('runtime', 'ubatch_size', 'moe_offload', 'resources', 'spec_decoding', 'cache_ram_mib', 'threads')) {
                if (Test-V2ModelSettingDeclared -Model $variant -Name $field) {
                    $copy = ConvertTo-Json -InputObject $variant.$field -Depth 20 -Compress | ConvertFrom-Json
                    Set-V2ObjectProperty -Object $effective -Name $field -Value $copy
                }
            }
            if (Test-V2ModelSettingDeclared -Model $variant -Name 'mmproj_offload') {
                Set-V2ObjectProperty -Object $effective.mmproj -Name 'offload' -Value $variant.mmproj_offload
            }
            [pscustomobject]@{
                Name          = $tier.Name
                Variant       = [string]$variant.name
                RouterKey     = Get-V2PlacementRouterKey -Id $Model.id -Name $tier.Name -Variant $variant.name
                Experimental  = $tier.Experimental
                ContextTokens = $tier.ContextTokens
                Model         = $effective
            }
        }
    }
}

function Assert-V2DraftMicrobatch {
    param([Parameter(Mandatory = $true)][object]$Spec, [int]$Batch, [string]$Label)
    $size = Get-V2ModelSetting -Model $Spec -Name 'draft_n_ubatch'
    if ($null -ne $size -and ([int]$size -lt 1 -or [int]$size -gt $Batch -or ([int]$size -ge 65 -and [int]$size -le 256))) {
        throw "$Label has an invalid draft_n_ubatch."
    }
}

function Assert-V2PlacementVariants {
    param([Parameter(Mandatory = $true)][object]$Model, [Parameter(Mandatory = $true)][object]$Tier)

    if (-not (Test-V2ModelSettingDeclared -Model $Tier -Name 'variants')) { return }
    $label = "Model '$($Model.id)' placement '$($Tier.name)'"
    if ([bool](Get-V2ModelSetting -Model $Tier -Name 'experimental') -or @($Tier.variants).Count -notin (1..9)) {
        throw "$label requires a stable tier and one to nine variants."
    }
    $names = @{}
    foreach ($v in $Tier.variants) {
        if ([string]::IsNullOrEmpty($v.name) -or $names.ContainsKey($v.name)) { throw "$label has an empty or duplicate variant name." }
        $names[$v.name] = $true
        $key = Get-V2PlacementRouterKey -Id $Model.id -Name $Tier.name -Variant $v.name
        if ($v.resources.provenance -cne 'measured') { throw "$key requires measured resources." }
        foreach ($field in @('peak_vram_gib', 'peak_commit_gib', 'peak_ram_gib')) {
            if ([double](Get-V2ModelSetting -Model $v.resources -Name $field) -le 0) {
                throw "$key needs a positive resources.$field."
            }
        }
        $prefer = Get-V2ModelSetting -Model $v -Name 'prefer_for'
        if ($null -ne $prefer) {
            $low = [int](Get-V2ModelSetting -Model $prefer -Name 'min_prompt_tokens')
            $high = [int](Get-V2ModelSetting -Model $prefer -Name 'max_output_tokens')
            if ($low -lt 1 -or $high -lt 1 -or $low -gt ([int]$Tier.context_tokens - $high)) {
                throw "$key has invalid prefer_for."
            }
        }
        $ubatch = [int]$v.ubatch_size
        if ($ubatch -lt 1 -or $ubatch -gt [int]$Model.batch_size -or ($ubatch -ge 65 -and $ubatch -le 256)) {
            throw "$key has an invalid ubatch_size."
        }
        $threads = Get-V2ModelSetting -Model $v -Name 'threads'
        if ($null -ne $threads -and ([int]$threads -lt 1 -or [int]$threads -gt 256)) {
            throw "$key has invalid threads."
        }
        $cache = Get-V2ModelSetting -Model $v -Name 'cache_ram_mib'
        if ($null -ne $cache -and [int]$cache -lt 0) { throw "$key has invalid cache_ram_mib." }
        $layers = Get-V2ModelSetting -Model $v.moe_offload -Name 'cpu_layers'
        $all = Get-V2ModelSetting -Model $v.moe_offload -Name 'cpu_all'
        if (($null -ne $layers) -eq ($null -ne $all) -or [int]$layers -lt 0 -or ($null -ne $all -and -not $all)) {
            throw "$key has invalid moe_offload."
        }
        if ((Test-V2ModelSettingDeclared -Model $v -Name 'mmproj_offload') -and -not (Test-V2ModelSettingDeclared -Model $Model -Name 'mmproj')) {
            throw "$key overrides mmproj_offload without a projector."
        }
        $spec = Get-V2ModelSetting -Model $v -Name 'spec_decoding'
        if ($null -ne $spec -and ((Get-V2ModelSetting -Model $Model -Name 'context_shift' -Default $true) -or
                $spec.type -cne 'draft-mtp' -or [int]$spec.draft_n_max -notin (1..16))) {
            throw "$key requires valid spec_decoding and context_shift=false."
        }
        if ($null -ne $spec) { Assert-V2DraftMicrobatch -Spec $spec -Batch $Model.batch_size -Label $key }
    }
}

function Test-V2OffloadsToCpu {
    # True when part of the model lives outside VRAM for this (effective) model:
    # a real MoE offload or any tensor override. Mirrors the rule the model-level
    # checks apply, so a tier is held to the same standard as the model.
    param([Parameter(Mandatory = $true)][object]$Model)

    $moe = Get-V2ModelSetting -Model $Model -Name 'moe_offload'
    if ($null -ne $moe) {
        if ((Test-V2ModelSettingDeclared -Model $moe -Name 'cpu_all') -and [bool]$moe.cpu_all) { return $true }
        if ((Test-V2ModelSettingDeclared -Model $moe -Name 'cpu_layers') -and [int]$moe.cpu_layers -gt 0) { return $true }
    }
    return (@(Get-V2ModelSetting -Model $Model -Name 'tensor_overrides' -Default @()).Count -gt 0)
}

function Assert-V2EffortBudgetsFit {
    <#
    .SYNOPSIS
    Applies the answer-reserve rule to every effort level that is a token budget.

    .DESCRIPTION
    When reasoning_control.effort translates a level to a reasoning budget, each
    level is a reasoning_budget the server may be asked to honour, so each one has
    to leave the same minimum answer reserve the model-level reasoning_budget
    does. Evaluated against the n_predict of the model or tier given, because the
    ceiling differs per tier.
    #>
    param(
        [Parameter(Mandatory = $true)][object]$Model,
        [Parameter(Mandatory = $true)][string]$Label
    )

    $control = Get-V2ModelSetting -Model $Model -Name 'reasoning_control'
    if ($null -eq $control) { return }
    $effort = Get-V2ModelSetting -Model $control -Name 'effort'
    if ($null -eq $effort -or [string](Get-V2ModelSetting -Model $effort -Name 'via' -Default '') -ne 'reasoning_budget') { return }
    $nPredict = Get-V2ModelSetting -Model $Model -Name 'n_predict'
    if ($null -eq $nPredict -or [int]$nPredict -le 0) { return }

    foreach ($level in $effort.levels.PSObject.Properties) {
        # A level that is not a number is refused, with a better message, by
        # Assert-V2ModelSamplingConfiguration; it has no budget to check here.
        if ($level.Value -is [string] -or $level.Value -is [bool] -or $level.Value -isnot [ValueType]) { continue }
        $budget = [int]$level.Value
        if ($budget -gt [int]$nPredict) {
            throw "$Label declares effort level '$($level.Name)' with a reasoning budget of $budget, greater than n_predict $nPredict."
        }
        $verdict = Test-V2AnswerReserve -RequestCeiling ([int]$nPredict) -ReasoningBudget $budget
        if (-not $verdict.ok) {
            throw "$Label leaves only $($verdict.answer_reserve) answer tokens after the '$($level.Name)' effort budget of $budget (n_predict $nPredict); effort levels must reserve at least $($verdict.minimum_reserve) answer tokens."
        }
    }
}

function Assert-V2ModelPlacements {
    param(
        [Parameter(Mandatory = $true)][object]$Model
    )

    $declared = Get-V2ModelSetting -Model $Model -Name 'placements'
    $preload = Get-V2ModelSetting -Model $Model -Name 'preload_tier'
    if ($null -eq $declared) {
        if ($null -ne $preload) { throw "Model '$($Model.id)' declares preload_tier without placements." }
        return
    }

    $id = [string]$Model.id
    $tiers = @($declared)
    if ($tiers.Count -lt 2) {
        throw "Model '$id' declares $($tiers.Count) placement(s); context tiers need at least 2. A single window is the model-level context_tokens."
    }

    # Shape of the tier list: unique names, each equal to context/1024 + 'k',
    # strictly ascending.
    $seen = @{}
    $previous = [int64]0
    foreach ($tier in $tiers) {
        $name = [string]$tier.name
        $context = [int64]$tier.context_tokens
        if ($seen.ContainsKey($name)) {
            throw "Model '$id' declares placement name '$name' twice."
        }
        $seen[$name] = $true
        if (($context % 1024) -ne 0 -or $name -cne ('{0}k' -f [int64]($context / 1024))) {
            throw "Model '$id' placement '$name' does not match its context_tokens $context; the name must be context_tokens / 1024 followed by k."
        }
        if ($context -le $previous) {
            throw "Model '$id' placements must be sorted by ascending context_tokens; '$name' ($context) does not follow $previous."
        }
        Assert-V2PlacementVariants -Model $Model -Tier $tier
        $previous = $context
    }

    $stable = @($tiers | Where-Object { -not [bool](Get-V2ModelSetting -Model $_ -Name 'experimental' -Default $false) })
    if ($stable.Count -eq 0) {
        throw "Model '$id' declares only experimental placements; at least one non-experimental tier must exist."
    }
    if ($null -ne $preload -and $preload -cnotin @($stable | ForEach-Object { $_.name })) {
        throw "Model '$id' preload_tier must name a stable placement."
    }
    $top = $stable[$stable.Count - 1]
    if ([int64]$Model.context_tokens -ne [int64]$top.context_tokens) {
        throw "Model '$id' context_tokens $($Model.context_tokens) must equal its largest non-experimental placement '$($top.name)' ($($top.context_tokens))."
    }
    # The model-level resources describe that same tier, so they must agree with
    # what the tier declares or two parts of one manifest quote two envelopes.
    foreach ($field in @('peak_vram_gib', 'peak_commit_gib', 'peak_ram_gib')) {
        $modelValue = Get-V2ModelSetting -Model $Model.resources -Name $field
        $tierValue = Get-V2ModelSetting -Model $top.resources -Name $field
        $same = ($null -eq $modelValue -and $null -eq $tierValue) -or
            ($null -ne $modelValue -and $null -ne $tierValue -and [double]$modelValue -eq [double]$tierValue)
        if (-not $same) {
            throw "Model '$id' resources.$field disagrees with its largest non-experimental placement '$($top.name)'; the model-level resources describe that tier."
        }
    }

    # Per-tier rules, against the tier as it will actually be launched.
    $baseKv = '{0}/{1}' -f (Get-V2ModelSetting -Model $Model -Name 'cache_type_k' -Default ''), (Get-V2ModelSetting -Model $Model -Name 'cache_type_v' -Default '')
    foreach ($tier in @(Get-V2ModelPlacements -Model $Model)) {
        $effective = $tier.Model
        $label = "Model '$id' placement '$($tier.Name)'"
        $raw = @($tiers | Where-Object { [string]$_.name -eq $tier.Name })[0]
        $context = [int64]$tier.ContextTokens
        $maxOutput = Get-V2ModelSetting -Model $effective -Name 'max_output_tokens'
        $nPredict = Get-V2ModelSetting -Model $effective -Name 'n_predict'
        $reasoningBudget = Get-V2ModelSetting -Model $effective -Name 'reasoning_budget'
        $compact = Get-V2ModelSetting -Model $effective -Name 'compact_threshold_tokens'

        if ($null -ne $nPredict -and $null -ne $maxOutput -and [int]$nPredict -lt [int]$maxOutput) {
            throw "$label declares n_predict lower than max_output_tokens."
        }
        if ($null -ne $reasoningBudget -and $null -ne $nPredict -and [int]$reasoningBudget -gt 0 -and [int]$reasoningBudget -gt [int]$nPredict) {
            throw "$label declares reasoning_budget greater than n_predict."
        }
        if ($null -ne $reasoningBudget -and $null -ne $nPredict -and [int]$reasoningBudget -gt 0) {
            $verdict = Test-V2AnswerReserve -RequestCeiling ([int]$nPredict) -ReasoningBudget ([int]$reasoningBudget)
            if (-not $verdict.ok) {
                throw "$label leaves only $($verdict.answer_reserve) tokens after reasoning_budget; profiles with reasoning must reserve at least $($verdict.minimum_reserve) answer tokens."
            }
        }
        Assert-V2EffortBudgetsFit -Model $effective -Label $label

        if ($null -ne $compact) {
            if ([int64]$compact -ge $context) {
                throw "$label declares compact_threshold_tokens greater than or equal to its context_tokens."
            }
            if ($null -ne $maxOutput -and ([int64]$compact + [int64]$maxOutput) -ge $context) {
                throw "$label lets compact_threshold_tokens invade the max_output_tokens reserve."
            }
        }

        # A tier that moves weights off the GPU, or reserves host cache, is only
        # admissible with a declared envelope, exactly as at model level.
        if (Test-V2OffloadsToCpu -Model $effective) {
            foreach ($field in @('peak_vram_gib', 'peak_commit_gib', 'peak_ram_gib')) {
                if ($null -eq (Get-V2ModelSetting -Model $tier.Model.resources -Name $field)) {
                    throw "$label offloads weights to the CPU without resources.$field; state the envelope (estimated is allowed) before offloading."
                }
            }
        }
        $cacheRam = Get-V2ModelSetting -Model $effective -Name 'cache_ram_mib'
        if ($null -ne $cacheRam -and [int]$cacheRam -gt 0 -and $null -eq (Get-V2ModelSetting -Model $tier.Model.resources -Name 'peak_commit_gib')) {
            throw "$label declares cache_ram_mib without resources.peak_commit_gib; admission control cannot account for the prompt cache."
        }
        if (Test-V2ModelSettingDeclared -Model $raw -Name 'tensor_overrides') {
            foreach ($override in @($raw.tensor_overrides)) {
                if ([string]$override.pattern -match '\s') {
                    throw "$label has a tensor_overrides pattern containing whitespace, which would split into separate llama-server arguments."
                }
                try { [void][regex]::new([string]$override.pattern) }
                catch { throw "$label has an invalid tensor_overrides regex '$($override.pattern)': $($_.Exception.Message)" }
            }
        }

        # YaRN: the three fields travel together, and a tier above the trained
        # context cannot be served without them.
        $rope = [string](Get-V2ModelSetting -Model $effective -Name 'rope_scaling' -Default '')
        $ropeScale = Get-V2ModelSetting -Model $effective -Name 'rope_scale'
        $yarnOrig = Get-V2ModelSetting -Model $effective -Name 'yarn_orig_ctx'
        if ($rope -ne '') {
            if ($null -eq $ropeScale -or $null -eq $yarnOrig) {
                throw "$label sets rope_scaling without both rope_scale and yarn_orig_ctx."
            }
        }
        elseif ($null -ne $ropeScale -or $null -ne $yarnOrig) {
            throw "$label sets rope_scale or yarn_orig_ctx without rope_scaling."
        }
        # A model trained wider than the roster default (Qwen 4: 1048576 natively)
        # says so in native_context_tokens; the rest keep the roster-wide figure.
        $native = [int64](Get-V2ModelSetting -Model $tier.Model -Name 'native_context_tokens' -Default $script:V2NativeContextTokens)
        if ($tier.Experimental -and $context -gt $native -and $rope -eq '') {
            throw "$label is experimental at $context tokens, above the trained context of $native, and must set rope_scaling (yarn) with rope_scale and yarn_orig_ctx."
        }

        $tierKv = '{0}/{1}' -f (Get-V2ModelSetting -Model $effective -Name 'cache_type_k' -Default ''), (Get-V2ModelSetting -Model $effective -Name 'cache_type_v' -Default '')
        if ($tierKv -ne $baseKv) {
            Write-Warning "$label uses KV cache types $tierKv while the model-level tier uses $baseKv; a tier change then cannot restore a saved slot."
        }
    }
}

function Get-V2SamplingValueError {
    # $null when the value is legal for the sampling field, otherwise what is
    # wrong with it. Ranges are the contract ranges (CONTRATO-PERFIS.md) and the
    # ones config/models.schema.json declares for sampling_set.
    param(
        [Parameter(Mandatory = $true)][string]$Field,
        $Value
    )

    if ($null -eq $Value -or $Value -is [bool] -or $Value -isnot [ValueType]) {
        return 'must be a number'
    }
    $number = [double]$Value
    switch ($Field) {
        'temperature' { if ($number -lt 0 -or $number -gt 2) { return 'must be within 0..2' } }
        'top_p' { if ($number -le 0 -or $number -gt 1) { return 'must be above 0 and at most 1' } }
        'top_k' { if ($number -lt 0 -or $number -gt 200 -or $number -ne [Math]::Floor($number)) { return 'must be an integer within 0..200' } }
        'min_p' { if ($number -lt 0 -or $number -gt 1) { return 'must be within 0..1' } }
        'presence_penalty' { if ($number -lt -2 -or $number -gt 2) { return 'must be within -2..2' } }
        'repeat_penalty' { if ($number -lt 0.5 -or $number -gt 2) { return 'must be within 0.5..2' } }
        default { return 'is not a sampling field' }
    }
    return $null
}

function Assert-V2EffortLists {
    param(
        [Parameter(Mandatory = $true)][object]$Lists,
        [Parameter(Mandatory = $true)][string]$Label
    )

    $selectable = @(Get-V2ModelSetting -Model $Lists -Name 'selectable' -Default @())
    $experimental = @(Get-V2ModelSetting -Model $Lists -Name 'experimental' -Default @())
    $default = [string](Get-V2ModelSetting -Model $Lists -Name 'default' -Default '')
    foreach ($level in @($default) + $selectable + $experimental) {
        if ($script:V2EffortLevels -cnotcontains [string]$level) {
            throw "$Label names effort level '$level', which is not one of $($script:V2EffortLevels -join ', ')."
        }
    }
    if ($selectable.Count -eq 0) {
        throw "$Label declares no selectable effort level."
    }
    if ($selectable -cnotcontains $default) {
        throw "$Label has effort default '$default' outside its selectable levels ($($selectable -join ', '))."
    }
    foreach ($level in $selectable) {
        if ($experimental -ccontains $level) {
            throw "$Label lists effort level '$level' as both selectable and experimental."
        }
    }
}

function Assert-V2SamplingProfiles {
    param(
        [Parameter(Mandatory = $true)][object]$Manifest
    )

    $profiles = Get-V2ModelSetting -Model $Manifest -Name 'sampling_profiles'
    if ($null -eq $profiles) { return }

    foreach ($entry in $profiles.PSObject.Properties) {
        $name = $entry.Name
        $profile = $entry.Value
        $sets = Get-V2ModelSetting -Model $profile -Name 'sets'
        $modes = Get-V2ModelSetting -Model $profile -Name 'modes'
        if ($null -eq $sets -or @($sets.PSObject.Properties).Count -eq 0) {
            throw "Sampling profile '$name' declares no sets."
        }
        if ($null -eq $modes -or @($modes.PSObject.Properties).Count -eq 0) {
            throw "Sampling profile '$name' declares no modes."
        }
        foreach ($set in $sets.PSObject.Properties) {
            foreach ($field in $set.Value.PSObject.Properties) {
                $problem = Get-V2SamplingValueError -Field $field.Name -Value $field.Value
                if ($null -ne $problem) {
                    throw "Sampling profile '$name' set '$($set.Name)': $($field.Name) $problem (got '$($field.Value)')."
                }
            }
        }
        foreach ($modeEntry in $modes.PSObject.Properties) {
            $mode = $modeEntry.Value
            $label = "Sampling profile '$name' mode '$($modeEntry.Name)'"
            if ($modeEntry.Name -cnotin @('chat', 'agent')) {
                throw "$label is not a mode; the modes are chat and agent."
            }
            foreach ($setField in @('set', 'set_when_thinking_off')) {
                $setName = Get-V2ModelSetting -Model $mode -Name $setField
                if ($null -ne $setName -and $null -eq $sets.PSObject.Properties[[string]$setName]) {
                    throw "$label references unknown set '$setName' in $setField."
                }
            }
            if ($null -eq (Get-V2ModelSetting -Model $mode -Name 'set')) {
                throw "$label declares no set."
            }
            if ([string](Get-V2ModelSetting -Model $mode -Name 'thinking' -Default '') -cnotin @('on', 'off')) {
                throw "$label must declare thinking as on or off."
            }
            $maxTokens = Get-V2ModelSetting -Model $mode -Name 'max_tokens'
            if ($null -ne $maxTokens -and [int64]$maxTokens -lt 1) {
                throw "$label declares max_tokens below 1."
            }
            $effort = Get-V2ModelSetting -Model $mode -Name 'effort'
            if ($null -eq $effort) {
                throw "$label declares no effort lists."
            }
            Assert-V2EffortLists -Lists $effort -Label $label
        }
    }
}

function Assert-V2ModelSamplingConfiguration {
    param(
        [Parameter(Mandatory = $true)][object]$Manifest,
        [Parameter(Mandatory = $true)][object]$Model
    )

    $profileName = Get-V2ModelSetting -Model $Model -Name 'sampling_profile'
    $control = Get-V2ModelSetting -Model $Model -Name 'reasoning_control'
    $policy = Get-V2ModelSetting -Model $Model -Name 'effort_policy'
    if ($null -eq $profileName -and $null -eq $control -and $null -eq $policy) { return }

    $id = [string]$Model.id
    if ($null -ne $policy -and $null -eq $profileName) {
        throw "Model '$id' declares effort_policy without a sampling_profile to override."
    }

    # How thinking and effort reach the model.
    $levelKeys = @()
    $effortVia = 'none'
    $thinkingVia = 'none'
    if ($null -ne $control) {
        $thinking = $control.thinking
        $thinkingVia = [string]$thinking.via
        $thinkingKey = Get-V2ModelSetting -Model $thinking -Name 'key'
        if ($thinkingVia -eq 'chat_template_kwargs' -and [string]::IsNullOrWhiteSpace([string]$thinkingKey)) {
            throw "Model '$id' reasoning_control.thinking uses chat_template_kwargs without a key."
        }
        if ($thinkingVia -eq 'none' -and $null -ne $thinkingKey) {
            throw "Model '$id' reasoning_control.thinking is none but names a key."
        }

        $effort = $control.effort
        $effortVia = [string]$effort.via
        $effortKey = Get-V2ModelSetting -Model $effort -Name 'key'
        $levels = Get-V2ModelSetting -Model $effort -Name 'levels'
        switch ($effortVia) {
            'chat_template_kwargs' {
                if ([string]::IsNullOrWhiteSpace([string]$effortKey) -or $null -eq $levels) {
                    throw "Model '$id' reasoning_control.effort uses chat_template_kwargs and needs a key and levels."
                }
            }
            # The effort as a top-level request field (Qwen 4: reasoning_effort). llama.cpp
            # answers 500 when that field travels only inside chat_template_kwargs.
            'top_level' {
                if ([string]::IsNullOrWhiteSpace([string]$effortKey) -or $null -eq $levels) {
                    throw "Model '$id' reasoning_control.effort uses top_level and needs a key and levels."
                }
            }
            'reasoning_budget' {
                if ($null -eq $levels) {
                    throw "Model '$id' reasoning_control.effort uses reasoning_budget and needs levels."
                }
                if ($null -ne $effortKey) {
                    throw "Model '$id' reasoning_control.effort uses reasoning_budget and must not name a key."
                }
            }
            'none' {
                if ($null -ne $levels -or $null -ne $effortKey) {
                    throw "Model '$id' reasoning_control.effort is none but declares a key or levels."
                }
            }
            default { throw "Model '$id' reasoning_control.effort.via '$effortVia' is not chat_template_kwargs, top_level, reasoning_budget or none." }
        }
        if ($null -ne $levels) {
            foreach ($level in $levels.PSObject.Properties) {
                if ($script:V2EffortLevels -cnotcontains $level.Name) {
                    throw "Model '$id' reasoning_control.effort declares unknown level '$($level.Name)'."
                }
                if ($effortVia -eq 'reasoning_budget') {
                    if ($level.Value -is [string] -or $level.Value -is [bool] -or $level.Value -isnot [ValueType] -or [int64]$level.Value -lt 1) {
                        throw "Model '$id' reasoning_control.effort level '$($level.Name)' must be a positive token budget."
                    }
                }
                elseif ($level.Value -isnot [string] -or [string]::IsNullOrWhiteSpace([string]$level.Value)) {
                    throw "Model '$id' reasoning_control.effort level '$($level.Name)' must be a template value (a non-empty string)."
                }
                $levelKeys += $level.Name
            }
        }
        Assert-V2EffortBudgetsFit -Model $Model -Label "Model '$id'"
    }

    if ($null -eq $profileName) { return }

    $profiles = Get-V2ModelSetting -Model $Manifest -Name 'sampling_profiles'
    $profile = $null
    if ($null -ne $profiles -and $null -ne $profiles.PSObject.Properties[[string]$profileName]) {
        $profile = $profiles.PSObject.Properties[[string]$profileName].Value
    }
    if ($null -eq $profile) {
        throw "Model '$id' references unknown sampling_profile '$profileName'."
    }
    if ($null -eq $control) {
        throw "Model '$id' uses sampling_profile '$profileName' without reasoning_control; effort levels need a declared way to reach the model."
    }

    $maxOutput = Get-V2ModelSetting -Model $Model -Name 'max_output_tokens'
    $reasoningDeclared = [bool](Get-V2ModelSetting -Model $Model.capabilities -Name 'reasoning' -Default $false)
    $thinkingOn = $false
    foreach ($modeEntry in $profile.modes.PSObject.Properties) {
        $mode = $modeEntry.Value
        $label = "Model '$id' mode '$($modeEntry.Name)'"
        $override = $null
        if ($null -ne $policy) { $override = Get-V2ModelSetting -Model $policy -Name $modeEntry.Name }

        $lists = if ($null -ne $override) { $override } else { $mode.effort }
        $thinkingDefault = if ($null -ne $override -and $null -ne (Get-V2ModelSetting -Model $override -Name 'thinking')) { [string]$override.thinking } else { [string]$mode.thinking }
        Assert-V2EffortLists -Lists $lists -Label $label
        foreach ($level in @($lists.default) + @($lists.selectable) + @(Get-V2ModelSetting -Model $lists -Name 'experimental' -Default @())) {
            if ($levelKeys -cnotcontains [string]$level) {
                throw "$label offers effort level '$level', which reasoning_control.effort does not declare (declared: $($levelKeys -join ', '))."
            }
        }
        if ($thinkingVia -eq 'none' -and $thinkingDefault -eq 'off') {
            throw "$label defaults thinking off, but reasoning_control.thinking is none: the model always reasons and cannot be switched."
        }
        if ($thinkingDefault -eq 'on') { $thinkingOn = $true }

        $modeMax = Get-V2ModelSetting -Model $mode -Name 'max_tokens'
        if ($null -ne $modeMax -and $null -ne $maxOutput -and [int64]$modeMax -gt [int64]$maxOutput) {
            throw "$label declares max_tokens $modeMax above the model's max_output_tokens $maxOutput."
        }
    }
    if ($null -ne $policy) {
        foreach ($overrideEntry in $policy.PSObject.Properties) {
            if ($null -eq $profile.modes.PSObject.Properties[$overrideEntry.Name]) {
                throw "Model '$id' effort_policy overrides mode '$($overrideEntry.Name)', which sampling_profile '$profileName' does not define."
            }
        }
    }

    # Inert presets are legal but worth saying out loud: the edge refuses an
    # explicit reasoning request while capabilities.reasoning is false, so a
    # preset on such a model does nothing until the capability is demonstrated.
    if (-not $reasoningDeclared -and ($thinkingOn -or $effortVia -ne 'none')) {
        Write-Warning "Model '$id' declares reasoning presets but capabilities.reasoning is false; they stay inert until reasoning_content is observed for this artifact (docs/MODEL_PROMOTION.md)."
    }
}

function New-V2SwapModelBlocks {
    <#
    .SYNOPSIS
    The llama-swap configuration for one model, one block per launch command.

    .DESCRIPTION
    A model without placements produces exactly the block it always has (the
    golden test pins this byte for byte). Each tier gets a base block and a
    separate block per measured variant. useModelName keeps the public id
    upstream. An alias would reuse the same launch command for every layout
    (docs/ARCHITECTURE.md).

    SupportedFlags is for single-runtime callers. When a private variant changes
    runtime, resolve both the executable and its capabilities independently.
    #>
    param(
        [Parameter(Mandatory = $true)][object]$Model,
        [Parameter(Mandatory = $true)][object]$Runtime,
        [Parameter(Mandatory = $true)][string]$RouterAPIKeyPath,
        [Parameter(Mandatory = $true)][string]$ManifestSha256,
        [object]$SupportedFlags = $null,
        [hashtable]$RuntimesById = @{},
        [hashtable]$FlagsByHash = @{}
    )

    $tiers = @(Get-V2RouterPlacements -Model $Model)
    $targets = @()
    if ($tiers.Count -eq 0) {
        $targets += [pscustomobject]@{ Key = [string]$Model.id; Name = $null; Variant = ''; Model = $Model; Label = [string]$Model.id }
    }
    else {
        foreach ($tier in $tiers) {
            $targets += [pscustomobject]@{
                Key     = $tier.RouterKey
                Variant = $tier.Variant
                Name    = $tier.Name
                Model   = $tier.Model
                Label   = if ($tier.Variant) { $tier.RouterKey } else { '{0} ({1})' -f $Model.id, $tier.Name }
            }
        }
    }

    $lines = [System.Collections.Generic.List[string]]::new()
    foreach ($target in $targets) {
        $effective = $target.Model
        $build = $Runtime
        $flags = $SupportedFlags
        if ($target.Variant -and $effective.runtime -cne $Runtime.id) {
            $build = $RuntimesById[$effective.runtime]
            if ($null -eq $build -or $build.id -cne $effective.runtime) {
                throw "No resolved runtime '$($effective.runtime)' for '$($target.Key)'."
            }
            $flags = $FlagsByHash[$build.artifact.sha256]
            if ($null -eq $flags) {
                throw "Missing capabilities for runtime '$($build.id)' required by '$($target.Key)'."
            }
        }
        $envLines = @()
        foreach ($entry in $build.environment.psobject.Properties) {
            $envLines += "      - " + (ConvertTo-V2YamlSingleQuoted "$($entry.Name)=$($entry.Value)")
        }
        $command = New-V2LlamaServerCommand -Runtime $build -Model $effective -RouterAPIKeyPath $RouterAPIKeyPath -FixedPlacement:([bool]$target.Variant)
        if ($null -ne $flags) {
            Assert-V2CommandFlagsSupported -Command $command -SupportedFlags $flags `
                -RuntimeId $build.id -RuntimeSha256 $build.artifact.sha256 -ModelId $target.Label
        }
        $tiered = ($null -ne $target.Name)
        $displayName = [string]$effective.display_name
        if ($tiered) {
            if ($target.Variant) { $displayName += " ($($target.Variant))" }
            $displayName = '{0} [{1}]' -f $displayName, $target.Name
        }

        $block = @(
            "  $($target.Key):",
            "    name: $(ConvertTo-V2YamlSingleQuoted $displayName)",
            "    description: 'Explicit local-only model; no fallback or aliases.'"
        )
        if ($tiered) {
            $block += "    useModelName: $(ConvertTo-V2YamlSingleQuoted ([string]$Model.id))"
        }
        $block += @(
            '    cmd: >-',
            "      $command",
            '    checkEndpoint: /health',
            '    ttl: 900',
            '    concurrencyLimit: 1',
            '    sendLoadingState: false',
            '    env:'
        ) + $envLines + @(
            '    metadata:',
            "      lifecycle: $(ConvertTo-V2YamlSingleQuoted $effective.state)",
            "      runtime: $(ConvertTo-V2YamlSingleQuoted $build.id)",
            "      context_tokens: $($effective.context_tokens)"
        )
        if ($tiered) {
            $block += @(
                "      public_model: $(ConvertTo-V2YamlSingleQuoted ([string]$Model.id))",
                "      placement: $(ConvertTo-V2YamlSingleQuoted $target.Name)"
            )
            if ($target.Variant) { $block += "      placement_variant: $(ConvertTo-V2YamlSingleQuoted $target.Variant)" }
        }
        $block += "      manifest_sha256: $(ConvertTo-V2YamlSingleQuoted $ManifestSha256)"
        # Only a fork adds provenance lines. An upstream model keeps the metadata
        # block it already had, so adopting the fork does not rewrite the generated
        # configuration of every other model in the deployment.
        if ((Get-V2RuntimeVariant -Runtime $build) -eq 'fork') {
            $block += @(
                "      runtime_variant: $(ConvertTo-V2YamlSingleQuoted 'fork')",
                "      runtime_commit: $(ConvertTo-V2YamlSingleQuoted ([string]$build.provenance.source_revision))"
            )
        }
        foreach ($line in $block) { $lines.Add($line) }
    }
    return [string[]]$lines
}

function Get-V2RouterKeyMap {
    <#
    .SYNOPSIS
    Map a public model to all its tiers, variants and internal router keys.

    .DESCRIPTION
    Only models with placements appear. An entry without a variant is the base
    process for that window. The edge resolves keys from the same manifest.
    #>
    param(
        [Parameter(Mandatory = $true)][object[]]$Models
    )

    $map = [ordered]@{}
    foreach ($model in $Models) {
        $tiers = @(Get-V2RouterPlacements -Model $model)
        if ($tiers.Count -eq 0) { continue }
        $map[[string]$model.id] = @($tiers | ForEach-Object {
                $record = [ordered]@{
                    placement     = $_.Name
                    key           = $_.RouterKey
                    context_tokens = $_.ContextTokens
                    experimental  = $_.Experimental
                }
                if ($_.Variant) { $record['variant'] = $_.Variant }
                if ($_.Variant -and $_.Model.runtime -cne $model.runtime) { $record['runtime'] = $_.Model.runtime }
                $record
            })
    }
    return $map
}

# Extracts every option token from a llama-server --help dump.
#
# Deliberately permissive: it collects any --flag appearing anywhere in the text,
# including inside prose. The failure it exists to catch is a flag that upstream
# *deleted* (--checkpoint-every-n-tokens, removed by llama.cpp PR #22929), and a
# deleted flag appears nowhere at all. Being strict about column layout would
# make this brittle against help-text reformatting for no gain, and the strict
# direction is the dangerous one: a false rejection blocks a valid deployment.
function Get-V2SupportedFlags {
    param(
        [Parameter(Mandatory = $true)]
        [AllowEmptyString()]
        [string]$HelpText
    )

    $flags = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($match in [regex]::Matches($HelpText, '(?<![\w-])(--?[A-Za-z][\w-]*)')) {
        [void]$flags.Add($match.Groups[1].Value)
    }
    return $flags
}

# Pulls the option tokens out of a generated command line. Values are skipped
# because they never start with a dash in a generated command: paths are quoted,
# cache types and buffer names are bare words, and tensor override patterns are
# quoted as one token.
function Get-V2CommandFlags {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Command
    )

    $flags = [System.Collections.Generic.List[string]]::new()
    foreach ($token in ($Command -split '\s+')) {
        if ($token -match '^--?[A-Za-z][\w-]*$') {
            $flags.Add($token)
        }
    }
    return $flags
}

# Fails generation when the selected runtime does not implement a flag the model
# requires. Without this the manifest can drift from the executable silently:
# llama-server rejects unknown arguments, so the failure surfaces as a model that
# will not start, at first inference, rather than at configuration time.
function Assert-V2CommandFlagsSupported {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Command,

        [Parameter(Mandatory = $true)]
        [object]$SupportedFlags,

        [Parameter(Mandatory = $true)]
        [string]$RuntimeId,

        [Parameter(Mandatory = $true)]
        [string]$RuntimeSha256,

        [Parameter(Mandatory = $true)]
        [string]$ModelId
    )

    $missing = @()
    foreach ($flag in (Get-V2CommandFlags -Command $Command)) {
        if (-not $SupportedFlags.Contains($flag)) {
            $missing += $flag
        }
    }
    if ($missing.Count -gt 0) {
        throw ("Runtime '{0}' (SHA-256 {1}) does not support {2} required by model '{3}': {4}. " -f
            $RuntimeId, $RuntimeSha256, $(if ($missing.Count -eq 1) { 'a flag' } else { 'flags' }), $ModelId, ($missing -join ', ')) +
            'Qualify a runtime build that implements them, or remove the manifest fields that emit them.'
    }
}

# Reads the runtime's own option list. Runs the executable with --help only:
# no model is loaded, no port is opened, no inference happens, and nothing is
# downloaded. The caller pairs the result with the artifact SHA-256 that
# Assert-V2Artifact already verified, so the capability snapshot is bound to the
# exact bytes rather than to a directory name.
function Get-V2RuntimeHelpText {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Path
    )

    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "Runtime executable is missing and its capabilities cannot be verified: $Path"
    }

    # Redirect to files rather than merging with 2>&1.
    #
    # Windows PowerShell 5.1 wraps every stderr line of a native command in an
    # ErrorRecord, and under ErrorActionPreference 'Stop' that record terminates
    # the caller. `llama-bench --help` initialises the GPU backend before it
    # prints anything and writes "ggml_cuda_init: found 2 ROCm devices" to
    # stderr, so on this host the old form could not query llama-bench at all:
    # Invoke-V2ThroughputSweep.ps1 failed on its first statement, before any
    # benchmark ran. `llama-server --help` prints nothing to stderr, which is
    # why the defect stayed hidden. Same locale-and-shell class of failure as
    # the one ADR 0011 records for Test-V2AgenticHarness.ps1, and CI did not see
    # it because CI runs pwsh 7.
    #
    # Both streams are kept: a tool that prints its option list to stderr is
    # unusual but not wrong, and discarding it would turn that into "no options".
    $stdoutPath = [IO.Path]::GetTempFileName()
    $stderrPath = [IO.Path]::GetTempFileName()
    try {
        $process = Start-Process -FilePath $Path -ArgumentList '--help' -NoNewWindow -Wait -PassThru `
            -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
        $captured = @()
        foreach ($stream in @($stdoutPath, $stderrPath)) {
            $content = Get-Content -Raw -LiteralPath $stream -ErrorAction SilentlyContinue
            if (-not [string]::IsNullOrEmpty($content)) { $captured += $content.TrimEnd() }
        }
        $text = ($captured -join [Environment]::NewLine)
    }
    catch {
        throw "Runtime '$Path' could not be queried with --help: $($_.Exception.Message)"
    }
    finally {
        Remove-Item -LiteralPath $stdoutPath, $stderrPath -Force -ErrorAction SilentlyContinue
    }

    if ([string]::IsNullOrWhiteSpace($text)) {
        throw "Runtime '$Path' returned no option list for --help; its capabilities cannot be verified."
    }
    return $text
}

# Formats generated argument tokens as a reproducible command string. The
# Start-Process callers use raw tokens; only persisted configuration needs the
# quote characters.
function ConvertTo-V2CommandLine {
    param(
        [Parameter(Mandatory = $true)]
        [string[]]$Arguments
    )

    $quotedValueFlags = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($flag in @('--model', '--api-key-file', '-ot', '--reasoning-budget-message', '--chat-template-file', '--mmproj')) {
        [void]$quotedValueFlags.Add($flag)
    }

    $formatted = @()
    for ($index = 0; $index -lt $Arguments.Count; $index++) {
        $argument = [string]$Arguments[$index]
        $previous = if ($index -gt 0) { [string]$Arguments[$index - 1] } else { '' }
        if ($index -eq 0 -or $quotedValueFlags.Contains($previous) -or $argument -match '\s') {
            $formatted += ('"{0}"' -f $argument)
        }
        else {
            $formatted += $argument
        }
    }
    return ($formatted -join ' ')
}

# Builds the llama-server argument vector for one model. Kept here, apart from
# the publication transaction in New-V2Config.ps1, so production and benchmark
# runners cannot maintain separate copies of the tuning surface.
#
# Ordering is load-bearing: every optional flag is emitted between
# --context-shift and --jinja, so a model that declares none of the optional
# tuning fields produces the exact byte sequence this generator emitted before
# those fields existed. Regenerating a qualified deployment must never rewrite
# its configuration just because the schema grew.
function New-V2LlamaServerArguments {
    param(
        [Parameter(Mandatory = $true)]
        [object]$Model,

        [string]$Port = '${PORT}',
        [string]$Alias = $null,
        [string]$ModelPath = $null,
        [switch]$IncludeJinja,
        [switch]$IncludeWarmup,
        [switch]$IncludeMetrics,
        [switch]$IncludeNoWebui,
        [string]$RouterAPIKeyPath = '',
        [switch]$FixedPlacement,
        [switch]$DisableLog
    )

    $arguments = [System.Collections.Generic.List[string]]::new()
    if ([string]::IsNullOrWhiteSpace($ModelPath)) {
        $ModelPath = [string]$Model.artifact.path
    }
    if ([string]::IsNullOrWhiteSpace($Alias)) {
        $Alias = [string]$Model.id
    }
    foreach ($argument in @(
            '--model', $ModelPath,
            '--host', '127.0.0.1',
            '--port', $Port,
            '--alias', $Alias,
            '--device', 'ROCm0',
            '--split-mode', 'none',
            '--gpu-layers', [string]$Model.gpu_layers,
            '--flash-attn', 'on',
            '--ctx-size', [string]$Model.context_tokens,
            '--batch-size', [string]$Model.batch_size,
            '--ubatch-size', [string]$Model.ubatch_size,
            '--cache-type-k', $Model.cache_type_k,
            '--cache-type-v', $Model.cache_type_v,
            '--parallel', [string]$Model.parallel,
            '--cont-batching'
        )) { $arguments.Add($argument) }

    # Context shift rewrites absolute positions in the KV cache. Models with a
    # recurrent state (Gated DeltaNet hybrids) have no way to rewind that state,
    # so the flag has to be selectable per model rather than always emitted.
    if ([bool](Get-V2ModelSetting -Model $Model -Name 'context_shift' -Default $true)) {
        $arguments.Add('--context-shift')
    }
    else {
        $arguments.Add('--no-context-shift')
    }

    if ([bool](Get-V2ModelSetting -Model $Model -Name 'kv_unified' -Default $false)) {
        $arguments.Add('--kv-unified')
    }
    # Thread counts only matter once part of the model is CPU-resident, and the
    # winner comes from the qualification sweep rather than from the core count:
    # on an 8C/16T part SMT contention often makes 8 beat 16 for quantized GEMM.
    # Omitted here, llama-server keeps its own default, so nothing changes for
    # the fully GPU-resident models.
    $threads = Get-V2ModelSetting -Model $Model -Name 'threads'
    if ($null -ne $threads) {
        $arguments.AddRange([string[]]@('--threads', [string][int]$threads))
    }
    $threadsBatch = Get-V2ModelSetting -Model $Model -Name 'threads_batch'
    if ($null -ne $threadsBatch) {
        $arguments.AddRange([string[]]@('--threads-batch', [string][int]$threadsBatch))
    }
    $cacheRamMib = Get-V2ModelSetting -Model $Model -Name 'cache_ram_mib'
    if ($null -ne $cacheRamMib) {
        $arguments.AddRange([string[]]@('--cache-ram', [string][int]$cacheRamMib))
    }
    $moeOffload = Get-V2ModelSetting -Model $Model -Name 'moe_offload'
    if ($null -ne $moeOffload) {
        if (Test-V2ModelSettingDeclared -Model $moeOffload -Name 'cpu_all') {
            $arguments.Add('--cpu-moe')
        }
        elseif (Test-V2ModelSettingDeclared -Model $moeOffload -Name 'cpu_layers') {
            $arguments.AddRange([string[]]@('--n-cpu-moe', [string][int]$moeOffload.cpu_layers))
        }
    }
    # The output contract, enforced at the server rather than trusted to the
    # harness. max_output_tokens is what the catalogs advertise; --n-predict is
    # what a client cannot exceed by asking for more.
    $nPredict = Get-V2ModelSetting -Model $Model -Name 'n_predict'
    if ($null -ne $nPredict) {
        $arguments.AddRange([string[]]@('--n-predict', [string][int]$nPredict))
    }
    # Thinking budget, separate from the output ceiling above. A model that
    # spends its entire output allowance inside reasoning_content returns an
    # empty answer, which a harness reads as a failed turn; bounding the
    # thinking half leaves the rest for the answer.
    $reasoningBudget = Get-V2ModelSetting -Model $Model -Name 'reasoning_budget'
    if ($null -ne $reasoningBudget) {
        $arguments.AddRange([string[]]@('--reasoning-budget', [string][int]$reasoningBudget))
    }
    $reasoningBudgetMessage = Get-V2ModelSetting -Model $Model -Name 'reasoning_budget_message'
    if ($null -ne $reasoningBudgetMessage) {
        $arguments.AddRange([string[]]@('--reasoning-budget-message', [string]$reasoningBudgetMessage))
    }
    $ctxCheckpoints = Get-V2ModelSetting -Model $Model -Name 'ctx_checkpoints'
    if ($null -ne $ctxCheckpoints) {
        $arguments.AddRange([string[]]@('--ctx-checkpoints', [string][int]$ctxCheckpoints))
    }
    # llama.cpp PR #22929 deleted --checkpoint-every-n-tokens on 2026-05-25 and
    # replaced it with --checkpoint-min-step. llama-server rejects unknown
    # arguments outright, so emitting the old spelling does not degrade - the
    # model fails to start. The manifest field was renamed with it rather than
    # translated, so a stale manifest fails schema validation instead of
    # silently producing a command line that cannot run.
    $checkpointMinStep = Get-V2ModelSetting -Model $Model -Name 'checkpoint_min_step'
    if ($null -ne $checkpointMinStep) {
        $arguments.AddRange([string[]]@('--checkpoint-min-step', [string][int]$checkpointMinStep))
    }
    # Three states, not two. Absent keeps whatever the runtime does by itself,
    # which is what every model generated before this field existed relies on.
    # Declared is emitted either way, because a fork that saves idle slots to the
    # prompt cache by default cannot be turned off by silence - only by
    # --no-cache-idle-slots.
    if (Test-V2ModelSettingDeclared -Model $Model -Name 'cache_idle_slots') {
        if ([bool](Get-V2ModelSetting -Model $Model -Name 'cache_idle_slots' -Default $false)) {
            $arguments.Add('--cache-idle-slots')
        }
        else {
            $arguments.Add('--no-cache-idle-slots')
        }
    }
    $specDecoding = Get-V2ModelSetting -Model $Model -Name 'spec_decoding'
    if ($null -ne $specDecoding) {
        $arguments.AddRange([string[]]@(
                '--spec-type', [string]$specDecoding.type,
                '--spec-draft-n-max', [string][int]$specDecoding.draft_n_max))
        $draftMicrobatch = Get-V2ModelSetting -Model $specDecoding -Name 'draft_n_ubatch'
        if ($null -ne $draftMicrobatch) {
            $arguments.AddRange([string[]]@('--spec-draft-n-ubatch', [string][int]$draftMicrobatch))
        }
    }
    foreach ($override in @(Get-V2ModelSetting -Model $Model -Name 'tensor_overrides' -Default @())) {
        $arguments.AddRange([string[]]@('-ot', ('{0}={1}' -f $override.pattern, $override.buffer)))
    }
    # How the weights are loaded. Absent keeps llama-server's own default, which is what
    # every model generated before these fields existed relies on. Only runtimes from
    # llama.cpp b12969 on know the flags, so a model on an older runtime must not declare
    # them. lazy_mode on reads large lookup tables (Qwen 4's n-gram embedding) from disk
    # on demand instead of keeping them resident, and needs memory-mapped loading.
    $loadMode = Get-V2ModelSetting -Model $Model -Name 'load_mode'
    if ($null -ne $loadMode) {
        $arguments.AddRange([string[]]@('--load-mode', [string]$loadMode))
    }
    $lazyMode = Get-V2ModelSetting -Model $Model -Name 'lazy_mode'
    if ($null -ne $lazyMode) {
        $arguments.AddRange([string[]]@('--lazy-mode', [string]$lazyMode))
    }
    # YaRN rope scaling, for a context tier served above the GGUF's trained
    # window. Absent on every model that predates tiers, so nothing is emitted.
    $ropeScaling = Get-V2ModelSetting -Model $Model -Name 'rope_scaling'
    if ($null -ne $ropeScaling) {
        $arguments.AddRange([string[]]@('--rope-scaling', [string]$ropeScaling))
    }
    $ropeScale = Get-V2ModelSetting -Model $Model -Name 'rope_scale'
    if ($null -ne $ropeScale) {
        $arguments.AddRange([string[]]@('--rope-scale', [string]$ropeScale))
    }
    $yarnOrigCtx = Get-V2ModelSetting -Model $Model -Name 'yarn_orig_ctx'
    if ($null -ne $yarnOrigCtx) {
        $arguments.AddRange([string[]]@('--yarn-orig-ctx', [string][int64]$yarnOrigCtx))
    }
    # The vision projector (ADR 0029). Absent on every model that predates it, so
    # nothing is emitted. offload false keeps it in host memory.
    $mmproj = Get-V2ModelSetting -Model $Model -Name 'mmproj'
    if ($null -ne $mmproj) {
        $arguments.AddRange([string[]]@('--mmproj', [string]$mmproj.artifact.path))
        if (-not [bool](Get-V2ModelSetting -Model $mmproj -Name 'offload' -Default $true)) {
            $arguments.Add('--no-mmproj-offload')
        }
    }

    # Measured alternatives must reproduce the tested split, with no
    # second sizing pass in the runtime. Base profiles keep their defaults.
    if ($FixedPlacement) { $arguments.AddRange([string[]]@('--fit', 'off')) }
    if ($IncludeJinja) { $arguments.Add('--jinja') }
    # An override for a GGUF whose embedded template is wrong for our contract;
    # config/chat-templates/README.md says when and how to add one. Emitted
    # after --jinja because llama-server only honours a template file in jinja
    # mode.
    $chatTemplateFile = Get-V2ModelSetting -Model $Model -Name 'chat_template_file'
    if (-not [string]::IsNullOrWhiteSpace($chatTemplateFile)) {
        if (-not $IncludeJinja) {
            throw "Model '$($Model.id)' sets chat_template_file but the command is not built with -IncludeJinja; llama-server would ignore it."
        }
        $arguments.AddRange([string[]]@('--chat-template-file', [string]$chatTemplateFile))
    }
    if ($IncludeWarmup) { $arguments.Add('--warmup') }
    if ($IncludeMetrics) { $arguments.Add('--metrics') }
    if ($IncludeNoWebui) { $arguments.Add('--no-webui') }
    if (-not [string]::IsNullOrWhiteSpace($RouterAPIKeyPath)) {
        $arguments.AddRange([string[]]@('--api-key-file', $RouterAPIKeyPath))
    }
    if ($DisableLog) { $arguments.Add('--log-disable') }

    return [string[]]$arguments
}

function New-V2LlamaServerCommand {
    param(
        [Parameter(Mandatory = $true)]
        [object]$Runtime,

        [Parameter(Mandatory = $true)]
        [object]$Model,

        [Parameter(Mandatory = $true)]
        [string]$RouterAPIKeyPath,
        [switch]$FixedPlacement
    )

    $arguments = @([string]$Runtime.artifact.path) + @(New-V2LlamaServerArguments -Model $Model `
            -RouterAPIKeyPath $RouterAPIKeyPath -IncludeJinja -IncludeWarmup -IncludeMetrics -IncludeNoWebui -FixedPlacement:$FixedPlacement -DisableLog)
    return ConvertTo-V2CommandLine -Arguments $arguments
}

function New-V2BenchmarkModelSpec {
    param(
        [Parameter(Mandatory = $true)][string]$ModelPath,
        [Parameter(Mandatory = $true)][string]$Alias,
        [Parameter(Mandatory = $true)][int]$ContextTokens,
        [Parameter(Mandatory = $true)][string]$CacheTypeK,
        [Parameter(Mandatory = $true)][string]$CacheTypeV,
        [Parameter(Mandatory = $true)][int]$UBatchSize,
        [Parameter(Mandatory = $true)][int]$BatchSize,
        [Parameter(Mandatory = $true)][int]$NGpuLayers,
        [Parameter(Mandatory = $true)][int]$Threads,
        [Parameter(Mandatory = $true)][int]$Parallel,
        [string]$TensorOverride = '',
        [ValidateRange(-1, 1024)][int]$NCpuMoe = -1,
        [switch]$CpuMoe,
        [string]$ChatTemplateFile = ''
    )

    if ($CpuMoe -and $NCpuMoe -ge 0) {
        throw 'CpuMoe and NCpuMoe are mutually exclusive.'
    }
    $model = [pscustomobject]@{
        id             = $Alias
        artifact       = [pscustomobject]@{ path = $ModelPath }
        gpu_layers     = $NGpuLayers
        context_tokens = $ContextTokens
        batch_size     = $BatchSize
        ubatch_size    = $UBatchSize
        cache_type_k   = $CacheTypeK
        cache_type_v   = $CacheTypeV
        parallel       = $Parallel
        context_shift  = $false
        threads        = $Threads
    }
    if (-not [string]::IsNullOrWhiteSpace($ChatTemplateFile)) {
        if (-not (Test-Path -LiteralPath $ChatTemplateFile)) {
            throw "ChatTemplateFile '$ChatTemplateFile' does not exist."
        }
        $model | Add-Member -NotePropertyName 'chat_template_file' -NotePropertyValue ((Resolve-Path -LiteralPath $ChatTemplateFile).Path)
    }
    if ($CpuMoe) {
        $model | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_all = $true })
    }
    elseif ($NCpuMoe -ge 0) {
        $model | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_layers = $NCpuMoe })
    }
    if (-not [string]::IsNullOrWhiteSpace($TensorOverride)) {
        $equals = $TensorOverride.LastIndexOf('=')
        if ($equals -le 0 -or $equals -eq $TensorOverride.Length - 1) {
            throw "TensorOverride must use the form '<regex>=<buffer>', got '$TensorOverride'."
        }
        $model | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @(
            [pscustomobject]@{
                pattern = $TensorOverride.Substring(0, $equals)
                buffer  = $TensorOverride.Substring($equals + 1)
            })
    }
    return $model
}

function New-V2LlamaBenchArguments {
    param(
        [Parameter(Mandatory = $true)][object]$Model,
        [Parameter(Mandatory = $true)][string]$TestKind,
        [Parameter(Mandatory = $true)][int]$Tokens,
        [int]$Depth = 0,
        [int]$Repetitions = 3,
        [object]$SupportedFlags = $null
    )

    $arguments = [System.Collections.Generic.List[string]]::new()
    foreach ($argument in @(
            '-m', [string]$Model.artifact.path,
            '-dev', 'ROCm0',
            '--split-mode', 'none',
            '-ngl', [string]$Model.gpu_layers,
            '-fa', 'on',
            '-b', [string]$Model.batch_size,
            '-ub', [string]$Model.ubatch_size,
            '-ctk', [string]$Model.cache_type_k,
            '-ctv', [string]$Model.cache_type_v,
            '-t', [string](Get-V2ModelSetting -Model $Model -Name 'threads' -Default 8),
            '-r', [string]$Repetitions,
            '-o', 'json'
        )) { $arguments.Add($argument) }

    foreach ($override in @(Get-V2ModelSetting -Model $Model -Name 'tensor_overrides' -Default @())) {
        $arguments.AddRange([string[]]@('-ot', ('{0}={1}' -f $override.pattern, $override.buffer)))
    }
    $moeOffload = Get-V2ModelSetting -Model $Model -Name 'moe_offload'
    if ($null -ne $moeOffload) {
        if (Test-V2ModelSettingDeclared -Model $moeOffload -Name 'cpu_all') {
            if ($null -ne $SupportedFlags -and $SupportedFlags.Contains('--cpu-moe')) {
                $arguments.Add('--cpu-moe')
            }
            elseif ($null -ne $SupportedFlags) {
                throw 'llama-bench does not support --cpu-moe in this runtime; pass -NCpuMoe with a GGUF-validated all-MoE layer count, or mark this cell NOT TESTED.'
            }
            else {
                $arguments.Add('--cpu-moe')
            }
        }
        elseif (Test-V2ModelSettingDeclared -Model $moeOffload -Name 'cpu_layers') {
            $arguments.AddRange([string[]]@('--n-cpu-moe', [string][int]$moeOffload.cpu_layers))
        }
    }

    if ($TestKind -eq 'pp') { $arguments.AddRange([string[]]@('-p', [string]$Tokens, '-n', '0')) }
    elseif ($TestKind -eq 'tg') { $arguments.AddRange([string[]]@('-p', '0', '-n', [string]$Tokens)) }
    else { throw "Unknown llama-bench test kind '$TestKind'." }
    if ($Depth -gt 0) { $arguments.AddRange([string[]]@('-d', [string]$Depth)) }
    return [string[]]$arguments
}

function Assert-V2ManifestSchema {
    param(
        [Parameter(Mandatory = $true)]
        [string]$ManifestPath,

        [Parameter(Mandatory = $true)]
        [string]$SchemaPath,

        [string]$ValidatorPath = 'C:\IA\local-ai-v2\bin\cia-manifest.exe'
    )

    foreach ($required in @($ManifestPath, $SchemaPath, $ValidatorPath)) {
        if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
            throw "Manifest schema validation dependency is missing: $required"
        }
    }
    & $ValidatorPath --schema $SchemaPath --manifest $ManifestPath
    if ($LASTEXITCODE -ne 0) {
        throw "Manifest does not match its versioned JSON Schema: $ManifestPath"
    }
}

function Assert-V2Artifact {
    param(
        [Parameter(Mandatory = $true)]
        [object]$Artifact,

        [Parameter(Mandatory = $true)]
        [string]$Label,

        [switch]$VerifyHash
    )

    if (-not (Test-Path -LiteralPath $Artifact.path -PathType Leaf)) {
        throw "$Label is missing: $($Artifact.path)"
    }

    $file = Get-Item -LiteralPath $Artifact.path -ErrorAction Stop
    if ([int64]$file.Length -ne [int64]$Artifact.bytes) {
        throw "$Label size mismatch at '$($Artifact.path)': expected $($Artifact.bytes), found $($file.Length)."
    }

    if ($VerifyHash) {
        $actual = (Get-FileHash -LiteralPath $Artifact.path -Algorithm SHA256).Hash
        if ($actual -ne $Artifact.sha256) {
            throw "$Label SHA-256 mismatch at '$($Artifact.path)'."
        }
    }
}

function ConvertTo-V2YamlSingleQuoted {
    param([AllowEmptyString()][string]$Value)
    return "'" + $Value.Replace("'", "''") + "'"
}

function Get-V2DeploymentSettings {
    param(
        [ValidateSet('Canary', 'Final')]
        [string]$Environment
    )

    if ($Environment -eq 'Canary') {
        return [pscustomobject]@{
            Name             = 'canary'
            RouterAddress    = '127.0.0.1:19292'
            DataAddress      = '127.0.0.1:18090'
            ControlAddress   = '127.0.0.1:18091'
            ModelStartPort   = 19300
        }
    }

    return [pscustomobject]@{
        Name             = 'final'
        RouterAddress    = '127.0.0.1:9292'
        DataAddress      = '127.0.0.1:8090'
        ControlAddress   = '127.0.0.1:8091'
        ModelStartPort   = 9300
    }
}

function Test-V2IsAdministrator {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Assert-V2DeploymentMarker {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Path,

        [Parameter(Mandatory = $true)]
        [ValidateSet('Canary', 'Final')]
        [string]$Environment,

        [string]$InstallRoot = 'C:\IA\local-ai-v2'
    )

    $settings = Get-V2DeploymentSettings -Environment $Environment
    $environmentName = $settings.Name
    $resolvedRoot = [IO.Path]::GetFullPath($InstallRoot).TrimEnd([char[]]@('\', '/'))
    $expectedRoot = [IO.Path]::GetFullPath('C:\IA\local-ai-v2').TrimEnd([char[]]@('\', '/'))
    if (-not [string]::Equals($resolvedRoot, $expectedRoot, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Deployment marker validation is restricted to '$expectedRoot'."
    }
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "Deployment marker is missing: $Path"
    }

    try {
        $marker = Get-Content -LiteralPath $Path -Raw -Encoding UTF8 | ConvertFrom-Json
    }
    catch {
        throw "Deployment marker is not valid JSON: $Path. $($_.Exception.Message)"
    }

    foreach ($propertyName in @(
            'schema_version',
            'environment',
            'manifest_path',
            'manifest_schema_path',
            'manifest_sha256',
            'schema_sha256',
            'generated_files'
        )) {
        $property = $marker.PSObject.Properties[$propertyName]
        if ($null -eq $property -or $null -eq $property.Value) {
            throw "Deployment marker is missing required property '$propertyName'. Regenerate it with New-V2Config.ps1."
        }
    }
    if ($marker.PSObject.Properties.Match('models').Count -eq 0 -and
        $marker.PSObject.Properties.Match('model').Count -eq 0) {
        throw "Deployment marker is missing required property 'models' (or transitional 'model'). Regenerate it with New-V2Config.ps1."
    }
    if ($marker.schema_version -ne 1) {
        throw "Deployment marker has unsupported schema_version '$($marker.schema_version)'."
    }
    if ($marker.environment -ne $environmentName) {
        throw "Deployment marker environment '$($marker.environment)' does not match '$environmentName'."
    }
    if ($marker.manifest_sha256 -notmatch '^[A-Fa-f0-9]{64}$' -or $marker.schema_sha256 -notmatch '^[A-Fa-f0-9]{64}$') {
        throw 'Deployment marker contains an invalid manifest or schema SHA-256.'
    }

    $expectedManifestPath = Join-Path $resolvedRoot 'config\models.yaml'
    $expectedSchemaPath = Join-Path $resolvedRoot 'config\models.schema.json'
    try {
        $markerManifestPath = [IO.Path]::GetFullPath([string]$marker.manifest_path)
        $markerSchemaPath = [IO.Path]::GetFullPath([string]$marker.manifest_schema_path)
    }
    catch {
        throw 'Deployment marker contains an invalid installed manifest or schema path.'
    }
    if (-not [string]::Equals($markerManifestPath, $expectedManifestPath, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Deployment marker references an unexpected installed manifest: $markerManifestPath"
    }
    if (-not [string]::Equals($markerSchemaPath, $expectedSchemaPath, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Deployment marker references an unexpected installed schema: $markerSchemaPath"
    }
    foreach ($requiredPath in @($expectedManifestPath, $expectedSchemaPath)) {
        if (-not (Test-Path -LiteralPath $requiredPath -PathType Leaf)) {
            throw "Deployment marker references a missing file: $requiredPath"
        }
    }
    $manifestHash = (Get-FileHash -LiteralPath $expectedManifestPath -Algorithm SHA256).Hash
    $schemaHash = (Get-FileHash -LiteralPath $expectedSchemaPath -Algorithm SHA256).Hash
    if (-not [string]::Equals($manifestHash, [string]$marker.manifest_sha256, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Deployment marker does not certify the installed manifest bytes.'
    }
    if (-not [string]::Equals($schemaHash, [string]$marker.schema_sha256, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Deployment marker does not certify the installed schema bytes.'
    }

    $expectedGeneratedPaths = @(
        (Join-Path $resolvedRoot "config\llama-swap.$environmentName.yaml"),
        (Join-Path $resolvedRoot "config\panel.$environmentName.json"),
        (Join-Path $resolvedRoot "launchers\router-$environmentName.vbs"),
        (Join-Path $resolvedRoot "launchers\edge-$environmentName.vbs"),
        (Join-Path $resolvedRoot "launchers\tray-$environmentName.vbs")
    )
    $certifiedPaths = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($generatedFile in @($marker.generated_files)) {
        if ($null -eq $generatedFile -or $generatedFile.sha256 -notmatch '^[A-Fa-f0-9]{64}$') {
            throw 'Deployment marker contains an invalid generated_files entry.'
        }
        try {
            $generatedPath = [IO.Path]::GetFullPath([string]$generatedFile.path)
        }
        catch {
            throw 'Deployment marker contains an invalid generated file path.'
        }
        if ($generatedPath -notin $expectedGeneratedPaths) {
            throw "Deployment marker certifies an unexpected generated file: $generatedPath"
        }
        if (-not $certifiedPaths.Add($generatedPath)) {
            throw "Deployment marker contains a duplicate generated file: $generatedPath"
        }
        if (-not (Test-Path -LiteralPath $generatedPath -PathType Leaf)) {
            throw "Deployment marker certifies a missing generated file: $generatedPath"
        }
        $actualHash = (Get-FileHash -LiteralPath $generatedPath -Algorithm SHA256).Hash
        if (-not [string]::Equals($actualHash, [string]$generatedFile.sha256, [StringComparison]::OrdinalIgnoreCase)) {
            throw "Deployment marker does not certify the installed bytes of '$generatedPath'."
        }
    }
    if ($certifiedPaths.Count -ne $expectedGeneratedPaths.Count) {
        $missing = @($expectedGeneratedPaths | Where-Object { -not $certifiedPaths.Contains($_) })
        throw "Deployment marker does not certify every generated file: $($missing -join ', ')"
    }

    $manifest = Read-V2Manifest -Path $expectedManifestPath
    Assert-V2ManifestSemantics -Manifest $manifest
    $markerModels = if ($marker.PSObject.Properties.Match('models').Count -gt 0) {
        @($marker.models)
    }
    else {
        @()
    }
    if ($markerModels.Count -eq 0 -and $marker.PSObject.Properties.Match('model').Count -gt 0 -and
        -not [string]::IsNullOrWhiteSpace([string]$marker.model)) {
        $markerModels = @([string]$marker.model)
    }
    $deployedModels = @($manifest.models | Where-Object { $_.deployments -contains $environmentName })
    $deployedIds = @($deployedModels | ForEach-Object { [string]$_.id })
    if ($markerModels.Count -eq 0 -or $markerModels.Count -ne $deployedIds.Count -or
        @($markerModels | Where-Object { $_ -notin $deployedIds }).Count -gt 0) {
        throw "Deployment marker models do not match the installed manifest for '$environmentName'."
    }

    return $marker
}

function Enter-V2RocmEnvironment {
    <#
    .SYNOPSIS
    Sets the process environment a ROCm llama.cpp build needs, and returns a
    token for restoring it.

    .DESCRIPTION
    `New-V2LlamaServerArguments` emits `--device ROCm0`, but which physical
    card `ROCm0` names is decided by the environment, not by that argument.
    This host enumerates two ROCm devices - the Raphael iGPU (gfx1036) first,
    the discrete RX 9070 XT (gfx1201) second - so without
    `HIP_VISIBLE_DEVICES=1` the flag selects the integrated GPU. The failure is
    not a clean refusal: the server loads, reports "model loaded", answers
    `/v1/models` with 200, and then aborts on the first completion with
    `rocBLAS error: Cannot read .../TensileLibrary.dat ... for GPU arch :
    gfx1036`, resetting the connection. Anything probing it reads that as the
    model failing.

    PATH matters for a second reason: `System32\downlevel` carries the UCRT API
    sets the ROCm build imports and $RuntimeRoot carries the rocBLAS closure.
    Without both, `ggml-hip.dll` does not load and the server runs on the CPU
    without saying so.

    Eight scripts under scripts/v2 and benchmarks/ set these two variables
    inline with their own save/restore boilerplate. This function exists so the
    ninth does not have to, and so the requirement lives next to the argument
    builder that creates it. The existing eight are deliberately left alone:
    they work, and rewriting them mid-campaign risks a regression for no
    measurement gain.

    .EXAMPLE
    $rocm = Enter-V2RocmEnvironment -RuntimeRoot $RuntimeRoot
    try { ... } finally { Exit-V2RocmEnvironment -State $rocm }
    #>
    param(
        [Parameter(Mandatory = $true)]
        [string]$RuntimeRoot,

        # The discrete card's index in HIP enumeration. A parameter rather than
        # a constant because it is a fact about this host, not about ROCm.
        [string]$VisibleDevices = '1'
    )

    $state = [pscustomobject]@{
        Path        = $env:PATH
        HadHip      = $null -ne $env:HIP_VISIBLE_DEVICES
        Hip         = $env:HIP_VISIBLE_DEVICES
    }
    $env:PATH = "$RuntimeRoot;C:\Windows\System32\downlevel;$env:PATH"
    $env:HIP_VISIBLE_DEVICES = $VisibleDevices
    return $state
}

function Exit-V2RocmEnvironment {
    <#
    .SYNOPSIS
    Restores what Enter-V2RocmEnvironment changed. Safe to call with $null.
    #>
    param([object]$State)

    if ($null -eq $State) { return }
    $env:PATH = $State.Path
    if ($State.HadHip) { $env:HIP_VISIBLE_DEVICES = $State.Hip }
    else { Remove-Item Env:\HIP_VISIBLE_DEVICES -ErrorAction SilentlyContinue }
}
