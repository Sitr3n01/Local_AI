<#
.SYNOPSIS
Self-test for fixed request shaping in the PowerShell measurement scripts (card S9).

.DESCRIPTION
No GPU, no llama-server, no edge. Five things are pinned:

1. The tier a run measures: for every model in the manifest, the default is its
   largest non-experimental placement and the model at that tier has that
   window; every placement can be named; a model without placements sends no
   X-CIA-Context; "auto" and unknown tiers are refused.
2. The request headers, byte for byte.
3. The validity verdict, against eval/shaping-cases.json, the same table the
   Python suite (eval/test_cia_shaping.py) reads.
4. Invoke-V2ShapedJsonPost on this very shell: headers out, observation back,
   and an HTTP error that still carries its body in ErrorDetails. The fake is a
   loopback TcpListener in a runspace, so the test needs neither admin rights
   nor Python.
5. Test-V2ProfileContracts.ps1 -DryRun starts its llama-server at the tier the
   header names.
#>
[CmdletBinding()]
param(
    [string]$ManifestPath,
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'Common.ps1')
. (Join-Path $PSScriptRoot 'RequestShaping.ps1')
if ([string]::IsNullOrWhiteSpace($ManifestPath)) {
    $ManifestPath = Join-Path (Get-V2RepoRoot) 'config\models.yaml'
}

$script:Checks = 0
function Assert-Shaping {
    param([Parameter(Mandatory = $true)][bool]$Condition, [Parameter(Mandatory = $true)][string]$Message)
    $script:Checks++
    if (-not $Condition) { throw "FAIL: $Message" }
}

function Assert-Refused {
    param([Parameter(Mandatory = $true)][scriptblock]$Action, [Parameter(Mandatory = $true)][string]$Expected,
        [Parameter(Mandatory = $true)][string]$Message)
    $refused = $null
    try { & $Action | Out-Null }
    catch { $refused = $_.Exception.Message }
    if ($null -eq $refused) { throw "FAIL: $Message (nothing was refused)" }
    if ($refused.IndexOf($Expected, [StringComparison]::OrdinalIgnoreCase) -lt 0) {
        throw "FAIL: $Message (refused with: $refused)"
    }
    $script:Checks++
}

$manifest = Read-V2Manifest -Path $ManifestPath

# --- 1. the tier --------------------------------------------------------
$tieredModels = 0
$experimentalSkipped = 0
foreach ($model in @($manifest.models)) {
    $id = [string]$model.id
    $tiers = @(Get-V2ModelPlacements -Model $model)
    $resolved = Resolve-V2ContextTier -Model $model
    if ($tiers.Count -eq 0) {
        Assert-Shaping ($null -eq $resolved.Tier -and $resolved.Source -ceq 'none') "$id without placements sends no tier"
        Assert-Shaping (-not (Get-V2ShapingHeaders -Tier $resolved.Tier).Contains('X-CIA-Context')) "$id sends no X-CIA-Context"
        Assert-Shaping ([string]$resolved.Model.id -ceq $id) "$id is served as itself"
        $implicit = '{0}k' -f [Math]::Floor([int]$model.context_tokens / 1024)
        Assert-Shaping ((Resolve-V2ContextTier -Model $model -ContextTier $implicit).Tier -ceq $implicit) "$id accepts its own window $implicit"
        Assert-Refused { Resolve-V2ContextTier -Model $model -ContextTier '2048k' } 'has no placements' "$id refuses a window it does not have"
        continue
    }
    $tieredModels++
    $stable = @($tiers | Where-Object { -not $_.Experimental } | Sort-Object -Property ContextTokens)
    $top = $stable[$stable.Count - 1]
    if (@($tiers | Where-Object { $_.Experimental }).Count -gt 0) { $experimentalSkipped++ }
    Assert-Shaping ($resolved.Tier -ceq $top.Name -and $resolved.Source -ceq 'manifest' -and -not $resolved.Experimental) `
        "$id defaults to its largest non-experimental tier $($top.Name) (got $($resolved.Tier))"
    Assert-Shaping ([int]$resolved.Model.context_tokens -eq $top.ContextTokens -and [int]$model.context_tokens -eq $top.ContextTokens) `
        "$id at its default tier has the model-level window"
    foreach ($tier in $tiers) {
        $named = Resolve-V2ContextTier -Model $model -ContextTier (' ' + $tier.Name.ToUpperInvariant() + ' ')
        Assert-Shaping ($named.Tier -ceq $tier.Name -and $named.Source -ceq 'argument') "$id accepts tier $($tier.Name)"
        Assert-Shaping ([int]$named.Model.context_tokens -eq $tier.ContextTokens) "$id at $($tier.Name) has its window"
        Assert-Shaping ($named.Experimental -eq $tier.Experimental) "$id knows whether $($tier.Name) is experimental"
    }
    Assert-Refused { Resolve-V2ContextTier -Model $model -ContextTier 'auto' } 'auto' "$id refuses auto"
    Assert-Refused { Resolve-V2ContextTier -Model $model -ContextTier '1k' } 'has no tier' "$id refuses a tier it does not have"
    Assert-Refused { Resolve-V2ContextTier -Model $model -ContextTier 'huge' } 'not a tier name' "$id refuses a non-tier"
}
Assert-Shaping ($tieredModels -gt 0) 'the manifest has tiered models to check'
Assert-Shaping ($experimentalSkipped -gt 0) 'the manifest has an experimental tier the default skips'

