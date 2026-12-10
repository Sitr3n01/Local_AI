# Problemas comuns

*[English](TROUBLESHOOTING.md)*

Comece por **Configurações → Modelos e agentes** no app: o diagnóstico no topo lista o servidor, as tarefas e as chaves dele, o Node.js, os motores do agente, a ponte de memória e a pasta padrão, cada um com o que está errado e, quando há, o conserto.

| O que aparece | Por quê | O que fazer |
|---|---|---|
| **Servidor de IA: Não encontrado em C:\IA\local-ai-v2** | O servidor não está instalado lá | Instale ([Instalar](INSTALL.pt-BR.md#o-servidor)). Para outra pasta, defina `IA_SH_SERVER_ROOT` antes de abrir o app |
| **Servidor desligado** no painel | As tarefas do roteador e do edge não estão rodando | Ícone da bandeja → **Iniciar o servidor**, ou ligue **Iniciar o servidor junto** em **Configurações → Preferências** |
| **Não cabe agora** numa resposta | O degrau pede mais VRAM, RAM ou commit do que há livre agora; o servidor recusa em vez de transbordar para a memória compartilhada e deixar o PC todo lento | Feche o que ocupa a memória da GPU (navegador com aceleração de hardware, jogos, editores de vídeo) e tente de novo, ou use **Tentar com** um degrau menor |
| **Na fila** por muito tempo | Outro cliente (Claude Desktop, Codex, outro chat) está com a única vaga de inferência | Espere, ou pare a outra rodada; a fila atende por ordem de chegada |
| **Lendo o contexto** por minutos | Uma conversa ou um arquivo muito longo está sendo lido; centenas de milhares de tokens levam muitos minutos | Espere, ou aperte Esc e comece uma conversa mais curta |
| **Motores do agente: Faltam…** | O OpenCode ou os adaptadores do Claude e do Codex não estão instalados nas versões presas | **Instalar** no diagnóstico; precisa do Node.js 22 no `PATH` e de acesso ao registro do npm |
| Uma rodada de agente falha na hora citando um modo de permissão | O motor não oferece o modo escolhido, e o app nunca cai para um modo mais livre | Escolha outro modo para esse motor |
| O SmartScreen do Windows bloqueia o instalador | Ele não tem assinatura de código | Confira o arquivo contra o `SHA256SUMS` do release, depois "Mais informações" → "Executar assim mesmo" |
| O servidor sobe, mas nenhum modelo carrega na GPU | O runtime não enxerga a placa | Confira o driver da AMD; rode o `--list-devices` do runtime e acerte o `HIP_VISIBLE_DEVICES` no manifesto ([Instalar, passo 3](INSTALL.pt-BR.md#3-apontar-o-runtime-para-a-sua-gpu)) |

## Onde olhar

- **O estado do servidor:** o painel do servidor no app, ou `http://127.0.0.1:18091/api/v1/status` (só leitura, sem chave).
- **O monitor no navegador** (`http://127.0.0.1:18095`): o que o servidor faz a cada segundo, qual processo ocupa a GPU, os pedidos recentes ([Monitor](../../server/docs/MONITOR.md), em inglês).
- **Os logs do servidor:** `C:\IA\local-ai-v2\logs` (só metadados: nenhum prompt nem resposta vai para o log).
- **A conferência da instalação:** `.\scripts\v2\Test-V2Installation.ps1 -Environment Canary -Online`, na pasta `server/` do repositório.

## Voltar atrás

- **O servidor:** o `scripts\v2\Rollback-V2Deployment.ps1` volta ao release anterior ([runbook](../../server/docs/RUNBOOK.md)).
- **O app:** desinstale em Configurações do Windows → Aplicativos e instale a versão anterior pelos releases. O desinstalador desliga a abertura com o Windows e mantém os seus dados.

Achou um defeito? Abra uma issue; para um problema de segurança, siga o [SECURITY.md](../../SECURITY.md).
