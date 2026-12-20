[CmdletBinding()]
param(
    # cia-manifest.exe, which Set-V2Firewall uses to check the manifest against its schema.
    [string]$SchemaValidatorPath = 'C:\IA\local-ai-v2\bin\cia-manifest.exe'
)

<#
Self-test for Set-V2Firewall.ps1 in preview mode: no administrator rights, no
firewall change. A fixture installation root and a copy of the repository
manifest, whose deployable runtimes point at a temporary file, check which
programs get an egress rule. The retired runtimes keep the paths they have in
the repository, which exist on no clean machine (one is not even a valid path):
the preview must not look at them.
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$script:Passed = 0
$script:Failures = [System.Collections.Generic.List[string]]::new()
function Test-Case {
    param([Parameter(Mandatory = $true)][string]$Name, [Parameter(Mandatory = $true)][scriptblock]$Body)
    try { & $Body; $script:Passed++ }
    catch { $script:Failures.Add("${Name}: $($_.Exception.Message)") }
}
function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw $Message }
}

$script = Join-Path $PSScriptRoot 'Set-V2Firewall.ps1'
$serverRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$schema = Join-Path $serverRoot 'config\models.schema.json'
$root = Join-Path ([IO.Path]::GetTempPath()) ('cia-v2-firewall-' + [Guid]::NewGuid().ToString('N'))
$installRoot = Join-Path $root 'install'
New-Item -ItemType Directory -Force -Path (Join-Path $installRoot 'bin') | Out-Null
[IO.File]::WriteAllText((Join-Path $installRoot 'bin\cia-edge.exe'), 'fixture')

function Invoke-Child {
    param([string]$ManifestPath)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & powershell -NoProfile -ExecutionPolicy Bypass -File $script -InstallRoot $installRoot `
            -ManifestPath $ManifestPath -SchemaPath $schema -SchemaValidatorPath $SchemaValidatorPath 3>$null 2>&1 | Out-String
        return [pscustomobject]@{ exit = $LASTEXITCODE; text = $output }
    }
    finally { $ErrorActionPreference = $previous }
}
function Get-PlannedPrograms {
    param([string]$Text)
    $start = $Text.IndexOf('{')
    $end = $Text.LastIndexOf('}')
    Assert-True ($start -ge 0 -and $end -gt $start) "no JSON preview in: $Text"
    return @(($Text.Substring($start, $end - $start + 1) | ConvertFrom-Json).egress_rules | ForEach-Object { [string]$_.program })
}
function Write-FixtureManifest {
    param([object]$Manifest, [string]$Path)
    [IO.File]::WriteAllText($Path, ($Manifest | ConvertTo-Json -Depth 100), [Text.UTF8Encoding]::new($false))
}

try {
    $manifest = Get-Content -Raw -LiteralPath (Join-Path $serverRoot 'config\models.yaml') | ConvertFrom-Json
    $active = @($manifest.models | Where-Object {
            [string]$_.state -ne 'retired' -and @($_.deployments).Count -gt 0
        })
    $ids = foreach ($model in $active) {
        $model.runtime
        if ($null -eq $model.PSObject.Properties['placements']) { continue }
        foreach ($tier in $model.placements) {
            if ($null -eq $tier.PSObject.Properties['variants']) { continue }
            foreach ($v in $tier.variants) {
                if ($null -ne $v.PSObject.Properties['runtime']) { $v.runtime }
            }
        }
    }
    $deployed = @($ids | Sort-Object -Unique)
    $undeployed = @($manifest.runtimes | Where-Object { [string]$_.id -notin $deployed })
    Assert-True ($deployed.Count -gt 0) 'the repository manifest deploys no runtime'
    Assert-True ($undeployed.Count -gt 0) 'the repository manifest has no runtime outside a deployment, so this test proves nothing'
    $runtimePaths = @()
    foreach ($runtime in @($manifest.runtimes | Where-Object { [string]$_.id -in $deployed })) {
        $runtimeExe = Join-Path $root "$($runtime.id)\llama-server.exe"
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $runtimeExe) | Out-Null
        [IO.File]::WriteAllText($runtimeExe, 'fixture')
        $runtimePaths += $runtimeExe
        $runtime.artifact.path = $runtimeExe
    }
    $fixture = Join-Path $root 'models.yaml'
    Write-FixtureManifest -Manifest $manifest -Path $fixture

    Test-Case 'only the runtimes of a deployment get an egress rule' {
        $child = Invoke-Child -ManifestPath $fixture
        Assert-True ($child.exit -eq 0) "preview failed: $($child.text)"
        $programs = Get-PlannedPrograms -Text $child.text
        foreach ($path in $runtimePaths) {
            Assert-True ($programs -contains $path) "missing egress rule for $path"
        }
        Assert-True ($programs -contains (Join-Path $installRoot 'bin\cia-edge.exe')) "the installed binary has no rule: $($programs -join ', ')"
        foreach ($runtime in $undeployed) {
            Assert-True ($programs -notcontains [string]$runtime.artifact.path) "runtime '$($runtime.id)' outside any deployment got a rule"
        }
        Assert-True ($programs.Count -eq (1 + $deployed.Count)) "unexpected rules: $($programs -join ', ')"
    }

    Test-Case 'a missing runtime of a deployment fails closed' {
        $broken = Get-Content -Raw -LiteralPath $fixture | ConvertFrom-Json
        $private = @($broken.runtimes | Where-Object { $_.id -in $deployed -and $_.id -notin $active.runtime })
        Assert-True ($private.Count -gt 0) 'fixture must include a variant-only executable'
        $private[0].artifact.path = Join-Path $root 'missing\llama-server.exe'
        $brokenPath = Join-Path $root 'models-missing.yaml'
        Write-FixtureManifest -Manifest $broken -Path $brokenPath
        $child = Invoke-Child -ManifestPath $brokenPath
        Assert-True ($child.exit -ne 0) "a deployed runtime that does not exist was accepted: $($child.text)"
    }
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

[pscustomobject]@{ passed = ($script:Failures.Count -eq 0); cases = $script:Passed; failures = @($script:Failures) } | ConvertTo-Json -Depth 3
# Explicit: the last child process failed on purpose, and $LASTEXITCODE would
# otherwise carry its code out of a passing run.
if ($script:Failures.Count -gt 0) { exit 1 }
exit 0