# --- 2. the headers -----------------------------------------------------
$headers = Get-V2ShapingHeaders -Tier '64k'
Assert-Shaping ((@($headers.Keys) -join '|') -ceq 'X-CIA-Sampling|X-CIA-Context') 'both headers, sampling first'
Assert-Shaping ($headers['X-CIA-Sampling'] -ceq 'v=1, apply=none' -and $headers['X-CIA-Context'] -ceq '64k') 'header values are exact'
$untiered = Get-V2ShapingHeaders -Tier $null
Assert-Shaping ($untiered.Count -eq 1 -and $untiered['X-CIA-Sampling'] -ceq 'v=1, apply=none') 'no tier, no X-CIA-Context'

# --- 3. the verdict, shared with the Python suite -----------------------
$casesPath = Join-Path $PSScriptRoot 'eval\shaping-cases.json'
$cases = @((Get-Content -LiteralPath $casesPath -Raw -Encoding UTF8 | ConvertFrom-Json).cases)
Assert-Shaping ($cases.Count -ge 10) 'the shared case table is present'
foreach ($case in $cases) {
    $observation = Get-V2ShapingObservation -RequestedTier $case.requested_tier -Headers $case.headers -Status $case.status
    Assert-Shaping ($observation.valid -eq [bool]$case.valid) ("{0}: valid={1} (reasons: {2})" -f $case.name, $observation.valid, (@($observation.invalid_reasons) -join '; '))
    if ($case.PSObject.Properties['reasons']) {
        foreach ($reason in @($case.reasons)) {
            Assert-Shaping (@($observation.invalid_reasons) -ccontains $reason) "$($case.name): reports '$reason'"
        }
    }
    foreach ($field in @('edge_reported', 'served_tier', 'served_window')) {
        if ($case.PSObject.Properties[$field]) {
            Assert-Shaping ([string]$observation.$field -ceq [string]$case.$field) "$($case.name): $field is $($case.$field)"
        }
    }
}
$summary = Get-V2ShapingSummary -Observations @(
    (Get-V2ShapingObservation -RequestedTier '64k' -Headers @{ 'X-CIA-Context-Tier' = '64k'; 'X-CIA-Context-Event' = 'none'; 'X-CIA-Sampling-Applied' = 'mode=chat, set=-, header=-, body=-, preset=-' } -Status 200),
    (Get-V2ShapingObservation -RequestedTier '64k' -Headers @{ 'X-CIA-Context-Tier' = '128k'; 'X-CIA-Context-Event' = 'none'; 'X-CIA-Sampling-Applied' = 'mode=chat, set=-, header=-, body=-, preset=-' } -Status 200),
    (Get-V2ShapingObservation -RequestedTier '64k' -Headers @{} -Status 200))
Assert-Shaping ($summary.requests -eq 3 -and $summary.edge_reported -eq 2 -and $summary.invalid -eq 1 -and -not $summary.valid) 'the summary counts requests, reports and invalid ones'
Assert-Shaping ((@($summary.served_tiers) -join ',') -ceq '64k,128k' -and $summary.context_events['none'] -eq 2) 'the summary lists tiers and events'
Assert-Shaping ((Get-V2ShapingSummary -Observations @()).valid) 'an empty run is not invalid'

# --- 4. the HTTP helper on this shell ------------------------------------
function New-FakeResponse {
    param([int]$Status, [string]$Reason, [hashtable]$Headers, [string]$Body)
    $lines = @("HTTP/1.1 $Status $Reason", 'Content-Type: application/json',
        "Content-Length: $([Text.Encoding]::UTF8.GetByteCount($Body))", 'Connection: close')
    foreach ($name in $Headers.Keys) { $lines += ('{0}: {1}' -f $name, $Headers[$name]) }
    return (($lines -join "`r`n") + "`r`n`r`n" + $Body)
}

