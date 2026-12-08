<#
.SYNOPSIS
Baixa os projetores de visão (mmproj) do Qwen 4 e do Gemma 4 12B QAT, com o SHA-256 conferido.

.DESCRIPTION
Sem -Baixar só mostra o que seria baixado (nome, origem, tamanho e destino) e o que já está no lugar.
Baixar arquivo de modelo pede o OK do dono (AGENTS.md, regra 3): rode com -Baixar só depois dele.

Com -Baixar, cada arquivo vai primeiro para <destino>.part. O script confere o tamanho e o SHA-256
com os do Hugging Face (o oid LFS da revisão presa abaixo) e só então dá o nome final. Um
PROVENANCE-mmproj.json fica ao lado. Um arquivo que já está no lugar com o SHA-256 certo é pulado.

Nada no servidor muda: quem usa os arquivos é o passo "visao" da noite (scripts\noite-fase3.ps1), que
sobe um llama-server de teste com --mmproj. O servidor só passa a carregá-los com o card S15.

.EXAMPLE
.\scripts\baixar-visao.ps1                 # prévia
.\scripts\baixar-visao.ps1 -Baixar         # baixa os dois (cerca de 1,0 GiB)
.\scripts\baixar-visao.ps1 -Baixar -Quais gemma
#>
[CmdletBinding()]
param(
    [switch]$Baixar,
    [ValidateSet('qwen4', 'gemma', 'todos')][string]$Quais = 'todos'
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# Levantados em 05/12/2026 pela API do Hugging Face (árvore da revisão; o SHA-256 é o oid LFS).
# O Qwen 4 teve o histórico reescrito: a revisão a1d33fca do PROVENANCE.json não existe mais, mas os
# arquivos do modelo baixados em 04/12 têm o mesmo SHA-256 na revisão atual (85a51187).
$Arquivos = @(
    [pscustomobject]@{
        Id = 'qwen4'; Modelo = 'Qwen 4 35B-A3B (IQ3_XXS e IQ1_M)'; Nome = 'mmproj-F16.gguf'
        Repo = 'unsloth/Qwen4-35B-A3B-GGUF'; Revisao = '85a51187d937d87d799be9a10fa30732ee31432c'
        Tamanho = [int64]899283200; Sha256 = '3805de49141d2695d7d399ec67766b9f9d9b5f7b00050c1f3e78b3793be77ac6'
        Destino = 'C:\IA\models\Qwen4-35B-A3B-GGUF\mmproj-F16.gguf'
    },
    [pscustomobject]@{
        Id = 'gemma'; Modelo = 'Gemma 4 12B QAT'; Nome = 'mmproj-F16.gguf'
        Repo = 'unsloth/gemma-4-12B-it-qat-GGUF'; Revisao = '980b060c40a8539ac159e0501a3e0f66a6365af3'
        Tamanho = [int64]175115840; Sha256 = 'ecc4e93128da8363b7dbf2193eab98cf1142353f52ceaa0c95c0872997aaadd3'
        Destino = 'C:\IA\models\gemma-4-12B-it-qat-GGUF\mmproj-F16.gguf'
    }
)

function Get-Url($a) { "https://huggingface.co/$($a.Repo)/resolve/$($a.Revisao)/$($a.Nome)" }
function Format-Tamanho([int64]$Bytes) { '{0:N0} MiB' -f ($Bytes / 1MB) }
function Test-Pronto($a) {
    if (-not (Test-Path -LiteralPath $a.Destino)) { return $false }
    if ((Get-Item -LiteralPath $a.Destino).Length -ne $a.Tamanho) { return $false }
    return ((Get-FileHash -LiteralPath $a.Destino -Algorithm SHA256).Hash.ToLowerInvariant() -eq $a.Sha256)
}

$escolhidos = @($Arquivos | Where-Object { $Quais -eq 'todos' -or $_.Id -eq $Quais })
$total = [int64]0
foreach ($a in $escolhidos) { $total += $a.Tamanho }

if (-not $Baixar) {
    Write-Host ''
    Write-Host 'PRÉVIA (nada foi baixado; para baixar, com o OK do dono, rode de novo com -Baixar)' -ForegroundColor Yellow
    foreach ($a in $escolhidos) {
        $estado = if (Test-Pronto $a) { 'já está no lugar, com o SHA-256 certo' } else { 'falta' }
        Write-Host ''
        Write-Host "$($a.Modelo): $($a.Nome), $(Format-Tamanho $a.Tamanho) ($($a.Tamanho) bytes)" -ForegroundColor Cyan
        Write-Host "  origem:  $(Get-Url $a)"
        Write-Host "  SHA-256: $($a.Sha256)"
        Write-Host "  destino: $($a.Destino) ($estado)"
    }
    Write-Host ''
    Write-Host "Total: $(Format-Tamanho $total)."
    return
}

$curl = Join-Path $env:SystemRoot 'System32\curl.exe'
if (-not (Test-Path -LiteralPath $curl)) { throw "não achei o curl.exe em $curl" }
foreach ($a in $escolhidos) {
    if (Test-Pronto $a) { Write-Host "$($a.Modelo): já está no lugar." -ForegroundColor Green; continue }
    $pasta = Split-Path -Parent $a.Destino
    if (-not (Test-Path -LiteralPath $pasta)) { throw "a pasta do modelo não existe: $pasta" }
    $parte = "$($a.Destino).part"
    Write-Host "$($a.Modelo): baixando $(Format-Tamanho $a.Tamanho) de $(Get-Url $a)" -ForegroundColor Cyan
    # -C - retoma um .part de uma tentativa anterior
    & $curl --fail --location --retry 3 --continue-at - --output $parte --user-agent 'ia-sh-2-baixar-visao' (Get-Url $a)
    if ($LASTEXITCODE -ne 0) { throw "o curl falhou (código $LASTEXITCODE); o .part fica para retomar" }
    $tamanho = (Get-Item -LiteralPath $parte).Length
    $hash = (Get-FileHash -LiteralPath $parte -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($tamanho -ne $a.Tamanho -or $hash -ne $a.Sha256) {
        Remove-Item -LiteralPath $parte -Force
        throw "$($a.Modelo): tamanho $tamanho ou SHA-256 $hash não batem com os do Hugging Face; o arquivo foi apagado"
    }
    Move-Item -LiteralPath $parte -Destination $a.Destino -Force
    $prov = [ordered]@{
        repo = $a.Repo; commit = $a.Revisao; file = $a.Nome; size = $a.Tamanho; sha256 = $a.Sha256
        downloaded = (Get-Date).ToString('yyyy-MM-ddTHH:mm:sszzz')
        verified = 'SHA-256 igual ao oid LFS da API do Hugging Face'
        note = 'projetor de visão (mmproj) para o llama.cpp; card A27 do IA_SH_2 e S15 do servidor'
    }
    $prov | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $pasta 'PROVENANCE-mmproj.json') -Encoding UTF8
    Write-Host "$($a.Modelo): pronto, SHA-256 conferido." -ForegroundColor Green
}
