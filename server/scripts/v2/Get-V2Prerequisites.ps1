<#
.SYNOPSIS
Downloads and verifies what the server needs before its first deployment:
llama-swap, the llama.cpp runtime and the model files the manifest declares.

.DESCRIPTION
Everything comes from the versioned manifest (config/models.yaml), so a machine
gets exactly the bytes the roster was qualified with:

- llama-swap from dependencies.llama_swap (release archive, then the executable);
- each runtime a deployable model uses, from its source (release archive);
- each deployable model and its projector from Hugging Face at the pinned
  revision, including every part of a split GGUF.

Every file is checked by size and SHA-256 before it is moved into place, and a
file already present is only verified, never downloaded again. Preview is the
default: it lists what is present, what is missing, the URLs and the disk space
needed, and changes nothing. -Apply downloads. Use -Offline with -DownloadRoot
to consume only previously acquired archives. No network fallback is allowed.

The install layout is the manifest's (C:\IA\models, C:\IA\runtimes and
C:\IA\local-ai-v2). Run it before the first deployment, or elevated once the
installation's ACLs are in place.

.EXAMPLE
.\Get-V2Prerequisites.ps1
.\Get-V2Prerequisites.ps1 -Models gemma4-12b-qat-ud-q4xl-256k -Apply
#>
[CmdletBinding()]
param(
    [string]$ManifestPath = '',
    [ValidateSet('Canary', 'Final')]
    [string]$Environment = 'Canary',
    # Only these model ids; by default every model deployable in the environment.
    [string[]]$Models = @(),
    [switch]$SkipModels,
    [string]$HuggingFaceBaseUri = 'https://huggingface.co',
    [string]$DownloadRoot = (Join-Path $env:TEMP 'cia-v2-prerequisites'),
    [switch]$Offline,
    # Also hash the files already present (always done by -Apply before skipping one).
    [switch]$VerifyPresent,
    # For the self-test only: accept file:// sources.
    [switch]$AllowFileUris,
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'Common.ps1')

if (-not $ManifestPath) { $ManifestPath = Join-Path (Get-V2RepoRoot) 'config\models.yaml' }
$manifest = Read-V2Manifest -Path $ManifestPath

function Test-V2Property {
    param($Object, [string]$Name)
    return ($null -ne $Object -and $null -ne $Object.PSObject.Properties[$Name] -and $null -ne $Object.$Name)
}

function Assert-V2SourceUri {
    param([string]$Uri)
    if ($Uri -match '^https://') { return }
    if ($AllowFileUris -and $Uri -match '^file:///') { return }
    throw "Refusing a download source that is not https: $Uri"
}

$deepCheck = ($Apply -or $VerifyPresent)
function Get-V2FileState {
    param([string]$Path, [long]$Bytes, [string]$Sha256, [switch]$NoSize)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return 'missing' }
    if (-not $NoSize -and (Get-Item -LiteralPath $Path).Length -ne $Bytes) { return 'mismatch' }
    if (-not $deepCheck) { return 'present' }
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Sha256.ToUpperInvariant()) { return 'mismatch' }
    return 'present'
}

$items = [System.Collections.Generic.List[object]]::new()
function Add-V2Item {
    param([string]$Kind, [string]$Id, [string]$Uri, [string]$Destination, [long]$Bytes, [string]$Sha256,
        [string]$ArchiveMember = '', [string]$ArchiveUri = '', [long]$ArchiveBytes = 0, [string]$ArchiveSha256 = '',
        [switch]$NoSize)
    Assert-V2SourceUri $(if ($ArchiveUri) { $ArchiveUri } else { $Uri })
    $items.Add([pscustomobject]@{
            kind = $Kind; id = $Id; uri = $(if ($ArchiveUri) { $ArchiveUri } else { $Uri })
            destination = $Destination; bytes = $Bytes; sha256 = $Sha256.ToUpperInvariant()
            archive_member = $ArchiveMember; archive_bytes = $ArchiveBytes
            archive_sha256 = $ArchiveSha256.ToUpperInvariant()
            state = (Get-V2FileState -Path $Destination -Bytes $Bytes -Sha256 $Sha256 -NoSize:$NoSize)
        })
}

