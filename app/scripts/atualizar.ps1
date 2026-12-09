<#
.SYNOPSIS
  Compila o app, instala em %LOCALAPPDATA%\Programs\Local AI e guarda a versao anterior para voltar.

.DESCRIPTION
  Por padrao so mostra a previa do que faria. Nada muda sem -Apply.

  -Apply
    1. Confere que o app instalado nao esta aberto (ele fica na bandeja). Se estiver, PARA e pede
       para sair pelo menu do icone (clique direito > Sair). O script nunca mata o processo.
    2. Compila pelo empacotar.ps1 (release, sem copiar o .tools) para dist\Local_AI.
    3. Move a instalacao atual para <Destino>.anterior (so uma; a mais antiga e descartada).
    4. Copia o pacote novo para <Destino> e grava versao.txt.
  -Voltar
    Troca a instalacao atual pela anterior (e a atual vira a anterior: voltar de novo desfaz).
  -Ferramentas
    Espelha o .tools do repositorio (adaptadores Claude e Codex, ~1 GB) para
    %APPDATA%\app.local-ai.desktop\tools, onde o app instalado os procura. Nao baixa nada. Para instalar os
    adaptadores do zero, use scripts\instalar-ferramentas.ps1 -Destino <pasta> (baixa do npm).
  -Atalho
    Cria o atalho "Local AI" no menu Iniciar do usuario.

  Nao mexe na chave Run do registro (isso e a opcao "Abrir o Local AI com o Windows" do app) e nao
  executa o app.

.PARAMETER Apply
  Executa de verdade. Sem ele, so mostra a previa.
.PARAMETER Voltar
  Volta para a versao anterior guardada.
.PARAMETER Destino
  Pasta de instalacao. Padrao: %LOCALAPPDATA%\Programs\Local AI. Precisa ficar em
  %LOCALAPPDATA%\Programs ou em dist\ do repositorio.
.PARAMETER Ferramentas
  Espelha o .tools do repositorio para -DestinoFerramentas.
.PARAMETER DestinoFerramentas
  Padrao: %APPDATA%\app.local-ai.desktop\tools.
.PARAMETER Atalho
  Cria o atalho no menu Iniciar.
.PARAMETER PastaAtalhos
  Pasta do atalho. Padrao: o menu Iniciar do usuario (Programs).
.PARAMETER SkipBuild
  Nao compila; usa o release que ja existe (CARGO_TARGET_DIR ou target\).

.EXAMPLE
  .\scripts\atualizar.ps1
.EXAMPLE
  $env:CARGO_TARGET_DIR = 'target/instalador'; $env:CARGO_BUILD_JOBS = '3'
  .\scripts\atualizar.ps1 -Apply -Ferramentas -Atalho
.EXAMPLE
  .\scripts\atualizar.ps1 -Voltar -Apply
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [switch]$Voltar,
    [string]$Destino,
    [switch]$Ferramentas,
    [string]$DestinoFerramentas,
    [switch]$Atalho,
    [string]$PastaAtalhos,
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'

function Fail([string]$msg, [int]$code = 1) {
    Write-Host "ERRO: $msg" -ForegroundColor Red
    exit $code
}
function Info([string]$msg) { Write-Host $msg }
function Plano([string]$msg) {
    if ($Apply) { Write-Host "  $msg" } else { Write-Host "  [previa] $msg" -ForegroundColor Cyan }
}

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$distRoot = Join-Path $root 'dist'
$programs = Join-Path $env:LOCALAPPDATA 'Programs'

