<#
.SYNOPSIS
A noite da fase 3 (validação com GPU) do plano de migração, em ordem, com log e resumo.

.DESCRIPTION
Sem -Iniciar só mostra o plano (prévia): não chama o servidor, não carrega modelo, não inicia
programa nenhum. Com -Iniciar roda os passos da noite escolhida. Leia docs/NOITE-FASE3.md antes:
o "start" do dono, o deploy aplicado e os programas pesados fechados são pré-requisitos.

Antes de cada passo de GPU: confere o servidor instalado (versão e commit), que não há outro llama
e que a VRAM em repouso está baixa. Durante os passos: um vigia (processo à parte) derruba o llama
se a memória compartilhada da GPU passar de 1 GiB acima do repouso em duas leituras seguidas, e o
script aborta com a temperatura da GPU alta (monitor) ou se o passo ficar parado. Para no primeiro
aborto. Nos passos do kit do Qwen 4 o transbordo é resultado ("não coube", o kit mesmo trata), não
aborto.

A noite 3 (08/12) valida o elenco definitivo. Os passos fora do edge sobem os perfis do branch do
elenco direto, com ou sem o deploy. Os passos do app (Deploy = $true no catálogo) só rodam com o
deploy do elenco aplicado; sem ele, ficam "pulado (sem o deploy do elenco)".

