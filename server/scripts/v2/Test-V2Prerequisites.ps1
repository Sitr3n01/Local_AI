[CmdletBinding()]
param()

<#
Self-test for Get-V2Prerequisites.ps1, with no network: a fixture manifest
points every source at file:/// URIs under a temporary folder, so the real
download path (curl.exe, size and SHA-256 checks, archive extraction, split
GGUF parts, a shared projector) runs end to end.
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

$script = Join-Path $PSScriptRoot 'Get-V2Prerequisites.ps1'
$root = Join-Path ([IO.Path]::GetTempPath()) ('cia-v2-prereq-' + [Guid]::NewGuid().ToString('N'))
$sources = Join-Path $root 'sources'
$target = Join-Path $root 'target'
$downloads = Join-Path $root 'downloads'
New-Item -ItemType Directory -Force -Path $sources, $target | Out-Null

function New-FixtureFile {
    param([string]$Path, [int]$Size)
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path) | Out-Null
    $bytes = [byte[]]::new($Size)
    [Random]::new($Size).NextBytes($bytes)
    [IO.File]::WriteAllBytes($Path, $bytes)
    return [pscustomobject]@{ bytes = [long]$Size; sha256 = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash }
}
# A child process writes its errors to stderr; under 'Stop' Windows PowerShell 5.1
# would turn the first such line into an exception before the output is read.
function Invoke-Child {
    param([string[]]$Arguments)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & powershell -NoProfile -ExecutionPolicy Bypass -File $script @Arguments 2>&1 | Out-String
        return [pscustomobject]@{ exit = $LASTEXITCODE; text = $output }
    }
    finally { $ErrorActionPreference = $previous }
}
function ConvertTo-FileUri {
    param([string]$Path)
    return ([uri]$Path).AbsoluteUri
}

