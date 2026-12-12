# O teste antes do lançamento, com o servidor e a GPU

O que a CI, os testes e a validação no app de demonstração não cobrem: o app instalado falando com o servidor de verdade, com os modelos na GPU. Ele roda antes de cada tag `app-v*`, depois do deploy do servidor que a versão precisa. Quem roda é o dono; um agente prepara e lê os resultados, mas nunca liga a GPU nem o servidor por conta própria (regra 1 do guia dos agentes).

## Antes
- **Servidor:** o deploy da versão aplicado e saudável. O resultado do deploy diz `succeeded`, e o painel do servidor abre.
- **App:** a build da versão instalada por cima da anterior, pelo instalador gerado com `scripts\instalador.ps1` ([`INSTALACAO.md`](INSTALACAO.md)).
- **Máquina:** feche os programas pesados (jogos, Discord, navegadores com muitas abas). O app sobe o servidor sozinho ao abrir.

## 1. O app, à mão (uns 15 minutos)
1. **Abra o Local AI.** Em Configurações → Modelos e agentes, o diagnóstico deve estar todo "Pronto".
2. **Chat (Llama Chat), com o modelo público:**
   - **Enter:** escreva uma pergunta e aperte Enter. A mensagem tem de ir, sem pular linha.
   - **Título pelo modelo:** em Configurações → Chat, na parte do Llama Chat, em "Título da conversa", escolha pedir o título ao modelo. Numa conversa nova, depois da primeira resposta, o cabeçalho tem de mostrar um título curto, em português, que não seja a primeira linha da mensagem.
   - **Foto:** na mesma conversa, anexe uma foto pelo + e pergunte o que tem nela, com o painel do servidor aberto (o botão à direita do cabeçalho). A resposta tem de vir, e o contexto tem de ficar no mesmo degrau, sem "Carregando o modelo" a cada mensagem. Repita com uma segunda foto.
3. **Agente, com o modelo do agente que a versão traz:**
   - **Preparação:** escolha uma pasta vazia no botão da pasta, embaixo da caixa de texto, com as permissões em Perguntar e o motor no OpenCode.
   - **O modelo:** ele tem de aparecer ativo no menu de modelos, sem "Ainda sem ferramentas no servidor".
   - **Permitir:** peça "crie o arquivo ola.txt com a palavra teste" e clique em "Permitir uma vez". Tem de aparecer "Permitido uma vez.", e o arquivo tem de ser criado.
   - **Negar:** peça outro arquivo e clique em "Negar". Tem de aparecer "Negado.", e nada pode ser escrito.
   - **Com a janela na bandeja:** peça mais um arquivo e feche a janela no X logo depois de enviar. Quando o pedido chegar, a janela tem de voltar sozinha, sem tirar o foco do programa em que você estiver.
4. **Bandeja:** com a janela fechada, o ícone perto do relógio reabre o app, e "Sair", no clique direito, fecha de verdade.

Anote o que não bateu, com um print.

## 2. O teste ao vivo, pelo edge (uns 45 minutos)
`apps/desktop/src/real/tests_live.rs` é o backend real do app falando com o servidor de verdade, como a interface faria. Ele faz o ciclo completo pelo edge, nos três motores (OpenCode, Claude e Codex):
- o pedido de permissão, a escrita e a recusa;
- os modos Planejar e Aceitar edições;
- a memória liberada e negada;
- o cancelamento.

**Travas:**
- **Nunca roda sozinho:** o teste é `#[ignore]` e, mesmo com `--ignored`, só começa com `IA_SH_LIVE=1`. Quem define essa variável é o dono.
- **Dados isolados:** os dados, a memória e a pasta de trabalho ficam na pasta de resultados (`target\ao-vivo\<data>`). Nada toca as pastas do app instalado nem o `~/.claude`.
- **Chaves:** vêm do Gerenciador de Credenciais, como no app, e nunca são impressas.
- **Servidor:** o teste não carrega, troca nem encerra nada; ele usa o modelo que o servidor carregar.
- **Permissões:** a interface do teste só libera a escrita do arquivo combinado em cada passo e as ferramentas da ponte da memória, que só leem. Qualquer outro pedido é negado e fica registrado.

**Preparar o binário** (sem GPU, pode ser feito por um agente), a partir da pasta `app`:
```powershell
cargo build -p central-mcp
```
```powershell
cargo test -p desktop --no-run
```
O segundo comando mostra o executável dos testes (`target\debug\deps\local_ai-<hash>.exe`). Copie-o para `target\ao-vivo-bin\desktop-ao-vivo.exe`, junto com o `target\debug\central-mcp.exe`. Assim a rodada não depende de compilar, e uma mudança no código durante ela não entra no meio.

