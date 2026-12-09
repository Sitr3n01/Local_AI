# Mede a RAM do local-ai.exe e dos processos filhos (WebView2) ao longo do tempo.
# Uso: medir-ram.ps1 -Exe <caminho> -Out <csv> -Minutos 10
param(
    [Parameter(Mandatory)] [string]$Exe,
    [Parameter(Mandatory)] [string]$Out,
    [int]$Minutos = 10
)
$ErrorActionPreference = 'Stop'
$base = Join-Path $env:TEMP ("local-ai-ram-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path (Join-Path $base 'roaming'), (Join-Path $base 'local') | Out-Null

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $Exe
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['APPDATA'] = (Join-Path $base 'roaming')
$psi.EnvironmentVariables['LOCALAPPDATA'] = (Join-Path $base 'local')
$psi.EnvironmentVariables['IA_SH_DEMO'] = '1'
$app = [System.Diagnostics.Process]::Start($psi)

function Get-Tree([int]$RootId) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
    $ids = New-Object System.Collections.Generic.HashSet[int]
    [void]$ids.Add($RootId)
    $changed = $true
    while ($changed) {
        $changed = $false
        foreach ($p in $all) {
            if ($ids.Contains([int]$p.ParentProcessId) -and -not $ids.Contains([int]$p.ProcessId)) {
                [void]$ids.Add([int]$p.ProcessId); $changed = $true
            }
        }
    }
    $ids
}

$marks = @(0.5, 1, 2, 5, $Minutos) | Where-Object { $_ -le $Minutos } | Sort-Object -Unique
$start = Get-Date
"minuto,processos,ws_total_mb,privado_total_mb,ws_app_mb,privado_app_mb" | Set-Content -Encoding utf8 $Out
foreach ($m in $marks) {
    $wait = $start.AddMinutes($m) - (Get-Date)
    if ($wait.TotalSeconds -gt 0) { Start-Sleep -Seconds ([int][math]::Ceiling($wait.TotalSeconds)) }
    if ($app.HasExited) { "o app saiu antes do minuto $m" | Add-Content $Out; break }
    $ids = Get-Tree $app.Id
    $procs = foreach ($id in $ids) { Get-Process -Id $id -ErrorAction SilentlyContinue }
    $ws = ($procs | Measure-Object WorkingSet64 -Sum).Sum / 1MB
    $priv = ($procs | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB
    $self = Get-Process -Id $app.Id
    "{0},{1},{2:N0},{3:N0},{4:N0},{5:N0}" -f $m, @($procs).Count, $ws, $priv, ($self.WorkingSet64 / 1MB), ($self.PrivateMemorySize64 / 1MB) | Add-Content -Encoding utf8 $Out
}
$ids = Get-Tree $app.Id
foreach ($id in $ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
Remove-Item -Recurse -Force $base -ErrorAction SilentlyContinue