$clean = 'mode=chat, set=-, header=-, body=temperature+max_tokens, preset=-'
$responses = @(
    (New-FakeResponse -Status 200 -Reason 'OK' -Body '{"choices":[{"message":{"content":"OK"}}],"usage":{"completion_tokens":1}}' `
            -Headers @{ 'X-CIA-Context-Tier' = '128k'; 'X-CIA-Context-Window' = '131072'; 'X-CIA-Context-Event' = 'none'; 'X-CIA-Sampling-Applied' = $clean }),
    (New-FakeResponse -Status 400 -Reason 'Bad Request' -Body '{"error":{"message":"the prompt is too long"}}' `
            -Headers @{ 'X-CIA-Sampling-Applied' = $clean })
)
$listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$listener.Start()
$received = [System.Collections.ArrayList]::Synchronized([System.Collections.ArrayList]::new())
$fake = [powershell]::Create()
[void]$fake.AddScript({
        param($Listener, $Responses, $Received)
        foreach ($response in $Responses) {
            $client = $Listener.AcceptTcpClient()
            try {
                $stream = $client.GetStream()
                $stream.ReadTimeout = 15000
                $buffer = New-Object byte[] 65536
                $text = ''
                while ($true) {
                    $count = $stream.Read($buffer, 0, $buffer.Length)
                    if ($count -le 0) { break }
                    $text += [Text.Encoding]::UTF8.GetString($buffer, 0, $count)
                    $end = $text.IndexOf("`r`n`r`n")
                    if ($end -lt 0) { continue }
                    $length = 0
                    if ($text -match '(?im)^Content-Length:\s*(\d+)') { $length = [int]$Matches[1] }
                    if ($text -match '(?im)^Expect:\s*100-continue' -and $text.Length -eq $end + 4) {
                        $continue = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 100 Continue`r`n`r`n")
                        $stream.Write($continue, 0, $continue.Length)
                    }
                    if ($text.Length -ge $end + 4 + $length) { break }
                }
                [void]$Received.Add($text)
                $bytes = [Text.Encoding]::UTF8.GetBytes($response)
                $stream.Write($bytes, 0, $bytes.Length)
                $stream.Flush()
            }
            finally { $client.Close() }
        }
    }).AddArgument($listener).AddArgument($responses).AddArgument($received)