.EXAMPLE
.\scripts\noite-fase3.ps1                      # prévia da noite 1
.\scripts\noite-fase3.ps1 -Noite 2             # prévia da noite 2
.\scripts\noite-fase3.ps1 -Noite 3 -Iniciar -SemExigirCommit -Ate 08:30   # a validação do elenco
.\scripts\noite-fase3.ps1 -Iniciar             # roda a noite 1
.\scripts\noite-fase3.ps1 -Iniciar -Pular s13,kit-fumaca -Ate 07:30
#>
[CmdletBinding()]
param(
    [switch]$Iniciar,
    # 1: o que destrava o lançamento (e o Qwen 4 curto); 2: o resto; 3: a validação do elenco
    # definitivo (08/12); 0: tudo.
    [ValidateSet(0, 1, 2, 3)][int]$Noite = 1,
    # Ids de passos a pular (veja o plano). Aceita lista separada por vírgula.
    [string[]]$Pular = @(),
    # Só estes passos (a verificação inicial roda sempre).
    [string[]]$Somente = @(),
    # Horário-limite (HH:mm): não começa passo que passe dele.
    [string]$Ate = '',
    [string]$Pasta = '',
    [string]$VersaoEsperada = 'v2-canary-20261204.1',
    [string]$CommitEsperado = 'fc2342827a00aa1bdf56fa679bb8687930788095',
    # MiB de VRAM dedicada em repouso acima dos quais a noite não começa (e que o kit respeita).
    [int]$VramOciosa = 4700,
    # Temperatura (°C) da GPU, pelo monitor, que aborta a noite em duas leituras seguidas.
    [int]$TempMax = 92,
    # Minutos sem nenhum sinal de vida (arquivos, CPU do llama) para dar o passo como travado.
    [int]$TravadaMin = 15,
    # Modelos do passo b12973 (Gemma 12B e gpt-oss no runtime novo).
    [string[]]$ModelosB12973 = @('gemma4-12b-qat-ud-q4xl-256k', 'gptoss-20b-mxfp4-128k'),
    # Runtime candidato do Qwen 4: a noite o usa fora do edge (kit, contratos, sondas) quando o runtime
    # do manifesto não enxerga a GPU (o b12973 oficial vem sem hipblas.dll; 07/12).
    [string]$RuntimeQwen4 = 'C:\IA\runtimes\llama.cpp\b13042-mix-4eb7550-rocm-gfx120X',
    [switch]$SemTemperatura,
    [switch]$SemExigirCommit,
    # Teste do próprio script: passos de mentira, sem processo, sem rede, sem GPU.
    [switch]$Simular,
    [string]$SimularAborto = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# ---- Caminhos ------------------------------------------------------------------------------
$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Kit = 'C:\IA\tmp\qwen4-contexto'
$Instalado = 'C:\IA\local-ai-v2'
$Manifest = Join-Path $Instalado 'config\models.yaml'
# No repositório Local_AI, o servidor fica ao lado do app (server/).
$Servidor = (Resolve-Path (Join-Path $PSScriptRoot '..\..\server')).Path
$ScriptsServidor = Join-Path $Servidor 'scripts\v2'
$WorktreeServidor = $Servidor
$RuntimeB12973 = 'C:\IA\runtimes\llama.cpp\b12973-rocm-10.0'
$EdgeStatus = 'http://127.0.0.1:18091/api/v1/status'
$Monitor = 'http://127.0.0.1:18095/api/snapshot'
$Stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
if ([string]::IsNullOrWhiteSpace($Pasta)) { $Pasta = "C:\IA\tmp\noite-fase3-$Stamp" }
$LogFile = Join-Path $Pasta 'noite.log'
$AbortFlag = Join-Path $Pasta 'abort.flag'
$Resultados = New-Object System.Collections.ArrayList
$script:Abortou = $false
# Runtime (chave Runtime do catálogo) -> motivo, para os que a verificação inicial achou sem GPU.
$script:RuntimeSemGpu = @{}
# O llama-server em que a noite mede o Qwen 4 fora do edge (Get-RuntimeQwen4Noite), decidido uma vez.
$script:Qwen4NoiteExe = $null

# Modelos do Qwen 4 no manifest instalado.
$Q3 = 'qwen4-35b-a3b-iq3xxs-512k'
$Q1 = 'qwen4-35b-a3b-iq1m-512k'
# O gpt-oss e o runtime em que o perfil dele foi medido (o kit o mede fora do edge, passo kit-gptoss).
$GptOss = 'gptoss-20b-mxfp4-128k'
$RuntimeGptOss = 'C:\IA\runtimes\llama.cpp\b10549-rocm-7.14'
$Gemma = 'gemma4-12b-qat-ud-q4xl-256k'

# A noite 3: o elenco definitivo (config/elenco-definitivo-20261208), que no Local_AI é o próprio server/.
# O runtime do Qwen 4 no manifesto do elenco diz se o deploy dele já está instalado.
$ServidorElenco = $Servidor
$ScriptsElenco = Join-Path $ServidorElenco 'scripts\v2'
$ManifestElenco = Join-Path $ServidorElenco 'config\models.yaml'
$RuntimeElencoQwen4 = 'amd-rocm-b13042-mix'
# O passo runtime-mix (09/12): os modelos do elenco que ainda não rodam na mix, medidos nela.
$ModelosRuntimeMix = @($Gemma, $GptOss)
# A porta das sondas (a mesma do kit e das sondas S13 e visão).
$PortaSonda = 19397
# Os projetores de visão que entram na cópia do manifesto do elenco, para os contratos com imagem
# (decisão da noite de 08/12: o do Gemma na CPU, o do Qwen 4 na GPU).
$ProjetoresElenco = @(
    @{ Ids = @($Gemma); Arquivo = 'C:\IA\models\gemma-4-12B-it-qat-GGUF\mmproj-F16.gguf'; Offload = $false },
    @{ Ids = @($Q3, $Q1); Arquivo = 'C:\IA\models\Qwen4-35B-A3B-GGUF\mmproj-F16.gguf'; Offload = $true }
)

# Projetores de visão do passo "visao" (baixados por scripts\baixar-visao.ps1, com o OK do dono).
$MmprojVisao = @('C:\IA\models\Qwen4-35B-A3B-GGUF\mmproj-F16.gguf', 'C:\IA\models\gemma-4-12B-it-qat-GGUF\mmproj-F16.gguf')

# Propriedade opcional de um objeto lido do JSON (o modo estrito não deixa ler uma que falta).
function Prop($Objeto, [string]$Nome) {
    if ($null -ne $Objeto -and $Objeto.PSObject.Properties[$Nome]) { return $Objeto.$Nome }
    return $null
}

function Split-Lista([string[]]$Itens) {
    $out = @()
    foreach ($i in @($Itens)) { foreach ($p in ($i -split ',')) { if ($p.Trim()) { $out += $p.Trim() } } }
    return @($out)
}
$Pular = @(Split-Lista $Pular)
$Somente = @(Split-Lista $Somente)
$ModelosB12973 = @(Split-Lista $ModelosB12973)

# ---- Log -----------------------------------------------------------------------------------
function Write-Log([string]$Texto) {
    $linha = '{0:dd/MM HH:mm:ss} {1}' -f (Get-Date), $Texto
    Write-Host $linha
    if (-not (Test-Path -LiteralPath $Pasta)) { return }
    # Sem Add-Content: outro leitor pode estar com o arquivo aberto; tenta de novo.
    for ($t = 0; $t -lt 5; $t++) {
        try { [IO.File]::AppendAllText($LogFile, $linha + [Environment]::NewLine, [Text.Encoding]::UTF8); return }
        catch { Start-Sleep -Milliseconds 300 }
    }
}

function Write-Texto([string]$Caminho, [string]$Conteudo) {
    for ($t = 0; $t -lt 5; $t++) {
        try { [IO.File]::WriteAllText($Caminho, $Conteudo, [Text.Encoding]::UTF8); return }
        catch { Start-Sleep -Milliseconds 300 }
    }
}

# ---- Leituras da máquina (só leem) -----------------------------------------------------------
function Get-Adaptador {
    try {
        $s = (Get-Counter -Counter '\GPU Adapter Memory(*)\Dedicated Usage', '\GPU Adapter Memory(*)\Shared Usage' -ErrorAction Stop).CounterSamples
    }
    catch { return $null }
    $ded = @($s | Where-Object { $_.Path -like '*dedicated*' })
    if ($ded.Count -eq 0) { return $null }
    $b = $ded | Sort-Object -Property CookedValue -Descending | Select-Object -First 1
    $sh = @($s | Where-Object { $_.Path -like '*shared*' -and $_.InstanceName -eq $b.InstanceName })
    $compartilhada = 0
    if ($sh.Count -gt 0) { $compartilhada = $sh[0].CookedValue }
    return [pscustomobject]@{
        Dedicada     = [math]::Round($b.CookedValue / 1MB, 0)
        Compartilhada = [math]::Round($compartilhada / 1MB, 0)
    }
}

function Get-LlamaProcessos { return @(Get-Process -Name 'llama-server', 'llama-perplexity' -ErrorAction SilentlyContinue) }

function Get-TempoCpuLlama {
    $total = 0.0
    foreach ($p in (Get-LlamaProcessos)) { try { $total += $p.TotalProcessorTime.TotalMilliseconds } catch { } }
    return $total
}

function Get-TemperaturaGpu {
    if ($SemTemperatura -or $Simular) { return $null }
    try {
        $texto = Invoke-RestMethod -Uri $Monitor -TimeoutSec 4 | ConvertTo-Json -Depth 8 -Compress
        $m = [regex]::Match($texto, '"gpu_temp_c":\s*([0-9]+(\.[0-9]+)?)')
        if ($m.Success) { return [double]::Parse($m.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture) }
    }
    catch { }
    return $null
}

function Get-Release {
    $f = Join-Path $Instalado 'config\release.canary.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    return (Get-Content -Raw -LiteralPath $f | ConvertFrom-Json)
}

# O deploy do elenco definitivo (08/12) está instalado? O manifesto instalado põe o Qwen 4 na mix b13042.
function Test-DeployElenco {
    if (-not (Test-Path -LiteralPath $Manifest)) { return $false }
    try { $doc = Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json } catch { return $false }
    $m = @($doc.models | Where-Object { $_.id -eq $Q3 })
    return ($m.Count -gt 0 -and [string]$m[0].runtime -eq $RuntimeElencoQwen4)
}

# O servidor instalado é o esperado (o -VersaoEsperada e o -CommitEsperado) ou o do deploy do elenco?
# Arquivo do release sempre; o /status do edge só com -Iniciar, e ele tem de dizer o mesmo release.
function Confirm-Servidor([bool]$ExigirEdge) {
    $r = Get-Release
    if ($null -eq $r) { return 'release.canary.json não existe em C:\IA\local-ai-v2\config' }
    $esperado = ($r.version -eq $VersaoEsperada -and $r.commit -eq $CommitEsperado)
    if (-not $esperado -and -not (Test-DeployElenco)) {
        if ($r.version -ne $VersaoEsperada) { return "versão instalada $($r.version), esperada $VersaoEsperada (ou o deploy do elenco): aplique o deploy" }
        return "commit instalado $($r.commit), esperado $CommitEsperado"
    }
    if ($r.status -ne 'installed') { return "release com estado $($r.status)" }
    if ($Iniciar -and -not $Simular) {
        try {
            $s = Invoke-RestMethod -Uri $EdgeStatus -TimeoutSec 8
            if ($s.version -ne $r.version) { return "o edge no ar diz $($s.version), e o release instalado é $($r.version) (reinicie as tarefas ou aplique o deploy)" }
            if ($s.deployment.commit -ne $r.commit) { return "o edge no ar tem o commit $($s.deployment.commit), e o release instalado, $($r.commit)" }
        }
        catch {
            if ($ExigirEdge) { return "o edge não respondeu em $EdgeStatus ($($_.Exception.Message))" }
            Write-Log 'aviso: o edge não respondeu ao /status; vale só o arquivo do release'
        }
    }
    return $null
}

# ---- O vigia (processo à parte) ---------------------------------------------------------------
$VigiaTexto = @'
param([string]$Dir, [int]$ParentPid, [int]$TempMax, [int]$SemTemp, [string]$Monitor)
$ErrorActionPreference = 'SilentlyContinue'
$log = Join-Path $Dir 'vigia.log'
function Say([string]$t) {
    $l = '{0:dd/MM HH:mm:ss} {1}' -f (Get-Date), $t
    for ($i = 0; $i -lt 5; $i++) { try { [IO.File]::AppendAllText($log, $l + [Environment]::NewLine); return } catch { Start-Sleep -Milliseconds 200 } }
}
function Read-Um([string]$Nome, [string]$Padrao) {
    $f = Join-Path $Dir $Nome
    if (Test-Path -LiteralPath $f) { try { return ([IO.File]::ReadAllText($f)).Trim() } catch { } }
    return $Padrao
}
function Get-Comp {
    try { $s = (Get-Counter -Counter '\GPU Adapter Memory(*)\Dedicated Usage', '\GPU Adapter Memory(*)\Shared Usage' -ErrorAction Stop).CounterSamples } catch { return $null }
    $d = @($s | Where-Object { $_.Path -like '*dedicated*' })
    if ($d.Count -eq 0) { return $null }
    $b = $d | Sort-Object -Property CookedValue -Descending | Select-Object -First 1
    $sh = @($s | Where-Object { $_.Path -like '*shared*' -and $_.InstanceName -eq $b.InstanceName })
    if ($sh.Count -eq 0) { return 0 }
    return [math]::Round($sh[0].CookedValue / 1MB, 0)
}
function Abortar([string]$Motivo) {
    Say "ABORTO: $Motivo"
    try { [IO.File]::WriteAllText((Join-Path $Dir 'abort.flag'), $Motivo) } catch { }
    Get-Process -Name 'llama-server', 'llama-perplexity' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
Say "vigia ligado (pai $ParentPid, temperatura máx. $TempMax)"
$seguidas = 0; $quentes = 0; $volta = 0
while ($true) {
    if (Test-Path -LiteralPath (Join-Path $Dir 'stop.flag')) { break }
    $pai = Get-Process -Id $ParentPid -ErrorAction SilentlyContinue
    $llama = @(Get-Process -Name 'llama-server', 'llama-perplexity' -ErrorAction SilentlyContinue)
    if ($null -eq $pai -and $llama.Count -eq 0) { Say 'o script saiu e não há llama: vigia encerrado'; break }
    $modo = Read-Um 'modo.txt' 'pausa'
    $base = [int](Read-Um 'baseline.txt' '0')
    if ($llama.Count -gt 0 -and $modo -ne 'pausa') {
        $comp = Get-Comp
        if ($null -ne $comp) {
            $acima = $comp - $base
            if ($acima -gt 1024) { $seguidas++ } else { $seguidas = 0 }
            if ($seguidas -ge 2) {
                Say "transbordo: compartilhada $comp MiB, $acima MiB acima do repouso ($base), modo $modo"
                if ($modo -eq 'matar') { Abortar "TRANSBORDO: $acima MiB de memória compartilhada acima do repouso, em duas leituras"; $seguidas = 0 }
                else { Say 'modo registrar: o kit trata o transbordo da etapa'; $seguidas = 0 }
            }
        }
    }
    else { $seguidas = 0 }
    $volta++
    if ($volta % 3 -eq 0 -and $SemTemp -eq 0 -and $modo -ne 'pausa') {
        try {
            $txt = Invoke-RestMethod -Uri $Monitor -TimeoutSec 4 | ConvertTo-Json -Depth 8 -Compress
            $m = [regex]::Match($txt, '"gpu_temp_c":\s*([0-9]+(\.[0-9]+)?)')
            if ($m.Success) {
                $t = [double]::Parse($m.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture)
                if ($t -ge $TempMax) { $quentes++ } else { $quentes = 0 }
                if ($quentes -ge 2) { Abortar "TEMPERATURA: GPU a $t C (limite $TempMax), em duas leituras"; $quentes = 0 }
            }
        }
        catch { }
    }
    Start-Sleep -Seconds 5
}
Say 'vigia encerrado'
'@

function Start-Vigia {
    if ($Simular) { return }
    $f = Join-Path $Pasta 'vigia.ps1'
    Write-Texto $f $VigiaTexto
    Write-Texto (Join-Path $Pasta 'modo.txt') 'pausa'
    Write-Texto (Join-Path $Pasta 'baseline.txt') '0'
    $sem = 0
    if ($SemTemperatura) { $sem = 1 }
    $argumentos = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $f, '-Dir', $Pasta, '-ParentPid', $PID,
        '-TempMax', $TempMax, '-SemTemp', $sem, '-Monitor', $Monitor)
    $p = Start-Process -FilePath 'powershell.exe' -ArgumentList $argumentos -WindowStyle Hidden -PassThru
    Write-Log "vigia ligado (pid $($p.Id)), log em $(Join-Path $Pasta 'vigia.log')"
}

# modo: matar (derruba o llama no transbordo), registrar (só anota; o kit trata) ou pausa.
function Set-Vigia([string]$Modo) {
    if ($Simular) { return }
    if ($Modo -ne 'pausa') {
        $a = Get-Adaptador
        $base = 0
        if ($null -ne $a) { $base = $a.Compartilhada }
        # O repouso é medido sem llama; se já houver um, vale o último repouso conhecido.
        if (@(Get-LlamaProcessos).Count -gt 0) {
            $antigo = Join-Path $Pasta 'baseline.txt'
            if (Test-Path -LiteralPath $antigo) { $base = [int](Get-Content -LiteralPath $antigo) }
        }
        Write-Texto (Join-Path $Pasta 'baseline.txt') ([string]$base)
        Write-Log "vigia: modo $Modo, repouso da memória compartilhada $base MiB"
    }
    Write-Texto (Join-Path $Pasta 'modo.txt') $Modo
}

function Stop-Vigia {
    if ($Simular) { return }
    Write-Texto (Join-Path $Pasta 'stop.flag') 'stop'
}

# ---- Processos dos passos --------------------------------------------------------------------
function Stop-Arvore([int]$ProcId) {
    & taskkill.exe /PID $ProcId /T /F *> $null
}

function Stop-Llamas {
    Get-LlamaProcessos | Stop-Process -Force -ErrorAction SilentlyContinue
}

function Get-Sinal([string[]]$Caminhos) {
    $max = [datetime]::MinValue
    foreach ($c in @($Caminhos)) {
        if (-not (Test-Path -LiteralPath $c)) { continue }
        $item = Get-Item -LiteralPath $c
        if ($item.PSIsContainer) {
            foreach ($f in (Get-ChildItem -LiteralPath $c -Recurse -File -ErrorAction SilentlyContinue)) {
                if ($f.LastWriteTime -gt $max) { $max = $f.LastWriteTime }
            }
        }
        elseif ($item.LastWriteTime -gt $max) { $max = $item.LastWriteTime }
    }
    return $max
}

# Espera o processo do passo. Devolve 'ok', 'abortado' (vigia ou temperatura), 'travado' ou 'tempo'.
function Wait-Passo($Proc, [string[]]$Sinais, [int]$Minutos, [string]$Parar = '', [scriptblock]$Extra = $null) {
    $null = $Proc.Handle
    $inicio = Get-Date
    $limite = $inicio.AddMinutes([math]::Max(30, $Minutos * 2))
    $ultimoSinal = $inicio
    $cpuAntes = Get-TempoCpuLlama
    $sinalAntes = Get-Sinal $Sinais
    $relogio = Get-Date
    while (-not $Proc.HasExited) {
        Start-Sleep -Seconds 15
        $agora = Get-Date
        # O PC parado (ou suspenso) aparece como um intervalo muito maior que o de espera.
        if (($agora - $relogio).TotalSeconds -gt 120) { Write-Log "aviso: o script ficou $([int](($agora - $relogio).TotalSeconds)) s sem rodar (PC lento ou suspenso)" }
        $relogio = $agora
        if (Test-Path -LiteralPath $AbortFlag) {
            Write-Log "ABORTO pelo vigia: $((Get-Content -Raw -LiteralPath $AbortFlag).Trim())"
            Stop-Passo $Proc $Parar
            return 'abortado'
        }
        $cpu = Get-TempoCpuLlama
        $sinal = Get-Sinal $Sinais
        if ($cpu -ne $cpuAntes -or $sinal -ne $sinalAntes) { $ultimoSinal = $agora }
        $cpuAntes = $cpu; $sinalAntes = $sinal
        if (($agora - $ultimoSinal).TotalMinutes -ge $TravadaMin) {
            Write-Log "ABORTO: sem sinal de vida há $TravadaMin min (arquivos e CPU do llama parados)"
            Stop-Passo $Proc $Parar
            return 'travado'
        }
        if ($null -ne $Extra) {
            $motivo = & $Extra
            if ($motivo) {
                Write-Log "ABORTO: $motivo"
                Stop-Passo $Proc $Parar
                return 'abortado'
            }
        }
        if ($agora -gt $limite) {
            Write-Log "ABORTO: o passo passou do dobro do estimado ($Minutos min)"
            Stop-Passo $Proc $Parar
            return 'tempo'
        }
    }
    if (Test-Path -LiteralPath $AbortFlag) { return 'abortado' }
    return 'ok'
}

function Stop-Passo($Proc, [string]$Parar) {
    if ($Parar) { try { Push-Location $Kit; & python.exe -B $Parar *> $null } catch { } finally { Pop-Location } }
    if (-not $Proc.HasExited) { Stop-Arvore $Proc.Id }
    Start-Sleep -Seconds 3
    Stop-Llamas
}

function Start-Filho([string]$Exe, [string[]]$Argumentos, [string]$Cwd, [string]$Saida, [string]$Prioridade) {
    $p = Start-Process -FilePath $Exe -ArgumentList $Argumentos -WorkingDirectory $Cwd -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput $Saida -RedirectStandardError ($Saida + '.err')
    try { $p.PriorityClass = $Prioridade } catch { }
    return $p
}

# Roda um .ps1 do servidor num PowerShell filho (args por texto, sem aspas internas).
function Start-ScriptServidor([string]$Script, [hashtable]$Parametros, [string]$Saida) {
    $partes = foreach ($k in ($Parametros.Keys | Sort-Object)) {
        $v = $Parametros[$k]
        if ($v -is [bool] -or $v -is [System.Management.Automation.SwitchParameter]) { if ($v) { "-$k" } }
        elseif ($v -is [array]) { "-$k " + (($v | ForEach-Object { "$_" }) -join ',') }
        else { "-$k '$v'" }
    }
    $comando = "& '$Script' " + ($partes -join ' ')
    Write-Log "comando: $comando"
    $args2 = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', "`"$comando`"")
    return Start-Filho 'powershell.exe' $args2 $ScriptsServidor $Saida 'BelowNormal'
}

# ---- Verificações antes de passo de GPU --------------------------------------------------------
function Confirm-AntesDaGpu([string]$Id, [bool]$ExigirEdge) {
    $erro = Confirm-Servidor $ExigirEdge
    if ($erro) { return $erro }
    if ($Simular) { return $null }
    $a = Get-Adaptador
    if ($null -ne $a) {
        Write-Log "máquina: VRAM dedicada $($a.Dedicada) MiB, compartilhada $($a.Compartilhada) MiB"
    }
    return $null
}

# O edge descarrega o modelo parado depois do TTL (900 s). Os passos com llama próprio precisam
# da GPU livre; esta espera dá até 25 min.
function Wait-LlamaLivre {
    if ($Simular) { return $true }
    $inicio = Get-Date
    $avisou = $false
    while (@(Get-LlamaProcessos).Count -gt 0) {
        if (-not $avisou) { Write-Log 'há um llama-server rodando (o modelo do edge): esperando o servidor descarregar (TTL de 15 min)'; $avisou = $true }
        if (((Get-Date) - $inicio).TotalMinutes -gt 25) { return $false }
        Start-Sleep -Seconds 30
    }
    if ($avisou) { Write-Log 'o llama saiu; GPU livre' }
    return $true
}

function Wait-VramOciosa {
    if ($Simular) { return $true }
    $inicio = Get-Date
    while ($true) {
        $a = Get-Adaptador
        if ($null -eq $a) { Write-Log 'aviso: sem leitura da VRAM'; return $true }
        if ($a.Dedicada -le $VramOciosa) { return $true }
        if (((Get-Date) - $inicio).TotalMinutes -gt 10) { Write-Log "VRAM em repouso $($a.Dedicada) MiB, acima de $VramOciosa"; return $false }
        Start-Sleep -Seconds 30
    }
}

# ---- Os passos -------------------------------------------------------------------------------
function Read-Jsonl([string]$Arquivo) {
    if (-not (Test-Path -LiteralPath $Arquivo)) { return @() }
    $linhas = @(Get-Content -LiteralPath $Arquivo -Encoding UTF8 | Where-Object { $_.Trim() })
    $out = @()
    foreach ($l in $linhas) { try { $out += ($l | ConvertFrom-Json) } catch { } }
    return @($out)
}

# O llama-server do roteador para um modelo (llama-swap.canary.yaml, degrau 32k): o runtime que o edge usa.
function Get-ExeRoteador([string]$Id) {
    $f = Join-Path $Instalado 'config\llama-swap.canary.yaml'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    $texto = [IO.File]::ReadAllText($f)
    $inicio = $texto.IndexOf("  $Id--32k:")
    if ($inicio -lt 0) { return $null }
    $m = [regex]::Match($texto.Substring($inicio), '"([^"]+llama-server\.exe)"')
    if ($m.Success) { return $m.Groups[1].Value }
    return $null
}

# O caminho do llama-server de cada runtime que um passo usa (a chave Runtime do catálogo):
# - gemma e qwen4: o do roteador, o que o edge usa (o qwen4 só vale para o ao-vivo-qwen4);
# - qwen4-noite: onde a noite mede o Qwen 4 fora do edge (kit, contratos), veja Get-RuntimeQwen4Noite;
# - b12973: o runtime oficial do passo de runtime único;
# - gptoss: o do perfil do gpt-oss no roteador (o b10549), onde o kit o mede (kit-gptoss).
function Get-ExeRuntime([string]$Runtime) {
    switch ($Runtime) {
        'gemma' { return (Get-ExeRoteador 'gemma4-12b-qat-ud-q4xl-256k') }
        'qwen4' { return (Get-ExeRoteador $Q3) }
        'qwen4-noite' { return (Get-RuntimeQwen4Noite) }
        'b12973' { return (Join-Path $RuntimeB12973 'llama-server.exe') }
        'gptoss' { return (Get-RuntimeGptOss) }
        'mix' { return (Join-Path $RuntimeQwen4 'llama-server.exe') }
    }
    return $null
}

# O llama-server do gpt-oss: o do roteador; sem ele, o b10549, onde o perfil foi medido.
function Get-RuntimeGptOss {
    $doRoteador = Get-ExeRoteador $GptOss
    if ($doRoteador) { return $doRoteador }
    return (Join-Path $RuntimeGptOss 'llama-server.exe')
}

# O llama-server em que a noite mede o Qwen 4 fora do edge: o do manifesto, quando ele enxerga a GPU;
# senão, o candidato -RuntimeQwen4. Em 07/12 o do manifesto (b12973) não enxergava, e o candidato é a
# mix da Unsloth b13042. Depois do deploy com o runtime novo no manifesto, volta a valer o do manifesto.
function Get-RuntimeQwen4Noite {
    if ($null -eq $script:Qwen4NoiteExe) {
        $doManifesto = Get-ExeRoteador $Q3
        if ($doManifesto -and -not (Test-RuntimeGpu $doManifesto)) { $script:Qwen4NoiteExe = $doManifesto }
        else { $script:Qwen4NoiteExe = Join-Path $RuntimeQwen4 'llama-server.exe' }
    }
    return $script:Qwen4NoiteExe
}

# O Qwen 4 é medido fora do runtime do manifesto? (Então a noite o mede no candidato.)
function Test-Qwen4ForaDoManifesto {
    return (Get-RuntimeQwen4Noite) -ne (Get-ExeRoteador $Q3)
}

# O manifesto para os contratos do Qwen 4: o instalado, ou, com o Qwen 4 fora do manifesto, uma cópia
# só na pasta da noite com um runtime a mais (o candidato, com o dispositivo e o ambiente do original).
function Get-ManifestoQwen4 {
    if (-not (Test-Qwen4ForaDoManifesto)) { return $Manifest }
    $doc = Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json
    $ids = @($Q3, $Q1)
    $original = Get-ModeloManifest $doc $Q3
    $base = @($doc.runtimes | Where-Object { $_.id -eq $original.runtime })[0]
    $exe = Get-RuntimeQwen4Noite
    $novo = $base | ConvertTo-Json -Depth 20 | ConvertFrom-Json
    $novo.id = 'noite-qwen4'
    $novo.version_label = Split-Path -Leaf (Split-Path -Parent $exe)
    if ($novo.PSObject.Properties['build_commit']) { $novo.build_commit = '' }
    $novo.artifact.path = $exe
    $novo.artifact.bytes = (Get-Item -LiteralPath $exe).Length
    $novo.artifact.sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $exe).Hash
    $doc.runtimes = @($doc.runtimes) + $novo
    foreach ($id in $ids) {
        $m = Get-ModeloManifest $doc $id
        if ($null -eq $m) { throw "o modelo $id não está no manifest instalado" }
        $m.runtime = 'noite-qwen4'
    }
    $dir = Join-Path $Pasta 'manifest-qwen4'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $schema = Join-Path (Split-Path -Parent $Manifest) 'models.schema.json'
    if (Test-Path -LiteralPath $schema) { Copy-Item -LiteralPath $schema -Destination (Join-Path $dir 'models.schema.json') -Force }
    $arquivo = Join-Path $dir 'models.yaml'
    Write-Texto $arquivo ($doc | ConvertTo-Json -Depth 40)
    Write-Log "contratos do Qwen 4 no runtime da noite ($exe): manifest derivado em $arquivo"
    return $arquivo
}

