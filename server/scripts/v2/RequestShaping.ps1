<#
.SYNOPSIS
Fixed request shaping for the PowerShell measurement scripts (backlog card S9).

.DESCRIPTION
Dot-source this file after Common.ps1; it defines functions and runs nothing.

The edge built on feat/context-tiers-edge fills in a model's card sampling
(`X-CIA-Sampling` with `apply=fill` by default) and chooses the context tier
itself (`X-CIA-Context: auto`). A measurement that let it would measure the card
and the tier policy instead of the model. So every request a measurement script
sends carries `X-CIA-Sampling: v=1, apply=none` and one fixed `X-CIA-Context`
tier, and every response's `X-CIA-Context-Tier`, `X-CIA-Context-Event` and
`X-CIA-Sampling-Applied` is recorded and judged.

This is the PowerShell half of scripts/v2/eval/cia_shaping.py: the same headers,
the same tier rule and the same validity verdict. eval/shaping-cases.json is
read by both test suites, so the two cannot drift. The contract is
docs/CONTRATO-PERFIS.md in the IA_SH_2 repository.
#>
Set-StrictMode -Version Latest

$script:V2SamplingNoneHeader = 'v=1, apply=none'

function Resolve-V2ContextTier {
    <#
    .SYNOPSIS
    The one tier a measurement run sends in X-CIA-Context, and the model at that tier.

    .DESCRIPTION
    An explicit -ContextTier must be one of the model's placements (or, for a
    model without placements, its one window). Without it, the largest
    non-experimental placement is used, which is the tier the model-level fields
    describe. A model without placements sends no X-CIA-Context: Tier is $null.
    "auto" is refused, because letting the edge choose is what this prevents.

    Model is the effective model for that tier (Get-V2ModelPlacements), so a
    llama-server started from it serves exactly the window the header names.
    #>
    param(
        [Parameter(Mandatory = $true)][object]$Model,
        [AllowEmptyString()][string]$ContextTier = ''
    )

    $requested = ([string]$ContextTier).Trim().ToLowerInvariant()
    if ($requested -eq 'auto') {
        throw 'X-CIA-Context: auto lets the edge choose the tier; name one tier instead.'
    }
    if ($requested -and $requested -cnotmatch '^[0-9]+k\z') {
        throw "Tier '$requested' is not a tier name (digits followed by k, for example 64k)."
    }

    $id = [string]$Model.id
    $tiers = @(Get-V2ModelPlacements -Model $Model)
    if ($tiers.Count -eq 0) {
        $implicit = $null
        $window = Get-V2ModelSetting -Model $Model -Name 'context_tokens'
        if ($null -ne $window -and [int]$window -gt 0) {
            $implicit = '{0}k' -f [Math]::Floor([int]$window / 1024)
        }
        if ($requested -and $requested -cne $implicit) {
            throw "Model '$id' has no placements; its only window is $(if ($implicit) { $implicit } else { 'undeclared' }), not $requested."
        }
        return [pscustomobject]@{
            Tier         = $(if ($requested) { $requested } else { $null })
            Source       = $(if ($requested) { 'argument' } else { 'none' })
            Experimental = $false
            Tiered       = $false
            Model        = $Model
        }
    }

    $ordered = @($tiers | Sort-Object -Property ContextTokens)
    if ($requested) {
        $match = @($ordered | Where-Object { $_.Name -ceq $requested })
        if ($match.Count -eq 0) {
            throw "Model '$id' has no tier $requested; its tiers are $((@($ordered | ForEach-Object { $_.Name })) -join ', ')."
        }
        $chosen = $match[0]
        $source = 'argument'
    }
    else {
        $stable = @($ordered | Where-Object { -not $_.Experimental })
        $chosen = $stable[$stable.Count - 1]
        $source = 'manifest'
    }
    return [pscustomobject]@{
        Tier         = [string]$chosen.Name
        Source       = $source
        Experimental = [bool]$chosen.Experimental
        Tiered       = $true
        Model        = $chosen.Model
    }
}

function Get-V2ShapingHeaders {
    # The two request headers. No X-CIA-Context without a tier.
    param([AllowNull()][AllowEmptyString()][string]$Tier)

    $headers = [ordered]@{ 'X-CIA-Sampling' = $script:V2SamplingNoneHeader }
    if (-not [string]::IsNullOrEmpty($Tier)) { $headers['X-CIA-Context'] = $Tier }
    return $headers
}

