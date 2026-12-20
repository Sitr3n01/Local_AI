[CmdletBinding()]
param(
    [string]$ManifestPath,
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
if ([string]::IsNullOrWhiteSpace($ManifestPath)) {
    $ManifestPath = Join-Path (Get-V2RepoRoot) 'config\models.yaml'
}

$routerAPIKeyPath = 'C:\IA\local-ai-v2\state\router-api-key.txt'

function Assert-CommandEquals {
    param(
        [Parameter(Mandatory = $true)][string]$Expected,
        [Parameter(Mandatory = $true)][string]$Actual,
        [Parameter(Mandatory = $true)][string]$Label
    )
    if ($Expected -cne $Actual) {
        throw "$Label`nexpected: $Expected`nactual:   $Actual"
    }
}

function Assert-Contains {
    param(
        [Parameter(Mandatory = $true)][string]$Haystack,
        [Parameter(Mandatory = $true)][string]$Needle,
        [Parameter(Mandatory = $true)][string]$Label
    )
    if (-not $Haystack.Contains($Needle)) {
        throw "$Label`nmissing: $Needle`nin:      $Haystack"
    }
}

function Assert-NotContains {
    param(
        [Parameter(Mandatory = $true)][string]$Haystack,
        [Parameter(Mandatory = $true)][string]$Needle,
        [Parameter(Mandatory = $true)][string]$Label
    )
    if ($Haystack.Contains($Needle)) {
        throw "$Label`nunexpected: $Needle`nin:         $Haystack"
    }
}

$manifest = Read-V2Manifest -Path $ManifestPath
$runtimesById = @{}
foreach ($runtime in @($manifest.runtimes)) { $runtimesById[$runtime.id] = $runtime }

# 1. Byte-identity for every model that declares no optional tuning field. This
#    is the regression that matters most: growing the schema must not rewrite an
#    already-published deployment. The expected string is rebuilt independently
#    of New-V2LlamaServerCommand, from the pre-tuning flag list.
#
#    The list is every optional field that CHANGES the emitted command line, not
#    every optional field: compact_threshold_tokens is deliberately absent
#    because it never reaches llama-server, so a model declaring only that one
#    must still match the historical line.
#
#    The generation-budget fields and chat_template_file were added on
#    2026-08-25. They had always belonged here, but no model had ever declared
#    them WITHOUT also declaring threads or tensor_overrides, so the gap could
#    not be reached. gemma4-12b-qat-ud-q4xl-256k is the first: it declares a
#    reasoning budget and nothing else from this list, and was held to a
#    historical line it has a documented reason to differ from.
#
#    load_mode and lazy_mode were added on 2026-12-04 with the Qwen 4 roster: they
#    emit --load-mode and --lazy-mode, which only runtimes from llama.cpp b12969 on
#    know, and nothing is emitted when they are absent.
#
#    mmproj was added on 2026-12-05 (ADR 0029): it emits --mmproj, and
#    --no-mmproj-offload when offload is false.
$untunedFields = @(
    'context_shift', 'kv_unified', 'threads', 'threads_batch', 'cache_ram_mib', 'ctx_checkpoints',
    'checkpoint_min_step', 'cache_idle_slots', 'spec_decoding', 'moe_offload', 'tensor_overrides',
    'n_predict', 'reasoning_budget', 'reasoning_budget_message', 'chat_template_file',
    'load_mode', 'lazy_mode', 'mmproj'
)
#    A real entry that declares any of these fields is proved through a copy with
#    every such field removed: the same artifact, runtime and base fields that a
#    deployment published before the fields existed would have carried. The proof
#    therefore never depends on the manifest keeping an untuned model, since every
#    active profile may legitimately pin its runtime's defaults.
$untunedCount = 0
$strippedCount = 0
foreach ($entry in @($manifest.models)) {
    $declared = @($untunedFields | Where-Object { $null -ne $entry.PSObject.Properties[$_] })
    $model = $entry
    if ($declared.Count -gt 0) {
        $model = ($entry | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
        foreach ($field in $declared) { $model.PSObject.Properties.Remove($field) }
    }
    $runtime = $runtimesById[$model.runtime]
    $legacy = @(
        ('"{0}"' -f $runtime.artifact.path),
        '--model', ('"{0}"' -f $model.artifact.path),
        '--host', '127.0.0.1',
        '--port', '${PORT}',
        '--alias', $model.id,
        '--device', 'ROCm0',
        '--split-mode', 'none',
        '--gpu-layers', [string]$model.gpu_layers,
        '--flash-attn', 'on',
        '--ctx-size', [string]$model.context_tokens,
        '--batch-size', [string]$model.batch_size,
        '--ubatch-size', [string]$model.ubatch_size,
        '--cache-type-k', $model.cache_type_k,
        '--cache-type-v', $model.cache_type_v,
        '--parallel', '1',
        '--cont-batching',
        '--context-shift',
        '--jinja',
        '--warmup',
        '--metrics',
        '--no-webui',
        '--api-key-file', ('"{0}"' -f $routerAPIKeyPath),
        '--log-disable'
    ) -join ' '
    $actual = New-V2LlamaServerCommand -Runtime $runtime -Model $model -RouterAPIKeyPath $routerAPIKeyPath
    if ($declared.Count -gt 0) {
        Assert-CommandEquals -Expected $legacy -Actual $actual -Label "Model '$($model.id)', stripped of its tuning fields, no longer generates its historical command line."
        $strippedCount++
    }
    else {
        Assert-CommandEquals -Expected $legacy -Actual $actual -Label "Model '$($model.id)' no longer generates its historical command line."
        $untunedCount++
    }
}
if (($untunedCount + $strippedCount) -lt 1) {
    throw 'No model was available to prove generator byte-stability.'
}

# 2. A fully tuned hybrid model must emit every optional flag, in the documented
#    position, and must replace --context-shift rather than merely dropping it.
#    Every case below derives from this template and adds the fields it tests, so
#    the template is the first real entry with its tuning fields removed: the
#    cases must not depend on what that entry happens to declare.
$template = (@($manifest.models)[0] | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
foreach ($field in $untunedFields) { [void]$template.PSObject.Properties.Remove($field) }
$tuned = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$tuned.id = 'tuned-hybrid'
$tuned | Add-Member -NotePropertyName 'context_shift' -NotePropertyValue $false
$tuned | Add-Member -NotePropertyName 'kv_unified' -NotePropertyValue $true
$tuned | Add-Member -NotePropertyName 'threads' -NotePropertyValue 8
$tuned | Add-Member -NotePropertyName 'threads_batch' -NotePropertyValue 16
$tuned | Add-Member -NotePropertyName 'cache_ram_mib' -NotePropertyValue 6144
$tuned | Add-Member -NotePropertyName 'ctx_checkpoints' -NotePropertyValue 64
$tuned | Add-Member -NotePropertyName 'checkpoint_min_step' -NotePropertyValue 8192
$tuned | Add-Member -NotePropertyName 'cache_idle_slots' -NotePropertyValue $true
$tuned | Add-Member -NotePropertyName 'spec_decoding' -NotePropertyValue ([pscustomobject]@{ type = 'draft-mtp'; draft_n_max = 5 })
$tuned | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_layers = 4 })
$tuned | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @(
    [pscustomobject]@{ pattern = 'blk\.(4[4-9]|5[0-9]|6[0-3])\.ffn_.*'; buffer = 'CPU' })

$tunedCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$tuned.runtime] -Model $tuned -RouterAPIKeyPath $routerAPIKeyPath
Assert-Contains -Haystack $tunedCommand -Needle '--cont-batching --no-context-shift --kv-unified --threads 8 --threads-batch 16 --cache-ram 6144 --n-cpu-moe 4 --ctx-checkpoints 64 --checkpoint-min-step 8192 --cache-idle-slots --spec-type draft-mtp --spec-draft-n-max 5 -ot "blk\.(4[4-9]|5[0-9]|6[0-3])\.ffn_.*=CPU" --jinja' -Label 'Tuned hybrid command does not emit the optional flag block in order.'
Assert-NotContains -Haystack $tunedCommand -Needle ' --context-shift ' -Label 'Tuned hybrid command still enables context shift.'

# 3. Turning context_shift back on must restore the historical flag exactly.
$shifted = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$shifted | Add-Member -NotePropertyName 'context_shift' -NotePropertyValue $true
$shiftedCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$shifted.runtime] -Model $shifted -RouterAPIKeyPath $routerAPIKeyPath
Assert-Contains -Haystack $shiftedCommand -Needle '--cont-batching --context-shift --jinja' -Label 'Explicit context_shift=true did not restore the historical flag.'
Assert-NotContains -Haystack $shiftedCommand -Needle '--no-context-shift' -Label 'Explicit context_shift=true emitted the negative flag.'

# 4. Multiple tensor overrides each get their own -ot argument.
$multi = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$multi | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @(
    [pscustomobject]@{ pattern = 'blk\.6[0-3]\.ffn_.*'; buffer = 'CPU' },
    [pscustomobject]@{ pattern = 'blk\.5[0-9]\.ffn_.*'; buffer = 'CPU' })
$multiCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$multi.runtime] -Model $multi -RouterAPIKeyPath $routerAPIKeyPath
Assert-Contains -Haystack $multiCommand -Needle '-ot "blk\.6[0-3]\.ffn_.*=CPU" -ot "blk\.5[0-9]\.ffn_.*=CPU"' -Label 'Multiple tensor overrides did not each produce an -ot argument.'

# 5. Generic MoE offload emits llama.cpp's typed MoE placement flags without
#    relying on tensor regexes. Declared zero is emitted too, so a sweep can pin
#    its full-GPU control cell instead of inheriting a runtime default.
$moeZero = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$moeZero | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_layers = 0 })
$moeZeroCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$moeZero.runtime] -Model $moeZero -RouterAPIKeyPath $routerAPIKeyPath
Assert-Contains -Haystack $moeZeroCommand -Needle '--n-cpu-moe 0' -Label 'moe_offload.cpu_layers=0 did not emit --n-cpu-moe 0.'
Assert-NotContains -Haystack $moeZeroCommand -Needle '--cpu-moe' -Label 'moe_offload.cpu_layers=0 emitted all-CPU MoE.'