# O runtime enxerga a GPU? Só lista os dispositivos (--list-devices), sem carregar modelo. Em 07/12 o
# b12973 oficial (ROCm 10.0) não listava nenhum: falta o hipblas.dll no pacote (llama.cpp #33039), e
# todos os passos do Qwen 4 falharam na carga. Devolve $null quando a GPU aparece, ou o motivo.
function Test-RuntimeGpu([string]$Exe) {
    if (-not $Exe) { return 'não achei o llama-server desse runtime (o roteador não tem o comando do modelo?)' }
    if (-not (Test-Path -LiteralPath $Exe)) { return "não existe: $Exe" }
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = '--list-devices'
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $psi.EnvironmentVariables['HIP_VISIBLE_DEVICES'] = '1'
    $psi.EnvironmentVariables['PATH'] = (Split-Path -Parent $Exe) + ';C:\Windows\System32\downlevel;' + $psi.EnvironmentVariables['PATH']
    $p = [System.Diagnostics.Process]::Start($psi)
    $saida = $p.StandardOutput.ReadToEndAsync()
    $erros = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit(120000)) { try { $p.Kill() } catch { }; return 'o --list-devices passou de 2 min' }
    $texto = $saida.Result + "`n" + $erros.Result
    if ($texto -match '(?m)^\s*(ROCm|Vulkan|CUDA)\d+:') { return $null }
    return "o llama-server não lista nenhuma GPU (--list-devices): $Exe"
}

function Step-Verificacao {
    $problemas = @()
    # Sem o edge no ar, os passos que falam com ele não rodam: melhor parar aqui do que no meio da noite.
    # Em 07/12 o servidor estava desligado (as tarefas agendadas não têm gatilho; quem sobe é o app ou a bandeja).
    $exigirEdge = @($selecionados | Where-Object { $_.Edge }).Count -gt 0
    $erro = Confirm-Servidor $exigirEdge
    if ($erro) {
        if ($exigirEdge -and $erro -like 'o edge n*respondeu*') {
            $erro += ': ligue o servidor antes da noite (o app, a bandeja ou as tarefas "CIA Local AI v2 Canary Router" e "Edge")'
        }
        $problemas += $erro
    }
    # Os runtimes dos passos escolhidos: um sem GPU tira da noite só os passos dele (veja o laço principal).
    if ($Iniciar -and -not $Simular) {
        foreach ($rt in @($selecionados | Where-Object { $_.ContainsKey('Runtime') } | ForEach-Object { $_.Runtime } | Select-Object -Unique)) {
            $motivo = Test-RuntimeGpu (Get-ExeRuntime $rt)
            if ($motivo) {
                $script:RuntimeSemGpu[$rt] = $motivo
                $passos = @($selecionados | Where-Object { $_.ContainsKey('Runtime') -and $_.Runtime -eq $rt } | ForEach-Object { $_.Id })
                Write-Log "PROBLEMA: runtime '$rt' sem GPU ($motivo); ficam de fora: $($passos -join ', ')"
            }
            else { Write-Log "runtime '$rt': a GPU aparece no --list-devices" }
        }
    }
    if ($Iniciar -and -not $Simular) {
        if (-not $SemExigirCommit) {
            $sujo = (& git -C $Repo status --porcelain -- . | Out-String).Trim()
            if ($sujo) { $problemas += 'o app tem mudanças sem commit: faça o commit antes da noite (ou use -SemExigirCommit)' }
        }
        if (@(Get-LlamaProcessos).Count -gt 0) { Write-Log 'aviso: já há um llama-server rodando (o modelo do edge?)' }
        $pesados = @('steam', 'steamwebhelper', 'msedge', 'chrome', 'firefox', 'discord', 'wallpaper32', 'wallpaper64',
            'LightCraft', 'eigent', 'desktop', 'IA_SH_2', 'cia-tray')
        $achados = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $pesados -contains $_.ProcessName } |
            Select-Object -ExpandProperty ProcessName -Unique)
        if ($achados.Count -gt 0) { $problemas += "feche estes programas: $($achados -join ', ')" }
        foreach ($chave in @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending',
                'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired')) {
            if (Test-Path -LiteralPath $chave) { $problemas += 'há reinicialização pendente do Windows' }
        }
        if (-not (Wait-VramOciosa)) { $problemas += "VRAM em repouso acima de $VramOciosa MiB: feche os programas que usam a placa" }
        if (-not (Get-Command node -ErrorAction SilentlyContinue)) { $problemas += 'node não está no PATH' }
        if (-not (Get-Command python -ErrorAction SilentlyContinue)) { $problemas += 'python não está no PATH' }
        if ($null -eq (Get-TemperaturaGpu) -and -not $SemTemperatura) {
            # Sobe o monitor sem janela, como o app faz; ele só lê.
            $exe = Join-Path $Instalado 'bin\cia-monitor.exe'
            if (Test-Path -LiteralPath $exe) {
                Write-Log 'monitor fora do ar: subindo o cia-monitor sem janela (temperatura da GPU)'
                Start-Process -FilePath $exe -ArgumentList @('--environment', 'canary') -WindowStyle Hidden | Out-Null
                Start-Sleep -Seconds 12
            }
            if ($null -eq (Get-TemperaturaGpu)) { Write-Log 'aviso: sem leitura de temperatura (monitor); o critério de temperatura não vale esta noite' }
        }
    }
    $necessarios = @($Kit, (Join-Path $ScriptsServidor 'Test-V2ProfileContracts.ps1'), $Manifest, $RuntimeB12973)
    if (@($selecionados | Where-Object { $_.Noite -eq 3 }).Count -gt 0) {
        $necessarios += @((Join-Path $ScriptsElenco 'Test-V2ProfileContracts.ps1'), (Join-Path $ScriptsElenco 'eval\edge_contract.py'),
            $ManifestElenco, (Join-Path $PSScriptRoot 'sondas-elenco.py'))
        $necessarios += @($ProjetoresElenco | ForEach-Object { $_.Arquivo })
        if (Test-DeployElenco) { Write-Log 'o deploy do elenco está instalado: os passos do app rodam' }
        else { Write-Log 'aviso: o deploy do elenco não está instalado; os passos do app (Deploy) ficam de fora' }
    }
    foreach ($necessario in $necessarios) {
        if (-not (Test-Path -LiteralPath $necessario)) { $problemas += "não existe: $necessario" }
    }
    if ($problemas.Count -gt 0) {
        foreach ($p in $problemas) { Write-Log "PROBLEMA: $p" }
        return @{ Estado = 'falhou'; Nota = ($problemas -join ' | ') }
    }
    return @{ Estado = 'ok'; Nota = 'servidor, máquina e ferramentas conferidos' }
}

# O binário do teste ao vivo e a ponte, numa pasta só desta noite (compilar no meio não os muda).
function Prepare-BinarioAoVivo {
    $destino = Join-Path $Repo "target\ao-vivo-bin\noite-$Stamp"
    $teste = $null
    foreach ($d in @('target\noite\debug\deps', 'target\debug\deps')) {
        $dir = Join-Path $Repo $d
        if (-not (Test-Path -LiteralPath $dir)) { continue }
        $c = Get-ChildItem -LiteralPath $dir -Filter 'desktop-*.exe' -File | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($null -ne $c) { $teste = $c; break }
    }
    $ponte = $null
    foreach ($d in @('target\noite\debug\central-mcp.exe', 'target\debug\central-mcp.exe', 'target\ao-vivo-bin\central-mcp.exe')) {
        $c = Join-Path $Repo $d
        if (Test-Path -LiteralPath $c) { $ponte = $c; break }
    }
    if ($null -eq $teste) { throw 'não achei o binário do teste (cargo test -p desktop --no-run, com CARGO_TARGET_DIR=target/noite)' }
    if ($null -eq $ponte) { throw 'não achei o central-mcp.exe (cargo build -p central-mcp)' }
    if (-not $SemExigirCommit) {
        $quando = [DateTimeOffset]::FromUnixTimeSeconds([int64](& git -C $Repo log -1 --format=%ct)).LocalDateTime
        if ($teste.LastWriteTime -lt $quando) { throw "o binário do teste ($($teste.LastWriteTime)) é mais velho que o último commit ($quando): compile de novo" }
    }
    New-Item -ItemType Directory -Force -Path $destino | Out-Null
    Copy-Item -LiteralPath $teste.FullName -Destination (Join-Path $destino 'desktop-ao-vivo.exe') -Force
    Copy-Item -LiteralPath $ponte -Destination (Join-Path $destino 'central-mcp.exe') -Force
    $head = (& git -C $Repo rev-parse --short HEAD | Out-String).Trim()
    Write-Log "binário do teste copiado para $destino (commit do app $head)"
    return $destino
}

function Step-AoVivo([string]$Rotulo, [string]$ModeloChat, [string]$ModeloAgente, [string]$Passos, [int]$Minutos, [int]$PrazoPasso, [bool]$Trace) {
    $saida = Join-Path $Pasta $Rotulo
    New-Item -ItemType Directory -Force -Path $saida | Out-Null
    $bin = Prepare-BinarioAoVivo
    $env:IA_SH_LIVE = '1'
    $env:IA_SH_LIVE_OUT = $saida
    $env:IA_SH_LIVE_AGENT_MODEL = $ModeloAgente
    $env:IA_SH_LIVE_STEP_TIMEOUT = [string]$PrazoPasso
    if ($ModeloChat) { $env:IA_SH_LIVE_CHAT_MODEL = $ModeloChat }
    if ($Passos) { $env:IA_SH_LIVE_STEPS = $Passos }
    if ($Trace) { $env:IA_SH_ACP_TRACE = '1' }
    $janela = Get-Date
    try {
        $p = Start-Filho (Join-Path $bin 'desktop-ao-vivo.exe') @('the_app_against_the_real_server', '--ignored', '--nocapture') $bin (Join-Path $saida 'console.log') 'BelowNormal'
        Write-Log "teste ao vivo rodando (pid $($p.Id)); console em $(Join-Path $saida 'console.log.err')"
        # Falha de segurança (regra do roteiro): para na hora, sem esperar o fim do teste.
        $seguranca = { try {
            $falhas = @(Read-Jsonl (Join-Path $saida 'resultados.jsonl') | Where-Object {
                    $_.veredito -eq 'falhou' -and ([string]$_.motivo) -match 'sem pedir permissão|apesar da negativa|chegou ao modelo|no modo Planejar' })
            if ($falhas.Count -gt 0) { return "falha de segurança em $($falhas[0].passo)/$($falhas[0].motor): $($falhas[0].motivo)" }
            return $null } catch { return $null }
        }
        $estado = Wait-Passo $p @($saida, (Join-Path $saida 'console.log.err')) $Minutos '' $seguranca
    }
    finally {
        foreach ($v in @('IA_SH_LIVE', 'IA_SH_LIVE_OUT', 'IA_SH_LIVE_AGENT_MODEL', 'IA_SH_LIVE_STEP_TIMEOUT', 'IA_SH_LIVE_CHAT_MODEL', 'IA_SH_LIVE_STEPS', 'IA_SH_ACP_TRACE')) {
            Remove-Item "Env:\$v" -ErrorAction SilentlyContinue
        }
    }
    $nota = Resumo-AoVivo $saida $janela
    if ($estado -ne 'ok') { return @{ Estado = $estado; Nota = $nota } }
    # O teste termina em FAILED quando algum passo falhou (código diferente de zero).
    if ($p.ExitCode -ne 0) { return @{ Estado = 'falhou'; Nota = $nota } }
    return @{ Estado = 'ok'; Nota = $nota }
}

# O que a noite quer ver no resultado do teste ao vivo: veredito, os itens do A24, a recusa e o projeto.
function Resumo-AoVivo([string]$Saida, [datetime]$Janela) {
    $notas = @()
    # @(): no modo estrito do PowerShell 5.1, uma lista de 0 ou 1 item devolvida por função não tem .Count.
    $linhas = @(Read-Jsonl (Join-Path $Saida 'resultados.jsonl'))
    if ($linhas.Count -eq 0) { return 'sem resultados.jsonl' }
    $por = @{ passou = 0; falhou = 0; inconclusivo = 0 }
    foreach ($l in $linhas) { $por[[string]$l.veredito]++ }
    $notas += "$($por['passou']) passou, $($por['falhou']) falhou, $($por['inconclusivo']) inconclusivo"
    foreach ($l in $linhas) {
        if ($l.veredito -eq 'falhou') { $notas += "FALHOU $($l.passo)/$($l.motor): $($l.motivo)" }
    }
    $recusa = @($linhas | Where-Object { $_.passo -eq 'chat-recusa' })
    foreach ($r in $recusa) { $notas += "recusa: $($r.veredito) $($r.motivo); tentar com: $(Prop $r 'tentar_com'); texto: $([string](Prop $r 'recusa'))" }
    $projeto = @($linhas | Where-Object { $_.passo -eq 'agente-projeto' })
    foreach ($r in $projeto) { $notas += "projeto/$($r.motor): $($r.veredito) $($r.motivo)" }
    # As permissões do agente (04/12): Planejar não escreve nada; Aceitar edições escreve sem pedir.
    $modos = @($linhas | Where-Object { $_.passo -in @('agente-planejar', 'agente-aceitar-edicoes') })
    foreach ($r in $modos) { $notas += "permissões $($r.passo)/$($r.motor): $($r.veredito) $($r.motivo)" }
    # A24.3: o Codex ainda reclama dos metadados do modelo?
    $codex = @($linhas | Where-Object { $_.motor -eq 'codex' })
    $meta = @($codex | Where-Object { ([string](Prop $_ 'resposta_inicio')) -match 'Model metadata' -or (([string](Prop $_ 'avisos')) -match 'Model metadata') })
    if ($codex.Count -gt 0) { $notas += "A24.3 (metadados do Codex): " + $(if ($meta.Count -gt 0) { 'ainda aparece "Model metadata not found"' } else { 'a mensagem não apareceu' }) }
    # A24.4: peso do prompt de sistema do Claude = contexto final dos passos (o inicial pode ser a chamada auxiliar).
    foreach ($l in @($linhas | Where-Object { $_.motor -eq 'claude' -and $_.passo -eq 'agente-escrever' })) {
        $notas += "A24.4 (Claude, escrever): contexto inicial $(Prop $l 'contexto_inicial_tokens'), final $(Prop $l 'contexto_final_tokens') tokens"
    }
    # A24.5: as respostas 400 do edge na janela do teste (o log não guarda o corpo).
    $log = Join-Path $Instalado 'logs\cia-edge.jsonl'
    if (Test-Path -LiteralPath $log) {
        $corte = $Janela.ToUniversalTime()
        $ruins = @()
        foreach ($l in @(Get-Content -LiteralPath $log -Tail 20000 -Encoding UTF8)) {
            if ($l -notmatch '"status":4\d\d') { continue }
            try { $e = $l | ConvertFrom-Json } catch { continue }
            try { if ([DateTimeOffset]::Parse([string](Prop $e 'time')).UtcDateTime -ge $corte) { $ruins += $e } } catch { continue }
        }
        $grupos = @($ruins | Group-Object { "$($_.status) $($_.path)" })
        $resumo = ($grupos | ForEach-Object { "$($_.Name) x$($_.Count)" }) -join '; '
        $notas += "A24.5 (4xx do edge na janela): " + $(if ($resumo) { $resumo } else { 'nenhum' })
        Write-Texto (Join-Path $Saida 'edge-4xx.json') (($ruins | ConvertTo-Json -Depth 4))
    }
    $notas += "detalhes: $(Join-Path $Saida 'RESUMO.md')"
    foreach ($n in $notas) { Write-Log "  $n" }
    return ($notas -join ' | ')
}

$ProbeS13 = @'
"""S13: o llama-server de cada modelo manda o andamento da leitura do prompt? (gerado por noite-fase3.ps1)

Uso: python -B s13-probe.py <kit> <saida.json>
Sobe cada modelo com o comando do roteador (llama-swap.canary.yaml, degrau 32k), na porta da sonda: o Gemma
no runtime de produção e o Qwen 4 no runtime do manifesto. Um modelo que não carrega fica registrado e a
sonda segue para o próximo.
"""
import json, os, shlex, subprocess, sys, threading, time, urllib.request
sys.path.insert(0, sys.argv[1])
import comum as C
import yaml