$fakeRun = $fake.BeginInvoke()
try {
    $uri = 'http://127.0.0.1:{0}/v1/chat/completions' -f $listener.LocalEndpoint.Port
    $observations = [System.Collections.Generic.List[object]]::new()
    $post = @{ Headers = (Get-V2ShapingHeaders -Tier '64k'); RequestedTier = '64k'; Observations = $observations }
    $served = Invoke-V2ShapedJsonPost @post -Uri $uri -Body '{"max_tokens":8,"temperature":0}' -TimeoutSec 30 -Tag 'served'
    Assert-Shaping ([string]$served.choices[0].message.content -ceq 'OK') 'the helper returns the parsed body'
    $refusal = $null
    try { Invoke-V2ShapedJsonPost @post -Uri $uri -Body '{"max_tokens":8}' -TimeoutSec 30 -Tag 'refused' | Out-Null }
    catch { $refusal = $_ }
    Assert-Shaping ($null -ne $refusal) 'an HTTP 400 still fails the call'
    $details = ''
    if ($refusal.ErrorDetails) { $details = [string]$refusal.ErrorDetails.Message }
    Assert-Shaping ($details.Contains('the prompt is too long')) "the 400 keeps its body in ErrorDetails (got: $details)"
    [void]$fakeRun.AsyncWaitHandle.WaitOne(15000)

    Assert-Shaping ($received.Count -eq 2) "the fake saw both requests (saw $($received.Count))"
    foreach ($request in @($received)) {
        Assert-Shaping ($request -match '(?im)^X-CIA-Sampling:\s*v=1, apply=none\r?$') 'the request carries X-CIA-Sampling: v=1, apply=none'
        Assert-Shaping ($request -match '(?im)^X-CIA-Context:\s*64k\r?$') 'the request carries X-CIA-Context: 64k'
    }
    Assert-Shaping ($observations.Count -eq 2) 'both responses were observed'
    Assert-Shaping (-not $observations[0].valid -and $observations[0].served_tier -ceq '128k' -and $observations[0].status -eq 200 `
            -and @($observations[0].invalid_reasons) -ccontains 'served by tier 128k, asked for 64k') 'a 200 from another tier is invalid'
    Assert-Shaping ($observations[1].valid -and $observations[1].status -eq 400 -and $observations[1].edge_reported) 'a refusal before a tier is chosen is observed and valid'
}
finally {
    $listener.Stop()
    [void]$fakeRun.AsyncWaitHandle.WaitOne(5000)
    $fake.Dispose()
}

# --- 5. Test-V2ProfileContracts.ps1 starts at the tier it names ----------
$contracts = Join-Path $PSScriptRoot 'Test-V2ProfileContracts.ps1'
function Get-ContractsPlan {
    param([string]$ModelId, [string]$ContextTier = '')
    return & $contracts -ManifestPath $ManifestPath -ModelId $ModelId -ContextTier $ContextTier -DryRun -Quiet
}
function Test-CtxSize {
    param([string]$Arguments, [int]$Tokens)
    return ($Arguments -match ('(^|\s)"?--ctx-size"?\s+"?{0}"?(\s|$)' -f $Tokens))
}

$multi = @($manifest.models | Where-Object {
        @(Get-V2ModelPlacements -Model $_ | Where-Object { -not $_.Experimental }).Count -ge 2 })[0]
$multiTiers = @(Get-V2ModelPlacements -Model $multi | Where-Object { -not $_.Experimental } | Sort-Object -Property ContextTokens)
$smallest = $multiTiers[0]
$plan = Get-ContractsPlan -ModelId $multi.id -ContextTier $smallest.Name
Assert-Shaping ($plan.context_tier -ceq $smallest.Name -and $plan.tier_source -ceq 'argument') "the dry run of $($multi.id) names tier $($smallest.Name)"
Assert-Shaping ([int]$plan.context_tokens -eq $smallest.ContextTokens) 'the dry run reports the tier window'
Assert-Shaping (Test-CtxSize -Arguments $plan.llama_server_arguments -Tokens $smallest.ContextTokens) "llama-server starts with --ctx-size $($smallest.ContextTokens): $($plan.llama_server_arguments)"
Assert-Shaping ($plan.request_headers['X-CIA-Context'] -ceq $smallest.Name -and $plan.request_headers['X-CIA-Sampling'] -ceq 'v=1, apply=none') 'the dry run sends both headers'

$plan = Get-ContractsPlan -ModelId $multi.id
$top = $multiTiers[$multiTiers.Count - 1]
Assert-Shaping ($plan.context_tier -ceq $top.Name -and $plan.tier_source -ceq 'manifest') "without -ContextTier, $($multi.id) runs at $($top.Name)"
Assert-Shaping (Test-CtxSize -Arguments $plan.llama_server_arguments -Tokens $top.ContextTokens) 'the default tier starts with the model-level window'

$withExperimental = @($manifest.models | Where-Object { @(Get-V2ModelPlacements -Model $_ | Where-Object { $_.Experimental }).Count -gt 0 })[0]
$experimental = @(Get-V2ModelPlacements -Model $withExperimental | Where-Object { $_.Experimental })[0]
$plan = Get-ContractsPlan -ModelId $withExperimental.id -ContextTier $experimental.Name
Assert-Shaping ($plan.tier_experimental -and (Test-CtxSize -Arguments $plan.llama_server_arguments -Tokens $experimental.ContextTokens)) "an experimental tier runs only when named ($($withExperimental.id) $($experimental.Name))"

$flat = @($manifest.models | Where-Object { @(Get-V2ModelPlacements -Model $_).Count -eq 0 })[0]
$plan = Get-ContractsPlan -ModelId $flat.id
Assert-Shaping ($null -eq $plan.context_tier -and -not $plan.request_headers.Contains('X-CIA-Context')) "$($flat.id) without placements sends no X-CIA-Context"
Assert-Shaping (Test-CtxSize -Arguments $plan.llama_server_arguments -Tokens ([int]$flat.context_tokens)) "$($flat.id) starts with its own window"
Assert-Refused { Get-ContractsPlan -ModelId $multi.id -ContextTier 'auto' } 'auto' 'the contracts script refuses auto'

if (-not $Quiet) {
    [pscustomobject]@{
        manifest      = (Resolve-Path -LiteralPath $ManifestPath).Path
        tiered_models = $tieredModels
        shared_cases  = $cases.Count
        checks        = $script:Checks
        valid         = $true
    } | ConvertTo-Json -Depth 3
}