$moeAll = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$moeAll | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_all = $true })
$moeAllCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$moeAll.runtime] -Model $moeAll -RouterAPIKeyPath $routerAPIKeyPath
Assert-Contains -Haystack $moeAllCommand -Needle '--cpu-moe' -Label 'moe_offload.cpu_all=true did not emit --cpu-moe.'
Assert-NotContains -Haystack $moeAllCommand -Needle '--n-cpu-moe' -Label 'moe_offload.cpu_all=true emitted partial MoE placement.'

# 6. Production and qualification use the same llama-server argument builder.
#    This pins the Gemma shape that matters next: gpu_layers=99, cpu_layers=4,
#    KV q4/q4, 128k context, no Qwen tensor split.
$gemmaProduction = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$gemmaProduction.id = 'local'
$gemmaProduction.artifact.path = 'C:\IA\models\Gemma-4-26B-A4B-QAT-UD-Q4_K_XL.gguf'
$gemmaProduction.context_tokens = 131072
$gemmaProduction.cache_type_k = 'q4_0'
$gemmaProduction.cache_type_v = 'q4_0'
$gemmaProduction.gpu_layers = 99
$gemmaProduction.batch_size = 2048
$gemmaProduction.ubatch_size = 288
$gemmaProduction.parallel = 1
$gemmaProduction | Add-Member -NotePropertyName 'context_shift' -NotePropertyValue $false
$gemmaProduction | Add-Member -NotePropertyName 'threads' -NotePropertyValue 8
$gemmaProduction | Add-Member -NotePropertyName 'moe_offload' -NotePropertyValue ([pscustomobject]@{ cpu_layers = 4 })

$gemmaQualification = New-V2BenchmarkModelSpec -ModelPath $gemmaProduction.artifact.path -Alias 'local' `
    -ContextTokens 131072 -CacheTypeK q4_0 -CacheTypeV q4_0 -UBatchSize 288 -BatchSize 2048 `
    -NGpuLayers 99 -Threads 8 -Parallel 1 -NCpuMoe 4
$productionArgs = New-V2LlamaServerArguments -Model $gemmaProduction -Port '19399' -Alias 'local' -IncludeJinja -IncludeWarmup -IncludeMetrics -IncludeNoWebui
$qualificationArgs = New-V2LlamaServerArguments -Model $gemmaQualification -Port '19399' -Alias 'local' -IncludeJinja -IncludeWarmup -IncludeMetrics -IncludeNoWebui
Assert-CommandEquals -Expected ($productionArgs -join ' ') -Actual ($qualificationArgs -join ' ') `
    -Label 'Gemma production and qualification arguments drifted.'
Assert-Contains -Haystack ($qualificationArgs -join ' ') -Needle '--n-cpu-moe 4' `
    -Label 'Gemma qualification arguments lost the MoE placement.'
Assert-NotContains -Haystack ($qualificationArgs -join ' ') -Needle 'blk\.(6[0-3])\.ffn_.*=CPU' `
    -Label 'Generic Gemma qualification inherited the Qwen tensor split.'

$genericBenchmark = New-V2BenchmarkModelSpec -ModelPath $gemmaProduction.artifact.path -Alias 'local' `
    -ContextTokens 32768 -CacheTypeK q4_0 -CacheTypeV q4_0 -UBatchSize 288 -BatchSize 2048 `
    -NGpuLayers 99 -Threads 8 -Parallel 1
$genericArgs = New-V2LlamaServerArguments -Model $genericBenchmark -Port '19399' -Alias 'local' -IncludeNoWebui
Assert-NotContains -Haystack ($genericArgs -join ' ') -Needle '-ot' `
    -Label 'Generic benchmark model emitted a tensor override by default.'

# 7. Runtime capability gate. The parsing and comparison halves are pure, so they
#    are asserted here without invoking a Windows binary; only Get-V2RuntimeHelpText
#    needs the real executable and it is exercised during -Apply generation.
$helpFixture = @'
usage: llama-server [options]

  -m,    --model FNAME            model path
  -c,    --ctx-size N             size of the prompt context
  -ot,   --override-tensor SPEC   tensor buffer overrides
  -cram, --cache-ram N            prompt cache size in MiB
  -t,    --threads N              number of CPU threads
  -tb,   --threads-batch N        number of CPU threads for batch processing
  -cmoe, --cpu-moe                keep all Mixture of Experts (MoE) weights in the CPU
  -ncmoe, --n-cpu-moe N           keep the Mixture of Experts (MoE) weights of the first N layers in the CPU
  -cms,  --checkpoint-min-step N  minimum spacing between context checkpoints
  -ctxcp, --ctx-checkpoints N     number of context checkpoints
         --no-context-shift       disable context shift
         --jinja                  use the model's chat template
'@
$supported = Get-V2SupportedFlags -HelpText $helpFixture
foreach ($expected in @('--model', '--ctx-size', '--override-tensor', '--cache-ram', '--cpu-moe', '--n-cpu-moe', '--checkpoint-min-step', '-ot', '-cms', '--jinja')) {
    if (-not $supported.Contains($expected)) {
        throw "Help parsing lost the flag '$expected'."
    }
}
# The flag this whole gate exists to catch: deleted upstream by llama.cpp #22929.
if ($supported.Contains('--checkpoint-every-n-tokens')) {
    throw 'Help parsing invented a flag that is absent from the fixture.'
}

$flagsOf = Get-V2CommandFlags -Command '"C:\r.exe" --model "C:\m.gguf" --ctx-size 4096 -ot "blk\.6[0-3]\.ffn_.*=CPU" --jinja'
foreach ($expected in @('--model', '--ctx-size', '-ot', '--jinja')) {
    if ($flagsOf -notcontains $expected) { throw "Command flag extraction lost '$expected'." }
}
foreach ($value in @('"C:\m.gguf"', '4096', '"blk\.6[0-3]\.ffn_.*=CPU"')) {
    if ($flagsOf -contains $value) { throw "Command flag extraction treated the value '$value' as a flag." }
}

Assert-V2CommandFlagsSupported -Command '"C:\r.exe" --model "C:\m.gguf" --ctx-size 4096 --jinja' `
    -SupportedFlags $supported -RuntimeId 'fixture' -RuntimeSha256 ('0' * 64) -ModelId 'fixture-model'

$rejected = $false
try {
    Assert-V2CommandFlagsSupported -Command '"C:\r.exe" --model "C:\m.gguf" --checkpoint-every-n-tokens 8192' `
        -SupportedFlags $supported -RuntimeId 'fixture' -RuntimeSha256 ('0' * 64) -ModelId 'fixture-model'
}
catch {
    $rejected = $_.Exception.Message -match 'checkpoint-every-n-tokens' -and
                $_.Exception.Message -match 'fixture-model' -and
                $_.Exception.Message -match 'fixture'
}
if (-not $rejected) {
    throw 'A flag absent from the runtime help was accepted, or the error did not name the runtime, model, and flag.'
}