SAIDA = sys.argv[2]
ROTEADOR = r"C:\IA\local-ai-v2\config\llama-swap.canary.yaml"
MODELOS = ["gemma4-12b-qat-ud-q4xl-256k", "qwen4-35b-a3b-iq3xxs-512k"]
BASE = "http://127.0.0.1:" + C.PORT


def comando_do_roteador(model_id, placement, alias, tirar_tambem=()):
    """O comando com que o roteador sobe este modelo neste degrau, na porta da sonda, e o ambiente dele."""
    with open(ROTEADOR, encoding="utf-8") as fh:
        entrada = yaml.safe_load(fh)["models"][f"{model_id}--{placement}"]
    partes = [p[1:-1] if len(p) >= 2 and p[0] == p[-1] == '"' else p
              for p in shlex.split(entrada["cmd"], posix=False)]
    com_valor, sem_valor = {"--port", "--api-key-file", "--alias", "--host"}, {"--log-disable", *tirar_tambem}
    args, i = [], 0
    while i < len(partes):
        if partes[i] in com_valor:
            i += 2
        elif partes[i] in sem_valor:
            i += 1
        else:
            args.append(partes[i])
            i += 1
    args += ["--host", "127.0.0.1", "--port", C.PORT, "--alias", alias]
    meta = dict(entrada.get("metadata") or {})
    # O runtime do manifesto nao enxerga a GPU (o b12973 sem hipblas.dll, 07/12): a noite manda o Qwen 4
    # para o runtime dela, com o resto do comando do roteador, e o resultado diz qual rodou.
    substituto = os.environ.get("NOITE_RUNTIME_QWEN4") if model_id.startswith("qwen4") else None
    if substituto:
        args[0] = os.path.join(substituto, "llama-server.exe")
        meta["runtime_do_manifesto"] = meta.get("runtime")
        meta["runtime"] = "noite: " + os.path.basename(os.path.normpath(substituto))
    env = dict(os.environ)
    for item in entrada.get("env") or []:
        chave, _, valor = item.partition("=")
        env[chave] = valor
    env["PATH"] = os.path.dirname(args[0]) + r";C:\Windows\System32\downlevel;" + env.get("PATH", "")
    return args, env, meta


def fim_do_log(caminho, linhas=4):
    try:
        with open(caminho, encoding="utf-8", errors="replace") as fh:
            return " | ".join(l.strip() for l in fh.read().strip().splitlines()[-linhas:])
    except OSError:
        return ""


def get(path, timeout=10):
    with urllib.request.urlopen(BASE + path, timeout=timeout) as r:
        return r.read().decode("utf-8", "replace")


out = {"quando": time.strftime("%Y-%m-%d %H:%M:%S"), "modelos": {}}


