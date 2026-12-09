<#
.SYNOPSIS
  Gera o instalador NSIS por usuario (sem administrador) do Local AI com o tauri-cli.

.DESCRIPTION
  Confere os pre-requisitos e, se tudo existir, roda:
    cargo tauri build --config apps\desktop\tauri.installer.conf.json
  O instalador sai em <target>\release\bundle\nsis\.

  Pre-requisitos (o script NAO baixa nada; se faltar algo, para e diz o que baixar):
    1. tauri-cli 2.13.0 (cargo install tauri-cli --version 2.13.0 --locked)
    2. NSIS 3 (makensis.exe)
    3. central-mcp compilado, copiado como apps\desktop\binaries\central-mcp-<alvo>.exe
       (o script faz a copia sozinho a partir do release; a pasta binaries\ e temporaria)

  A config do instalador e separada de tauri.conf.json porque o tauri-build confere o externalBin
  em todo cargo build, e o arquivo so existe aqui.

  Os adaptadores (.tools, ~1 GB) e o Node ficam fora do instalador.

.PARAMETER Verificar
  So confere os pre-requisitos e para (nao compila, nao copia nada).
.PARAMETER SkipBuild
  Nao recompila o central-mcp: usa o release que ja existe.
.PARAMETER BaixarNsis
  Sem o NSIS instalado, deixa o tauri-cli baixar o dele para %LOCALAPPDATA%\tauri na primeira vez
  (o NSIS e o plugin nsis_tauri_utils, do GitHub tauri-apps/binary-releases). Use so com o OK do dono.

.EXAMPLE
  .\scripts\instalador.ps1 -Verificar
.EXAMPLE
  $env:CARGO_TARGET_DIR = 'target/instalador'; $env:CARGO_BUILD_JOBS = '3'
  .\scripts\instalador.ps1
#>
[CmdletBinding()]
param(
    [switch]$Verificar,
    [switch]$SkipBuild,
    [switch]$BaixarNsis
)

$ErrorActionPreference = 'Stop'

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$desktop = Join-Path $root 'apps\desktop'
$config = Join-Path $desktop 'tauri.installer.conf.json'
$alvo = 'x86_64-pc-windows-msvc'

$targetDir = $env:CARGO_TARGET_DIR
if ([string]::IsNullOrWhiteSpace($targetDir)) { $targetDir = Join-Path $root 'target' }
elseif (-not [System.IO.Path]::IsPathRooted($targetDir)) { $targetDir = Join-Path $root $targetDir }
$release = Join-Path $targetDir 'release'
# O cargo tauri build roda dentro de apps\desktop: com o caminho relativo, a saída iria para lá.
$env:CARGO_TARGET_DIR = $targetDir

$faltas = New-Object System.Collections.Generic.List[string]

if (-not (Test-Path -LiteralPath $config -PathType Leaf)) {
    $faltas.Add("Config do instalador ausente: $config")
}

# 1. cargo e tauri-cli (subcomando `cargo tauri`)
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargo) {
    $faltas.Add('cargo nao esta no PATH (instale o Rust pelo rustup).')
} else {
    $tauri = Get-Command cargo-tauri -ErrorAction SilentlyContinue
    if ($tauri) {
        # a versão presa: outra versão do tauri-cli pode montar um instalador diferente
        $tauriVersion = ((& cargo tauri --version) -join ' ').Trim()
        if ($tauriVersion -notmatch '\b2\.13\.0\b') {
            $faltas.Add("tauri-cli na versao errada ($tauriVersion); a presa e a 2.13.0: cargo install tauri-cli --version 2.13.0 --locked")
        }
    }
    if (-not $tauri) {
        $faltas.Add("tauri-cli (cargo-tauri) NAO instalado.`n      Baixar: pacote 'tauri-cli' 2.x do crates.io (https://crates.io/crates/tauri-cli), com: cargo install tauri-cli --version 2.13.0 --locked`n      Tamanho: compila ~400 crates (~10 a 20 min); o cargo-tauri.exe final tem ~15 MB.")
    }
}