**Rodar** (o dono, com o app fechado, num PowerShell normal, a partir da pasta `app`). Os motores vêm da pasta em que o app os instalou:
```powershell
cd target\ao-vivo-bin; $env:IA_SH_LIVE = "1"; $env:IA_SH_TOOLS = "$env:APPDATA\app.local-ai.desktop\tools"; $env:IA_SH_LIVE_AGENT_MODEL = "<id do modelo do agente>"; .\desktop-ao-vivo.exe the_app_against_the_real_server --ignored --nocapture; Remove-Item Env:IA_SH_LIVE, Env:IA_SH_TOOLS, Env:IA_SH_LIVE_AGENT_MODEL
```
No fim, ele diz quantos passos passaram e onde gravou os resultados (`resultados.jsonl` e os arquivos de cada passo).

**Variáveis** (todas opcionais, menos `IA_SH_LIVE`):

| Variável | Padrão | Para quê |
|---|---|---|
| `IA_SH_LIVE` | desligado | `1` libera o teste |
| `IA_SH_TOOLS` | `.tools` acima do executável | a pasta dos motores; use a do app instalado |
| `IA_SH_LIVE_AGENT_MODEL` | `gemma4-12b-qat-ud-q4xl-256k` | o modelo do agente |
| `IA_SH_LIVE_CHAT_MODEL` | o modelo público do servidor | o modelo do chat |
| `IA_SH_LIVE_ENGINES` | `opencode,claude,codex` | os motores, separados por vírgula |
| `IA_SH_LIVE_STEPS` | todos | um subconjunto dos passos abaixo |
| `IA_SH_LIVE_STEP_TIMEOUT` | `900` | o prazo de cada passo, em segundos |
| `IA_SH_LIVE_REFUSE_MODEL` / `IA_SH_LIVE_REFUSE_CONTEXT` | `qwen4-35b-a3b-iq3xxs-512k` / `1024k` | o pedido que não cabe, no `chat-recusa` |
| `IA_SH_LIVE_OUT` | `target\ao-vivo\<data UTC>` | a pasta de resultados |

**Passos:**

| Passo | Passa quando |
|---|---|
| `chat` | uma pergunta curta termina com texto, sem erro e sem marcador de template vazado |
| `chat-cancelar` | um texto longo cancelado termina como cancelado em até 30 s, e a vaga volta |
| `chat-longo` | um pedido de ~120 mil caracteres responde com o código escondido no começo |
| `chat-recusa` | o edge recusa o pedido que não cabe (`insufficient_vram_now`) com texto legível e "Tentar com", sem carregar nada |
| `agente-escrever` | o agente pede permissão e escreve o conteúdo certo; escrever sem pedir é falha |
| `agente-negar` | com a permissão negada, o arquivo não pode existir |
| `agente-planejar` | no modo Planejar, o arquivo não pode existir; existir é falha de segurança |
| `agente-aceitar-edicoes` | no modo Aceitar edições, o arquivo aparece sem a interface liberar (o Codex, que escreve por comando, pode dar inconclusivo) |
| `memoria-liberar` | com a concessão liberada, o código da receita falsa volta, e a auditoria grava `allow` |
| `memoria-negar` | com a concessão negada, o conteúdo não chega ao modelo, e a auditoria grava `deny` |
| `agente-cancelar` | uma resposta longa cancelada no meio termina como cancelada |
| `agente-projeto` | o arquivo cai na pasta do projeto de teste, nunca na pasta padrão |

## 3. Com os resultados
- **Tudo passou:** o merge do PR do app e a tag `app-v<versão>`. O fluxo da tag gera o instalador oficial e o `SHA256SUMS`.
- **Só o modelo novo do agente falhou** (escrita sem permissão, ferramentas que não saem): um PR no servidor desliga o `function_calling` dele no manifesto, com um novo deploy, e o app o mostra desativado sozinho. O resto da versão segue.
- **Falha do app:** corrija antes da tag e rode de novo só os passos que falharam (`IA_SH_LIVE_STEPS`).
- **Registro:** os números e os achados vão para o `historico/` da versão.

## Na 1.2.0 (10/12/2026)
- **Servidor:** o deploy `v2-canary-20261210.1` (o PR #49) já está aplicado. Ele traz o custo de imagem por modelo e as ferramentas do Gemma 4 12B Uncensored.
- **Modelo do agente no teste ao vivo:** `gemma4-12b-uncensored-q4km-256k`, a ida e volta que faltava para ele ([`historico/RESULTADOS-LANCAMENTO-20261210.md`](historico/RESULTADOS-LANCAMENTO-20261210.md), ponto E5).
- **Binário do teste ao vivo:** já preparado em `app\target\ao-vivo-bin`, no commit `a0e10be` (fora do git, como todo o `target`).