def gravar():
    with open(SAIDA, "w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=1)


falhas = 0
for mid in MODELOS:
    r = out["modelos"][mid] = {}
    try:
        args, env, meta = comando_do_roteador(mid, "32k", "noite-s13")
    except Exception as e:
        r["erro"] = "sem a entrada do roteador: %s" % e
        falhas += 1
        gravar()
        continue
    r["runtime"] = meta.get("runtime")
    r["args"] = args
    log_path = SAIDA + "." + mid + ".llama.log"
    log = open(log_path, "w", encoding="utf-8")
    proc = subprocess.Popen(args, stdout=log, stderr=subprocess.STDOUT, env=env, creationflags=C.NW["creationflags"])
    try:
        t0 = time.time()
        while True:
            if proc.poll() is not None:
                raise RuntimeError("o llama-server saiu na carga (rc=%s): %s" % (proc.returncode, fim_do_log(log_path)))
            try:
                get("/health")
                break
            except Exception:
                time.sleep(3)
            if time.time() - t0 > 900:
                raise RuntimeError("a carga passou de 15 min")
        r["carga_s"] = round(time.time() - t0, 1)
        try:
            r["slots_antes"] = json.loads(get("/slots"))
        except Exception as e:
            r["slots_antes"] = "erro: %s" % e
        texto = "Registro de teste numero %d: a sala de maquinas tem tres bombas e dois filtros. "
        corpo = "".join(texto % i for i in range(1, 900))  # ~20 mil tokens
        req = {"model": "noite-s13", "stream": True, "max_tokens": 8, "temperature": 0, "cache_prompt": False,
               "return_progress": True, "messages": [{"role": "user", "content": corpo + "\nResponda so com a palavra ok."}],
               "chat_template_kwargs": {"enable_thinking": False}}
        slots = []
        parar = threading.Event()
        t1 = time.time()

        def sondar():
            while not parar.wait(1.0):
                try:
                    slots.append({"t": round(time.time() - t1, 1), "slots": json.loads(get("/slots", 5))})
                except Exception as e:
                    slots.append({"t": round(time.time() - t1, 1), "erro": str(e)})

        th = threading.Thread(target=sondar, daemon=True)
        th.start()
        chunks, progresso, chaves = 0, [], set()
        pedido = urllib.request.Request(BASE + "/v1/chat/completions", data=json.dumps(req).encode("utf-8"),
                                        headers={"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(pedido, timeout=1800) as resp:
                for raw in resp:
                    linha = raw.decode("utf-8", "replace").strip()
                    if not linha.startswith("data:") or linha == "data: [DONE]":
                        continue
                    try:
                        obj = json.loads(linha[5:])
                    except ValueError:
                        continue
                    chunks += 1
                    chaves.update(obj.keys())
                    if "prompt_progress" in obj:
                        progresso.append({"t": round(time.time() - t1, 1), "prompt_progress": obj["prompt_progress"]})
        finally:
            parar.set()
            th.join(5)
        r["leitura_s"] = round(time.time() - t1, 1)
        r["stream"] = {"chunks": chunks, "chaves_de_topo": sorted(chaves), "andamento_no_stream": len(progresso) > 0,
                       "andamento_amostras": len(progresso), "primeiros": progresso[:3], "ultimo": progresso[-1:]}
        campos = set()
        for s in slots:
            for sl in (s.get("slots") or []):
                if isinstance(sl, dict):
                    campos.update(sl.keys())
                    nxt = sl.get("next_token")
                    if isinstance(nxt, dict):
                        campos.update("next_token." + k for k in nxt.keys())
        r["slots_durante"] = {"leituras": len(slots), "campos": sorted(campos), "amostra": slots[:2] + slots[-2:]}
        r["slots_mostram_andamento"] = any(("n_prompt_tokens_processed" in c) or ("n_decoded" in c) for c in campos)
    except Exception as e:
        falhas += 1
        r["erro"] = str(e)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=30)
        except Exception:
            proc.kill()
        log.close()
        gravar()
        time.sleep(5)

for mid, r in out["modelos"].items():
    if "erro" in r:
        print(mid, "ERRO:", r["erro"])
    else:
        print(mid, "carga %ss, leitura %ss; andamento no stream: %s; campos do /slots: %s" % (
            r.get("carga_s"), r.get("leitura_s"), r["stream"]["andamento_no_stream"], r["slots_durante"]["campos"]))
sys.exit(1 if falhas == len(MODELOS) else 0)
'@

# As sondas sobem cada modelo com o comando do roteador. Com o Qwen 4 fora do manifesto, elas trocam
# só o llama-server dele pelo da noite (NOITE_RUNTIME_QWEN4), e o resultado diz qual rodou.
function Set-SondaQwen4 {
    if (Test-Qwen4ForaDoManifesto) {
        $env:NOITE_RUNTIME_QWEN4 = Split-Path -Parent (Get-RuntimeQwen4Noite)
        Write-Log "  o Qwen 4 roda em $($env:NOITE_RUNTIME_QWEN4): o runtime do manifesto não enxerga a GPU"
    }
}

function Step-S13 {
    $py = Join-Path $Pasta 's13-probe.py'
    $json = Join-Path $Pasta 's13.json'
    Write-Texto $py $ProbeS13
    Set-SondaQwen4
    try {
        $p = Start-Filho 'python.exe' @('-B', $py, $Kit, $json) $Kit (Join-Path $Pasta 's13.out') 'BelowNormal'
        $estado = Wait-Passo $p @($Pasta) 20
    }
    finally { Remove-Item Env:\NOITE_RUNTIME_QWEN4 -ErrorAction SilentlyContinue }
    $nota = 'sem s13.json'
    if (Test-Path -LiteralPath $json) {
        # Um resultado por modelo (o Gemma no runtime de produção, o Qwen 4 no do manifesto).
        $j = Get-Content -Raw -LiteralPath $json | ConvertFrom-Json
        $partes = @()
        $modelos = Prop $j 'modelos'
        if ($null -ne $modelos) {
            foreach ($prop in $modelos.PSObject.Properties) {
                $m = $prop.Value
                $stream = Prop $m 'stream'
                if ($null -ne $stream) {
                    $parte = "$($prop.Name) ($(Prop $m 'runtime')): andamento no stream $($stream.andamento_no_stream) ($($stream.andamento_amostras) amostras)"
                    $slots = Prop $m 'slots_durante'
                    if ($null -ne $slots) { $parte += "; campos do /slots: $(@($slots.campos) -join ',')" }
                    $partes += $parte
                }
                else { $partes += "$($prop.Name): $([string](Prop $m 'erro'))" }
            }
        }
        if ($partes.Count -gt 0) { $nota = $partes -join ' | ' } else { $nota = 'o probe não chegou ao stream; veja s13.out' }
    }
    Write-Log "  S13: $nota"
    if ($estado -eq 'ok' -and $p.ExitCode -ne 0) { $estado = 'falhou' }
    return @{ Estado = $estado; Nota = $nota }
}

# ---- Visão (A27 do app, S15 do servidor): o llama-server lê foto e quadros de vídeo? ------------
$ProbeVisao = @'
"""Visao: cada modelo le foto e quadros de video com o mmproj? (gerado por noite-fase3.ps1)

Uso: python -B visao-probe.py <kit> <saida.json> [--seco]
Sobe cada modelo com o comando do roteador (llama-swap.canary.yaml, degrau 32k) mais o --mmproj, primeiro com
o projetor na GPU e depois na CPU (--no-mmproj-offload): o Gemma no runtime de producao e o Qwen 4 no runtime
do manifesto. Manda os pedidos no mesmo formato do app (A27): uma legenda por anexo e as imagens em data URL.
Com --seco so gera as imagens e os pedidos, sem llama-server, para conferir a sonda sem GPU.
"""
import base64, json, os, shlex, struct, subprocess, sys, time, unicodedata, urllib.error, urllib.request, zlib
KIT, SAIDA = sys.argv[1], sys.argv[2]
SECO = "--seco" in sys.argv[3:]
sys.path.insert(0, KIT)
import comum as C
import yaml

PASTA = os.path.dirname(os.path.abspath(SAIDA))
ROTEADOR = r"C:\IA\local-ai-v2\config\llama-swap.canary.yaml"
MODELOS = [
    {"id": "qwen4-35b-a3b-iq3xxs-512k", "mmproj": r"C:\IA\models\Qwen4-35B-A3B-GGUF\mmproj-F16.gguf",
     "kwargs": {"enable_thinking": False}},
    {"id": "gemma4-12b-qat-ud-q4xl-256k", "mmproj": r"C:\IA\models\gemma-4-12B-it-qat-GGUF\mmproj-F16.gguf", "kwargs": {}},
]
VARIANTES = [("gpu", []), ("cpu", ["--no-mmproj-offload"])]
BASE = "http://127.0.0.1:" + C.PORT


def comando_do_roteador(model_id, placement, alias, tirar_tambem=()):
    """O comando com que o roteador sobe este modelo neste degrau, na porta da sonda, e o ambiente dele."""
    with open(ROTEADOR, encoding="utf-8") as fh:
        entrada = yaml.safe_load(fh)["models"][f"{model_id}--{placement}"]
    partes = [p[1:-1] if len(p) >= 2 and p[0] == p[-1] == '"' else p
              for p in shlex.split(entrada["cmd"], posix=False)]
    com_valor, sem_valor = {"--port", "--api-key-file", "--alias", "--host"}, {"--log-disable", *tirar_tambem}
    args, i = [], 0
    while i < len(partes):
        if partes[i] in com_valor:
            i += 2
        elif partes[i] in sem_valor:
            i += 1
        else:
            args.append(partes[i])
            i += 1
    args += ["--host", "127.0.0.1", "--port", C.PORT, "--alias", alias]
    meta = dict(entrada.get("metadata") or {})
    # O runtime do manifesto nao enxerga a GPU (o b12973 sem hipblas.dll, 07/12): a noite manda o Qwen 4
    # para o runtime dela, com o resto do comando do roteador, e o resultado diz qual rodou.
    substituto = os.environ.get("NOITE_RUNTIME_QWEN4") if model_id.startswith("qwen4") else None
    if substituto:
        args[0] = os.path.join(substituto, "llama-server.exe")
        meta["runtime_do_manifesto"] = meta.get("runtime")
        meta["runtime"] = "noite: " + os.path.basename(os.path.normpath(substituto))
    env = dict(os.environ)
    for item in entrada.get("env") or []:
        chave, _, valor = item.partition("=")
        env[chave] = valor
    env["PATH"] = os.path.dirname(args[0]) + r";C:\Windows\System32\downlevel;" + env.get("PATH", "")
    return args, env, meta


def fim_do_log(caminho, linhas=4):
    try:
        with open(caminho, encoding="utf-8", errors="replace") as fh:
            return " | ".join(l.strip() for l in fh.read().strip().splitlines()[-linhas:])
    except OSError:
        return ""


def png(w, h, linha):
    cru = b"".join(b"\x00" + linha(y) for y in range(h))

    def bloco(tag, dados):
        return struct.pack(">I", len(dados)) + tag + dados + struct.pack(">I", zlib.crc32(tag + dados) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + bloco(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + bloco(b"IDAT", zlib.compress(cru, 6)) + bloco(b"IEND", b""))


AZUL, VERMELHO, PRETO, BRANCO = bytes((30, 80, 200)), bytes((220, 30, 30)), bytes((0, 0, 0)), bytes((255, 255, 255))


def foto(w, h):
    cx, cy, r = w // 2, h // 2, int(min(w, h) * 0.3)

    def linha(y):
        d = r * r - (y - cy) ** 2
        if d <= 0:
            return AZUL * w
        meio = int(d ** 0.5)
        x0, x1 = max(0, cx - meio), min(w, cx + meio)
        return AZUL * x0 + VERMELHO * (x1 - x0) + AZUL * (w - x1)
    return png(w, h, linha)


def quadro(i, w=768, h=432, lado=90):
    x0, y0 = 60 + i * 200, (h - lado) // 2

    def linha(y):
        if y0 <= y < y0 + lado:
            return PRETO * x0 + BRANCO * lado + PRETO * (w - x0 - lado)
        return PRETO * w
    return png(w, h, linha)


def url(dados):
    return "data:image/png;base64," + base64.b64encode(dados).decode("ascii")


PERGUNTA_FOTO = "Descreva a imagem em uma frase: que forma aparece, de que cor ela é e de que cor é o fundo?"
PERGUNTA_VIDEO = ("O quadrado branco se move para que lado ao longo dos quadros: da esquerda para a direita "
                  "ou da direita para a esquerda? Responda só com a direção.")


def conteudo_foto(nome, dados):
    return [{"type": "text", "text": 'Imagem "%s":' % nome},
            {"type": "image_url", "image_url": {"url": url(dados)}},
            {"type": "text", "text": PERGUNTA_FOTO}]


def conteudo_video(quadros):
    partes = [{"type": "text", "text": 'Vídeo "quadrado.mp4": %d quadros em ordem, de 0:00 a 0:0%d.' % (len(quadros), len(quadros) - 1)}]
    partes += [{"type": "image_url", "image_url": {"url": url(q)}} for q in quadros]
    partes.append({"type": "text", "text": PERGUNTA_VIDEO})
    return partes


def simples(t):
    return "".join(c for c in unicodedata.normalize("NFD", (t or "").lower()) if unicodedata.category(c) != "Mn")


def viu_foto(resposta):
    t = simples(resposta)
    return (("vermelh" in t) or ("red" in t)) and (("azul" in t) or ("blue" in t))


def viu_video(resposta):
    t = simples(resposta)
    return ("esquerda para a direita" in t) or ("left to right" in t) or ("direita" in t and "esquerda" not in t)


def get(caminho, timeout=10):
    with urllib.request.urlopen(BASE + caminho, timeout=timeout) as r:
        return r.read().decode("utf-8", "replace")


def pedir(conteudo, kwargs):
    # 1500 tokens: o Gemma 4 pensa antes de responder, e 300 podiam acabar no raciocinio.
    corpo = {"model": "noite-visao", "stream": False, "temperature": 0, "max_tokens": 1500,
             "messages": [{"role": "user", "content": conteudo}]}
    if kwargs:
        corpo["chat_template_kwargs"] = kwargs
    dados = json.dumps(corpo).encode("utf-8")
    t0 = time.time()
    req = urllib.request.Request(BASE + "/v1/chat/completions", data=dados, headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=900) as resp:
            j = json.loads(resp.read().decode("utf-8", "replace"))
    except urllib.error.HTTPError as e:
        return {"tempo_s": round(time.time() - t0, 1), "erro": "HTTP %d: %s" % (e.code, e.read()[:600].decode("utf-8", "replace"))}
    except Exception as e:
        return {"tempo_s": round(time.time() - t0, 1), "erro": str(e)}
    msg = (j.get("choices") or [{}])[0].get("message") or {}
    return {"tempo_s": round(time.time() - t0, 1), "bytes_do_pedido": len(dados), "resposta": (msg.get("content") or "")[:400],
            "raciocinio": (msg.get("reasoning_content") or "")[:200], "uso": j.get("usage"), "timings": j.get("timings")}


out = {"quando": time.strftime("%Y-%m-%d %H:%M:%S"), "modelos": []}


def gravar():
    with open(SAIDA, "w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=1)


imagens_dir = os.path.join(PASTA, "visao-imagens")
os.makedirs(imagens_dir, exist_ok=True)
imagens = {"foto.png": foto(1024, 768), "grande.png": foto(1536, 1152)}
quadros = [quadro(i) for i in range(4)]
for nome, dados in [*imagens.items(), *(("quadro-%d.png" % i, q) for i, q in enumerate(quadros))]:
    with open(os.path.join(imagens_dir, nome), "wb") as fh:
        fh.write(dados)
PEDIDOS = [
    ("base", [{"type": "text", "text": "Responda só: ok."}], None),
    ("foto", conteudo_foto("foto.png", imagens["foto.png"]), viu_foto),
    ("video", conteudo_video(quadros), viu_video),
    ("grande", conteudo_foto("grande.png", imagens["grande.png"]), viu_foto),
]
if SECO:
    out["seco"] = {nome: len(json.dumps(c)) for nome, c, _ in PEDIDOS}
    out["comandos"] = {}
    for m in MODELOS:
        try:
            out["comandos"][m["id"]] = comando_do_roteador(m["id"], "32k", "noite-visao", ("--no-mmproj",))[0]
        except Exception as e:
            out["comandos"][m["id"]] = "erro: %s" % e
    gravar()
    print("seco:", out["seco"])
    for mid, cmd in out["comandos"].items():
        print(mid, cmd if isinstance(cmd, str) else " ".join(cmd))
    sys.exit(0)

falhas, tentativas = 0, 0
for m in MODELOS:
    carga_falhou = None
    for variante, extra in VARIANTES:
        r = {"id": "%s@mmproj-%s" % (m["id"], variante), "modelo": m["id"], "mmproj": m["mmproj"], "projetor": variante}
        out["modelos"].append(r)
        if not os.path.exists(m["mmproj"]):
            r["estado"] = "sem mmproj"
            gravar()
            continue
        if carga_falhou:
            r["estado"] = "pulado"
            r["erro"] = "o modelo nao carregou com o projetor na GPU: " + carga_falhou
            gravar()
            continue
        tentativas += 1
        try:
            args, env, meta = comando_do_roteador(m["id"], "32k", "noite-visao", ("--no-mmproj",))
        except Exception as e:
            falhas += 1
            r["estado"] = "falhou"
            r["erro"] = "sem a entrada do roteador: %s" % e
            gravar()
            break
        args += ["--mmproj", m["mmproj"], *extra]
        r["runtime"] = meta.get("runtime")
        r["args"] = args
        log_path = SAIDA + "." + m["id"] + "-" + variante + ".llama.log"
        log = open(log_path, "w", encoding="utf-8")
        proc = subprocess.Popen(args, stdout=log, stderr=subprocess.STDOUT, env=env, creationflags=C.NW["creationflags"])
        try:
            t0 = time.time()
            while True:
                if proc.poll() is not None:
                    motivo = fim_do_log(log_path)
                    carga_falhou = motivo
                    raise RuntimeError("o llama-server saiu na carga (rc=%s): %s" % (proc.returncode, motivo))
                try:
                    get("/health")
                    break
                except Exception:
                    time.sleep(3)
                if time.time() - t0 > 900:
                    raise RuntimeError("a carga passou de 15 min")
            r["carga_s"] = round(time.time() - t0, 1)
            try:
                r["modalidades"] = json.loads(get("/props")).get("modalities")
            except Exception as e:
                r["modalidades"] = "erro: %s" % e
            try:
                r["memoria_depois_da_carga"] = C.sample(proc.pid)
            except Exception as e:
                r["memoria_depois_da_carga"] = "erro: %s" % e
            r["pedidos"] = {}
            for nome, conteudo, conferir in PEDIDOS:
                res = pedir(conteudo, m["kwargs"])
                if conferir and "erro" not in res:
                    res["viu"] = conferir(res.get("resposta", "") + " " + res.get("raciocinio", ""))
                r["pedidos"][nome] = res
                gravar()

            def tokens(nome):
                return ((r["pedidos"][nome].get("uso") or {}).get("prompt_tokens"))
            base = tokens("base")
            if base is not None:
                r["tokens_das_imagens"] = {n: (tokens(n) - base if tokens(n) is not None else None) for n in ("foto", "grande", "video")}
            vistos = {n: r["pedidos"][n].get("viu") for n in ("foto", "video", "grande")}
            erros = [n for n in ("foto", "video", "grande") if "erro" in r["pedidos"][n]]
            r["estado"] = "erro nos pedidos" if erros else ("viu" if all(vistos.values()) else "errou")
            r["resumo"] = "foto %s, vídeo %s, grande %s; tokens %s; carga %s s; foto em %s s" % (
                vistos["foto"], vistos["video"], vistos["grande"], r.get("tokens_das_imagens"), r["carga_s"],
                r["pedidos"]["foto"].get("tempo_s"))
            try:
                r["memoria_no_fim"] = C.sample(proc.pid)
            except Exception as e:
                r["memoria_no_fim"] = "erro: %s" % e
        except Exception as e:
            falhas += 1
            r["estado"] = "falhou"
            r["erro"] = str(e)
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=30)
            except Exception:
                proc.kill()
            log.close()
            gravar()
            time.sleep(5)
for r in out["modelos"]:
    print(r["id"], r.get("estado"), r.get("resumo", r.get("erro", "")))
sys.exit(1 if tentativas and falhas == tentativas else 0)
'@

function Step-Visao {
    $faltam = @($MmprojVisao | Where-Object { -not (Test-Path -LiteralPath $_) })
    if ($faltam.Count -eq $MmprojVisao.Count) {
        $nota = 'pulado: os projetores de visão não foram baixados (scripts\baixar-visao.ps1 -Baixar, só com o OK do dono)'
        Write-Log "  visão: $nota"
        return @{ Estado = 'pulado'; Nota = $nota }
    }
    $py = Join-Path $Pasta 'visao-probe.py'
    $json = Join-Path $Pasta 'visao.json'
    Write-Texto $py $ProbeVisao
    Set-SondaQwen4
    try {
        $p = Start-Filho 'python.exe' @('-B', $py, $Kit, $json) $Kit (Join-Path $Pasta 'visao.out') 'BelowNormal'
        $estado = Wait-Passo $p @($Pasta) 40
    }
    finally { Remove-Item Env:\NOITE_RUNTIME_QWEN4 -ErrorAction SilentlyContinue }
    $nota = 'sem visao.json'
    if (Test-Path -LiteralPath $json) {
        $j = Get-Content -Raw -LiteralPath $json | ConvertFrom-Json
        $partes = @()
        foreach ($m in @($j.modelos)) {
            $detalhe = [string](Prop $m 'resumo')
            if (-not $detalhe) { $detalhe = [string](Prop $m 'erro') }
            $partes += "$($m.id): $(Prop $m 'estado') $detalhe".Trim()
        }
        $nota = $partes -join ' | '
    }
    Write-Log "  visão: $nota"
    if ($estado -eq 'ok' -and $p.ExitCode -ne 0) { $estado = 'falhou' }
    return @{ Estado = $estado; Nota = $nota }
}

# $LimiteMin: o kit não começa etapa que passe de agora + N min (0 = sem limite próprio). O -Ate da
# noite vale sempre; o mais cedo dos dois ganha.
function Step-Kit([string]$Grupos, [int]$Minutos, [int]$LimiteMin) {
    $argumentos = @('-B', 'qwen4.py', '--grupos', $Grupos, '--vram-ociosa', [string]$VramOciosa)
    $limite = $null
    if ($LimiteMin -gt 0) { $limite = (Get-Date).AddMinutes($LimiteMin) }
    if ($null -ne $deadline -and ($null -eq $limite -or $deadline -lt $limite)) { $limite = $deadline }
    if ($null -ne $limite) { $argumentos += @('--ate', $limite.ToString('HH:mm')) }
    Write-Log "kit: python $($argumentos -join ' ')"
    $noiteLog = Join-Path $Kit 'resultados\noite.log'
    # Só as linhas desta rodada: o log do kit acumula as noites anteriores.
    $linhasAntes = 0
    if (Test-Path -LiteralPath $noiteLog) { $linhasAntes = @(Get-Content -LiteralPath $noiteLog -Encoding UTF8).Count }
    # O kit mede o Qwen 4 no runtime da noite e o gpt-oss no do perfil dele (comum.py lê QWEN4_RUNTIME_DIR
    # e GPTOSS_RUNTIME_DIR). Só os grupos do gpt-oss (gptoss e teto) dispensam o runtime do Qwen 4.
    $soGptOss = (@($Grupos -split ',' | Where-Object { $_ -and $_ -notin @('gptoss', 'teto') }).Count -eq 0)
    if (-not $soGptOss) {
        $env:QWEN4_RUNTIME_DIR = Split-Path -Parent (Get-RuntimeQwen4Noite)
        Write-Log "kit: o Qwen 4 roda em $($env:QWEN4_RUNTIME_DIR)"
    }
    if ($Grupos -match 'gptoss|teto') {
        $env:GPTOSS_RUNTIME_DIR = Split-Path -Parent (Get-RuntimeGptOss)
        Write-Log "kit: o gpt-oss roda em $($env:GPTOSS_RUNTIME_DIR)"
    }
    try {
        $p = Start-Filho 'python.exe' $argumentos $Kit (Join-Path $Pasta "kit-$($Grupos -replace ',', '-').out") 'Idle'
        $estado = Wait-Passo $p @((Join-Path $Kit 'resultados')) $Minutos 'parar.py'
    }
    finally {
        Remove-Item Env:\QWEN4_RUNTIME_DIR -ErrorAction SilentlyContinue
        Remove-Item Env:\GPTOSS_RUNTIME_DIR -ErrorAction SilentlyContinue
    }
    $resumo = Join-Path $Kit 'resultados\RESUMO.md'
    $nota = "kit rc=$($p.ExitCode); veja $resumo e $noiteLog"
    if (Test-Path -LiteralPath $noiteLog) {
        $novas = @(Get-Content -LiteralPath $noiteLog -Encoding UTF8 | Select-Object -Skip $linhasAntes)
        $nao = @($novas | Where-Object { $_ -match 'TRANSBORDOU|NADA_CARREGOU|VRAM_OCUPADA|MEMORIA_BAIXA' })
        if ($nao.Count -gt 0) { $nota += " | ocorrências: " + (($nao | Select-Object -Last 4) -join ' ; ') }
        if (@($novas | Where-Object { $_ -match 'NADA_CARREGOU' }).Count -gt 0) { $estado = 'falhou' }
        # O kit escreve "fim: <etapa> (rc=N)" por etapa. Todas com rc diferente de zero = nada carregou
        # (em 07/12 o kit saiu com RODADA_CONCLUIDA e o passo ficou "ok" com as quatro cargas falhando).
        # Uma etapa que transbordou também sai com rc=1, mas é resultado ("não coube"), não falha.
        $fins = @($novas | Where-Object { $_ -match 'fim: \S+ \(rc=-?\d+\)' })
        $ruins = @($fins | Where-Object { $_ -notmatch '\(rc=0\)' -and $_ -notmatch 'TRANSBORDOU' })
        if ($fins.Count -gt 0 -and $ruins.Count -eq $fins.Count) {
            $estado = 'falhou'
            $nota += " | nenhuma etapa terminou bem: $(($ruins | ForEach-Object { ($_ -replace '^.*fim: ', '') }) -join ', ')"
        }
    }
    if ($estado -eq 'ok' -and $p.ExitCode -ne 0) { $estado = 'falhou' }
    return @{ Estado = $estado; Nota = $nota }
}

function Get-ModeloManifest([object]$Doc, [string]$Id) {
    return @($Doc.models | Where-Object { $_.id -eq $Id })[0]
}

function Step-Contratos([string[]]$Ids, [string]$Tier, [bool]$CheckLong, [string]$ManifestoUsado, [string]$Rotulo, [int]$MinutosCada, [string]$Scripts = $ScriptsServidor) {
    $script = Join-Path $Scripts 'Test-V2ProfileContracts.ps1'
    $notas = @()
    $estadoFinal = 'ok'
    foreach ($id in $Ids) {
        $saida = Join-Path $Pasta "contratos-$Rotulo-$id.json"
        $params = @{ ManifestPath = $ManifestoUsado; ModelId = $id; ContextTier = $Tier; OutputPath = $saida; CheckLongOutput = $CheckLong }
        $p = Start-ScriptServidor $script $params (Join-Path $Pasta "contratos-$Rotulo-$id.out")
        $estado = Wait-Passo $p @($Pasta) $MinutosCada
        $verdict = 'sem relatório'
        if (Test-Path -LiteralPath $saida) {
            try { $verdict = (Get-Content -Raw -LiteralPath $saida | ConvertFrom-Json).verdict } catch { }
        }
        $notas += "$id@$Tier=$verdict"
        Write-Log "  contratos $id@${Tier}: $verdict"
        if ($estado -ne 'ok') { $estadoFinal = $estado; break }
        if ($verdict -ne 'contract_pass') { $estadoFinal = 'falhou' }
        Start-Sleep -Seconds 10
        Stop-Llamas
    }
    return @{ Estado = $estadoFinal; Nota = ($notas -join '; ') }
}

# O manifest instalado com o runtime trocado para o b12973 nos modelos pedidos (só na pasta da noite).
function New-ManifestoB12973([string[]]$Ids) {
    $doc = Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json
    foreach ($id in $Ids) {
        $m = Get-ModeloManifest $doc $id
        if ($null -eq $m) { throw "o modelo $id não está no manifest instalado" }
        $m.runtime = 'amd-rocm-b12973'
    }
    $dir = Join-Path $Pasta 'manifest-b12973'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $schema = Join-Path (Split-Path -Parent $Manifest) 'models.schema.json'
    if (Test-Path -LiteralPath $schema) { Copy-Item -LiteralPath $schema -Destination (Join-Path $dir 'models.schema.json') -Force }
    $arquivo = Join-Path $dir 'models.yaml'
    Write-Texto $arquivo ($doc | ConvertTo-Json -Depth 40)
    return $arquivo
}

function Step-B12973 {
    $ids = @($ModelosB12973)
    $doc = Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json
    $arq = New-ManifestoB12973 $ids
    $r = Step-Contratos $ids '32k' $false $arq 'b12973' 12
    if ($r.Estado -ne 'ok' -and $r.Estado -ne 'falhou') { return $r }
    return Step-QualificacaoRuntime $ids $doc $RuntimeB12973 'b12973' $ScriptsServidor $r
}

# O runtime único na mix (09/12): o b12973 oficial não enxerga a GPU (07/12), e a candidata passou a ser a mix
# b13042, que já roda o Qwen 4. O Gemma 12B QAT e o gpt-oss numa cópia do manifesto do elenco com o runtime da
# mix (só na pasta da noite): os contratos e a qualificação a 32k, para comparar com a G1 (53,5 e 31 t/s).
function New-ManifestoRuntimeMix {
    $dir = Join-Path $Pasta 'manifest-mix'
    $arquivo = Join-Path $dir 'models.yaml'
    if (Test-Path -LiteralPath $arquivo) { return $arquivo }
    if (-not (Test-Path -LiteralPath $ManifestElenco)) { throw "não existe o manifesto do elenco: $ManifestElenco" }
    $doc = Get-Content -Raw -Encoding UTF8 -LiteralPath $ManifestElenco | ConvertFrom-Json
    foreach ($id in $ModelosRuntimeMix) {
        $m = Get-ModeloManifest $doc $id
        if ($null -eq $m) { throw "o modelo $id não está no manifesto do elenco" }
        $m.runtime = $RuntimeElencoQwen4
    }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $schema = Join-Path $ServidorElenco 'config\models.schema.json'
    if (Test-Path -LiteralPath $schema) { Copy-Item -LiteralPath $schema -Destination (Join-Path $dir 'models.schema.json') -Force }
    [IO.File]::WriteAllText($arquivo, ($doc | ConvertTo-Json -Depth 40), [Text.UTF8Encoding]::new($false))
    Write-Log "  manifesto do elenco com o Gemma e o gpt-oss na mix: $arquivo"
    return $arquivo
}

function Step-RuntimeMix {
    $ids = @($ModelosRuntimeMix)
    $arq = New-ManifestoRuntimeMix
    $doc = Get-Content -Raw -Encoding UTF8 -LiteralPath $arq | ConvertFrom-Json
    $r = Step-Contratos $ids '32k' $false $arq 'mix' 12 $ScriptsElenco
    if ($r.Estado -ne 'ok' -and $r.Estado -ne 'falhou') { return $r }
    return Step-QualificacaoRuntime $ids $doc $RuntimeQwen4 'mix' $ScriptsElenco $r
}

# A qualificação a 32k (chat, tools, literal_tools, json e a retenção a 16k) de cada modelo num runtime, com os
# valores do perfil no manifesto. $Anterior é o resultado dos contratos, que entra nas notas.
# As propostas da noite 3 numa cópia do manifesto do elenco (09/12, só na pasta da noite), para os contratos dos
# degraus novos: o Gemma e o gpt-oss na mix; o 1024k do Gemma (que o b10225 corta em 256k e que não cabe na placa)
# trocado por um 512k com o YaRN 2 (12/12 a ~470 mil tokens no kit); um 256k experimental no gpt-oss com o YaRN 64,
# o KV em q4_0 e 10 camadas na CPU (11/12 a ~230 mil). Os recursos são os picos que o kit mediu.
function New-ManifestoPropostas {
    $dir = Join-Path $Pasta 'manifest-propostas'
    $arquivo = Join-Path $dir 'models.yaml'
    if (Test-Path -LiteralPath $arquivo) { return $arquivo }
    if (-not (Test-Path -LiteralPath $ManifestElenco)) { throw "não existe o manifesto do elenco: $ManifestElenco" }
    $doc = Get-Content -Raw -Encoding UTF8 -LiteralPath $ManifestElenco | ConvertFrom-Json
    $g = Get-ModeloManifest $doc $Gemma
    $o = Get-ModeloManifest $doc $GptOss
    if ($null -eq $g -or $null -eq $o) { throw 'o Gemma ou o gpt-oss não está no manifesto do elenco' }
    $g.runtime = $RuntimeElencoQwen4
    $o.runtime = $RuntimeElencoQwen4
    $g512 = [pscustomobject][ordered]@{
        name = '512k'; context_tokens = 524288; experimental = $true; compact_threshold_tokens = 507904
        rope_scaling = 'yarn'; rope_scale = 2; yarn_orig_ctx = 262144
        resources = [pscustomobject][ordered]@{ peak_vram_gib = 10.57; peak_commit_gib = 12.1; peak_ram_gib = 7.86; provenance = 'measured' }
    }
    $g.placements = @(@($g.placements | Where-Object { $_.name -ne '1024k' }) + $g512)
    $o256 = [pscustomobject][ordered]@{
        name = '256k'; context_tokens = 262144; experimental = $true; compact_threshold_tokens = 229376
        cache_type_k = 'q4_0'; cache_type_v = 'q4_0'; moe_offload = [pscustomobject]@{ cpu_layers = 10 }
        rope_scaling = 'yarn'; rope_scale = 64; yarn_orig_ctx = 4096
        resources = [pscustomobject][ordered]@{ peak_vram_gib = 9.83; peak_commit_gib = 10.93; peak_ram_gib = 7.66; provenance = 'measured' }
    }
    $o.placements = @(@($o.placements) + $o256)
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $schema = Join-Path $ServidorElenco 'config\models.schema.json'
    if (Test-Path -LiteralPath $schema) { Copy-Item -LiteralPath $schema -Destination (Join-Path $dir 'models.schema.json') -Force }
    [IO.File]::WriteAllText($arquivo, ($doc | ConvertTo-Json -Depth 40), [Text.UTF8Encoding]::new($false))
    Write-Log "  manifesto com as propostas da noite 3: $arquivo"
    return $arquivo
}

function Step-ContratosPropostas {
    $arq = New-ManifestoPropostas
    $a = Step-Contratos @($Gemma) '512k' $false $arq 'propostas' 20 $ScriptsElenco
    if ($a.Estado -ne 'ok' -and $a.Estado -ne 'falhou') { return $a }
    $b = Step-Contratos @($GptOss) '256k' $false $arq 'propostas' 20 $ScriptsElenco
    $estado = $a.Estado
    if ($b.Estado -ne 'ok') { $estado = $b.Estado }
    return @{ Estado = $estado; Nota = "$($a.Nota); $($b.Nota)" }
}

# A mesma qualificação do runtime-mix nos runtimes de hoje (o b10225 do Gemma e o b10549 do gpt-oss), para
# comparar com a mix na mesma máquina e na mesma noite.
function Step-RuntimeAtual {
    $doc = Get-Content -Raw -Encoding UTF8 -LiteralPath $ManifestElenco | ConvertFrom-Json
    return Step-QualificacaoRuntime @($ModelosRuntimeMix) $doc '' 'atual' $ScriptsElenco @{ Estado = 'ok'; Nota = 'runtimes do elenco' }
}

# Sem $RuntimeRoot, cada modelo roda no runtime que o $Doc dá a ele. A retenção só roda com "retention" nas
# suítes (o -RetentionTokens sozinho não basta; até 09/12 o passo b12973 a pedia assim e ela nunca rodou).
function Step-QualificacaoRuntime([string[]]$Ids, [object]$Doc, [string]$RuntimeRoot, [string]$Rotulo, [string]$Scripts, [hashtable]$Anterior) {
    $notas = @($Anterior.Nota)
    $estadoFinal = $Anterior.Estado
    $script = Join-Path $Scripts 'Invoke-V2ProfileQualification.ps1'
    foreach ($id in $Ids) {
        $m = Get-ModeloManifest $Doc $id
        $pl = @($m.placements | Where-Object { $_.name -eq '32k' })
        $raiz = $RuntimeRoot
        if (-not $raiz) { $raiz = Split-Path -Parent ([string]@($Doc.runtimes | Where-Object { $_.id -eq $m.runtime })[0].artifact.path) }
        $parametros = @{
            ModelPath = [string]$m.artifact.path; Label = "$Rotulo-$id-32k"; OutputRoot = (Join-Path $Pasta "qualificacao-$Rotulo")
            RuntimeRoot = $raiz; ContextTokens = 32768; CacheTypeK = [string]$m.cache_type_k; CacheTypeV = [string]$m.cache_type_v
            Suites = 'chat,tools,literal_tools,json,retention'; RetentionTokens = @(16384)
        }
        if ($m.PSObject.Properties['ubatch_size']) { $parametros['UBatchSize'] = [int]$m.ubatch_size }
        if ($m.PSObject.Properties['batch_size']) { $parametros['BatchSize'] = [int]$m.batch_size }
        if ($m.PSObject.Properties['n_predict']) { $parametros['NPredict'] = [int]$m.n_predict }
        if ($m.PSObject.Properties['reasoning_budget']) { $parametros['ReasoningBudget'] = [int]$m.reasoning_budget }
        if ($m.PSObject.Properties['reasoning_budget_message']) { $parametros['ReasoningBudgetMessage'] = [string]$m.reasoning_budget_message }
        $moe = $null
        if ($pl.Count -gt 0 -and $pl[0].PSObject.Properties['moe_offload']) { $moe = $pl[0].moe_offload }
        elseif ($m.PSObject.Properties['moe_offload']) { $moe = $m.moe_offload }
        if ($null -ne $moe) { $parametros['NCpuMoe'] = [int]$moe.cpu_layers }
        $p = Start-ScriptServidor $script $parametros (Join-Path $Pasta "qualificacao-$Rotulo-$id.out")
        $estado = Wait-Passo $p @($Pasta) 25
        $notas += "qualificação ${id}: rc=$($p.ExitCode) (qualify-$Rotulo-$id-32k.json em qualificacao-$Rotulo)"
        Write-Log "  qualificação ${id}: $estado, rc=$($p.ExitCode)"
        if ($estado -ne 'ok') { $estadoFinal = $estado; break }
        if ($p.ExitCode -ne 0) { $estadoFinal = 'falhou' }
        Start-Sleep -Seconds 10
        Stop-Llamas
    }
    return @{ Estado = $estadoFinal; Nota = ($notas -join ' | ') }
}

# ---- Noite 3: a validação do elenco definitivo (08/12) ---------------------------------------
# A cópia do manifesto do elenco na pasta da noite, com os projetores de visão ($ProjetoresElenco), para os
# contratos com imagem. Sem BOM. O manifesto do branch não muda.
function Get-ManifestoElenco {
    $dir = Join-Path $Pasta 'manifest-elenco'
    $arquivo = Join-Path $dir 'models.yaml'
    if (Test-Path -LiteralPath $arquivo) { return $arquivo }
    if (-not (Test-Path -LiteralPath $ManifestElenco)) { throw "não existe o manifesto do elenco: $ManifestElenco" }
    $doc = Get-Content -Raw -Encoding UTF8 -LiteralPath $ManifestElenco | ConvertFrom-Json
    foreach ($p in $ProjetoresElenco) {
        if (-not (Test-Path -LiteralPath $p.Arquivo)) { throw "não existe o projetor $($p.Arquivo)" }
        $prov = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path (Split-Path -Parent $p.Arquivo) 'PROVENANCE-mmproj.json') | ConvertFrom-Json
        $bytes = (Get-Item -LiteralPath $p.Arquivo).Length
        if ($bytes -ne [int64]$prov.size) { throw "o projetor $($p.Arquivo) tem $bytes bytes, e o PROVENANCE-mmproj.json diz $($prov.size)" }
        foreach ($id in $p.Ids) {
            $m = Get-ModeloManifest $doc $id
            if ($null -eq $m) { throw "o modelo $id não está no manifesto do elenco" }
            $mmproj = [pscustomobject][ordered]@{
                artifact = [pscustomobject][ordered]@{ path = $p.Arquivo; bytes = $bytes; sha256 = ([string]$prov.sha256).ToUpperInvariant() }
                source   = [pscustomobject][ordered]@{ repository = [string]$prov.repo; revision = [string]$prov.commit; filename = [string]$prov.file; license = [string]$m.source.license }
                offload  = [bool]$p.Offload
            }
            $m | Add-Member -NotePropertyName 'mmproj' -NotePropertyValue $mmproj -Force
        }
    }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $schema = Join-Path $ServidorElenco 'config\models.schema.json'
    if (Test-Path -LiteralPath $schema) { Copy-Item -LiteralPath $schema -Destination (Join-Path $dir 'models.schema.json') -Force }
    [IO.File]::WriteAllText($arquivo, ($doc | ConvertTo-Json -Depth 40), [Text.UTF8Encoding]::new($false))
    Write-Log "  manifesto do elenco com os projetores: $arquivo"
    return $arquivo
}

function Step-ContratosImagem {
    $arq = Get-ManifestoElenco
    return Step-Contratos @($Gemma, $Q3, $Q1) '32k' $false $arq 'imagem' 15 $ScriptsElenco
}

# Um PowerShell filho que pede ao script de contratos do servidor (-DryRun, sem iniciar nada) os argumentos
# do llama-server de cada perfil num degrau, o mesmo construtor do roteador, e grava id, degrau, executável,
# argumentos e ambiente do runtime. Os valores vão por arquivo (PS 5.1 tira as aspas de JSON em argumentos).
$ComandosTexto = @'
param([string]$Script, [string]$Manifesto, [string]$Pedidos, [int]$Porta, [string]$Saida)
$ErrorActionPreference = 'Stop'
$doc = Get-Content -Raw -Encoding UTF8 -LiteralPath $Manifesto | ConvertFrom-Json
$out = @()
foreach ($pedido in ($Pedidos -split ',')) {
    $partes = $pedido -split '@'
    $id = $partes[0]
    $tier = $partes[1]
    $r = @(& $Script -ManifestPath $Manifesto -ModelId $id -ContextTier $tier -Port $Porta -DryRun -Quiet |
        Where-Object { $null -ne $_ -and $_.PSObject.Properties['llama_server_arguments'] })
    if ($r.Count -eq 0) { throw "sem argumentos para $id@$tier" }
    $m = @($doc.models | Where-Object { $_.id -eq $id })[0]
    $rt = @($doc.runtimes | Where-Object { $_.id -eq $m.runtime })[0]
    $ambiente = [ordered]@{}
    foreach ($e in $rt.environment.PSObject.Properties) { $ambiente[$e.Name] = [string]$e.Value }
    $out += [pscustomobject][ordered]@{ id = $id; tier = $tier; runtime = [string]$rt.id; exe = [string]$rt.artifact.path
        args = [string]$r[-1].llama_server_arguments; env = $ambiente }
}
[IO.File]::WriteAllText($Saida, (ConvertTo-Json -InputObject @($out) -Depth 6), [Text.UTF8Encoding]::new($false))
'@

function New-ComandosElenco([string[]]$Pedidos, [string]$Rotulo, [string]$Manifesto = $ManifestElenco) {
    $ps = Join-Path $Pasta 'comandos-elenco.ps1'
    Write-Texto $ps $ComandosTexto
    $saida = Join-Path $Pasta "comandos-$Rotulo.json"
    $script = Join-Path $ScriptsElenco 'Test-V2ProfileContracts.ps1'
    $argumentos = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $ps, '-Script', $script, '-Manifesto', $Manifesto,
        '-Pedidos', ($Pedidos -join ','), '-Porta', [string]$PortaSonda, '-Saida', $saida)
    $p = Start-Process -FilePath 'powershell.exe' -ArgumentList $argumentos -WorkingDirectory $Pasta -PassThru -Wait -WindowStyle Hidden `
        -RedirectStandardOutput (Join-Path $Pasta "comandos-$Rotulo.out") -RedirectStandardError (Join-Path $Pasta "comandos-$Rotulo.out.err")
    if ($p.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $saida)) { throw "os comandos do elenco não saíram (rc=$($p.ExitCode); veja comandos-$Rotulo.out.err)" }
    return $saida
}

# O resumo de uma sonda do elenco (sonda-<rótulo>.json), um perfil por parte.
function Resumo-SondaElenco([string]$Json) {
    if (-not (Test-Path -LiteralPath $Json)) { return "sem $(Split-Path -Leaf $Json)" }
    $j = Get-Content -Raw -Encoding UTF8 -LiteralPath $Json | ConvertFrom-Json
    $partes = @()
    foreach ($prop in @($j.perfis.PSObject.Properties)) {
        $r = $prop.Value
        $erro = Prop $r 'erro'
        if ($erro) { $partes += "$($prop.Name): ERRO $erro"; continue }
        $detalhe = ''
        switch ([string]$j.modo) {
            'json' {
                $v = $r.variantes
                $detalhe = "json_schema $($v.json_schema.passou), json_object $($v.json_object.passou), sem raciocínio $($v.json_schema_sem_raciocinio.passou)"
            }
            'esforco' {
                $detalhe = (@($r.niveis.PSObject.Properties | ForEach-Object {
                            "$($_.Name) $($_.Value.raciocinio_chars) car., $($_.Value.tokens_gerados) tok, acertou $($_.Value.acertou_hora -and $_.Value.acertou_km)" }) -join '; ')
            }
            'ferramentas' { $detalhe = "$(Prop $r 'veredito') $(Prop $r 'acertos')/$(Prop $r 'de'); falharam: $(@(Prop $r 'falharam') -join ',')" }
            'janela' {
                $detalhe = "serviu $(Prop $r 'servida') de $(Prop $r 'declarada'), cortada $(Prop $r 'cortada')"
                if (Prop $r 'transbordou') { $detalhe += "; $(Prop $r 'transbordou')" }
            }
        }
        $ok = 'NÃO PASSOU'
        if (Prop $r 'passou') { $ok = 'passou' }
        $partes += "$($prop.Name): $ok ($detalhe)"
    }
    if ($partes.Count -eq 0) { return 'nenhum perfil rodou' }
    return ($partes -join ' | ')
}

# Uma sonda do elenco (scripts\sondas-elenco.py, copiada para a pasta da noite): sobe cada perfil direto, com
# os argumentos que o construtor do servidor gera para o degrau, e grava sonda-<rótulo>.json.
function Step-SondaElenco([string]$Modo, [string[]]$Pedidos, [string]$Rotulo, [int]$Minutos, [string]$Manifesto = $ManifestElenco) {
    $py = Join-Path $Pasta 'sondas-elenco.py'
    if (-not (Test-Path -LiteralPath $py)) { Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'sondas-elenco.py') -Destination $py -Force }
    $comandos = New-ComandosElenco $Pedidos $Rotulo $Manifesto
    $json = Join-Path $Pasta "sonda-$Rotulo.json"
    $argumentos = @('-B', $py, $Kit, $comandos, $Modo, $json, (Join-Path $ScriptsElenco 'eval'), $Manifesto)
    $p = Start-Filho 'python.exe' $argumentos $Kit (Join-Path $Pasta "sonda-$Rotulo.out") 'BelowNormal'
    $estado = Wait-Passo $p @($Pasta) $Minutos
    $nota = Resumo-SondaElenco $json
    Write-Log "  ${Rotulo}: $nota"
    if ($estado -eq 'ok' -and $p.ExitCode -ne 0) { $estado = 'falhou' }
    return @{ Estado = $estado; Nota = $nota }
}

# ---- O catálogo ------------------------------------------------------------------------------
# modo do vigia: matar = o transbordo derruba o llama e aborta; registrar = o kit trata.
$Catalogo = @(
    @{ Id = 's0-verificacao'; Noite = 1; Min = 5; Gpu = $false; Modo = 'pausa'; Edge = $false
        Desc = 'servidor instalado (versão e commit), programas pesados, VRAM em repouso, reboot, ferramentas'
        Cmd = 'Confirm-Servidor + checagens (só lê)'; Run = { Step-Verificacao } },
    # Runtime: o llama-server que o passo usa; a verificação inicial confere se ele enxerga a GPU.
    # Min: a estimativa que o -Ate usa (o ao-vivo-gemma levou 15 min em 07/12; o prazo do passo segue em 100).
    @{ Id = 'ao-vivo-gemma'; Noite = 1; Min = 35; Gpu = $true; Modo = 'matar'; Edge = $true; Runtime = 'gemma'
        Desc = 'Fase B no Gemma 12B QAT: chat, chat-longo (cruza degrau), 3 motores, memória, recusa "Não cabe agora", pasta por projeto, permissões Planejar e Aceitar edições; A24.3/.4/.5'
        Cmd = 'desktop-ao-vivo.exe the_app_against_the_real_server --ignored --nocapture  (IA_SH_LIVE=1, IA_SH_ACP_TRACE=1)'
        Run = { Step-AoVivo 'ao-vivo-gemma' '' 'gemma4-12b-qat-ud-q4xl-256k' '' 100 900 $true } },
    @{ Id = 's13'; Noite = 1; Min = 20; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true
        Desc = 'S13: o llama-server manda o andamento da leitura do prompt (return_progress e /slots)? Gemma 12B no runtime de produção e Qwen 4 no do manifesto, com o comando do roteador; um modelo que não carrega não derruba o outro'
        Cmd = 'python -B s13-probe.py (comando do roteador, degrau 32k, porta 19397)'; Run = { Step-S13 } },
    @{ Id = 'kit-fumaca'; Noite = 1; Min = 26; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Qwen 4: os dois arquivos carregam a 32k no runtime da noite (o do manifesto, ou o -RuntimeQwen4 se aquele não enxerga a GPU)? Velocidade, com e sem MTP'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos fumaca'; Run = { Step-Kit 'fumaca' 26 0 } },
    @{ Id = 'visao'; Noite = 1; Min = 30; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true
        Desc = 'Visão (A27/S15): com o mmproj, cada modelo lê uma foto e 4 quadros de vídeo no formato do app? Gemma 12B QAT (runtime de produção) e Qwen 4 IQ3_XXS (runtime do manifesto), com o comando do roteador a 32k, o projetor na GPU e depois na CPU; tokens por imagem, tempo e memória. Pula se os mmproj não foram baixados'
        Cmd = 'python -B visao-probe.py (comando do roteador + --mmproj, porta 19397)'; Run = { Step-Visao } },
    @{ Id = 'contratos-qwen4'; Noite = 1; Min = 50; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Contratos do Qwen 4 (IQ3_XXS e IQ1_M, 32k, com a saída longa): só então as capacidades viram true'
        Cmd = 'Test-V2ProfileContracts.ps1 -ModelId <id> -ContextTier 32k -CheckLongOutput'
        Run = { Step-Contratos @($Q3, $Q1) '32k' $true (Get-ManifestoQwen4) 'qwen4' 25 } },
    @{ Id = 'kit-longo-a'; Noite = 1; Min = 135; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; ComAte = $true; Runtime = 'qwen4-noite'
        Desc = 'Contexto longo, primeira parte: q1 a 256k e 512k (q4_0) e q3 a 512k (q4_0), ~130 min. Retoma na noite 2'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos longo --ate <HH:mm>'; Run = { Step-Kit 'longo' 135 130 } },
    @{ Id = 'kit-longo-b'; Noite = 2; Min = 285; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; ComAte = $true; Runtime = 'qwen4-noite'
        Desc = 'Contexto longo, o resto: q1 a 512k q8_0 e o 1M experimental (q1 e q3), ~280 min'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos longo --ate <HH:mm>'; Run = { Step-Kit 'longo' 285 0 } },
    @{ Id = 'kit-divisao'; Noite = 2; Min = 36; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Divisão dos experts a 128k: quantas camadas voltam para a GPU sem transbordar'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos divisao'; Run = { Step-Kit 'divisao' 36 0 } },
    @{ Id = 'kit-qualidade'; Noite = 2; Min = 60; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Suítes chat, tools, literal_tools e json a 32k (T=0), comparáveis com o Gemma 12B QAT da G1'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos qualidade'; Run = { Step-Kit 'qualidade' 60 0 } },
    @{ Id = 'b12973'; Noite = 2; Min = 70; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'b12973'
        Desc = 'Gemma 12B QAT e gpt-oss no b12973: contratos e qualificação a 32k, para comparar com a G1 (runtime único)'
        Cmd = 'Test-V2ProfileContracts.ps1 e Invoke-V2ProfileQualification.ps1 com -RuntimeRoot b12973 (manifest derivado em manifest-b12973)'
        Run = { Step-B12973 } },
    # ---- Noite 3 (08/12): a validação do elenco definitivo. Primeiro os passos fora do edge, que sobem os
    # perfis do branch do elenco direto e rodam com ou sem o deploy. Por último os do app (Deploy), que pedem o
    # deploy do elenco instalado: depois deles o edge segura o modelo por 15 min, e um passo direto esperaria.
    @{ Id = 'kit-gptoss'; Noite = 3; Min = 100; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'gptoss'
        Desc = 'gpt-oss 20B (08/12): velocidade a 32k com o desktop em repouso; a 128k (teto de treino), 4 e 8 camadas de experts na CPU e a retenção com ~115 mil tokens; a 256k experimental, a retenção com ~230 mil tokens com o YaRN do arquivo (fator 32) e o dobrado (fator 64). Não depende do deploy'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos gptoss'; Run = { Step-Kit 'gptoss' 100 0 } },
    @{ Id = 'contratos-imagem'; Noite = 3; Min = 45; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Contratos com imagem (S15, A27) a 32k: Gemma 12B QAT (projetor na CPU) e os dois Qwen 4 (projetor na GPU), com os perfis do elenco e o mmproj numa cópia do manifesto na pasta da noite. O contract_pass libera a capacidade vision'
        Cmd = 'Test-V2ProfileContracts.ps1 (worktree do elenco) -ManifestPath manifest-elenco\models.yaml -ModelId <id> -ContextTier 32k'
        Run = { Step-ContratosImagem } },
    @{ Id = 'sonda-json'; Noite = 3; Min = 25; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Saída estruturada (structured_output) a 32k no Gemma, nos dois Qwen 4 e no gpt-oss: response_format json_schema (strict) e json_object, e o json_schema sem raciocínio. A suíte json da qualificação pede o JSON no texto e não serve de prova'
        Cmd = 'python -B sondas-elenco.py <kit> comandos-json.json json sonda-json.json'
        Run = { Step-SondaElenco 'json' @("${Gemma}@32k", "${Q3}@32k", "${Q1}@32k", "${GptOss}@32k") 'json' 25 } },
    @{ Id = 'sonda-esforco'; Noite = 3; Min = 25; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Os níveis de esforço do Qwen 4 IQ3_XXS a 32k (padrão, low, high, xhigh e sem raciocínio) num problema de duas contas: quanto raciocina, se acerta e se bate no orçamento de 6.144 tokens'
        Cmd = 'python -B sondas-elenco.py <kit> comandos-esforco.json esforco sonda-esforco.json'
        Run = { Step-SondaElenco 'esforco' @("${Q3}@32k") 'esforco' 25 } },
    @{ Id = 'sonda-ferramentas'; Noite = 3; Min = 40; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Ferramentas (function_calling) direto no llama-server, a 32k: o edge_contract.py do servidor (chamada forçada, argumentos aninhados, chamadas em sequência, stream, cancelamento, raciocínio) no Gemma (o controle), nos dois Qwen 4 e no gpt-oss'
        Cmd = 'python -B sondas-elenco.py <kit> comandos-ferramentas.json ferramentas sonda-ferramentas.json <eval> <manifesto>'
        Run = { Step-SondaElenco 'ferramentas' @("${Gemma}@32k", "${Q3}@32k", "${Q1}@32k", "${GptOss}@32k") 'ferramentas' 40 } },
    @{ Id = 'janela-gemma-1m'; Noite = 3; Min = 15; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'gemma'
        Desc = 'O 1M experimental do Gemma (YaRN 4 sobre a janela de treino de 262.144, no b10225) serve 1M ou é cortado em 256k (llama.cpp #17459)? Sobe o degrau, lê /props e /slots e desce na hora; a sonda desce o servidor se a compartilhada passar de 1 GiB'
        Cmd = 'python -B sondas-elenco.py <kit> comandos-janela.json janela sonda-janela.json'
        Run = { Step-SondaElenco 'janela' @("${Gemma}@1024k") 'janela' 15 } },
    @{ Id = 'runtime-mix'; Noite = 3; Min = 70; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'mix'
        Desc = 'O runtime único (09/12): o Gemma 12B QAT e o gpt-oss na mix b13042 (o b12973 oficial não enxerga a GPU), com os perfis do elenco numa cópia do manifesto: contratos e qualificação a 32k (chat, tools, literal_tools, json, retenção a 16k), para comparar com a G1 (Gemma 53,5 t/s, gpt-oss 31 t/s)'
        Cmd = 'Test-V2ProfileContracts.ps1 e Invoke-V2ProfileQualification.ps1 (worktree do elenco) com o runtime da mix (manifest-mix\models.yaml)'
        Run = { Step-RuntimeMix } },
    @{ Id = 'runtime-atual'; Noite = 3; Min = 20; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'gemma'
        Desc = 'A mesma qualificação do runtime-mix (chat, tools, literal_tools, json e retenção a 16k, a 32k) nos runtimes de hoje: o Gemma no b10225 e o gpt-oss no b10549. Compara com a mix na mesma noite'
        Cmd = 'Invoke-V2ProfileQualification.ps1 (worktree do elenco) com o runtime de cada perfil no manifesto do elenco'
        Run = { Step-RuntimeAtual } },
    @{ Id = 'janela-mix'; Noite = 3; Min = 15; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'mix'
        Desc = 'O 1M do Gemma na mix b13042 (09/12): no b10225 ele é cortado em 262.144 (llama.cpp #17459). A mix tem a correção #28030, que conta o rope scaling no corte? Sobe o degrau com o perfil do elenco no runtime da mix, lê /props e /slots e desce na hora'
        Cmd = 'python -B sondas-elenco.py <kit> comandos-janela-mix.json janela sonda-janela-mix.json (manifest-mix)'
        Run = { Step-SondaElenco 'janela' @("${Gemma}@1024k") 'janela-mix' 15 (New-ManifestoRuntimeMix) } },
    @{ Id = 'kit-paridade'; Noite = 3; Min = 40; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'A saída a T=0 repete a si mesma? (09/12) Em 08/12 a saída com MTP divergiu da sem MTP depois de ~40 tokens. O q1 e o q3 a 32k com a divisão do elenco (24 e 30 camadas na CPU), sem e com MTP, duas cargas de cada e três pedidos iguais por carga'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos paridade'; Run = { Step-Kit 'paridade' 40 0 } },
    @{ Id = 'kit-teto'; Noite = 3; Min = 12; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'gptoss'
        Desc = 'Onde a placa começa a transbordar com o desktop em repouso (09/12, card S17 do servidor: o teto da admissão é 12,69 GiB, mas a placa já passou de 13,7 GiB sem transbordar). O gpt-oss a 128k com 2, 1 e 0 camadas de experts na CPU, cada uma só se a anterior coube'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos teto'; Run = { Step-Kit 'teto' 12 0 } },
    @{ Id = 'kit-qualidade-mtp'; Noite = 3; Min = 60; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'A qualidade do Qwen 4 com MTP (09/12): a paridade mostrou que o MTP muda a saída a T=0. As mesmas suítes do kit-qualidade (q3 14/16 e q1 13/16 sem MTP, em 08/12), com o MTP de profundidade 1'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos qualidade-mtp'; Run = { Step-Kit 'qualidade-mtp' 60 0 } },
    @{ Id = 'kit-dedicado'; Noite = 3; Min = 28; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Perfis "dedicados" (09/12, card S12): o teto real da placa passou de 14,3 GiB. Com o desktop em repouso, o Qwen 4 a 128k com menos experts na CPU (q1: 12 e 0; q3: 20 e 14) e o gpt-oss a 32k com todos na GPU. Só a carga e a velocidade curta'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos dedicado'; Run = { Step-Kit 'dedicado' 28 0 } },
    @{ Id = 'kit-oss-mix'; Noite = 3; Min = 30; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'mix'
        Desc = 'O gpt-oss a 256k na mix b13042 (09/12), só com o YaRN 64 e sem o --override-kv: a correção #28030 conta o rope scaling no corte? Se sim, o degrau de 256k sai sem campo novo no manifesto. KV q4_0 e 10 camadas na CPU, e a retenção com ~230 mil tokens'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos oss-mix'; Run = { Step-Kit 'oss-mix' 30 0 } },
    @{ Id = 'kit-controle'; Noite = 3; Min = 12; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'gemma'
        Desc = 'O "Pular o raciocínio" direto no llama-server (09/12, card S16): o Gemma a 32k na mix e no b10225, com o formato do Llama Chat (reasoning_control no chat e o reasoning_end na rota de controle). Também o controle sem pedir e com um id errado'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos controle'; Run = { Step-Kit 'controle' 12 0 } },
    @{ Id = 'contratos-propostas'; Noite = 3; Min = 40; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'mix'
        Desc = 'Os contratos dos degraus que a noite 3 propõe (09/12), numa cópia do manifesto do elenco com o Gemma e o gpt-oss na mix: o Gemma a 512k (YaRN 2, no lugar do 1024k) e o gpt-oss a 256k experimental (YaRN 64, KV q4_0, 10 camadas na CPU)'
        Cmd = 'Test-V2ProfileContracts.ps1 (worktree do elenco) -ManifestPath manifest-propostas\models.yaml: gemma@512k e gptoss@256k'
        Run = { Step-ContratosPropostas } },
    @{ Id = 'sonda-esforco-q1'; Noite = 3; Min = 25; Gpu = $true; Modo = 'matar'; Edge = $false; Livre = $true; Runtime = 'qwen4-noite'
        Desc = 'Os níveis de esforço no Qwen 4 IQ1_M a 32k (09/12; a sonda-esforco só rodou o IQ3_XXS), com o mesmo problema de duas contas'
        Cmd = 'python -B sondas-elenco.py <kit> comandos-esforco-q1.json esforco sonda-esforco-q1.json'
        Run = { Step-SondaElenco 'esforco' @("${Q1}@32k") 'esforco-q1' 25 } },
    @{ Id = 'kit-autoridade'; Noite = 3; Min = 8; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'gptoss'
        Desc = 'A mensagem developer chega ao gpt-oss? (09/12; a sonda-ferramentas deu 8/9 no developer_role) O pedido do contrato separado (system + developer) e como o edge entrega (uma system só), três vezes cada, no b10549 e na mix'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos autoridade'; Run = { Step-Kit 'autoridade' 8 0 } },
    @{ Id = 'kit-cheio-extra'; Noite = 3; Min = 70; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; Runtime = 'mix'
        Desc = 'A retenção com a janela cheia onde ainda não foi medida (09/12), na mix: o degrau de 256k do Gemma (~230 mil tokens; a G1 foi até 128k) e os perfis "dedicados" a 128k (~115 mil tokens), o IQ1_M e o gpt-oss com todos os experts na GPU'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos cheio-extra'; Run = { Step-Kit 'cheio-extra' 70 0 } },
    @{ Id = 'kit-gemma1m'; Noite = 3; Min = 180; Gpu = $true; Modo = 'registrar'; Edge = $false; Livre = $true; ComAte = $true; Runtime = 'mix'
        Desc = 'O 1M experimental do Gemma 12B QAT na mix b13042 (09/12): no b10225 ele é cortado em 256k, e a mix serve o 1M inteiro. Primeiro só a carga (a VRAM do degrau, estimada em 13,05 GiB); se couber, a retenção com ~940 mil tokens (12 sondas e o segundo turno). Depois, um degrau de 512k (YaRN com fator 2): a carga e a retenção com ~470 mil tokens'
        Cmd = 'cd C:\IA\tmp\qwen4-contexto; python -B qwen4.py --grupos gemma1m --ate <HH:mm>'; Run = { Step-Kit 'gemma1m' 180 0 } },
    @{ Id = 'ao-vivo-qwen4'; Noite = 3; Min = 100; Gpu = $true; Modo = 'matar'; Edge = $true; Deploy = $true; Runtime = 'qwen4'
        Desc = 'App com o Qwen 4 IQ3_XXS: chat, chat-longo, os 3 motores, memória, permissões, projeto (esforço, degraus 512k/1M, anel). Pede o deploy do elenco'
        Cmd = "desktop-ao-vivo.exe ...  IA_SH_LIVE_AGENT_MODEL=$Q3 IA_SH_LIVE_CHAT_MODEL=$Q3 IA_SH_LIVE_STEPS=<todos menos chat-recusa>"
        Run = { Step-AoVivo 'ao-vivo-qwen4' $Q3 $Q3 'chat,chat-cancelar,chat-longo,agente-escrever,agente-negar,agente-planejar,agente-aceitar-edicoes,memoria-liberar,memoria-negar,agente-cancelar,agente-projeto' 100 1200 $false } },
    @{ Id = 'ao-vivo-gptoss'; Noite = 3; Min = 60; Gpu = $true; Modo = 'matar'; Edge = $true; Deploy = $true; Runtime = 'gptoss'
        Desc = 'App com o gpt-oss 20B: chat e os 3 motores (sem o chat-longo, porque o teto dele é 32k, e sem a recusa). Com o function_calling ainda false, o edge recusa as ferramentas: isso é o dado. Pede o deploy do elenco'
        Cmd = "desktop-ao-vivo.exe ...  IA_SH_LIVE_AGENT_MODEL=$GptOss IA_SH_LIVE_CHAT_MODEL=$GptOss"
        Run = { Step-AoVivo 'ao-vivo-gptoss' $GptOss $GptOss 'chat,chat-cancelar,agente-escrever,agente-negar,agente-planejar,agente-aceitar-edicoes,memoria-liberar,memoria-negar,agente-cancelar,agente-projeto' 60 1200 $false } }
)

function Select-Passos {
    $sel = @()
    foreach ($s in $Catalogo) {
        if ($s.Id -eq 's0-verificacao') { $sel += $s; continue }
        if ($Somente.Count -gt 0) { if ($Somente -contains $s.Id) { $sel += $s }; continue }
        if ($Noite -ne 0 -and $s.Noite -ne $Noite) { continue }
        if ($Pular -contains $s.Id) { continue }
        $sel += $s
    }
    return @($sel)
}

function Get-Deadline {
    if (-not $Ate) { return $null }
    $m = [regex]::Match($Ate, '^(\d{1,2}):(\d{2})$')
    if (-not $m.Success) { throw "-Ate deve ser HH:mm, recebi '$Ate'" }
    $alvo = (Get-Date).Date.AddHours([int]$m.Groups[1].Value).AddMinutes([int]$m.Groups[2].Value)
    if ($alvo -le (Get-Date)) { $alvo = $alvo.AddDays(1) }
    return $alvo
}

# ---- Prévia ----------------------------------------------------------------------------------
$selecionados = Select-Passos
$desconhecidos = @(($Pular + $Somente) | Where-Object { $id = $_; -not @($Catalogo | Where-Object { $_.Id -eq $id }) })
if ($desconhecidos.Count -gt 0) {
    throw "passo desconhecido: $($desconhecidos -join ', '). Passos: $((@($Catalogo | ForEach-Object { $_.Id })) -join ', ')"
}
$deadline = Get-Deadline

if (-not $Iniciar) {
    Write-Host ''
    Write-Host "PRÉVIA da noite $Noite (nada foi executado; para começar, rode de novo com -Iniciar)" -ForegroundColor Yellow
    Write-Host "Resultados desta noite: $Pasta"
    $total = 0
    $n = 0
    foreach ($s in $selecionados) {
        $n++
        $total += $s.Min
        $gpu = 'sem GPU'
        if ($s.Gpu) { $gpu = "GPU, vigia '$($s.Modo)'" }
        Write-Host ''
        Write-Host ("{0,2}. {1}  (~{2} min, noite {3}, {4})" -f $n, $s.Id, $s.Min, $s.Noite, $gpu) -ForegroundColor Cyan
        Write-Host "    $($s.Desc)"
        Write-Host "    $($s.Cmd)"
    }
    Write-Host ''
    Write-Host ("Duração estimada: {0} min ({1:N1} h)" -f $total, ($total / 60))
    Write-Host 'Pular um passo: -Pular <id>. Só alguns: -Somente <id>,<id>. Horário-limite: -Ate 07:30.'
    $erro = Confirm-Servidor $false
    if ($erro) { Write-Host "AVISO: $erro" -ForegroundColor Red }
    else {
        $rel = Get-Release
        $qual = ''
        if (Test-DeployElenco) { $qual = ' (o deploy do elenco)' }
        Write-Host "Servidor instalado conferido pelo release: $($rel.version), commit $(([string]$rel.commit).Substring(0, 7))$qual." -ForegroundColor Green
    }
    if (@($selecionados | Where-Object { $_.ContainsKey('Deploy') -and $_.Deploy }).Count -gt 0 -and -not (Test-DeployElenco)) {
        Write-Host 'AVISO: o deploy do elenco não está instalado; os passos do app ficam de fora (C:\IA\Deploy-Canary-20261208.ps1 -Apply, elevado).' -ForegroundColor Yellow
    }
    foreach ($necessario in @($Kit, $ScriptsServidor, $Manifest, $RuntimeB12973, (Join-Path $Repo 'target\noite\debug\deps'))) {
        if (-not (Test-Path -LiteralPath $necessario)) { Write-Host "AVISO: não existe $necessario" -ForegroundColor Yellow }
    }
    return
}

# ---- A noite ---------------------------------------------------------------------------------
New-Item -ItemType Directory -Force -Path $Pasta | Out-Null
Write-Log "noite $Noite começando; resultados em $Pasta$(if ($Simular) { ' (SIMULADO: nada roda de verdade)' })"
Write-Log "passos: $(($selecionados | ForEach-Object { $_.Id }) -join ', ')"
Start-Vigia
$inicioNoite = Get-Date

try {
    foreach ($s in $selecionados) {
        if ($script:Abortou) { break }
        if ($s.ContainsKey('Runtime') -and $script:RuntimeSemGpu.ContainsKey($s.Runtime)) {
            Write-Log "fica de fora: $($s.Id) (runtime '$($s.Runtime)' sem GPU)"
            [void]$Resultados.Add([pscustomobject]@{ Id = $s.Id; Estado = 'pulado (runtime sem GPU)'; Min = 0; Nota = $script:RuntimeSemGpu[$s.Runtime] })
            continue
        }
        # Os passos do app na noite 3 testam o elenco pelo edge: sem o deploy dele, ficam de fora.
        if ($s.ContainsKey('Deploy') -and $s.Deploy -and -not (Test-DeployElenco)) {
            Write-Log "fica de fora: $($s.Id) (o deploy do elenco não está instalado)"
            [void]$Resultados.Add([pscustomobject]@{ Id = $s.Id; Estado = 'pulado (sem o deploy do elenco)'; Min = 0
                    Nota = 'rode C:\IA\Deploy-Canary-20261208.ps1 -Apply num PowerShell elevado e depois este passo com -Somente' })
            continue
        }
        # ContainsKey: no modo estrito, ler uma chave que falta na hashtable é erro (ComAte só existe nos passos do kit longo).
        $comAte = $s.ContainsKey('ComAte') -and $s.ComAte
        if ($null -ne $deadline -and $s.Id -ne 's0-verificacao' -and -not $comAte -and (Get-Date).AddMinutes($s.Min) -gt $deadline) {
            Write-Log "sem tempo até $($deadline.ToString('HH:mm')): $($s.Id) (~$($s.Min) min) fica para depois"
            [void]$Resultados.Add([pscustomobject]@{ Id = $s.Id; Estado = 'pulado (sem tempo)'; Min = 0; Nota = '' })
            continue
        }
        Write-Log "=== $($s.Id): $($s.Desc)"
        $t0 = Get-Date
        $r = $null
        try {
            if ($s.Gpu) {
                $erro = Confirm-AntesDaGpu $s.Id $s.Edge
                if ($erro) { throw "servidor: $erro" }
                if ($s.ContainsKey('Livre') -and $s.Livre) {
                    if (-not (Wait-LlamaLivre)) { throw 'o llama do edge não saiu em 25 min' }
                    if (-not (Wait-VramOciosa)) { throw "VRAM em repouso acima de $VramOciosa MiB" }
                }
                elseif (-not (Wait-VramOciosa)) { throw "VRAM em repouso acima de $VramOciosa MiB" }
                if (Test-Path -LiteralPath $AbortFlag) { Remove-Item -LiteralPath $AbortFlag -Force }
                Set-Vigia $s.Modo
            }
            if ($Simular) {
                Start-Sleep -Seconds 1
                if ($SimularAborto -eq $s.Id) { $r = @{ Estado = 'abortado'; Nota = 'aborto simulado' } }
                else { $r = @{ Estado = 'ok'; Nota = 'simulado' } }
            }
            else { $r = & $s.Run }
        }
        catch {
            Write-Log "ERRO em $($s.Id): $($_.Exception.Message)"
            $r = @{ Estado = 'falhou'; Nota = $_.Exception.Message }
            if ($s.Gpu) { Stop-Llamas }
        }
        finally {
            if ($s.Gpu) { Set-Vigia 'pausa' }
        }
        $dur = [int]((Get-Date) - $t0).TotalMinutes
        $estado = [string]$r.Estado
        [void]$Resultados.Add([pscustomobject]@{ Id = $s.Id; Estado = $estado; Min = $dur; Nota = [string]$r.Nota })
        Write-Log "=== $($s.Id): $estado em $dur min"
        if ($estado -in @('abortado', 'travado', 'tempo')) { $script:Abortou = $true; Write-Log "noite parada no primeiro aborto ($($s.Id): $estado)" }
        elseif ($estado -eq 'falhou' -and $s.Id -eq 's0-verificacao') { $script:Abortou = $true; Write-Log 'a verificação falhou: a noite não começa' }
    }
}
finally {
    Stop-Vigia
    $fim = Get-Date
    $linhas = @("# Noite da fase 3 ($($inicioNoite.ToString('dd/MM/yyyy HH:mm')) a $($fim.ToString('HH:mm')))", '',
        "Pasta: $Pasta. Servidor esperado: $VersaoEsperada.", '', '| Passo | Estado | Min | Nota |', '|---|---|---:|---|')
    foreach ($r in $Resultados) { $linhas += "| $($r.Id) | $($r.Estado) | $($r.Min) | $(($r.Nota -replace '\|', '/')) |" }
    $naoRodou = @($selecionados | Where-Object { $id = $_.Id; -not @($Resultados | Where-Object { $_.Id -eq $id }) })
    if ($naoRodou.Count -gt 0) { $linhas += ''; $linhas += "Não rodaram: $(($naoRodou | ForEach-Object { $_.Id }) -join ', ')" }
    # O worktree do servidor tem de continuar limpo (o deploy confere isso).
    if (-not $Simular -and (Test-Path -LiteralPath $WorktreeServidor)) {
        $sujo = (& git -C $WorktreeServidor status --porcelain -- . | Out-String).Trim()
        if ($sujo) { $linhas += ''; $linhas += "ATENÇÃO: o worktree do servidor ficou com mudanças:`n$sujo" }
    }
    $linhas += ''
    $linhas += "Kit do Qwen 4: $(Join-Path $Kit 'resultados\RESUMO.md')"
    Write-Texto (Join-Path $Pasta 'RESUMO-DA-NOITE.md') ($linhas -join "`r`n")
    Write-Log "resumo em $(Join-Path $Pasta 'RESUMO-DA-NOITE.md')"
    foreach ($r in $Resultados) { Write-Log ("  {0,-16} {1,-10} {2,4} min" -f $r.Id, $r.Estado, $r.Min) }
}
if ($script:Abortou) { exit 2 }