$moeRejected = $false
try {
    Assert-V2CommandFlagsSupported -Command '"C:\r.exe" --model "C:\m.gguf" --n-cpu-moe 4' `
        -SupportedFlags (Get-V2SupportedFlags -HelpText 'usage: llama-server [options] --model FNAME') -RuntimeId 'legacy-fixture' -RuntimeSha256 ('0' * 64) -ModelId 'moe-model'
}
catch {
    $moeRejected = $_.Exception.Message -match 'n-cpu-moe' -and
                   $_.Exception.Message -match 'moe-model' -and
                   $_.Exception.Message -match 'legacy-fixture'
}
if (-not $moeRejected) {
    throw 'A runtime whose help omits --n-cpu-moe accepted a MoE partial-offload profile.'
}

$benchHelpWithoutCpuAll = Get-V2SupportedFlags -HelpText @'
usage: llama-bench [options]
  -m FNAME
  -ncmoe, --n-cpu-moe N
'@
$benchPartial = New-V2LlamaBenchArguments -Model $gemmaQualification -TestKind pp -Tokens 512 -Repetitions 1 -SupportedFlags $benchHelpWithoutCpuAll
if ($benchPartial -notcontains '--n-cpu-moe' -or $benchPartial -notcontains '4') {
    throw 'llama-bench partial MoE placement did not emit --n-cpu-moe 4.'
}
$gemmaAllBench = New-V2BenchmarkModelSpec -ModelPath $gemmaProduction.artifact.path -Alias 'local' `
    -ContextTokens 32768 -CacheTypeK q4_0 -CacheTypeV q4_0 -UBatchSize 288 -BatchSize 2048 `
    -NGpuLayers 99 -Threads 8 -Parallel 1 -CpuMoe
$benchCpuAllRejected = $false
try {
    [void](New-V2LlamaBenchArguments -Model $gemmaAllBench -TestKind pp -Tokens 512 -Repetitions 1 -SupportedFlags $benchHelpWithoutCpuAll)
}
catch {
    $benchCpuAllRejected = $_.Exception.Message -match 'does not support --cpu-moe'
}
if (-not $benchCpuAllRejected) {
    throw 'llama-bench --cpu-moe was emitted or accepted when its help did not advertise it.'
}

# 8. The first buun-llama-cpp qualification profile. Every setting whose fork
#    default differs from the upstream baseline has to appear on the command
#    line, because on this runtime silence is not neutrality: omitting
#    --cache-ram leaves an 8 GiB host prompt cache enabled, and omitting
#    --no-cache-idle-slots leaves idle slots being written into it. Both would
#    change what is being compared and neither would be visible in the manifest.
$fork = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$fork.id = 'qwen38-27b-buun'
$fork.context_tokens = 262144
$fork.cache_type_k = 'q4_0'
$fork.cache_type_v = 'q4_0'
$fork.batch_size = 2048
$fork.ubatch_size = 288
$fork | Add-Member -NotePropertyName 'context_shift' -NotePropertyValue $false
$fork | Add-Member -NotePropertyName 'kv_unified' -NotePropertyValue $true
$fork | Add-Member -NotePropertyName 'cache_ram_mib' -NotePropertyValue 0
$fork | Add-Member -NotePropertyName 'ctx_checkpoints' -NotePropertyValue 64
$fork | Add-Member -NotePropertyName 'checkpoint_min_step' -NotePropertyValue 512
$fork | Add-Member -NotePropertyName 'cache_idle_slots' -NotePropertyValue $false
$fork | Add-Member -NotePropertyName 'spec_decoding' -NotePropertyValue ([pscustomobject]@{ type = 'draft-mtp'; draft_n_max = 3 })
$fork | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @(
    [pscustomobject]@{ pattern = 'blk\.(4[4-9]|5[0-9]|6[0-3])\.ffn_.*'; buffer = 'CPU' })

$forkCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$fork.runtime] -Model $fork -RouterAPIKeyPath $routerAPIKeyPath
Assert-Contains -Haystack $forkCommand -Needle '--cache-type-k q4_0 --cache-type-v q4_0 --parallel 1 --cont-batching --no-context-shift --kv-unified --cache-ram 0 --ctx-checkpoints 64 --checkpoint-min-step 512 --no-cache-idle-slots --spec-type draft-mtp --spec-draft-n-max 3 -ot "blk\.(4[4-9]|5[0-9]|6[0-3])\.ffn_.*=CPU" --jinja' -Label 'The buun qualification profile does not pin every control variable in order.'
Assert-Contains -Haystack $forkCommand -Needle '--ctx-size 262144' -Label 'The buun profile lost its configured context.'
Assert-NotContains -Haystack $forkCommand -Needle ' --context-shift ' -Label 'The buun profile enables context shift on a recurrent model.'
Assert-NotContains -Haystack $forkCommand -Needle '--cache-idle-slots --' -Label 'The buun profile emitted the positive idle-slot flag.'

# 9. The prompt cache stays off, and off is stated rather than assumed. A run
#    that silently allocated 8 GiB of host cache would also be charged for it by
#    admission only if the manifest declared it, so the two have to agree.
if ($forkCommand -notmatch '--cache-ram\s+0(\s|$)') {
    throw "The buun profile does not disable the host prompt cache explicitly: $forkCommand"
}

# 10. cache_idle_slots is three-valued. Absent must emit nothing, so a model
#    generated before the field existed keeps its historical command line; only
#    a declared value produces a flag, and a declared false produces the negative
#    form rather than silence.
$idleAbsent = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$idleAbsentCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$idleAbsent.runtime] -Model $idleAbsent -RouterAPIKeyPath $routerAPIKeyPath
Assert-NotContains -Haystack $idleAbsentCommand -Needle 'cache-idle-slots' -Label 'An undeclared cache_idle_slots emitted a flag.'

$idleEnabled = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$idleEnabled | Add-Member -NotePropertyName 'cache_idle_slots' -NotePropertyValue $true
$idleEnabledCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$idleEnabled.runtime] -Model $idleEnabled -RouterAPIKeyPath $routerAPIKeyPath
Assert-Contains -Haystack $idleEnabledCommand -Needle '--cache-idle-slots' -Label 'A declared cache_idle_slots=true emitted no flag.'
Assert-NotContains -Haystack $idleEnabledCommand -Needle '--no-cache-idle-slots' -Label 'A declared cache_idle_slots=true emitted the negative flag.'

# 11. The capability gate has to cover the negative flag too. A runtime whose
#    help does not list --no-cache-idle-slots cannot be told to leave the cache
#    alone, and generation must fail rather than produce a command that silently
#    keeps the fork default.
$forkHelpFixture = $helpFixture + @'

       --cache-idle-slots, --no-cache-idle-slots   save idle slots to the prompt cache
       --kv-unified             use a single unified KV buffer
       --spec-type TYPE         speculative implementation
       --spec-draft-n-max N     maximum draft tokens
'@
$forkSupported = Get-V2SupportedFlags -HelpText $forkHelpFixture
foreach ($expected in @('--cache-idle-slots', '--no-cache-idle-slots', '--kv-unified', '--spec-type')) {
    if (-not $forkSupported.Contains($expected)) {
        throw "Help parsing lost the flag '$expected' from a two-form boolean option."
    }
}

$negativeRejected = $false
try {
    Assert-V2CommandFlagsSupported -Command '"C:\r.exe" --model "C:\m.gguf" --no-cache-idle-slots' `
        -SupportedFlags $supported -RuntimeId 'buun-fixture' -RuntimeSha256 ('0' * 64) -ModelId 'qwen38-27b-buun'
}
catch {
    $negativeRejected = $_.Exception.Message -match 'no-cache-idle-slots'
}
if (-not $negativeRejected) {
    throw 'A runtime whose help omits --no-cache-idle-slots accepted a profile that requires it.'
}

# 12. Multi-word argument values must survive command construction as ONE argv
#    token. Windows PowerShell 5.1's Start-Process joins an argument array into
#    a command line without quoting elements that contain spaces, so on
#    2026-08-23 the qwen38-27b-huge-256k reasoning-budget message reached
#    llama-server as five stray words and the process died five seconds after
#    launch on `invalid argument: budget`. Three benchmark runners now build
#    their argument line through ConvertTo-V2CommandLine for exactly that
#    reason, and this asserts the property they depend on: parsing the generated
#    line back into argv must return the phrase intact.
$reasoningMessage = 'Thinking budget reached. Stop analysing and write the final answer now.'
$spacedSpec = New-V2BenchmarkModelSpec -ModelPath 'C:\IA\models\Qwen3.8-27B-GGUF\Qwen3.8-27B-UD-Q2_K_XL.gguf' `
    -Alias 'local' -ContextTokens 262144 -CacheTypeK q4_0 -CacheTypeV q4_0 -UBatchSize 288 `
    -BatchSize 2048 -NGpuLayers 99 -Threads 8 -Parallel 1 -TensorOverride 'blk\.(6[0-3])\.ffn_.*=CPU'
$spacedSpec | Add-Member -NotePropertyName 'n_predict' -NotePropertyValue 32768
$spacedSpec | Add-Member -NotePropertyName 'reasoning_budget' -NotePropertyValue 24576
$spacedSpec | Add-Member -NotePropertyName 'reasoning_budget_message' -NotePropertyValue $reasoningMessage
$spacedArguments = New-V2LlamaServerArguments -Model $spacedSpec -Port '19399' -Alias 'local' `
    -IncludeJinja -IncludeWarmup -IncludeMetrics -IncludeNoWebui
$spacedLine = ConvertTo-V2CommandLine -Arguments $spacedArguments

Assert-Contains -Haystack $spacedLine -Needle ('--reasoning-budget-message "{0}"' -f $reasoningMessage) `
    -Label 'The reasoning-budget message was not emitted as a single quoted value.'

# The assertion that actually matters: split the generated line the way a
# process launcher does and count the tokens. A regression that re-introduces
# the raw-array pattern yields several tokens here instead of one.
function Split-CommandLineForTest {
    param([Parameter(Mandatory = $true)][string]$Line)
    $tokens = [System.Collections.Generic.List[string]]::new()
    $current = [System.Text.StringBuilder]::new()
    $inQuotes = $false
    $started = $false
    foreach ($char in $Line.ToCharArray()) {
        if ($char -eq [char]34) { $inQuotes = -not $inQuotes; $started = $true; continue }
        if ($char -eq ' ' -and -not $inQuotes) {
            if ($started) { [void]$tokens.Add($current.ToString()); [void]$current.Clear(); $started = $false }
            continue
        }
        [void]$current.Append($char)
        $started = $true
    }
    if ($started) { [void]$tokens.Add($current.ToString()) }
    return [string[]]$tokens
}

$argv = Split-CommandLineForTest -Line $spacedLine
$messageIndex = [Array]::IndexOf($argv, '--reasoning-budget-message')
if ($messageIndex -lt 0) {
    throw 'The generated command line lost --reasoning-budget-message entirely.'
}
if ($argv[$messageIndex + 1] -cne $reasoningMessage) {
    throw ("A multi-word argument value was split across argv tokens." +
        "`nexpected: $reasoningMessage`nactual:   $($argv[$messageIndex + 1])")
}
# The stray word that killed the first Huge-256k attempt. If quoting regresses,
# 'budget' becomes an argv entry of its own.
if ($argv -ccontains 'budget') {
    throw 'The reasoning-budget message was split into separate command-line tokens again.'
}
$otIndex = [Array]::IndexOf($argv, '-ot')
if ($otIndex -lt 0 -or $argv[$otIndex + 1] -cne 'blk\.(6[0-3])\.ffn_.*=CPU') {
    throw 'The tensor override did not survive command construction as one argv value.'
}