function ConvertTo-V2HeaderMap {
    # A case-insensitive name -> value table from a WebHeaderCollection (5.1 and
    # HttpWebRequest), a Dictionary (Invoke-WebRequest), the HttpResponseHeaders
    # of PowerShell 7, a hashtable, or an object read from JSON.
    param([AllowNull()][object]$Headers)

    $map = @{}
    if ($null -eq $Headers) { return $map }
    if ($Headers -is [System.Net.WebHeaderCollection]) {
        foreach ($name in $Headers.AllKeys) { $map[$name] = [string]$Headers[$name] }
        return $map
    }
    if ($Headers -is [System.Management.Automation.PSCustomObject]) {
        foreach ($property in $Headers.PSObject.Properties) { $map[$property.Name] = [string]$property.Value }
        return $map
    }
    foreach ($entry in $Headers.GetEnumerator()) {
        $map[[string]$entry.Key] = [string]::Join(',', [string[]]@($entry.Value))
    }
    return $map
}

function ConvertFrom-V2SamplingApplied {
    # `mode=<m>, set=<s>, header=<a+b>, body=<c>, preset=<d>`; "-" is none.
    param([AllowNull()][string]$Value)

    if ($null -eq $Value) { return $null }
    $parsed = [ordered]@{ mode = $null; set = $null; header = @(); body = @(); preset = @() }
    foreach ($part in $Value.Split(',')) {
        $index = $part.IndexOf('=')
        if ($index -lt 0) { continue }
        $key = $part.Substring(0, $index).Trim().ToLowerInvariant()
        $item = $part.Substring($index + 1).Trim()
        if (-not $parsed.Contains($key)) { continue }
        if ($key -eq 'mode' -or $key -eq 'set') {
            $parsed[$key] = $(if ($item -eq '' -or $item -eq '-') { $null } else { $item })
        }
        elseif ($item -eq '' -or $item -eq '-') {
            $parsed[$key] = @()
        }
        else {
            $parsed[$key] = @($item.Split('+') | Where-Object { $_ })
        }
    }
    return $parsed
}

function Get-V2ShapingObservation {
    <#
    .SYNOPSIS
    One response's shaping and whether the measurement it belongs to is valid.

    .DESCRIPTION
    Invalid only on evidence: a tier other than the one requested; a 2xx the
    edge served without naming the tier; a named sampling set, preset fields or
    header fields this run never sent; a tier reported without the sampling
    report. A response with none of the headers came from a direct llama-server
    or an older edge and is valid.
    #>
    param(
        [AllowNull()][AllowEmptyString()][string]$RequestedTier,
        [AllowNull()][object]$Headers,
        [AllowNull()][object]$Status = $null,
        [string]$Tag = ''
    )

    $map = ConvertTo-V2HeaderMap -Headers $Headers
    $served = $map['X-CIA-Context-Tier']
    $window = $null
    if ($map.ContainsKey('X-CIA-Context-Window')) {
        $parsedWindow = 0
        if ([int]::TryParse([string]$map['X-CIA-Context-Window'], [ref]$parsedWindow)) { $window = $parsedWindow }
    }
    $contextEvent = $map['X-CIA-Context-Event']
    $appliedRaw = $map['X-CIA-Sampling-Applied']
    # A [string] parameter turns $null into '', so "not reported" is decided
    # here, before the value is parsed.
    $applied = $null
    if ($map.ContainsKey('X-CIA-Sampling-Applied')) { $applied = ConvertFrom-V2SamplingApplied -Value $appliedRaw }
    $edgeReported = $false
    foreach ($name in @('X-CIA-Context-Tier', 'X-CIA-Context-Window', 'X-CIA-Context-Event', 'X-CIA-Sampling-Applied')) {
        if ($map.ContainsKey($name)) { $edgeReported = $true }
    }
    $servedOk = ($null -eq $Status) -or ([int]$Status -ge 200 -and [int]$Status -lt 300)

    $reasons = [System.Collections.Generic.List[string]]::new()
    if ($RequestedTier -and $served -and $served -cne $RequestedTier) {
        $reasons.Add(('served by tier {0}, asked for {1}' -f $served, $RequestedTier))
    }
    if ($RequestedTier -and $edgeReported -and $servedOk -and -not $served) {
        $reasons.Add('the edge served it without reporting the tier')
    }
    if ($null -ne $applied) {
        if ($applied.set) { $reasons.Add(('sampling set {0} applied' -f $applied.set)) }
        if (@($applied.preset).Count -gt 0) { $reasons.Add(('preset fields applied: {0}' -f (@($applied.preset) -join '+'))) }
        if (@($applied.header).Count -gt 0) {
            $reasons.Add(('header fields applied that this run never sent: {0}' -f (@($applied.header) -join '+')))
        }
    }
    elseif ($served) {
        $reasons.Add('the edge reported the tier but not the sampling it applied')
    }

    $observation = [ordered]@{
        requested_tier   = $(if ($RequestedTier) { $RequestedTier } else { $null })
        served_tier      = $served
        served_window    = $window
        context_event    = $contextEvent
        sampling_applied = $appliedRaw
        edge_reported    = $edgeReported
        valid            = ($reasons.Count -eq 0)
        invalid_reasons  = @($reasons.ToArray())
    }
    if ($null -ne $Status) { $observation['status'] = [int]$Status }
    if ($Tag) { $observation['tag'] = $Tag }
    return [pscustomobject]$observation
}

