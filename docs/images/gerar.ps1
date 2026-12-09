# Gera um PNG a partir de um HTML desta pasta, com o Edge sem janela.
# Sem parâmetros, gera a prévia social (1280x640); a capa do README: -Pagina hero -Largura 1760 -Altura 1080.
# Usa um perfil temporário, então não mexe no perfil do Edge do dono.
param(
    [string] $Pagina = 'social-preview',
    [int] $Largura = 1280,
    [int] $Altura = 640
)
$ErrorActionPreference = 'Stop'
$aqui = Split-Path -Parent $MyInvocation.MyCommand.Path
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$perfil = Join-Path $env:TEMP ("edge-previa-" + [guid]::NewGuid())
$html = (New-Object System.Uri (Join-Path $aqui "$Pagina.html")).AbsoluteUri
$png = Join-Path $aqui "$Pagina.png"

& $edge --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 `
    --window-size="$Largura,$Altura" --user-data-dir="$perfil" --screenshot="$png" $html | Out-Null
Start-Sleep -Milliseconds 500
Remove-Item -Recurse -Force $perfil -ErrorAction SilentlyContinue
Get-Item $png | Select-Object Name, Length