if ([string]::IsNullOrWhiteSpace($Destino)) { $Destino = Join-Path $programs 'Local AI' }
$Destino = [System.IO.Path]::GetFullPath($Destino).TrimEnd('\')
$okPrograms = $Destino.StartsWith($programs + '\', [System.StringComparison]::OrdinalIgnoreCase)
$okDist = $Destino.StartsWith($distRoot + '\', [System.StringComparison]::OrdinalIgnoreCase)
if (-not ($okPrograms -or $okDist)) {
    Fail "O destino precisa ficar em $programs ou em $distRoot (recebido: $Destino)."
}
$anterior = $Destino + '.anterior'
$troca = $Destino + '.troca'
$staging = Join-Path $distRoot 'Local_AI'

if ([string]::IsNullOrWhiteSpace($DestinoFerramentas)) {
    $DestinoFerramentas = Join-Path $env:APPDATA 'app.local-ai.desktop\tools'
}
$DestinoFerramentas = [System.IO.Path]::GetFullPath($DestinoFerramentas).TrimEnd('\')
if ([string]::IsNullOrWhiteSpace($PastaAtalhos)) {
    $PastaAtalhos = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
}

function Get-Versao([string]$pasta) {
    $f = Join-Path $pasta 'versao.txt'
    if (Test-Path -LiteralPath $f -PathType Leaf) { return ((Get-Content -LiteralPath $f -TotalCount 1)).Trim() }
    # local-ai.exe desde a 1.1.0; desktop.exe nas instalacoes anteriores
    foreach ($exe in 'local-ai.exe', 'desktop.exe') {
        if (Test-Path -LiteralPath (Join-Path $pasta $exe) -PathType Leaf) { return '(sem versao.txt)' }
    }
    return $null
}

# O app instalado fica na bandeja. Se estiver aberto, o script para: sair e do dono.
function Test-AppAberto {
    $alvos = @((Join-Path $Destino 'local-ai.exe'), (Join-Path $Destino 'desktop.exe'), (Join-Path $Destino 'central-mcp.exe'))
    foreach ($p in (Get-Process -Name 'local-ai', 'desktop', 'central-mcp' -ErrorAction SilentlyContinue)) {
        $caminho = $null
        try { $caminho = $p.Path } catch { }
        if ($caminho) {
            foreach ($a in $alvos) {
                if ([string]::Equals($caminho, $a, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
            }
        }
    }
    return $false
}

$aberto = Test-AppAberto
$versaoAtual = Get-Versao $Destino
$versaoAnterior = Get-Versao $anterior

Info ''
Info ("Local AI: {0}" -f $(if ($Voltar) { 'voltar' } else { 'atualizar' }))
if (-not $Apply) { Write-Host 'Modo previa: nada sera alterado. Use -Apply para executar.' -ForegroundColor Cyan }
Info ("  destino:  $Destino")
$legado = Join-Path $programs 'IA_SH_2'
if (Test-Path -LiteralPath $legado) {
    Info ("  aviso:    a instalacao do nome antigo (IA_SH_2) continua em $legado. Os dados mudam de pasta na primeira abertura do Local AI; apague a pasta antiga e o atalho IA_SH_2 depois de conferir.")
}
Info ("  instalada: {0}" -f $(if ($versaoAtual) { $versaoAtual } else { 'nenhuma' }))
Info ("  anterior:  {0}" -f $(if ($versaoAnterior) { $versaoAnterior } else { 'nenhuma' }))

if ($aberto) {
    $msg = "O Local AI instalado em $Destino esta aberto (fica na bandeja). Saia pelo menu do icone (clique direito > Sair) e rode de novo. O script nao encerra o processo."
    if ($Apply) { Fail $msg } else { Write-Host "AVISO: $msg" -ForegroundColor Yellow }
}

# ---------------------------------------------------------------- voltar
if ($Voltar) {
    if (-not $versaoAnterior) { Fail "Nao ha versao anterior em $anterior." }
    Plano "troca: $Destino <-> $anterior"
    Plano ("fica instalada: $versaoAnterior (a de agora, $versaoAtual, vira a anterior)")
    if ($Apply) {
        if (Test-Path -LiteralPath $troca) { Fail "Sobrou $troca de uma troca interrompida. Confira e apague a pasta." }
        try {
            if (Test-Path -LiteralPath $Destino) { Move-Item -LiteralPath $Destino -Destination $troca }
            Move-Item -LiteralPath $anterior -Destination $Destino
            if (Test-Path -LiteralPath $troca) { Move-Item -LiteralPath $troca -Destination $anterior }
        } catch {
            Fail "Nao consegui trocar as pastas ($($_.Exception.Message)). Algum arquivo esta em uso?"
        }
        Write-Host ("Pronto: instalada {0}." -f (Get-Versao $Destino)) -ForegroundColor Green
    }
    exit 0
}

# ---------------------------------------------------------------- atualizar
$cfg = Get-Content -Raw -LiteralPath (Join-Path $root 'apps\desktop\tauri.conf.json') | ConvertFrom-Json
$versao = $cfg.version
$commit = ''
if (Get-Command git -ErrorAction SilentlyContinue) {
    $commit = (& git -C $root rev-parse --short HEAD 2>$null)
    if ($LASTEXITCODE -ne 0) { $commit = '' }
    $global:LASTEXITCODE = 0
}
$rotulo = if ($commit) { "$versao ($commit)" } else { $versao }
Info ("  nova:      $rotulo")

if ($SkipBuild) { Plano 'compilacao pulada (-SkipBuild): usa o release que ja existe' }
else { Plano 'compila desktop e central-mcp em release (empacotar.ps1 -SkipTools)' }
Plano "monta o pacote em $staging"
if ($versaoAtual) { Plano "guarda a instalacao atual em $anterior (a mais antiga sai)" }
Plano "copia o pacote para $Destino (sem .tools) e grava versao.txt"
if ($Ferramentas) {
    if (-not (Test-Path -LiteralPath (Join-Path $root '.tools\node_modules') -PathType Container)) {
        Fail '.tools\node_modules nao existe no repositorio. Rode scripts\instalar-ferramentas.ps1 (baixa do npm; so com o OK do dono).'
    }
    $leaf = Split-Path -Leaf $DestinoFerramentas
    if ($leaf -ne 'tools') { Fail "-DestinoFerramentas deve terminar em 'tools' (recebido: $DestinoFerramentas)." }
    Plano "espelha .tools -> $DestinoFerramentas (adaptadores; nao baixa nada; extras no destino saem)"
} else {
    $semTools = -not (Test-Path -LiteralPath $DestinoFerramentas -PathType Container)
    if ($semTools) {
        Write-Host ("AVISO: nao ha adaptadores em $DestinoFerramentas. O Claude e o Codex nao abrem no modo agente; use -Ferramentas ou o diagnostico do app.") -ForegroundColor Yellow
    }
}
if ($Atalho) { Plano "cria o atalho Local AI.lnk em $PastaAtalhos" }
if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
    Write-Host 'AVISO: o Node.js 22 ou mais novo nao esta no PATH; os adaptadores precisam dele.' -ForegroundColor Yellow
}

if (-not $Apply) { exit 0 }

# Compila e monta o pacote antes de mexer na instalacao: se falhar, nada mudou.
$empacotar = Join-Path $PSScriptRoot 'empacotar.ps1'
$opcoes = @{ SkipTools = $true; Out = $staging }
if ($SkipBuild) { $opcoes['SkipBuild'] = $true }
if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
& $empacotar @opcoes
if ($LASTEXITCODE -ne 0) { Fail "O empacotar.ps1 falhou (codigo $LASTEXITCODE). A instalacao nao foi tocada." $LASTEXITCODE }

$movido = $false
try {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Destino) | Out-Null
    if (Test-Path -LiteralPath $Destino) {
        if (-not $versaoAtual) { Fail "$Destino existe mas nao parece uma instalacao do Local AI (sem local-ai.exe nem desktop.exe). Nao vou mexer nela." }
        if (Test-Path -LiteralPath $anterior) { Remove-Item -LiteralPath $anterior -Recurse -Force }
        Move-Item -LiteralPath $Destino -Destination $anterior
        $movido = $true
    }
    New-Item -ItemType Directory -Force -Path $Destino | Out-Null
    & robocopy $staging $Destino /E /XD '.tools' /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy falhou ($LASTEXITCODE)" }
    $global:LASTEXITCODE = 0
    $linhas = @($rotulo, ('instalada em ' + (Get-Date -Format 'yyyy-MM-dd HH:mm')))
    Set-Content -LiteralPath (Join-Path $Destino 'versao.txt') -Value $linhas -Encoding ASCII
} catch {
    Write-Host "ERRO ao instalar: $($_.Exception.Message)" -ForegroundColor Red
    if ($movido) {
        if (Test-Path -LiteralPath $Destino) { Remove-Item -LiteralPath $Destino -Recurse -Force -ErrorAction SilentlyContinue }
        if (-not (Test-Path -LiteralPath $Destino)) {
            Move-Item -LiteralPath $anterior -Destination $Destino
            Write-Host 'A instalacao anterior foi restaurada.' -ForegroundColor Yellow
        }
    }
    exit 1
}
Write-Host "Instalado: $Destino ($rotulo)" -ForegroundColor Green

if ($Ferramentas) {
    Info "Espelhando .tools para $DestinoFerramentas (grande, pode demorar)..."
    New-Item -ItemType Directory -Force -Path $DestinoFerramentas | Out-Null
    & robocopy (Join-Path $root '.tools') $DestinoFerramentas /MIR /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
    if ($LASTEXITCODE -ge 8) { Fail "O espelho de .tools falhou (robocopy $LASTEXITCODE)." $LASTEXITCODE }
    $global:LASTEXITCODE = 0
    Write-Host "Adaptadores em $DestinoFerramentas." -ForegroundColor Green
}

if ($Atalho) {
    New-Item -ItemType Directory -Force -Path $PastaAtalhos | Out-Null
    $lnk = Join-Path $PastaAtalhos 'Local AI.lnk'
    $sh = New-Object -ComObject WScript.Shell
    $s = $sh.CreateShortcut($lnk)
    $s.TargetPath = Join-Path $Destino 'local-ai.exe'
    $s.WorkingDirectory = $Destino
    $s.Description = 'Local AI'
    $s.Save()
    Write-Host "Atalho: $lnk" -ForegroundColor Green
}

Info 'Para voltar a anterior: .\scripts\atualizar.ps1 -Voltar -Apply'
exit 0