function Get-V2ShapingSummary {
    # One verdict for a set of observations: a run, or one check of it.
    param([AllowEmptyCollection()][object[]]$Observations = @())

    $items = @($Observations | Where-Object { $null -ne $_ })
    $tiers = [System.Collections.Generic.List[string]]::new()
    $applied = [System.Collections.Generic.List[string]]::new()
    $reasons = [System.Collections.Generic.List[string]]::new()
    $events = [ordered]@{}
    $invalid = 0
    $reported = 0
    foreach ($item in $items) {
        if ($item.edge_reported) { $reported++ }
        if ($item.context_event) {
            if ($events.Contains($item.context_event)) { $events[$item.context_event]++ } else { $events[$item.context_event] = 1 }
        }
        if ($item.served_tier -and -not $tiers.Contains($item.served_tier)) { $tiers.Add($item.served_tier) }
        if ($item.sampling_applied -and -not $applied.Contains($item.sampling_applied)) { $applied.Add($item.sampling_applied) }
        if (-not $item.valid) {
            $invalid++
            foreach ($reason in @($item.invalid_reasons)) {
                if (-not $reasons.Contains($reason) -and $reasons.Count -lt 20) { $reasons.Add($reason) }
            }
        }
    }
    return [pscustomobject][ordered]@{
        requests         = $items.Count
        edge_reported    = $reported
        served_tiers     = @($tiers.ToArray())
        context_events   = $events
        sampling_applied = @($applied.ToArray())
        invalid          = $invalid
        invalid_reasons  = @($reasons.ToArray())
        valid            = ($invalid -eq 0)
    }
}

function Invoke-V2ShapedJsonPost {
    <#
    .SYNOPSIS
    POSTs JSON with the shaping headers and returns the parsed response.

    .DESCRIPTION
    Invoke-RestMethod in Windows PowerShell 5.1 cannot return response headers,
    so this is Invoke-WebRequest plus ConvertFrom-Json. It fails exactly where
    Invoke-RestMethod would, with the same error record (ErrorDetails holds the
    response body), after adding the response's shaping to -Observations.
    #>
    param(
        [Parameter(Mandatory = $true)][string]$Uri,
        [Parameter(Mandatory = $true)][string]$Body,
        [Parameter(Mandatory = $true)][System.Collections.IDictionary]$Headers,
        [AllowNull()][AllowEmptyString()][string]$RequestedTier,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()]
        [System.Collections.Generic.List[object]]$Observations,
        [ValidateRange(1, 86400)][int]$TimeoutSec = 600,
        [string]$Tag = ''
    )

    try {
        $response = Invoke-WebRequest -Uri $Uri -Method Post -Body $Body -ContentType 'application/json' `
            -Headers $Headers -TimeoutSec $TimeoutSec -UseBasicParsing
    }
    catch {
        $failed = $null
        if ($_.Exception.PSObject.Properties['Response']) { $failed = $_.Exception.Response }
        if ($null -ne $failed) {
            $Observations.Add((Get-V2ShapingObservation -RequestedTier $RequestedTier -Headers $failed.Headers `
                        -Status ([int]$failed.StatusCode) -Tag $Tag))
        }
        throw
    }
    $Observations.Add((Get-V2ShapingObservation -RequestedTier $RequestedTier -Headers $response.Headers `
                -Status ([int]$response.StatusCode) -Tag $Tag))
    return ($response.Content | ConvertFrom-Json)
}
