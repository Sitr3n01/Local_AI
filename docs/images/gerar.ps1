# Gera social-preview.png (1280x640) a partir de social-preview.html, com o Edge sem janela.
# Usa um perfil temporário, então não mexe no perfil do Edge do dono.
$ErrorActionPreference = 'Stop'
$aqui = Split-Path -Parent $MyInvocation.MyCommand.Path
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$perfil = Join-Path $env:TEMP ("edge-previa-" + [guid]::NewGuid())
$html = (New-Object System.Uri (Join-Path $aqui 'social-preview.html')).AbsoluteUri
$png = Join-Path $aqui 'social-preview.png'

& $edge --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 `
    --window-size=1280,640 --user-data-dir="$perfil" --screenshot="$png" $html | Out-Null
Start-Sleep -Milliseconds 500
Remove-Item -Recurse -Force $perfil -ErrorAction SilentlyContinue
Get-Item $png | Select-Object Name, Length