function Get-V2HuggingFaceUri {
    param($Source, [string]$FileName = '')
    $relative = [string]$Source.filename
    if ($FileName) {
        $directory = ($relative -replace '[^/]+$', '')
        $relative = $directory + $FileName
    }
    return '{0}/{1}/resolve/{2}/{3}' -f $HuggingFaceBaseUri.TrimEnd('/'), $Source.repository, $Source.revision, $relative
}

function Add-V2ModelFiles {
    param([string]$Id, [string]$Kind, $Artifact, $Source)
    if (-not (Test-V2Property $Source 'repository')) {
        $items.Add([pscustomobject]@{ kind = $Kind; id = $Id; uri = ''; destination = $Artifact.path; bytes = [long]$Artifact.bytes
                sha256 = $Artifact.sha256; archive_member = ''; archive_bytes = 0; archive_sha256 = ''; state = 'no-source' })
        return
    }
    Add-V2Item -Kind $Kind -Id $Id -Uri (Get-V2HuggingFaceUri $Source) -Destination $Artifact.path -Bytes $Artifact.bytes -Sha256 $Artifact.sha256
    if (Test-V2Property $Artifact 'parts') {
        $directory = Split-Path -Parent $Artifact.path
        foreach ($part in @($Artifact.parts)) {
            Add-V2Item -Kind "$Kind-part" -Id $Id -Uri (Get-V2HuggingFaceUri $Source -FileName $part.filename) `
                -Destination (Join-Path $directory $part.filename) -Bytes $part.bytes -Sha256 $part.sha256
        }
    }
}

# llama-swap: the manifest pins the archive and the executable's hash, not its size.
$swap = $manifest.dependencies.llama_swap
Add-V2Item -Kind 'llama-swap' -Id ([string]$swap.version) -Uri '' -Destination $swap.install_path -Bytes 0 `
    -Sha256 $swap.executable_sha256 -ArchiveMember 'llama-swap.exe' -ArchiveUri $swap.release_url -ArchiveSha256 $swap.archive_sha256 -NoSize

# The models a deployment of this environment would serve, and their runtimes.
$environmentName = $Environment.ToLowerInvariant()
$deployable = @($manifest.models | Where-Object {
        [string]$_.state -ne 'retired' -and @($_.deployments) -contains $environmentName
    })
if ($Models.Count -gt 0) {
    $unknown = @($Models | Where-Object { $_ -notin @($deployable | ForEach-Object { [string]$_.id }) })
    if ($unknown.Count -gt 0) { throw "Not deployable in ${environmentName}: $($unknown -join ', ')" }
    $deployable = @($deployable | Where-Object { [string]$_.id -in $Models })
}

foreach ($runtimeId in @(Get-V2RuntimeIds -Models $deployable)) {
    $runtime = @($manifest.runtimes | Where-Object { [string]$_.id -eq $runtimeId })[0]
    if (-not (Test-V2Property $runtime 'source')) {
        $items.Add([pscustomobject]@{ kind = 'runtime'; id = $runtimeId; uri = ''; destination = $runtime.artifact.path
                bytes = [long]$runtime.artifact.bytes; sha256 = $runtime.artifact.sha256; archive_member = ''
                archive_bytes = 0; archive_sha256 = ''; state = 'no-source' })
        continue
    }
    Add-V2Item -Kind 'runtime' -Id $runtimeId -Uri '' -Destination $runtime.artifact.path -Bytes $runtime.artifact.bytes `
        -Sha256 $runtime.artifact.sha256 -ArchiveMember '*' -ArchiveUri $runtime.source.release_url `
        -ArchiveBytes $runtime.source.archive_bytes -ArchiveSha256 $runtime.source.archive_sha256
}

if (-not $SkipModels) {
    foreach ($model in $deployable) {
        Add-V2ModelFiles -Id ([string]$model.id) -Kind 'model' -Artifact $model.artifact -Source $model.source
        if (Test-V2Property $model 'mmproj') {
            Add-V2ModelFiles -Id ([string]$model.id) -Kind 'projector' -Artifact $model.mmproj.artifact -Source $model.mmproj.source
        }
    }
}

# The same file can serve two models (a shared projector): count it once.
$unique = @($items | Group-Object destination | ForEach-Object { $_.Group[0] })
$toFetch = @($unique | Where-Object { $_.state -ne 'present' -and $_.state -ne 'no-source' })
$drives = @($toFetch | Group-Object { [IO.Path]::GetPathRoot($_.destination) } | ForEach-Object {
        $needed = [long](($_.Group | ForEach-Object { if ($_.archive_bytes -gt 0) { 2 * $_.archive_bytes } else { $_.bytes } } | Measure-Object -Sum).Sum)
        $free = $null
        try { $free = ([IO.DriveInfo]::new($_.Name)).AvailableFreeSpace } catch { $free = $null }
        [pscustomobject]@{ drive = $_.Name; needed_bytes = $needed; free_bytes = $free; fits = ($null -eq $free -or $free -gt $needed) }
    })

$report = [pscustomobject]@{
    mode = $(if ($Apply) { 'apply' } else { 'preview' })
    offline = [bool]$Offline
    manifest = (Resolve-Path -LiteralPath $ManifestPath).Path
    environment = $environmentName
    items = @($unique | Select-Object kind, id, state, bytes, destination, uri)
    to_download = $(if ($Offline) { 0 } else { $toFetch.Count })
    required_from_cache = $(if ($Offline) { $toFetch.Count } else { 0 })
    disk = $drives
}
if (-not $Apply) {
    $report | ConvertTo-Json -Depth 5
    if ($Offline) {
        Write-Host "Preview only. Offline apply requires matching archives in '$DownloadRoot'. No files changed."
    }
    else {
        Write-Host 'Preview only. Nothing was downloaded or written. Re-run with -Apply to download and verify the missing files.'
    }
    return
}

foreach ($drive in $drives) {
    if (-not $drive.fits) { throw "Not enough free space on $($drive.drive): $($drive.needed_bytes) bytes needed, $($drive.free_bytes) free." }
}
$noSource = @($unique | Where-Object { $_.state -eq 'no-source' -or $_.state -eq 'mismatch' })
foreach ($item in $noSource) {
    if ($item.state -eq 'mismatch') {
        throw "A file is present but differs from the manifest; move it away and run again: $($item.destination)"
    }
}
function Get-V2CachedArchive {
    param([object]$Item)
    if (-not $Item.archive_member) { return }
    $path = Join-Path $DownloadRoot ([IO.Path]::GetFileName(([uri]$Item.uri).LocalPath))
    if ((Get-V2FileState -Path $path -Bytes $Item.archive_bytes -Sha256 $Item.archive_sha256 -NoSize:($Item.archive_bytes -eq 0)) -eq 'present') {
        return $path
    }
}

if ($Offline) {
    # Check the complete set before placing anything. Never overwrite a bad
    # cached file with a download, even when it vanishes after this preflight.
    foreach ($item in $toFetch) {
        if (-not (Get-V2CachedArchive -Item $item)) {
            throw "Offline preparation requires a matching cached archive for '$($item.id)'. No download attempted."
        }
    }
}
else {
    $curl = Get-Command curl.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $curl) { throw 'curl.exe is required (it ships with Windows 10 1803 and later).' }
    New-Item -ItemType Directory -Force -Path $DownloadRoot | Out-Null
}

function Invoke-V2Download {
    param([string]$Uri, [string]$Target, [long]$Bytes, [string]$Sha256)
    if ($Offline) { throw 'Downloads are disabled in offline mode.' }
    & $curl.Source --fail --location --silent --show-error --retry 3 --continue-at - --output $Target $Uri
    if ($LASTEXITCODE -ne 0) { throw "Download failed (curl exit $LASTEXITCODE): $Uri" }
    if ($Bytes -gt 0 -and (Get-Item -LiteralPath $Target).Length -ne $Bytes) {
        Remove-Item -LiteralPath $Target -Force
        throw "Size mismatch for $Uri"
    }
    if ((Get-FileHash -LiteralPath $Target -Algorithm SHA256).Hash -ne $Sha256) {
        Remove-Item -LiteralPath $Target -Force
        throw "SHA-256 mismatch for $Uri"
    }
}

$done = [System.Collections.Generic.List[object]]::new()
foreach ($item in $toFetch) {
    $directory = Split-Path -Parent $item.destination
    if ($item.archive_member) {
        $archive = Get-V2CachedArchive -Item $item
        if (-not $archive) {
            $archive = Join-Path $DownloadRoot ([IO.Path]::GetFileName(([uri]$item.uri).LocalPath))
            Invoke-V2Download -Uri $item.uri -Target $archive -Bytes $item.archive_bytes -Sha256 $item.archive_sha256
        }
        $staging = Join-Path $DownloadRoot ('extract-' + [Guid]::NewGuid().ToString('N'))
        Expand-Archive -LiteralPath $archive -DestinationPath $staging
        try {
            if ($item.archive_member -eq '*') {
                $source = Join-Path $staging ([IO.Path]::GetFileName($item.destination))
                if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "The archive has no $([IO.Path]::GetFileName($item.destination)) at its root: $($item.uri)" }
                if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $item.sha256) { throw "The archive's $([IO.Path]::GetFileName($item.destination)) does not match the manifest." }
                New-Item -ItemType Directory -Force -Path $directory | Out-Null
                Copy-Item -Path (Join-Path $staging '*') -Destination $directory -Recurse -Force
            }
            else {
                $source = @(Get-ChildItem -LiteralPath $staging -Recurse -File -Filter $item.archive_member)[0]
                if ($null -eq $source) { throw "The archive has no $($item.archive_member): $($item.uri)" }
                if ((Get-FileHash -LiteralPath $source.FullName -Algorithm SHA256).Hash -ne $item.sha256) { throw "The archive's $($item.archive_member) does not match the manifest." }
                New-Item -ItemType Directory -Force -Path $directory | Out-Null
                Copy-Item -LiteralPath $source.FullName -Destination $item.destination -Force
            }
        }
        finally {
            Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
    else {
        $partial = Join-Path $DownloadRoot ([IO.Path]::GetFileName($item.destination) + '.partial')
        Invoke-V2Download -Uri $item.uri -Target $partial -Bytes $item.bytes -Sha256 $item.sha256
        New-Item -ItemType Directory -Force -Path $directory | Out-Null
        Move-Item -LiteralPath $partial -Destination $item.destination -Force
    }
    if ((Get-V2FileState -Path $item.destination -Bytes $item.bytes -Sha256 $item.sha256 -NoSize:($item.kind -eq 'llama-swap')) -ne 'present') {
        throw "Verification failed after placing $($item.destination)."
    }
    $done.Add($item.destination)
}

$report.items = @($unique | ForEach-Object {
        $state = $_.state
        if ($done -contains $_.destination) { $state = if ($Offline) { 'from-cache' } else { 'downloaded' } }
        [pscustomobject]@{ kind = $_.kind; id = $_.id; state = $state; bytes = $_.bytes; destination = $_.destination }
    })
$report | ConvertTo-Json -Depth 5
$skipped = @($unique | Where-Object { $_.state -eq 'no-source' })
if ($skipped.Count -gt 0) {
    Write-Warning "No download source is recorded for $($skipped.Count) file(s); place them by hand: $(@($skipped | ForEach-Object { $_.destination }) -join ', ')"
}