# The same property through the production path rather than the benchmark path,
# so the two cannot drift apart.
$spacedProduction = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$spacedProduction | Add-Member -NotePropertyName 'reasoning_budget' -NotePropertyValue 24576
$spacedProduction | Add-Member -NotePropertyName 'reasoning_budget_message' -NotePropertyValue $reasoningMessage
$spacedProductionLine = New-V2LlamaServerCommand -Runtime $runtimesById[$spacedProduction.runtime] `
    -Model $spacedProduction -RouterAPIKeyPath $routerAPIKeyPath
$productionArgv = Split-CommandLineForTest -Line $spacedProductionLine
$productionIndex = [Array]::IndexOf($productionArgv, '--reasoning-budget-message')
if ($productionIndex -lt 0 -or $productionArgv[$productionIndex + 1] -cne $reasoningMessage) {
    throw 'The production command line split the multi-word reasoning-budget message.'
}

# 13. The qualification request ceiling. Resolve-V2QualificationRequestBudget is
#    the single source of truth for what one qualification run may generate, and
#    its precedence is the contract the 2026-08-23 campaign violated by letting
#    every profile inherit a coding-fixture default.
function Assert-Budget {
    param(
        [Parameter(Mandatory = $true)][object]$Budget,
        [Parameter(Mandatory = $true)][int]$ExpectedMaxTokens,
        [Parameter(Mandatory = $true)][string]$ExpectedSource,
        [Parameter(Mandatory = $true)][string]$Label
    )
    if ([int]$Budget.max_tokens -ne $ExpectedMaxTokens) {
        throw "$Label`nexpected max_tokens: $ExpectedMaxTokens`nactual:              $($Budget.max_tokens)"
    }
    if ([string]$Budget.source -cne $ExpectedSource) {
        throw "$Label`nexpected source: $ExpectedSource`nactual:          $($Budget.source)"
    }
}

# The shipped canary profiles, by their manifest values.
Assert-Budget -Budget (Resolve-V2QualificationRequestBudget -NPredict 8192) `
    -ExpectedMaxTokens 8192 -ExpectedSource 'profile' `
    -Label 'A Deep/Agent-shaped profile did not derive its request ceiling from n_predict.'
Assert-Budget -Budget (Resolve-V2QualificationRequestBudget -NPredict 32768 -ReasoningBudget 24576) `
    -ExpectedMaxTokens 32768 -ExpectedSource 'profile' `
    -Label 'Huge 256k did not derive its 32768-token request ceiling from n_predict.'
# Gemma declares no n_predict, so each suite keeps its own fixture default and
# the resolver says so by returning 0 rather than inventing a number.
Assert-Budget -Budget (Resolve-V2QualificationRequestBudget) `
    -ExpectedMaxTokens 0 -ExpectedSource 'fixture' `
    -Label 'A profile without n_predict did not fall through to the fixture default.'
# An operator override outranks the profile in both directions.
Assert-Budget -Budget (Resolve-V2QualificationRequestBudget -ExplicitMaxTokens 2048 -NPredict 32768) `
    -ExpectedMaxTokens 2048 -ExpectedSource 'explicit' `
    -Label 'An explicit -MaxTokens did not outrank the profile ceiling.'
Assert-Budget -Budget (Resolve-V2QualificationRequestBudget -ExplicitMaxTokens 16384) `
    -ExpectedMaxTokens 16384 -ExpectedSource 'explicit' `
    -Label 'An explicit -MaxTokens was not honoured without a profile ceiling.'

# 13b. The effective generation ceiling. The server stops at n_predict whatever
#    max_tokens asks for, so min() of the two is the only number a budget rule
#    may use. Mirrored by CEILING_TABLE in scripts/v2/eval/test_qualify_budget.py.
function Assert-EffectiveCeiling {
    param(
        [int]$RequestMaxTokens,
        [int]$NPredict,
        [Parameter(Mandatory = $true)][int]$Expected
    )
    $got = Get-V2EffectiveGenerationCeiling -RequestMaxTokens $RequestMaxTokens -NPredict $NPredict
    if ([int]$got -ne $Expected) {
        throw ("min(request=$RequestMaxTokens, n_predict=$NPredict) resolved to $got; expected $Expected.")
    }
}

Assert-EffectiveCeiling -RequestMaxTokens 0 -NPredict 0 -Expected 0
Assert-EffectiveCeiling -RequestMaxTokens 8192 -NPredict 0 -Expected 8192
Assert-EffectiveCeiling -RequestMaxTokens 0 -NPredict 32768 -Expected 32768
Assert-EffectiveCeiling -RequestMaxTokens 8192 -NPredict 8192 -Expected 8192
Assert-EffectiveCeiling -RequestMaxTokens 32768 -NPredict 32768 -Expected 32768
# The regression: an explicit request above the profile contract is truncated by
# the server, so the ceiling that applies is the profile's.
Assert-EffectiveCeiling -RequestMaxTokens 32768 -NPredict 8192 -Expected 8192
Assert-EffectiveCeiling -RequestMaxTokens 16384 -NPredict 8192 -Expected 8192
# A request below the contract is honoured as asked; the server never raises one.
Assert-EffectiveCeiling -RequestMaxTokens 4096 -NPredict 32768 -Expected 4096

# 13c. budget_profile. Only `deployment` is a baseline. Mirrored by
#    BUDGET_PROFILE_TABLE in scripts/v2/eval/test_qualify_budget.py.
function Assert-BudgetProfile {
    param(
        [Parameter(Mandatory = $true)][string]$Source,
        [int]$RequestMaxTokens,
        [int]$NPredict,
        [Parameter(Mandatory = $true)][string]$Expected
    )
    $got = Get-V2BudgetProfile -Source $Source -RequestMaxTokens $RequestMaxTokens -NPredict $NPredict
    if ([string]$got -cne $Expected) {
        throw ("budget_profile(source=$Source, request=$RequestMaxTokens, n_predict=$NPredict) " +
            "was '$got'; expected '$Expected'.")
    }
}

Assert-BudgetProfile -Source 'fixture' -RequestMaxTokens 0 -NPredict 0 -Expected 'deployment'
Assert-BudgetProfile -Source 'profile' -RequestMaxTokens 8192 -NPredict 8192 -Expected 'deployment'
Assert-BudgetProfile -Source 'profile' -RequestMaxTokens 32768 -NPredict 32768 -Expected 'deployment'
# An explicit ceiling that restates the contract exactly is still the contract.
Assert-BudgetProfile -Source 'explicit' -RequestMaxTokens 8192 -NPredict 8192 -Expected 'deployment'
Assert-BudgetProfile -Source 'explicit' -RequestMaxTokens 32768 -NPredict 32768 -Expected 'deployment'
Assert-BudgetProfile -Source 'explicit' -RequestMaxTokens 4096 -NPredict 8192 -Expected 'constrained'
Assert-BudgetProfile -Source 'explicit' -RequestMaxTokens 8192 -NPredict 32768 -Expected 'constrained'
Assert-BudgetProfile -Source 'explicit' -RequestMaxTokens 32768 -NPredict 8192 -Expected 'expanded'
Assert-BudgetProfile -Source 'explicit' -RequestMaxTokens 16384 -NPredict 8192 -Expected 'expanded'
# With no declared n_predict the per-suite fixture defaults are the contract, and
# a uniform explicit ceiling is compared against the widest of them.
Assert-BudgetProfile -Source 'explicit' -RequestMaxTokens 8192 -NPredict 0 -Expected 'deployment'
Assert-BudgetProfile -Source 'explicit' -RequestMaxTokens 4096 -NPredict 0 -Expected 'constrained'
Assert-BudgetProfile -Source 'explicit' -RequestMaxTokens 16384 -NPredict 0 -Expected 'expanded'

$hugeBudget = Resolve-V2QualificationRequestBudget -NPredict 32768 -ReasoningBudget 24576
if ([int]$hugeBudget.answer_reserve -ne 8192) {
    throw "Huge 256k reported an answer reserve of $($hugeBudget.answer_reserve); 32768 - 24576 = 8192."
}
if (-not $hugeBudget.reserve_ok) {
    throw 'The shipped Huge 256k budget was reported as leaving too little for the answer.'
}
if ($hugeBudget.diagnostic) {
    throw 'A normal profile qualification was flagged as a constrained diagnostic.'
}

# The exact combination the 2026-08-23 campaign ran, and the reason this
# resolver exists: an 8192-token request against a 24576-token thinking budget
# has a negative answer reserve and must never start a model.
$impossibleRefused = $false
try {
    Resolve-V2QualificationRequestBudget -ExplicitMaxTokens 8192 -ReasoningBudget 24576 | Out-Null
}
catch {
    $impossibleRefused = $_.Exception.Message -match 'reasoning_budget'
}
if (-not $impossibleRefused) {
    throw 'max_tokens=8192 with reasoning_budget=24576 was accepted for a normal qualification.'
}

# The shape this hardening pass added: an explicit ceiling ABOVE the profile's
# n_predict. The old resolver let the operator's 32768 outrank the profile and
# computed 32768 - 24576 = 8192, a legal-looking reserve for a run the server
# would have cut off at 8192 with 24576 already spent thinking. The effective
# ceiling is 8192, the real reserve is -16384, and it must be refused as a
# baseline exactly as -MaxTokens 8192 is.
$expandedRefused = ''
try {
    Resolve-V2QualificationRequestBudget -NPredict 8192 -ExplicitMaxTokens 32768 `
        -ReasoningBudget 24576 | Out-Null
}
catch {
    $expandedRefused = $_.Exception.Message
}
if ($expandedRefused -notmatch 'reasoning_budget') {
    throw 'n_predict=8192 with max_tokens=32768 and reasoning_budget=24576 was accepted as a baseline.'
}
if ($expandedRefused -notmatch 'effective generation ceiling of 8192') {
    throw "The refusal did not name the effective generation ceiling: $expandedRefused"
}
if ($expandedRefused -notmatch '-16384') {
    throw "The refusal did not report the real (negative) answer reserve: $expandedRefused"
}
# Named as a diagnostic it is still measurable, and still not a baseline.
$expandedDiagnostic = Resolve-V2QualificationRequestBudget -NPredict 8192 `
    -ExplicitMaxTokens 32768 -ReasoningBudget 24576 -Diagnostic
if ([int]$expandedDiagnostic.effective_generation_ceiling -ne 8192) {
    throw 'The expanded diagnostic did not report an 8192-token effective ceiling.'
}
if ([int]$expandedDiagnostic.answer_reserve -ne -16384 -or $expandedDiagnostic.reserve_ok) {
    throw 'The expanded diagnostic reported a satisfiable answer reserve.'
}
if ([string]$expandedDiagnostic.budget_profile -cne 'expanded') {
    throw "The expanded diagnostic was labelled '$($expandedDiagnostic.budget_profile)'."
}
# Every shipped profile still resolves as the deployment contract it is.
foreach ($shipped in @(
        (Resolve-V2QualificationRequestBudget -NPredict 8192),
        (Resolve-V2QualificationRequestBudget -NPredict 32768 -ReasoningBudget 24576),
        (Resolve-V2QualificationRequestBudget))) {
    if ([string]$shipped.budget_profile -cne 'deployment') {
        throw "A shipped profile was classified as '$($shipped.budget_profile)' rather than deployment."
    }
}

# The same shape reached by silence rather than by an explicit cap: a profile
# with a reasoning budget and no ceiling would inherit a fixture default that
# cannot hold the answer either.
$impossibleByDefaultRefused = $false
try {
    Resolve-V2QualificationRequestBudget -ReasoningBudget 24576 | Out-Null
}
catch {
    $impossibleByDefaultRefused = $_.Exception.Message -match 'fixture default'
}
if (-not $impossibleByDefaultRefused) {
    throw 'A reasoning budget above every fixture default was accepted with no request ceiling.'
}

# Deliberately measuring a constrained cap stays possible, and is stamped.
$diagnosticBudget = Resolve-V2QualificationRequestBudget -ExplicitMaxTokens 8192 `
    -ReasoningBudget 24576 -Diagnostic
if (-not $diagnosticBudget.diagnostic -or $diagnosticBudget.reserve_ok) {
    throw 'The constrained-budget diagnostic did not record itself as constrained.'
}
if ([int]$diagnosticBudget.max_tokens -ne 8192) {
    throw 'The constrained-budget diagnostic did not honour the explicit cap it was asked for.'
}