try {
    # llama-swap: an archive holding the executable.
    $swapStage = Join-Path $root 'swap-stage'
    $swapExe = New-FixtureFile -Path (Join-Path $swapStage 'llama-swap.exe') -Size 3000
    $swapZip = Join-Path $sources 'llama-swap.zip'
    Compress-Archive -Path (Join-Path $swapStage '*') -DestinationPath $swapZip
    $swapZipHash = (Get-FileHash -LiteralPath $swapZip -Algorithm SHA256).Hash

    # A runtime: a flat archive with llama-server.exe and a DLL.
    $runtimeStage = Join-Path $root 'runtime-stage'
    $server = New-FixtureFile -Path (Join-Path $runtimeStage 'llama-server.exe') -Size 2000
    [void](New-FixtureFile -Path (Join-Path $runtimeStage 'ggml-base.dll') -Size 1500)
    $runtimeZip = Join-Path $sources 'runtime.zip'
    Compress-Archive -Path (Join-Path $runtimeStage '*') -DestinationPath $runtimeZip
    $runtimeZipItem = Get-Item -LiteralPath $runtimeZip

    # Hugging Face layout: <base>/<repo>/resolve/<revision>/<filename>.
    $hf = Join-Path $sources 'hf'
    $revision = 'a' * 40
    $model = New-FixtureFile -Path (Join-Path $hf "org/split-GGUF/resolve/$revision/Q1/Split-Q1-00001-of-00002.gguf") -Size 4096
    $part = New-FixtureFile -Path (Join-Path $hf "org/split-GGUF/resolve/$revision/Q1/Split-Q1-00002-of-00002.gguf") -Size 2048
    $projector = New-FixtureFile -Path (Join-Path $hf "org/split-GGUF/resolve/$revision/mmproj-F16.gguf") -Size 1024
    $single = New-FixtureFile -Path (Join-Path $hf "org/single-GGUF/resolve/$revision/single.gguf") -Size 3072

    $modelsRoot = Join-Path $target 'models'
    $manifest = [ordered]@{
        dependencies = [ordered]@{ llama_swap = [ordered]@{
                version = 'v240'; release_url = (ConvertTo-FileUri $swapZip); archive_name = 'llama-swap.zip'
                archive_sha256 = $swapZipHash; executable_sha256 = $swapExe.sha256
                install_path = (Join-Path $target 'bin\llama-swap.exe')
            } }
        runtimes = @([ordered]@{
                id = 'fixture-runtime'; state = 'candidate'
                artifact = [ordered]@{ path = (Join-Path $target 'runtimes\fixture\llama-server.exe'); bytes = $server.bytes; sha256 = $server.sha256 }
                source = [ordered]@{ release_url = (ConvertTo-FileUri $runtimeZip); archive_name = 'runtime.zip'
                    archive_bytes = $runtimeZipItem.Length; archive_sha256 = (Get-FileHash -LiteralPath $runtimeZip -Algorithm SHA256).Hash }
            })
        models = @(
            [ordered]@{
                id = 'split-model'; state = 'candidate'; deployments = @('canary'); runtime = 'fixture-runtime'
                artifact = [ordered]@{ path = (Join-Path $modelsRoot 'split\Split-Q1-00001-of-00002.gguf'); bytes = $model.bytes; sha256 = $model.sha256
                    parts = @([ordered]@{ filename = 'Split-Q1-00002-of-00002.gguf'; bytes = $part.bytes; sha256 = $part.sha256 }) }
                source = [ordered]@{ repository = 'org/split-GGUF'; revision = $revision; filename = 'Q1/Split-Q1-00001-of-00002.gguf' }
                mmproj = [ordered]@{
                    artifact = [ordered]@{ path = (Join-Path $modelsRoot 'split\mmproj-F16.gguf'); bytes = $projector.bytes; sha256 = $projector.sha256 }
                    source = [ordered]@{ repository = 'org/split-GGUF'; revision = $revision; filename = 'mmproj-F16.gguf' }
                }
            },
            [ordered]@{
                id = 'single-model'; state = 'candidate'; deployments = @('canary'); runtime = 'fixture-runtime'
                artifact = [ordered]@{ path = (Join-Path $modelsRoot 'single\single.gguf'); bytes = $single.bytes; sha256 = $single.sha256 }
                source = [ordered]@{ repository = 'org/single-GGUF'; revision = $revision; filename = 'single.gguf' }
                mmproj = [ordered]@{
                    artifact = [ordered]@{ path = (Join-Path $modelsRoot 'split\mmproj-F16.gguf'); bytes = $projector.bytes; sha256 = $projector.sha256 }
                    source = [ordered]@{ repository = 'org/split-GGUF'; revision = $revision; filename = 'mmproj-F16.gguf' }
                }
            },
            [ordered]@{
                id = 'retired-model'; state = 'retired'; deployments = @(); runtime = 'fixture-runtime'
                artifact = [ordered]@{ path = (Join-Path $modelsRoot 'retired\retired.gguf'); bytes = 1; sha256 = ('0' * 64) }
                source = [ordered]@{ repository = 'org/retired'; revision = $revision; filename = 'retired.gguf' }
            }
        )
    }
    $manifestPath = Join-Path $root 'models.yaml'
    [IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json -Depth 10), [Text.UTF8Encoding]::new($false))
    $common = @('-ManifestPath', $manifestPath, '-HuggingFaceBaseUri', (ConvertTo-FileUri $hf), '-DownloadRoot', $downloads, '-AllowFileUris')

    function Invoke-Prerequisites {
        param([string[]]$Arguments)
        $child = Invoke-Child $Arguments
        $report = $null
        $start = $child.text.IndexOf('{')
        if ($child.exit -eq 0 -and $start -ge 0) {
            $report = $child.text.Substring($start, $child.text.LastIndexOf('}') - $start + 1) | ConvertFrom-Json
        }
        return [pscustomobject]@{ exit = $child.exit; text = $child.text; report = $report }
    }

    Test-Case 'preview lists every missing file once and writes nothing' {
        $result = Invoke-Prerequisites $common
        Assert-True ($result.exit -eq 0) "preview failed: $($result.text)"
        Assert-True ($result.report.mode -eq 'preview') 'mode is not preview'
        Assert-True (@($result.report.items).Count -eq 6) "expected 6 files (swap, runtime, model, part, projector, single), got $(@($result.report.items).Count)"
        Assert-True (@($result.report.items | Where-Object { $_.state -ne 'missing' }).Count -eq 0) 'a file was not missing'
        Assert-True (@($result.report.items | Where-Object { $_.id -eq 'retired-model' }).Count -eq 0) 'a retired model was listed'
        Assert-True (-not (Test-Path -LiteralPath $modelsRoot)) 'preview created the models folder'
        Assert-True ($result.text -match 'Preview only') 'preview did not say so'
    }

    # Keep the online fixture cold so it still exercises both archive downloads.
    $cache = Join-Path $root 'cache'
    $cacheManifestPath = Join-Path $root 'offline.yaml'
    $cacheManifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $cacheManifest.dependencies.llama_swap.install_path = Join-Path $root 'offline\bin\llama-swap.exe'
    $cacheManifest.runtimes[0].artifact.path = Join-Path $root 'offline\runtime\llama-server.exe'
    [IO.File]::WriteAllText($cacheManifestPath, ($cacheManifest | ConvertTo-Json -Depth 10), [Text.UTF8Encoding]::new($false))
    $offlineArgs = @('-ManifestPath', $cacheManifestPath, '-DownloadRoot', $cache, '-AllowFileUris', '-SkipModels', '-Offline', '-Apply')
    New-Item -ItemType Directory -Path $cache -Force | Out-Null
    Copy-Item -LiteralPath $swapZip -Destination $cache
    Test-Case 'an offline cache miss stops before extracting a different archive' {
        $result = Invoke-Prerequisites $offlineArgs
        Assert-True ($result.exit -ne 0 -and $result.text -match 'matching cached archive') "expected an offline refusal: $($result.text)"
        Assert-True (-not (Test-Path -LiteralPath $cacheManifest.dependencies.llama_swap.install_path)) 'offline preparation placed a partial set'
    }

    Test-Case 'the pinned archive cache can supply both executables without a download' {
        Copy-Item -LiteralPath $runtimeZip -Destination $cache
        $result = Invoke-Prerequisites $offlineArgs
        Assert-True ($result.exit -eq 0) "offline apply failed: $($result.text)"
        Assert-True ($result.report.to_download -eq 0 -and $result.report.required_from_cache -eq 2) 'wrong cache plan'
        Assert-True (@($result.report.items | Where-Object { $_.state -eq 'from-cache' }).Count -eq 2) 'cache did not supply both executables'
    }

    Test-Case 'apply downloads, verifies and places every file' {
        $result = Invoke-Prerequisites ($common + @('-Apply'))
        Assert-True ($result.exit -eq 0) "apply failed: $($result.text)"
        Assert-True ((Get-FileHash -LiteralPath (Join-Path $target 'bin\llama-swap.exe')).Hash -eq $swapExe.sha256) 'llama-swap not placed'
        Assert-True (Test-Path -LiteralPath (Join-Path $target 'runtimes\fixture\ggml-base.dll')) 'the runtime archive was not extracted whole'
        Assert-True ((Get-FileHash -LiteralPath (Join-Path $modelsRoot 'split\Split-Q1-00002-of-00002.gguf')).Hash -eq $part.sha256) 'the second part was not placed'
        Assert-True ((Get-FileHash -LiteralPath (Join-Path $modelsRoot 'single\single.gguf')).Hash -eq $single.sha256) 'the single file was not placed'
    }

    Test-Case 'a second apply verifies and downloads nothing' {
        $result = Invoke-Prerequisites ($common + @('-Apply'))
        Assert-True ($result.exit -eq 0) "second apply failed: $($result.text)"
        Assert-True (@($result.report.items | Where-Object { $_.state -ne 'present' }).Count -eq 0) 'a present file was downloaded again'
    }

    Test-Case 'a source that does not match the manifest is refused and not placed' {
        Remove-Item -LiteralPath (Join-Path $modelsRoot 'single\single.gguf')
        [IO.File]::WriteAllBytes((Join-Path $hf "org/single-GGUF/resolve/$revision/single.gguf"), [byte[]]::new(3072))
        $result = Invoke-Prerequisites ($common + @('-Apply'))
        Assert-True ($result.exit -ne 0) 'a mismatching download was accepted'
        Assert-True ($result.text -match 'mismatch') "the failure does not name the mismatch: $($result.text)"
        Assert-True (-not (Test-Path -LiteralPath (Join-Path $modelsRoot 'single\single.gguf'))) 'the mismatching file was placed'
    }

    Test-Case 'a non-https source is refused without the test switch' {
        $child = Invoke-Child @('-ManifestPath', $manifestPath, '-HuggingFaceBaseUri', (ConvertTo-FileUri $hf))
        Assert-True ($child.exit -ne 0 -and $child.text -match 'not https') "a file:// source was accepted: $($child.text)"
    }

    Test-Case 'the repository manifest previews without error' {
        $child = Invoke-Child @('-SkipModels')
        Assert-True ($child.exit -eq 0 -and $child.text -match 'Preview only') "repository manifest preview failed: $($child.text)"
    }
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

[pscustomobject]@{ passed = ($script:Failures.Count -eq 0); cases = $script:Passed; failures = @($script:Failures) } | ConvertTo-Json -Depth 3
if ($script:Failures.Count -gt 0) { exit 1 }
