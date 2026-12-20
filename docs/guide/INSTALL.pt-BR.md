# Instalar o Local AI

*[English](INSTALL.md)*

O Local AI tem duas partes, instaladas em separado: o **servidor** (um plano de controle em Go na frente do `llama.cpp`, com os modelos) e o **app** (chat, agentes e memória). O app precisa do servidor; o servidor funciona sem o app.

Este guia reproduz a configuração de referência. Os scripts do servidor foram escritos para ela, e o manifesto prende cada arquivo pelo caminho, pelo tamanho e pelo SHA-256: a máquina ou é igual, ou é ajustada de propósito (passo 3).

## O que é preciso

| | Máquina de referência | Por quê |
|---|---|---|
| Windows | 11, 64 bits | Pipes nomeados, Job Objects, Gerenciador de Credenciais, tarefas agendadas |
| GPU | AMD Radeon RX 9070 XT, 16 GB (RDNA4, gfx1201), driver Adrenalin atual | O runtime é um build ROCm para gfx120X; os envelopes de memória foram medidos nesta placa |
| RAM | 32 GB | Os degraus grandes deixam camadas de especialistas e o cache do prompt na memória do sistema |
| Disco | cerca de 80 GB livres no `C:` | Todos os arquivos dos modelos do elenco; uns 8 GB só para o modelo padrão |
| Go | 1.26.12 no `PATH` | Compila os binários do servidor (`server/go.mod`) |
| Node.js | 22 ou mais novo no `PATH` | Só para o modo agente do app (OpenCode, Claude, Codex) |
| PowerShell | Windows PowerShell 5.1 (vem com o Windows) | Todos os scripts rodam nele; alguns passos pedem uma janela elevada |

Outras GPUs não têm suporte: outra placa pede outro build do runtime e as próprias medidas.

O servidor usa pastas fixas: os modelos em `C:\IA\models`, os runtimes em `C:\IA\runtimes` e a instalação em `C:\IA\local-ai-v2`. O repositório pode ficar em qualquer lugar.

## O servidor

Todo script começa em prévia e não muda nada até rodar de novo com `-Apply`. Rode a partir da pasta `server/` do repositório.

### 1. Baixar o código

```powershell
git clone https://github.com/Sitr3n01/Local_AI.git
cd Local_AI\server
```

### 2. Baixar o que o manifesto prende

O [`Get-V2Prerequisites.ps1`](../../server/scripts/v2/Get-V2Prerequisites.ps1) identifica o llama-swap, os motores necessários e os arquivos dos modelos. Ao aplicar, ele confere os tamanhos e os hashes SHA-256 e aproveita os arquivos que já correspondem ao manifesto.

```powershell
.\scripts\v2\Get-V2Prerequisites.ps1          # o que falta, as URLs e o espaço em disco
.\scripts\v2\Get-V2Prerequisites.ps1 -Apply   # baixa e confere (cerca de 80 GB)
```

O deploy serve todos os modelos do elenco canary, então todos precisam estar lá. Para instalar menos, tire o modelo de `deployments` no manifesto antes: ele deixa de ser baixado e servido.