# A ceiling at or below the 8192 floor is judged against itself rather than
# against an unreachable target, which is what makes the manifest rule and this
# resolver the same rule: reserve min(8192, ceiling), so a ceiling that small
# cannot fund bounded reasoning at all until it is raised. The error has to name
# the profile's own ceiling, not 8192, or the operator is told to clear a bar
# that does not apply to them.
$smallCeilingRefused = ''
try {
    Resolve-V2QualificationRequestBudget -NPredict 4096 -ReasoningBudget 1024 | Out-Null
}
catch {
    $smallCeilingRefused = $_.Exception.Message
}
if ($smallCeilingRefused -notmatch 'at least 4096 are required') {
    throw "A 4096-token ceiling was judged against the 8192-token floor instead of its own: $smallCeilingRefused"
}
$smallVerdict = Test-V2AnswerReserve -RequestCeiling 4096 -ReasoningBudget 1024
if ([int]$smallVerdict.minimum_reserve -ne 4096 -or [int]$smallVerdict.answer_reserve -ne 3072) {
    throw 'Test-V2AnswerReserve did not scale its floor to a ceiling below 8192.'
}
# Raising the ceiling is the documented way out, and it works.
$raisedBudget = Resolve-V2QualificationRequestBudget -NPredict 16384 -ReasoningBudget 8192
if (-not $raisedBudget.reserve_ok -or [int]$raisedBudget.answer_reserve -ne 8192) {
    throw 'A 16384/8192 split was not accepted despite reserving the full 8192-token floor.'
}
# A profile with no reasoning budget is never asked about an answer reserve.
$noReasoning = Resolve-V2QualificationRequestBudget -NPredict 8192
if (-not $noReasoning.reserve_ok -or $null -ne $noReasoning.answer_reserve) {
    throw 'A profile without a reasoning budget was given an answer-reserve verdict.'
}

# 14. The manifest validator and the qualification runner must agree. A profile
#    the manifest accepts has to be one the runner will measure at the ceiling
#    it declares, or a legal manifest becomes an impossible benchmark -- which
#    is the whole defect.
foreach ($budgetModel in @($manifest.models)) {
    $modelNPredict = Get-V2ModelSetting -Model $budgetModel -Name 'n_predict'
    if ($null -eq $modelNPredict) { continue }
    $modelReasoning = Get-V2ModelSetting -Model $budgetModel -Name 'reasoning_budget'
    $resolved = Resolve-V2QualificationRequestBudget -NPredict ([int]$modelNPredict) `
        -ReasoningBudget $(if ($null -ne $modelReasoning) { [int]$modelReasoning } else { -1 })
    if ([int]$resolved.max_tokens -ne [int]$modelNPredict) {
        throw "Model '$($budgetModel.id)' would be qualified at $($resolved.max_tokens) tokens against a declared n_predict of $modelNPredict."
    }
    $modelMaxOutput = Get-V2ModelSetting -Model $budgetModel -Name 'max_output_tokens'
    if ($null -ne $modelMaxOutput -and [int]$resolved.max_tokens -lt [int]$modelMaxOutput) {
        throw "Model '$($budgetModel.id)' would be qualified below its advertised max_output_tokens."
    }
}

# 15. The runner's own wiring, end to end. Sections 12-14 prove the helpers are
#    right; this proves Invoke-V2ProfileQualification.ps1 actually calls them.
#    The 2026-08-23 defect was not a wrong helper -- it was a correct profile
#    ceiling that the runner never forwarded, so `--max-tokens` was absent and
#    every suite fell back to a fixture default. -DryRun resolves and prints
#    exactly what the real run would execute, without loading anything.
$qualificationRunner = Join-Path $PSScriptRoot 'Invoke-V2ProfileQualification.ps1'
$dryRunRoot = Join-Path ([IO.Path]::GetTempPath()) ('v2-dryrun-' + [Guid]::NewGuid().ToString('N'))

function Get-QualificationPlan {
    param([hashtable]$Splat)
    $defaults = @{
        DryRun     = $true
        ModelPath  = 'C:\IA\models\does-not-need-to-exist.gguf'
        Label      = 'dryrun'
        OutputRoot = $dryRunRoot
    }
    foreach ($key in $Splat.Keys) { $defaults[$key] = $Splat[$key] }
    # 6>$null drops the runner's progress banner. A test that prints a plan for
    # every cell it checks buries the one line that matters when it fails.
    return & $qualificationRunner @defaults -WarningAction SilentlyContinue 6>$null
}

function Get-ArgumentValue {
    param([string[]]$Arguments, [string]$Name)
    $index = [Array]::IndexOf($Arguments, $Name)
    if ($index -lt 0 -or $index -eq $Arguments.Count - 1) { return $null }
    return [string]$Arguments[$index + 1]
}

# Huge 256k: the profile whose declared contract the campaign never measured.
$hugePlan = Get-QualificationPlan -Splat @{
    Label                  = 'huge-256k'
    ContextTokens          = 262144
    NPredict               = 32768
    ReasoningBudget        = 24576
    ReasoningBudgetMessage = 'Thinking budget reached. Stop analysing and write the final answer now.'
}
if ((Get-ArgumentValue -Arguments $hugePlan.qualify_arguments -Name '--max-tokens') -cne '32768') {
    throw 'Huge 256k did not forward its 32768-token profile ceiling to qualify.py.'
}
if ((Get-ArgumentValue -Arguments $hugePlan.qualify_arguments -Name '--max-tokens-source') -cne 'profile') {
    throw 'Huge 256k did not record that its request ceiling came from the profile.'
}
if ((Get-ArgumentValue -Arguments $hugePlan.qualify_arguments -Name '--reasoning-budget') -cne '24576') {
    throw 'Huge 256k did not report its reasoning budget to qualify.py.'
}
if ([int]$hugePlan.request_budget.answer_reserve -ne 8192) {
    throw 'The Huge 256k plan did not report an 8192-token answer reserve.'
}
if ($hugePlan.qualify_arguments -ccontains '--allow-constrained-request-budget') {
    throw 'A normal Huge 256k qualification asked to allow a constrained request budget.'
}
if ($hugePlan.started) { throw 'A dry run reported that it started something.' }

# Deep and Agent both declare n_predict 8192, which happens to equal the coding
# fixture default. Asserted anyway: the value has to arrive by derivation, and
# --max-tokens-source is what tells a future reader which it was.
foreach ($profile in @('deep-32k', 'agent-128k')) {
    $plan = Get-QualificationPlan -Splat @{ Label = $profile; NPredict = 8192 }
    if ((Get-ArgumentValue -Arguments $plan.qualify_arguments -Name '--max-tokens') -cne '8192') {
        throw "$profile did not forward its 8192-token profile ceiling to qualify.py."
    }
    if ((Get-ArgumentValue -Arguments $plan.qualify_arguments -Name '--max-tokens-source') -cne 'profile') {
        throw "$profile did not record that its request ceiling came from the profile."
    }
}

# Gemma declares no n_predict, so the fixtures keep their own defaults and the
# plan says so rather than inventing a ceiling.
$gemmaPlan = Get-QualificationPlan -Splat @{ Label = 'gemma4-12b'; ContextTokens = 131072 }
if ($gemmaPlan.qualify_arguments -ccontains '--max-tokens') {
    throw 'A profile without n_predict invented a request ceiling instead of using fixture defaults.'
}
if ((Get-ArgumentValue -Arguments $gemmaPlan.qualify_arguments -Name '--max-tokens-source') -cne 'fixture') {
    throw 'A profile without n_predict did not record the fixture-default origin.'
}
if ($null -ne $gemmaPlan.request_budget.effective_max_tokens) {
    throw 'A fixture-default plan reported a numeric effective ceiling.'
}

# The profile's n_predict reaches qualify.py separately from the request, so the
# verifier can compute min(max_tokens, n_predict) instead of trusting a request
# the server is about to truncate.
if ((Get-ArgumentValue -Arguments $hugePlan.qualify_arguments -Name '--n-predict') -cne '32768') {
    throw 'Huge 256k did not forward its n_predict to qualify.py.'
}
if ([string]$hugePlan.request_budget.budget_profile -cne 'deployment') {
    throw "A profile qualified at its own n_predict was labelled '$($hugePlan.request_budget.budget_profile)'."
}
if ([int]$hugePlan.request_budget.effective_generation_ceiling -ne 32768) {
    throw 'The Huge 256k plan did not report a 32768-token effective generation ceiling.'
}
if ($gemmaPlan.qualify_arguments -ccontains '--n-predict') {
    throw 'A profile without n_predict forwarded one anyway.'
}
if ([string]$gemmaPlan.request_budget.budget_profile -cne 'deployment') {
    throw 'A fixture-default plan was not labelled as the deployment contract.'
}

# An explicit ceiling that is not the profile's contract is a diagnostic cell,
# whichever side of the contract it falls on, and the plan has to say so before
# the night it costs hours -- not afterwards in a report someone re-reads.
$constrainedPlan = Get-QualificationPlan -Splat @{
    Label = 'below'; NPredict = 32768; MaxTokens = 8192
}
if ([string]$constrainedPlan.request_budget.budget_profile -cne 'constrained') {
    throw "An 8192-token cap on a 32768-token profile was labelled '$($constrainedPlan.request_budget.budget_profile)'."
}
$expandedPlan = Get-QualificationPlan -Splat @{
    Label = 'above'; NPredict = 8192; MaxTokens = 32768
}
if ([string]$expandedPlan.request_budget.budget_profile -cne 'expanded') {
    throw "A 32768-token cap on an 8192-token profile was labelled '$($expandedPlan.request_budget.budget_profile)'."
}
if ([int]$expandedPlan.request_budget.effective_generation_ceiling -ne 8192) {
    throw 'An expanded plan reported more effective generation headroom than n_predict allows.'
}
# The request itself is still recorded verbatim: the operator asked for 32768 and
# the report must not quietly rewrite that to 8192.
if ((Get-ArgumentValue -Arguments $expandedPlan.qualify_arguments -Name '--max-tokens') -cne '32768') {
    throw 'An expanded plan rewrote the operator request instead of recording it.'
}
if ([int]$expandedPlan.request_budget.request_max_tokens -ne 32768) {
    throw 'An expanded plan did not record the request the operator actually made.'
}
# The runner refuses the physically impossible expansion before loading anything.
$expandedRunnerRefused = ''
try {
    Get-QualificationPlan -Splat @{
        Label = 'expanded-impossible'; NPredict = 8192; MaxTokens = 32768; ReasoningBudget = 24576
    } | Out-Null
}
catch {
    $expandedRunnerRefused = $_.Exception.Message
}
if ($expandedRunnerRefused -notmatch 'effective generation ceiling of 8192') {
    throw "The runner accepted -NPredict 8192 -MaxTokens 32768 -ReasoningBudget 24576: $expandedRunnerRefused"
}

# An operator override still wins, and is labelled as an override.
$overridePlan = Get-QualificationPlan -Splat @{
    Label = 'override'; NPredict = 32768; MaxTokens = 4096
}
if ((Get-ArgumentValue -Arguments $overridePlan.qualify_arguments -Name '--max-tokens') -cne '4096') {
    throw 'An explicit -MaxTokens did not reach qualify.py.'
}
if ((Get-ArgumentValue -Arguments $overridePlan.qualify_arguments -Name '--max-tokens-source') -cne 'explicit') {
    throw 'An explicit -MaxTokens was not labelled as an override.'
}

# The impossible combination must be refused by the runner, not only by the
# helper, and must be refused before anything expensive happens.
$runnerRefused = $false
try {
    Get-QualificationPlan -Splat @{
        Label = 'impossible'; MaxTokens = 8192; ReasoningBudget = 24576
    } | Out-Null
}
catch {
    $runnerRefused = $_.Exception.Message -match 'reasoning_budget'
}
if (-not $runnerRefused) {
    throw 'The qualification runner accepted max_tokens=8192 against reasoning_budget=24576.'
}

# ... and must stay available when the constrained cap IS the experiment.
$diagnosticPlan = Get-QualificationPlan -Splat @{
    Label = 'constrained'; MaxTokens = 8192; ReasoningBudget = 24576
    ConstrainedRequestBudgetDiagnostic = $true
}
if (-not ($diagnosticPlan.qualify_arguments -ccontains '--allow-constrained-request-budget')) {
    throw 'The constrained diagnostic did not tell qualify.py to allow the constrained cap.'
}
if (-not $diagnosticPlan.request_budget.constrained_diagnostic) {
    throw 'The constrained diagnostic plan did not label itself.'
}

# The runner also has to survive its own multi-word argument, all the way to the
# command line it would execute. This is section 12's property at the call site.
$hugeArgv = Split-CommandLineForTest -Line $hugePlan.server_command
$hugeMessageIndex = [Array]::IndexOf($hugeArgv, '--reasoning-budget-message')
if ($hugeMessageIndex -lt 0 -or
    $hugeArgv[$hugeMessageIndex + 1] -cne 'Thinking budget reached. Stop analysing and write the final answer now.') {
    throw 'The qualification runner split its multi-word reasoning-budget message.'
}
if ($hugeArgv -ccontains 'budget') {
    throw 'The qualification runner emitted the reasoning-budget message as separate tokens again.'
}

# 16. Context tiers (docs/adr/0024). The generator turns a model with placements
#    into one llama-swap block per tier, and a model without them into exactly
#    the block it always produced.
$repoRoot = Get-V2RepoRoot
$manifestSha = ('A' * 64)

# Every option the generator can emit, as a runtime's --help would list it. The
# per-tier flag check is run against this so it proves the generator, not a
# particular binary; the two real runtimes were checked against the same list by
# reading their llama-common.dll option tables (docs/adr/0024).
$fullHelp = @'
usage: llama-server [options]
  -m,    --model FNAME
         --host HOST
         --port PORT
  -a,    --alias STRING
         --device <dev1,dev2,..>
  -sm,   --split-mode {none,layer,row}
  -ngl,  --gpu-layers N
  -fa,   --flash-attn [on|off|auto]
  -c,    --ctx-size N
  -b,    --batch-size N
  -ub,   --ubatch-size N
  -ctk,  --cache-type-k TYPE
  -ctv,  --cache-type-v TYPE
  -np,   --parallel N
  -cb,   --cont-batching
         --context-shift, --no-context-shift
         --kv-unified
  -t,    --threads N
  -tb,   --threads-batch N
  -cram, --cache-ram N
  -cmoe, --cpu-moe
  -ncmoe, --n-cpu-moe N
  -n,    --n-predict N
         --reasoning-budget N
         --reasoning-budget-message MESSAGE
  -ctxcp, --ctx-checkpoints N
  -cms,  --checkpoint-min-step N
         --cache-idle-slots, --no-cache-idle-slots
         --spec-type TYPE
         --fit [on|off]
         --spec-draft-n-max N
         --spec-draft-n-ubatch N
  -ot,   --override-tensor SPEC
         --load-mode {auto,none,mmap,mlock,mmap+mlock,dio}
         --lazy-mode {auto,on,off}
         --rope-scaling {none,linear,yarn}
         --rope-scale N
         --yarn-orig-ctx N
  -mm,   --mmproj FILE
         --no-mmproj-offload
         --jinja
         --chat-template-file FNAME
         --warmup
         --metrics
         --no-webui
         --api-key-file FNAME
         --log-disable
'@
$fullFlags = Get-V2SupportedFlags -HelpText $fullHelp
$flagsByHash = @{}
foreach ($build in $manifest.runtimes) { $flagsByHash[$build.artifact.sha256] = $fullFlags }

function Split-V2SwapBlocks {
    # One entry per top-level model key of a generated llama-swap models: section.
    param([Parameter(Mandatory = $true)][string[]]$Lines)
    $blocks = [ordered]@{}
    $current = $null
    foreach ($line in $Lines) {
        if ($line -cmatch '^  ([a-z0-9][a-z0-9._-]*):$') {
            $current = $Matches[1]
            $blocks[$current] = [System.Collections.Generic.List[string]]::new()
        }
        if ($null -eq $current) { throw "A generated block line precedes any model key: $line" }
        $blocks[$current].Add($line)
    }
    return $blocks
}

# 16a. Golden: a model without placements generates the block the pre-tier loop
#      produced, line for line. The golden file was made by the generator and the
#      loop at 3f2bad4, not by the code under test.
$goldenFixture = Get-Content -LiteralPath (Join-Path $repoRoot 'testdata\swap-golden\untiered.model.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$goldenLines = @(Get-Content -LiteralPath (Join-Path $repoRoot 'testdata\swap-golden\untiered.block.yaml') -Encoding UTF8)
$actualLines = @(New-V2SwapModelBlocks -Model $goldenFixture.model -Runtime $goldenFixture.runtime `
        -RouterAPIKeyPath $routerAPIKeyPath -ManifestSha256 $manifestSha -SupportedFlags $fullFlags)
