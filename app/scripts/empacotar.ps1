<#
.SYNOPSIS
  Monta dist\Local_AI\ com o app, a ponte da memoria e os adaptadores Node.

.DESCRIPTION
  1. Compila em release `desktop` e `central-mcp` (respeita CARGO_TARGET_DIR, se definido).
  2. Copia local-ai.exe, central-mcp.exe e modelos.toml para dist\Local_AI\.
  3. Copia .tools\ para dist\Local_AI\.tools\ (o app procura ali; ~1 GB, o claude.exe tem ~400 MB).

  Nao baixa nada e so escreve dentro de dist\. Sai com codigo diferente de zero se algo faltar.

.PARAMETER SkipTools
  Pula a copia de .tools (o app ainda acha os adaptadores por IA_SH_TOOLS ou %APPDATA%\app.local-ai.desktop\tools).

.PARAMETER SkipBuild
  Nao compila; usa os binarios release que ja existem.

.PARAMETER Out
  Pasta de saida. Padrao: dist\Local_AI na raiz do repositorio.

.EXAMPLE
  .\scripts\empacotar.ps1
.EXAMPLE
  $env:CARGO_TARGET_DIR = 'target/empacotar'; $env:CARGO_BUILD_JOBS = '3'
  .\scripts\empacotar.ps1 -SkipTools
#>
[CmdletBinding()]
param(
    [switch]$SkipTools,
    [switch]$SkipBuild,
    [string]$Out
)

$ErrorActionPreference = 'Stop'

function Fail([string]$msg, [int]$code = 1) {
    Write-Host "ERRO: $msg" -ForegroundColor Red
    exit $code
}

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $root

if ([string]::IsNullOrWhiteSpace($Out)) { $Out = Join-Path $root 'dist\Local_AI' }
$distRoot = Join-Path $root 'dist'
$Out = [System.IO.Path]::GetFullPath($Out)
if (-not $Out.StartsWith($distRoot + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
    Fail "A saida precisa ficar dentro de $distRoot (recebido: $Out)."
}

# Pasta de build: CARGO_TARGET_DIR ou target\ do repositorio.
$targetDir = $env:CARGO_TARGET_DIR
if ([string]::IsNullOrWhiteSpace($targetDir)) { $targetDir = Join-Path $root 'target' }
elseif (-not [System.IO.Path]::IsPathRooted($targetDir)) { $targetDir = Join-Path $root $targetDir }
$release = Join-Path $targetDir 'release'

if (-not $SkipBuild) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Fail 'cargo nao esta no PATH.' }
    Write-Host 'Compilando desktop e central-mcp (release)...'
    & cargo build --release -p desktop -p central-mcp
    if ($LASTEXITCODE -ne 0) { Fail "cargo build falhou (codigo $LASTEXITCODE)." $LASTEXITCODE }
}

$files = @(
    @{ Src = (Join-Path $release 'local-ai.exe');    Dst = 'local-ai.exe' },
    @{ Src = (Join-Path $release 'central-mcp.exe'); Dst = 'central-mcp.exe' },
    @{ Src = (Join-Path $root 'apps\desktop\modelos.toml'); Dst = 'modelos.toml' }
)
foreach ($f in $files) {
    if (-not (Test-Path -LiteralPath $f.Src -PathType Leaf)) { Fail "Arquivo nao encontrado: $($f.Src)" }
}
$toolsSrc = Join-Path $root '.tools'
if (-not $SkipTools -and -not (Test-Path -LiteralPath (Join-Path $toolsSrc 'node_modules') -PathType Container)) {
    Fail ".tools\node_modules nao existe. Rode: npm install --prefix .tools @agentclientprotocol/claude-agent-acp @agentclientprotocol/codex-acp (ou use -SkipTools)."
}

New-Item -ItemType Directory -Force -Path $Out | Out-Null
foreach ($f in $files) {
    Copy-Item -LiteralPath $f.Src -Destination (Join-Path $Out $f.Dst) -Force
    Write-Host "  copiado: $($f.Dst)"
}

if ($SkipTools) {
    Write-Host 'Adaptadores pulados (-SkipTools).' -ForegroundColor Yellow
} else {
    $toolsDst = Join-Path $Out '.tools'
    Write-Host 'Copiando .tools (grande, pode demorar)...'
    # robocopy: codigos 0 a 7 sao sucesso.
    & robocopy $toolsSrc $toolsDst /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
    if ($LASTEXITCODE -ge 8) { Fail "Copia de .tools falhou (robocopy $LASTEXITCODE)." $LASTEXITCODE }
    $global:LASTEXITCODE = 0
}

$bytes = (Get-ChildItem -LiteralPath $Out -Recurse -File -Force | Measure-Object -Property Length -Sum).Sum
Write-Host ("Pronto: {0} ({1:N1} MB)" -f $Out, ($bytes / 1MB)) -ForegroundColor Green
exit 0