# 2. NSIS
$makensis = Get-Command makensis -ErrorAction SilentlyContinue
if (-not $makensis) {
    foreach ($p in @("$env:ProgramFiles\NSIS\makensis.exe", "${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe")) {
        if (Test-Path -LiteralPath $p -PathType Leaf) { $makensis = $p; break }
    }
}
if (-not $makensis -and -not $BaixarNsis) {
    $faltas.Add("NSIS 3 (makensis.exe) NAO encontrado. Com o OK do dono, rode de novo com -BaixarNsis.`n      Baixar: https://nsis.sourceforge.io/Download (instalador oficial 'nsis-3.x-setup.exe', ~2 MB; o tauri-cli tambem baixa o seu sozinho para %LOCALAPPDATA%\tauri na primeira vez).")
}

# 3. central-mcp com o nome do alvo
$bin = Join-Path $desktop "binaries\central-mcp-$alvo.exe"
$origem = Join-Path $release 'central-mcp.exe'
$temBin = Test-Path -LiteralPath $bin -PathType Leaf
$temOrigem = Test-Path -LiteralPath $origem -PathType Leaf
if (-not $temBin -and -not $temOrigem -and $SkipBuild) {
    $faltas.Add("central-mcp nao compilado: $origem nao existe.`n      Compile com: cargo build --release -p central-mcp (sem download; usa so pacotes do crates.io).")
}

Write-Host ''
Write-Host 'Pre-requisitos do instalador:'
Write-Host ("  tauri-cli : {0}" -f $(if ($cargo -and (Get-Command cargo-tauri -ErrorAction SilentlyContinue)) { 'ok' } else { 'FALTA' }))
Write-Host ("  NSIS      : {0}" -f $(if ($makensis) { 'ok' } elseif ($BaixarNsis) { 'o tauri-cli baixa (-BaixarNsis)' } else { 'FALTA' }))
Write-Host ("  central-mcp-{0}.exe : {1}" -f $alvo, $(if ($temBin) { 'ok (ja copiado)' } elseif ($temOrigem) { 'sera copiado do release' } else { 'sera compilado' }))

if ($faltas.Count -gt 0) {
    Write-Host ''
    Write-Host 'Faltam pre-requisitos (nada foi baixado nem alterado):' -ForegroundColor Yellow
    foreach ($f in $faltas) { Write-Host "  - $f" -ForegroundColor Yellow }
    Write-Host ''
    Write-Host 'Baixar pede o OK do dono. Enquanto isso, instale com: .\scripts\atualizar.ps1 -Apply' -ForegroundColor Yellow
    exit 2
}
if ($Verificar) {
    Write-Host 'Tudo pronto.' -ForegroundColor Green
    exit 0
}

# Compila o central-mcp e o poe com o nome que o tauri espera (sufixo do alvo).
if (-not $SkipBuild) {
    Write-Host 'Compilando central-mcp (release)...'
    & cargo build --release -p central-mcp
    if ($LASTEXITCODE -ne 0) { Write-Host "cargo build falhou ($LASTEXITCODE)." -ForegroundColor Red; exit $LASTEXITCODE }
}
if (-not (Test-Path -LiteralPath $origem -PathType Leaf)) {
    Write-Host "ERRO: $origem nao existe." -ForegroundColor Red
    exit 1
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $bin) | Out-Null
Copy-Item -LiteralPath $origem -Destination $bin -Force

try {
    Push-Location $desktop
    Write-Host 'Gerando o instalador (cargo tauri build)...'
    & cargo tauri build --config $config
    $codigo = $LASTEXITCODE
} finally {
    Pop-Location
    # A pasta binaries\ e so de passagem: nao fica no repositorio.
    Remove-Item -LiteralPath (Join-Path $desktop 'binaries') -Recurse -Force -ErrorAction SilentlyContinue
}
if ($codigo -ne 0) { Write-Host "cargo tauri build falhou ($codigo)." -ForegroundColor Red; exit $codigo }

$saida = Join-Path $release 'bundle\nsis'
Write-Host "Pronto: $saida" -ForegroundColor Green
Get-ChildItem -LiteralPath $saida -Filter '*.exe' -ErrorAction SilentlyContinue | ForEach-Object { Write-Host ("  {0} ({1:N1} MB)" -f $_.Name, ($_.Length / 1MB)) }
exit 0