if ($goldenLines.Count -ne $actualLines.Count) {
    throw "The untiered golden block has $($goldenLines.Count) lines; the generator produced $($actualLines.Count)."
}
for ($i = 0; $i -lt $goldenLines.Count; $i++) {
    Assert-CommandEquals -Expected $goldenLines[$i] -Actual $actualLines[$i] -Label "Untiered golden block differs at line $($i + 1)."
}

# A fork runtime keeps its two extra metadata lines and an upstream one never gets them.
$forkRuntime = ($goldenFixture.runtime | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
Set-V2ObjectProperty -Object $forkRuntime -Name 'variant' -Value 'fork'
Set-V2ObjectProperty -Object $forkRuntime -Name 'provenance' -Value ([pscustomobject]@{ source_revision = ('1' * 40) })
$forkLines = @(New-V2SwapModelBlocks -Model $goldenFixture.model -Runtime $forkRuntime -RouterAPIKeyPath $routerAPIKeyPath -ManifestSha256 $manifestSha)
if ($forkLines.Count -ne $goldenLines.Count + 2 -or $forkLines[-2] -cne "      runtime_variant: 'fork'" -or $forkLines[-1] -cne "      runtime_commit: '$('1' * 40)'") {
    throw 'A fork runtime did not add exactly its two provenance metadata lines to an untiered block.'
}

# 16b. Every model of the manifest without placements: one block, keyed by its own
#      id, with none of the tier-only lines.
$untieredCount = 0
foreach ($entry in @($manifest.models | Where-Object { $null -eq $_.PSObject.Properties['placements'] })) {
    $lines = @(New-V2SwapModelBlocks -Model $entry -Runtime $runtimesById[$entry.runtime] `
            -RouterAPIKeyPath $routerAPIKeyPath -ManifestSha256 $manifestSha -SupportedFlags $fullFlags)
    $blocks = Split-V2SwapBlocks -Lines $lines
    if (@($blocks.Keys).Count -ne 1 -or @($blocks.Keys)[0] -cne [string]$entry.id) {
        throw "Model '$($entry.id)' has no placements and must generate exactly one block keyed by its id."
    }
    foreach ($forbidden in @('useModelName', 'public_model:', 'placement:')) {
        Assert-NotContains -Haystack ($lines -join "`n") -Needle $forbidden -Label "Untiered model '$($entry.id)' got a tier-only line."
    }
    $untieredCount++
}
if ($untieredCount -lt 1) { throw 'No untiered model was available to prove the single-block path.' }

# 16c. Every tiered model of the manifest: N blocks, each its own process.
$tieredCount = 0
$tierBlockCount = 0
foreach ($entry in @($manifest.models | Where-Object { $null -ne $_.PSObject.Properties['placements'] })) {
    $runtime = $runtimesById[$entry.runtime]
    $declaredTiers = @($entry.placements)
    $lines = @(New-V2SwapModelBlocks -Model $entry -Runtime $runtime -RouterAPIKeyPath $routerAPIKeyPath `
            -ManifestSha256 $manifestSha -SupportedFlags $fullFlags -RuntimesById $runtimesById -FlagsByHash $flagsByHash)
    $blocks = Split-V2SwapBlocks -Lines $lines
    $blockIndex = 0
    $variantCount = 0
    foreach ($raw in $declaredTiers) {
        $variantCount += @(Get-V2ModelSetting -Model $raw -Name 'variants' -Default @()).Count
    }
    if (@($blocks.Keys).Count -ne ($declaredTiers.Count + $variantCount)) {
        throw "Model '$($entry.id)' declares $($declaredTiers.Count) tiers plus $variantCount variants and generated $(@($blocks.Keys).Count) blocks."
    }
    $baseCommand = New-V2LlamaServerCommand -Runtime $runtime -Model $entry -RouterAPIKeyPath $routerAPIKeyPath
    $matchedTopTier = $false
    for ($i = 0; $i -lt $declaredTiers.Count; $i++) {
        $tier = $declaredTiers[$i]
        $key = Get-V2PlacementRouterKey -Id ([string]$entry.id) -Name ([string]$tier.name)
        if (@($blocks.Keys)[$blockIndex] -cne $key) {
            throw "Unexpected block at index $blockIndex for '$($entry.id)', expected '$key'."
        }
        $blockIndex++
        $text = ($blocks[$key] -join "`n")
        Assert-Contains -Haystack $text -Needle $runtime.artifact.path -Label "Wrong base runtime in '$key'."
        Assert-Contains -Haystack $text -Needle "runtime: '$($runtime.id)'" -Label "Wrong runtime metadata in '$key'."
        Assert-Contains -Haystack $text -Needle "    useModelName: '$($entry.id)'" -Label "Block '$key' does not serve the public model id."
        Assert-Contains -Haystack $text -Needle " --alias $($entry.id) " -Label "Block '$key' does not alias the public model id."
        Assert-NotContains -Haystack $text -Needle " --alias $key " -Label "Block '$key' aliases its own router key instead of the public id."
        Assert-Contains -Haystack $text -Needle " --ctx-size $($tier.context_tokens) " -Label "Block '$key' lost its tier's context."
        Assert-Contains -Haystack $text -Needle "      context_tokens: $($tier.context_tokens)`n" -Label "Block '$key' metadata lost its tier's context."
        Assert-Contains -Haystack $text -Needle "      public_model: '$($entry.id)'" -Label "Block '$key' metadata lost its public model."
        Assert-Contains -Haystack $text -Needle "      placement: '$($tier.name)'" -Label "Block '$key' metadata lost its tier name."
        Assert-Contains -Haystack $text -Needle "[$($tier.name)]'" -Label "Block '$key' display name does not name its tier."

        $ropeDeclared = ($null -ne $tier.PSObject.Properties['rope_scaling'])
        if ($ropeDeclared) {
            # A vision projector (ADR 0029) sits between the YaRN flags and --jinja.
            $afterYarn = ' --jinja'
            if ($null -ne $entry.PSObject.Properties['mmproj']) { $afterYarn = ' --mmproj ' }
            Assert-Contains -Haystack $text -Needle "--rope-scaling $($tier.rope_scaling) --rope-scale $($tier.rope_scale) --yarn-orig-ctx $($tier.yarn_orig_ctx)$afterYarn" `
                -Label "Block '$key' does not emit the YaRN flags in order before the projector and --jinja."
        }
        else {
            foreach ($flag in @('--rope-scaling', '--rope-scale', '--yarn-orig-ctx')) {
                Assert-NotContains -Haystack $text -Needle $flag -Label "Block '$key' emitted $flag without declaring it."
            }
        }
        if ($null -ne $tier.PSObject.Properties['moe_offload']) {
            Assert-Contains -Haystack $text -Needle " --n-cpu-moe $($tier.moe_offload.cpu_layers) " -Label "Block '$key' did not apply its tier's MoE offload."
        }
        $tierExperimental = ($null -ne $tier.PSObject.Properties['experimental'] -and [bool]$tier.experimental)
        if ([int]$tier.context_tokens -eq [int]$entry.context_tokens -and -not $tierExperimental) {
            # The model-level fields describe this tier, so its command line is
            # the one the model produced before tiers existed.
            Assert-Contains -Haystack $text -Needle $baseCommand -Label "The largest non-experimental tier of '$($entry.id)' no longer generates the model's own command line."
            $matchedTopTier = $true
        }
        $tierBlockCount++
        foreach ($variant in @(Get-V2ModelSetting -Model $tier -Name 'variants' -Default @())) {
            $variantKey = "$key--$($variant.name)"
            if (@($blocks.Keys)[$blockIndex] -cne $variantKey) { throw "Missing or reordered block '$variantKey'." }
            $blockIndex++
            $tierBlockCount++
            $variantText = $blocks[$variantKey] -join "`n"
            $expectedRuntime = $runtimesById[(Get-V2ModelSetting -Model $variant -Name 'runtime' -Default $entry.runtime)]
            Assert-Contains -Haystack $variantText -Needle $expectedRuntime.artifact.path -Label "Wrong runtime in '$variantKey'."
            Assert-Contains -Haystack $variantText -Needle "runtime: '$($expectedRuntime.id)'" -Label "Wrong runtime metadata in '$variantKey'."
            if ($expectedRuntime.id -ne $runtime.id) {
                Assert-NotContains -Haystack $variantText -Needle $runtime.artifact.path -Label "Base runtime leaked into '$variantKey'."
            }
            foreach ($needle in @("useModelName: '$($entry.id)'", " --alias $($entry.id) ", " --ctx-size $($tier.context_tokens) ",
                    "placement: '$($tier.name)'", "placement_variant: '$($variant.name)'", ' --fit off ', " --ubatch-size $($variant.ubatch_size) ")) {
                Assert-Contains -Haystack $variantText -Needle $needle -Label "Variant '$variantKey' lost $needle."
            }
            $cpu = Get-V2ModelSetting -Model $variant.moe_offload -Name 'cpu_layers'
            $moeFlag = if ($null -ne $cpu) { " --n-cpu-moe $cpu " } else { ' --cpu-moe ' }
            Assert-Contains -Haystack $variantText -Needle $moeFlag -Label "Wrong CPU split in '$variantKey'."
            $spec = Get-V2ModelSetting -Model $variant -Name 'spec_decoding' -Default (Get-V2ModelSetting -Model $entry -Name 'spec_decoding')
            if ($null -ne $spec) {
                Assert-Contains -Haystack $variantText -Needle " --spec-type draft-mtp --spec-draft-n-max $($spec.draft_n_max) " -Label "Missing MTP in '$variantKey'."
            }
            else { Assert-NotContains -Haystack $variantText -Needle ' --spec-type ' -Label "MTP leaked to '$variantKey'." }
            $draftSize = $null
            if ($null -ne $spec) { $draftSize = Get-V2ModelSetting -Model $spec -Name 'draft_n_ubatch' }
            if ($null -ne $draftSize) {
                Assert-Contains -Haystack $variantText -Needle " --spec-draft-n-ubatch $draftSize " -Label "Wrong draft microbatch in '$variantKey'."
            }
            else { Assert-NotContains -Haystack $variantText -Needle ' --spec-draft-n-ubatch ' -Label "Draft microbatch leaked to '$variantKey'." }
            foreach ($pair in @(@('threads','--threads'), @('cache_ram_mib','--cache-ram'))) {
                $override = Get-V2ModelSetting -Model $variant -Name $pair[0]
                if ($null -ne $override) {
                    Assert-Contains -Haystack $variantText -Needle " $($pair[1]) $override " -Label "Wrong $($pair[0]) in '$variantKey'."
                }
            }
            if (Test-V2ModelSettingDeclared -Model $variant -Name 'mmproj_offload') {
                if (($variantText -match ' --no-mmproj-offload ') -eq [bool]$variant.mmproj_offload) { throw "Wrong projector in '$variantKey'." }
            }
        }
    }
    if (-not $matchedTopTier) { throw "Model '$($entry.id)' has no tier that reproduces its model-level command line." }
    $tieredCount++
}
if ($tieredCount -lt 5) { throw "Only $tieredCount tiered models were generated; the roster declares more." }

# The base can run without draft microbatch support. A runtime which lacks
# that flag must fail generation at the first variant that actually needs it.
$qwenDraft = @($manifest.models | Where-Object { $_.id -eq 'qwen4-35b-a3b-iq3xxs-512k' })[0]
$withoutDraftBatch = Get-V2SupportedFlags -HelpText ($fullHelp.Replace('--spec-draft-n-ubatch N', ''))
$otherBuild = $runtimesById[$qwenDraft.placements[0].variants[0].runtime]
$withoutDraftByHash = $flagsByHash.Clone()
$withoutDraftByHash[$otherBuild.artifact.sha256] = $withoutDraftBatch
$draftRejected = ''
try {
    [void](New-V2SwapModelBlocks -Model $qwenDraft -Runtime $runtimesById[$qwenDraft.runtime] -RouterAPIKeyPath $routerAPIKeyPath `
            -ManifestSha256 $manifestSha -SupportedFlags $fullFlags -RuntimesById $runtimesById -FlagsByHash $withoutDraftByHash)
}
catch { $draftRejected = $_.Exception.Message }
if (-not $draftRejected.Contains($otherBuild.id) -or $draftRejected -notmatch '--spec-draft-n-ubatch' -or $draftRejected -notmatch 'qwen4-35b-a3b-iq3xxs-512k--32k--[a-z0-9]+') {
    throw "Expected the missing draft flag and the affected router key in the error, got: $draftRejected"
}
$baseOnly = $qwenDraft | ConvertTo-Json -Depth 30 | ConvertFrom-Json
$baseOnly.placements[0].PSObject.Properties.Remove('variants')
[void](New-V2SwapModelBlocks -Model $baseOnly -Runtime $runtimesById[$qwenDraft.runtime] -RouterAPIKeyPath $routerAPIKeyPath `
        -ManifestSha256 $manifestSha -SupportedFlags $withoutDraftBatch)

# 16d. The runtime flag check covers the YaRN flags: a runtime whose option list
#      lacks them cannot serve the experimental tier, and generation says so at
#      configuration time, naming the tier.
$coder = @($manifest.models | Where-Object { $_.id -eq 'gemma4-12b-coding-monkey-q4km' })[0]
$helpWithoutYarn = Get-V2SupportedFlags -HelpText (($fullHelp -split "`n" | Where-Object { $_ -notmatch 'rope-scal|yarn-orig-ctx' }) -join "`n")
$yarnRejected = ''
try {
    [void](New-V2SwapModelBlocks -Model $coder -Runtime $runtimesById[$coder.runtime] -RouterAPIKeyPath $routerAPIKeyPath `
            -ManifestSha256 $manifestSha -SupportedFlags $helpWithoutYarn)
}
catch { $yarnRejected = $_.Exception.Message }
if ($yarnRejected -notmatch '--rope-scaling' -or $yarnRejected -notmatch '--yarn-orig-ctx' -or $yarnRejected -notmatch 'gemma4-12b-coding-monkey-q4km \(1024k\)') {
    throw "A runtime without YaRN flags accepted the experimental tier, or the refusal did not name the tier: $yarnRejected"
}
# Dropping only the experimental tier makes the same runtime acceptable: the other
# tiers need nothing the baseline lacks.
$coderWithoutYarnTier = ($coder | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$coderWithoutYarnTier.placements = @($coderWithoutYarnTier.placements | Where-Object { $_.name -ne '1024k' })
[void](New-V2SwapModelBlocks -Model $coderWithoutYarnTier -Runtime $runtimesById[$coder.runtime] -RouterAPIKeyPath $routerAPIKeyPath `
        -ManifestSha256 $manifestSha -SupportedFlags $helpWithoutYarn)

# 16e. Overlay semantics. A tier overrides only what it states, the model is not
#      mutated, and the public id survives.
$qwen36 = @($manifest.models | Where-Object { $_.id -eq 'qwen36-35b-a3b-huge-256k' })[0]
$qwen36Tiers = @(Get-V2ModelPlacements -Model $qwen36)
if ($qwen36Tiers.Count -ne 2 -or $qwen36Tiers[0].RouterKey -cne 'qwen36-35b-a3b-huge-256k--128k' -or $qwen36Tiers[1].RouterKey -cne 'qwen36-35b-a3b-huge-256k--256k') {
    throw 'Get-V2ModelPlacements did not return the 128k and 256k tiers of the Qwen 3.6 profile in order.'
}
if ([int]$qwen36Tiers[0].Model.moe_offload.cpu_layers -ne 10 -or [int]$qwen36.moe_offload.cpu_layers -ne 8 -or [int]$qwen36Tiers[1].Model.moe_offload.cpu_layers -ne 8) {
    throw 'The 128k tier did not override the MoE offload, or the overlay leaked into the model or the largest tier.'
}
if ([int]$qwen36Tiers[0].Model.context_tokens -ne 131072 -or [int]$qwen36.context_tokens -ne 262144) {
    throw 'The tier overlay changed the model context, or did not apply the tier context.'
}
if ([string]$qwen36Tiers[0].Model.id -cne 'qwen36-35b-a3b-huge-256k' -or $null -ne $qwen36Tiers[0].Model.PSObject.Properties['placements']) {
    throw 'An effective tier model must keep the public id and carry no placements of its own.'
}
if ([int]$qwen36Tiers[0].Model.n_predict -ne [int]$qwen36.n_predict -or $qwen36Tiers[0].Model.cache_type_k -cne $qwen36.cache_type_k) {
    throw 'A tier lost a field it did not override.'
}
if (@(Get-V2ModelPlacements -Model $goldenFixture.model).Count -ne 0) {
    throw 'A model without placements must return no tiers.'
}

# 16f. YaRN flags in the argument builder: after the tensor overrides, before
#      --jinja, and never emitted unless the tier declares them.
$yarnModel = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$yarnModel | Add-Member -NotePropertyName 'tensor_overrides' -NotePropertyValue @([pscustomobject]@{ pattern = 'blk\.6[0-3]\.ffn_.*'; buffer = 'CPU' })
$yarnModel | Add-Member -NotePropertyName 'rope_scaling' -NotePropertyValue 'yarn'
$yarnModel | Add-Member -NotePropertyName 'rope_scale' -NotePropertyValue 4
$yarnModel | Add-Member -NotePropertyName 'yarn_orig_ctx' -NotePropertyValue 262144
$yarnCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$yarnModel.runtime] -Model $yarnModel -RouterAPIKeyPath $routerAPIKeyPath
Assert-Contains -Haystack $yarnCommand -Needle '-ot "blk\.6[0-3]\.ffn_.*=CPU" --rope-scaling yarn --rope-scale 4 --yarn-orig-ctx 262144 --jinja' `
    -Label 'The YaRN flags are not emitted after the tensor overrides and before --jinja.'
$yarnScaleOnly = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$yarnScaleOnly | Add-Member -NotePropertyName 'rope_scale' -NotePropertyValue 2.5
Assert-Contains -Haystack (New-V2LlamaServerCommand -Runtime $runtimesById[$yarnScaleOnly.runtime] -Model $yarnScaleOnly -RouterAPIKeyPath $routerAPIKeyPath) `
    -Needle '--rope-scale 2.5 --jinja' -Label 'A fractional rope_scale was not emitted verbatim.'
Assert-NotContains -Haystack (New-V2LlamaServerCommand -Runtime $runtimesById[$template.runtime] -Model $template -RouterAPIKeyPath $routerAPIKeyPath) `
    -Needle '--rope' -Label 'A model without YaRN fields emitted a rope flag.'

# 16g. The router-key map the deployment marker carries lists tiered models only.
$keyMap = Get-V2RouterKeyMap -Models @($manifest.models | Where-Object { $_.deployments -contains 'canary' })
$canaryTiered = @($manifest.models | Where-Object { $_.deployments -contains 'canary' -and $null -ne $_.PSObject.Properties['placements'] })
if (@($keyMap.Keys).Count -ne $canaryTiered.Count) {
    throw 'The router-key map does not list exactly the canary models that have placements.'
}
if ($keyMap.Contains('qwen38-27b-deep-32k')) { throw 'An untiered model appears in the router-key map.' }
$gemmaMap = @($keyMap['gemma4-12b-qat-ud-q4xl-256k'])
if ($gemmaMap.Count -ne 3 -or $gemmaMap[2].key -cne 'gemma4-12b-qat-ud-q4xl-256k--512k' -or -not $gemmaMap[2].experimental -or $gemmaMap[0].experimental -or [int]$gemmaMap[0].context_tokens -ne 32768) {
    throw 'The router-key map entry of the public model is wrong.'
}
foreach ($model in $canaryTiered) {
    $expected = @(Get-V2RouterPlacements -Model $model | ForEach-Object { $_.RouterKey })
    $actual = @($keyMap[$model.id] | ForEach-Object { $_.key })
    if (($actual -join ',') -cne ($expected -join ',')) { throw "Wrong router-key map for '$($model.id)'." }
}
$mapJson = $keyMap | ConvertTo-Json -Depth 6
if (($mapJson | ConvertFrom-Json).PSObject.Properties['gemma4-12b-qat-ud-q4xl-256k'] -eq $null) {
    throw 'The router-key map does not survive the JSON round trip the deployment marker applies.'
}

# 16h. The vision projector (ADR 0029): --mmproj, quoted like --model, after the
#      YaRN flags and before --jinja; --no-mmproj-offload only when offload is
#      false; nothing without the field; and a runtime that does not list the
#      flags cannot serve the model.
$projectorFixture = [pscustomobject]@{
    artifact = [pscustomobject]@{ path = 'C:\IA\models\example GGUF\mmproj-F16.gguf'; bytes = 1; sha256 = ('A' * 64) }
    source   = [pscustomobject]@{ repository = 'unsloth/example-GGUF'; revision = ('a' * 40); filename = 'mmproj-F16.gguf'; license = 'Apache-2.0' }
}
$seeing = ($template | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$seeing | Add-Member -NotePropertyName 'mmproj' -NotePropertyValue $projectorFixture
$seeingCommand = New-V2LlamaServerCommand -Runtime $runtimesById[$seeing.runtime] -Model $seeing -RouterAPIKeyPath $routerAPIKeyPath
Assert-Contains -Haystack $seeingCommand -Needle '--context-shift --mmproj "C:\IA\models\example GGUF\mmproj-F16.gguf" --jinja' `
    -Label 'The vision projector is not emitted, quoted, right before --jinja.'
Assert-NotContains -Haystack $seeingCommand -Needle '--no-mmproj-offload' -Label 'A projector without offload=false was kept off the GPU.'
$seeingOnCpu = ($seeing | ConvertTo-Json -Depth 20 | ConvertFrom-Json)
$seeingOnCpu.mmproj | Add-Member -NotePropertyName 'offload' -NotePropertyValue $false
Assert-Contains -Haystack (New-V2LlamaServerCommand -Runtime $runtimesById[$seeingOnCpu.runtime] -Model $seeingOnCpu -RouterAPIKeyPath $routerAPIKeyPath) `
    -Needle '--mmproj "C:\IA\models\example GGUF\mmproj-F16.gguf" --no-mmproj-offload --jinja' -Label 'offload=false did not emit --no-mmproj-offload.'
Assert-NotContains -Haystack (New-V2LlamaServerCommand -Runtime $runtimesById[$template.runtime] -Model $template -RouterAPIKeyPath $routerAPIKeyPath) `
    -Needle '--mmproj' -Label 'A model without a projector emitted --mmproj.'
$helpWithoutProjector = Get-V2SupportedFlags -HelpText (($fullHelp -split "`n" | Where-Object { $_ -notmatch 'mmproj' }) -join "`n")
$projectorRejected = ''
try {
    [void](New-V2SwapModelBlocks -Model $seeing -Runtime $runtimesById[$seeing.runtime] -RouterAPIKeyPath $routerAPIKeyPath `
            -ManifestSha256 $manifestSha -SupportedFlags $helpWithoutProjector)
}
catch { $projectorRejected = $_.Exception.Message }
if ($projectorRejected -notmatch '--mmproj') {
    throw "A runtime without --mmproj accepted a model with a vision projector: $projectorRejected"
}
[void](New-V2SwapModelBlocks -Model $seeing -Runtime $runtimesById[$seeing.runtime] -RouterAPIKeyPath $routerAPIKeyPath `
        -ManifestSha256 $manifestSha -SupportedFlags $fullFlags)

if (Test-Path -LiteralPath $dryRunRoot) {
    Remove-Item -LiteralPath $dryRunRoot -Recurse -Force -ErrorAction SilentlyContinue
}

if (-not $Quiet) {
    [pscustomobject]@{
        manifest              = (Resolve-Path -LiteralPath $ManifestPath).Path
        byte_stable_models    = $untunedCount
        byte_stable_stripped  = $strippedCount
        generation_tests      = 17
        vision_generation_tests = 5
        tier_generation_tests = $tierBlockCount
        untiered_golden_models = $untieredCount
        argv_quoting_tests    = 5
        request_budget_tests  = 36
        runner_wiring_tests   = 27
        valid                 = $true
    } | ConvertTo-Json -Depth 3
}
