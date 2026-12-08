<#
.SYNOPSIS
Instala os adaptadores ACP dos motores (Claude e Codex) exatamente nas versões presas em
ferramentas/package-lock.json, com `npm ci`.

.DESCRIPTION
Um `npm install` comum aceitaria uma versão mais nova (^), e uma atualização do adaptador pode
quebrar os motores do app. Este script copia ferramentas/package.json e package-lock.json para a
pasta de destino e roda `npm ci`, que instala o que o lock diz e falha se o lock não fecha.
Baixa do registro do npm: rode quando o dono pedir. Precisa do Node.js 22 ou mais novo.

.EXAMPLE
.\scripts\instalar-ferramentas.ps1
Instala em .tools, na raiz do repositório (onde o app procura em desenvolvimento).

.EXAMPLE
.\scripts\instalar-ferramentas.ps1 -Destino dist\Local_AI\.tools
Instala ao lado do app empacotado.

.EXAMPLE
.\scripts\instalar-ferramentas.ps1 -Destino "$env:APPDATA\app.local-ai.desktop\tools"
Instala onde o app instalado (em %LOCALAPPDATA%\Programs) procura os adaptadores. Sem baixar de
novo, o `atualizar.ps1 -Ferramentas` espelha o .tools do repositório para lá.
#>
[CmdletBinding()]
param([string]$Destino = '')

$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
if (-not $Destino) { $Destino = Join-Path $raiz '.tools' }
$origem = Join-Path $raiz 'ferramentas'

$npm = (Get-Command npm.cmd -ErrorAction SilentlyContinue).Source
if (-not $npm) { throw 'O npm não foi encontrado. Instale o Node.js 22 ou mais novo e abra um terminal novo.' }

New-Item -ItemType Directory -Force -Path $Destino | Out-Null
Copy-Item -LiteralPath (Join-Path $origem 'package.json'), (Join-Path $origem 'package-lock.json') -Destination $Destino -Force
& $npm ci --prefix $Destino --no-audit --no-fund
if ($LASTEXITCODE -ne 0) { throw "npm ci falhou (código $LASTEXITCODE). Nada foi trocado além da pasta $Destino." }

# Confere o que ficou instalado contra o que está preso.
$presos = (Get-Content -Raw -LiteralPath (Join-Path $origem 'package.json') | ConvertFrom-Json).dependencies
foreach ($pacote in $presos.PSObject.Properties) {
    $arquivo = Join-Path $Destino ("node_modules\{0}\package.json" -f $pacote.Name)
    $instalado = (Get-Content -Raw -LiteralPath $arquivo | ConvertFrom-Json).version
    if ($instalado -ne $pacote.Value) { throw "$($pacote.Name) ficou em $instalado; o preso é $($pacote.Value)." }
    Write-Host ("{0} {1}" -f $pacote.Name, $instalado)
}
Write-Host "Adaptadores instalados em $Destino."