O canary do Qwen 4 usa o b13042 e o b13171 em pastas separadas. O segundo ZIP ocupa cerca de 507 MiB. Para aproveitar os pacotes já baixados com a rede desativada no script, siga as [instruções do modo offline](../../server/docs/RUNBOOK.md#2-install-pinned-artifacts).

### 3. Apontar os dois motores para a sua GPU

O manifesto (`config/models.yaml`) define `HIP_VISIBLE_DEVICES=1` para as duas versões porque a máquina de referência tem uma GPU integrada no índice 0. Confira se as duas listam a mesma placa.

```powershell
& 'C:\IA\runtimes\llama.cpp\b13042-mix-4eb7550-rocm-gfx120X\llama-server.exe' --list-devices
& 'C:\IA\runtimes\llama.cpp\b13171-mix-b01aa90-rocm-gfx120X\llama-server.exe' --list-devices
```

Se a sua RX 9070 usar outro índice, defina `runtimes[].environment.HIP_VISIBLE_DEVICES` com o mesmo valor nas duas versões.

### 4. Compilar os binários

```powershell
$version = 'v2-local-1'
.\scripts\v2\Build-V2Binaries.ps1 -Version $version
.\scripts\v2\Build-V2Binaries.ps1 -Version $version -Apply
```

O apply roda a suíte de testes do Go e deixa oito binários em `C:\IA\local-ai-v2\state\staging`. Guarde os oito SHA-256 que ele mostra: o passo 7 pede cada um.

### 5. Criar as chaves

```powershell
.\scripts\v2\Initialize-V2Secrets.ps1
.\scripts\v2\Initialize-V2Secrets.ps1 -Apply
```

As chaves vão para o Gerenciador de Credenciais do Windows (alvos `CIA Local AI/...`) e nunca aparecem na tela.

### 6. Gerar a configuração e as tarefas (elevado)

Num PowerShell aberto como administrador, na mesma pasta:

```powershell
.\scripts\v2\New-V2Config.ps1 -Environment Canary -Apply
.\scripts\v2\Install-V2ScheduledTasks.ps1 -Environment Canary -Apply
```

### 7. Instalar

Veja a prévia do plano do harness com o seu usuário normal e guarde o `plan_sha256`:

```powershell
.\scripts\v2\Install-V2Harness.ps1 -Environment Canary -TargetCodexHome "$env:USERPROFILE\.codex" -Replace
```

Depois, elevado, preencha o mapa de aprovação com os valores dos passos 4 e 7 e rode a transação: primeiro em prévia, depois de verdade. Uma primeira instalação não tem edge rodando para drenar, e o `-AllowUndrainableProvider` reconhece isso uma vez:

```powershell
$approval = @{
    TargetCodexHome            = "$env:USERPROFILE\.codex"
    Version                    = 'v2-local-1'
    ExpectedHarnessPlanSha256  = '<plan_sha256>'
    ExpectedEdgeSha256         = '<cia-edge.exe>'
    ExpectedCredentialSha256   = '<cia-credential.exe>'
    ExpectedSupervisorSha256   = '<cia-supervisor.exe>'
    ExpectedMcpSha256          = '<cia-mcp.exe>'
    ExpectedMcpAdminSha256     = '<cia-mcp-admin.exe>'
    ExpectedMcpInferenceSha256 = '<cia-mcp-inference.exe>'
    ExpectedMonitorSha256      = '<cia-monitor.exe>'
    ExpectedTraySha256         = '<cia-tray.exe>'
    Replace                    = $true
}
.\scripts\v2\Complete-V2Canary.ps1 @approval
.\scripts\v2\Complete-V2Canary.ps1 @approval -Apply -AllowUndrainableProvider
```

A transação instala os binários, as tarefas, as ACLs e a política de firewall de saída, sobe o roteador e o edge e confere a instalação. Ela não carrega modelo: o primeiro pedido carrega.

### 8. Conferir

```powershell
(Invoke-RestMethod http://127.0.0.1:18091/api/v1/status).deployment
.\scripts\v2\Test-V2Installation.ps1 -Environment Canary -Online
```

O [runbook](../../server/docs/RUNBOOK.md) (em inglês) explica cada passo a fundo, as atualizações e a volta à versão anterior.

## O app

1. Baixe o `Local.AI_<versão>_x64-setup.exe` e o `SHA256SUMS` nos [releases](https://github.com/Sitr3n01/Local_AI/releases) e confira o hash:

   ```powershell
   Get-FileHash '.\Local.AI_*_x64-setup.exe' -Algorithm SHA256
   ```

   O instalador não tem assinatura de código, então o SmartScreen do Windows pode avisar na primeira vez ("Mais informações" → "Executar assim mesmo"). A proveniência do build fica atestada no GitHub.
2. Instale. É por usuário (sem administrador) e vai para `%LOCALAPPDATA%\Local AI`.
3. Abra o **Local AI**. Com **Iniciar o servidor junto** ligado (o padrão), ele sobe as tarefas do servidor; o chat funciona assim que o servidor responde.
4. Para o modo agente, abra **Configurações → Modelos e agentes** e toque em **Instalar** em **Motores do agente**. O app instala o OpenCode e os adaptadores do Claude e do Codex nas versões presas (cerca de 1,3 GB do npm; o Node.js 22 precisa estar no `PATH`).
5. Opcional: **Configurações → Geral → Abrir o Local AI com o Windows** põe o app na bandeja no logon, no lugar da entrada de inicialização do próprio servidor.

As conversas, a memória e as configurações ficam em `%APPDATA%\app.local-ai.desktop`; desinstalar o app não as apaga.

Próximo: [Usar o Local AI](USE.pt-BR.md) · [Problemas comuns](TROUBLESHOOTING.pt-BR.md)
