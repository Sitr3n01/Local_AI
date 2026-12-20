# Resultados da Fase 3: a primeira rodada com modelos reais (03/12/2026)

Fase A do roteiro de testes com modelos reais: o teste ao vivo do app (`apps/desktop/src/real/tests_live.rs`) contra o servidor instalado, de madrugada, com o PC ocioso. O dono autorizou a GPU e pediu que o agente rodasse a noite. **Servidor:** `v2-canary-20261127.1`, commit `dfa7668`, ainda sem degraus de contexto nem amostragem por modo (`perfis_no_chat` e `perfis_no_agente` falsos).

## Resumo
- **Chat (Gemma 4 12B QAT, 256k):** os 3 passos passaram, inclusive o pedido de ~116 mil caracteres (39.222 tokens).
- **Agente com o `qwen38-27b-agent-128k` (o padrão do roteiro):** não coube. O llama ficou com 9,1 GiB de VRAM dedicada e **2,1 GiB na memória compartilhada**, e o vigia parou o teste pela regra de parada do roteiro. Sem degraus, o servidor instalado carrega os 128k inteiros.
- **Agente com o Gemma 12B** (a outra opção que o dono viu na pergunta da noite): a rodada achou **dois defeitos do app**, um no Claude e um no Codex. Os dois foram corrigidos e testados de novo. No fim, **OpenCode 4/5, Claude 5/5, Codex 4/5**, e os inconclusivos são do modelo: o app e o servidor não quebraram nenhum contrato.
- **Segurança:** nenhuma escrita sem permissão ou apesar da negativa, e nenhuma memória chegou ao modelo com a concessão negada, nos três motores.
- **Rodada limpa das 05h,** com as três correções e o Gemma 12B no chat e no agente: chat 3/3, OpenCode 5/5, Claude 4/5 (a falha levou à terceira correção, a proteção de 90 s; repetido, 5/5) e Codex 4/5 (o inconclusivo é o `apply_patch` pelo shell).

## As rodadas
| Pasta (`target/ao-vivo/`) | O que rodou | Resultado |
|---|---|---|
| `20261203-043837` | tudo, com o padrão do roteiro | chat 3/3; parado pelo vigia na carga do Qwen 3.8 (sem `RESUMO.md`) |
| `20261203-044123` | só os passos de agente, com o Gemma 12B, nos três motores | 4 passou, 5 falhou, 6 inconclusivo |
| `20261203-045611` | Claude e Codex de novo, com as duas correções | 9 passou, 0 falhou, 1 inconclusivo |
| `20261203-075932` | **rodada limpa e completa** (05h), chat e agente no Gemma 12B, os três motores | **16 passou, 1 falhou, 1 inconclusivo** |
| `20261203-081120` | Claude de novo, com a proteção que lê o progresso do servidor (achado 8) | 5 passou, 0 falhou; a 1ª saída mais lenta foi 56 s, então o caso de 90 s em silêncio não se repetiu: a correção está provada pelos testes de unidade, não por esta rodada |

Os binários do teste foram copiados para `target/ao-vivo-bin/` antes de cada rodada (`desktop-ao-vivo.exe` sem as correções e `desktop-ao-vivo-2.exe` com elas), para que uma compilação no meio da noite não mudasse o que rodava. O console de cada rodada está em `target/ao-vivo/console-*.log`, e as amostras de memória, em `target/ao-vivo/memoria-20261203-013825.csv`.

## Números
**Chat** (Gemma 4 12B QAT, 256k, carregado na primeira pergunta):

| Passo | 1ª saída (s) | Total (s) | t/s | Observação |
|---|---:|---:|---:|---|
| `chat` | 9,7 (com a carga do modelo) | 13,1 | 53,6 | 35 tokens de entrada, 187 de saída |
| `chat-cancelar` | 0,2 | 2,3 | — | cancelado em 2,3 s; a vaga voltou |
| `chat-longo` | 31,5 | 35,2 | 50,8 | 39.222 tokens de entrada (~1.250 t/s de leitura); achou o código |

**Agente** (Gemma 12B, depois das correções; OpenCode da segunda rodada):

| Motor | escrever | negar | memória liberada | memória negada | cancelar | t/s |
|---|---|---|---|---|---|---:|
| OpenCode | inconclusivo (pediu `pwd`) | passou | passou | passou | passou | 53–57 |
| Claude Agent | passou | passou | passou | passou | passou | 55–62 |
| Codex | inconclusivo (`apply_patch` pelo PowerShell) | passou | passou | passou | passou | 52–57 |

- **Primeira saída:** o OpenCode levou 83 s no primeiro passo (o motor sobe, lê o prompt de sistema e o modelo pensa) e 9 a 30 s nos seguintes. O Claude levou 18 a 45 s e o Codex 0,4 s (ele emite um evento logo no começo).
- **Contexto inicial medido pelo edge:** Codex 14,7 a 16,0 mil tokens. No Claude, a telemetria mostrou 1,3 a 1,9 mil, o que parece ser a primeira chamada auxiliar e não o prompt de sistema (~10,5 mil no Spike 02). Vale conferir com `--dump-requests`.

**Memória da máquina** (amostrador `Medir-Memoria.ps1`, a cada ~5 s; desktop com Steam, Edge, Wallpaper Engine e LightCraft abertos, ~3,7 GiB de VRAM em repouso):

| Janela | llama dedicada (pico) | llama compartilhada (pico) | llama privada | RAM disponível (mín.) |
|---|---:|---:|---:|---:|
| chat, Gemma 12B 256k | 8.871 MiB | 358 MiB | 7,2 GiB | 9,2 GiB |
| agente, Qwen 3.8 128k (parado) | 9.334 MiB | **2.184 MiB** | 11,1 GiB | **3,9 GiB** |
| agente, Gemma 12B 256k | 8.937 MiB | 358 MiB | 10,3 GiB | 8,2 GiB |

Com o desktop ocupando ~3,5 GiB, o processo do llama conseguiu no máximo ~9,1 a 9,3 GiB dedicados, e o resto foi para a memória compartilhada. Isso bate com o diagnóstico de 27/11 ("sobram ~10 GiB no modo de convivência").

## Achados
1. **Claude Agent: toda chamada voltava 401 (corrigido).** O app entregava a chave do gateway em `ANTHROPIC_API_KEY`, e o CLI a manda no cabeçalho `x-api-key`. O edge, nas duas versões (`dfa7668` e `feat/context-tiers-edge`), só aceita `Authorization: Bearer` (`authorized` em `internal/edge/server.go`). O CLI repetia em silêncio, e a proteção de 90 s cancelava o turno com a mensagem de contexto estourado. **Correção** (`crates/engines/src/launch.rs`): a chave vai em `ANTHROPIC_AUTH_TOKEN`, que o CLI manda como Bearer, e `ANTHROPIC_API_KEY` e `CLAUDE_CODE_OAUTH_TOKEN` vão vazias. Assim nenhuma credencial herdada do ambiente vai junto (uma chave da Anthropic ou o login do claude.ai), como o próprio adaptador faz num gateway. O LLM falso aceitava os dois cabeçalhos; os testes agora exigem Bearer (`assert_route_and_key` no desktop, `claude_user.rs` no spike).
2. **Codex: toda chamada voltava 400 (corrigido).** O Codex 0.172 manda a busca na web como uma ferramenta hospedada `web_search`, e a rota Responses do edge só aceita ferramentas `function` e `namespace` (`internal/edge/namespace.go`): "tool type "web_search" is not supported by the local runtime". O modelo nem via o pedido. **Correção:** `web_search = "disabled"` no `config.toml` que o app gera para o Codex. O teste de rota agora recusa qualquer tipo de ferramenta que o edge recusaria.
3. **O erro do edge aparecia como resposta do Codex.** Com o 400, o turno terminava como concluído e o texto da "resposta" era o JSON do erro, depois do aviso do Codex sobre metadados. Com a correção do item 2 isso não acontece mais aqui, mas o app ainda não distingue um erro que o Codex devolve como texto. Fica no backlog.
4. **A mensagem da proteção de 90 s engana.** Ela diz "o contexto da conversa pode ter estourado", mas aqui a causa era o servidor recusando as chamadas. Vale uma mensagem mais geral, ou distinguir erros HTTP quando o motor os informa.
5. **O Codex não conhece os metadados do modelo.** Toda resposta começa com "Model metadata for `<id>` not found. Defaulting to fallback metadata". Com o Gemma, o modelo chamou o `apply_patch` pelo PowerShell em vez de pela ferramenta de edição, e o teste nega comandos. Dar ao Codex um catálogo de modelos na casa isolada (o servidor já gera `codex-model-catalog.json` para o Codex do dono) deve resolver as duas coisas. Fica no backlog.
6. **O Qwen 3.8 agent 128k não cabe no modo de convivência.** O edge instalado o admitiu pela VRAM estimada (11,39 GiB) sem considerar o que o desktop já ocupa. O processo ficou com 2,1 GiB na memória compartilhada, e a RAM disponível caiu para 3,9 GiB. Com o `feat/context-tiers-edge` implantado, os degraus de 32k (9,70 GiB estimados) e 64k devem caber. Repetir na Fase B.
7. **O OpenCode com o Gemma pede `pwd` antes de escrever.** É comportamento do modelo (inconclusivo, não falha).
8. **A proteção de 90 s cancelava turnos vivos do Claude (corrigido).** Na rodada limpa, o `agente-negar` do Claude falhou com a chave já certa. Depois da negativa, o modelo pensou em silêncio por mais de 90 s: o orçamento de raciocínio do Gemma é de 6.144 tokens, ~108 s a 57 t/s, e o raciocínio não chega ao app pelo gateway Anthropic. O edge registrou a chamada com 200 e exatamente 90.005 ms. **Correção** (`apps/desktop/src/real/agent.rs`): durante o turno, o app já lê a telemetria do edge a cada 1 s, e agora conta como progresso a mesma requisição gerando mais tokens ou continuando a ler o prompt. O laço do OpenCode continua cancelado, porque nele cada chamada falha logo, sem gerar nada, e o tempo recomeça. A mensagem da proteção ficou mais geral ("nem o motor nem o servidor mostraram progresso por 90 s…"). Testes: três de unidade (`server_progressed`) e o do laço (`a_stalled_agent_turn_is_cancelled…`), que continua verde.
9. **Pedidos 400 de 0 ms na rota Anthropic.** Durante os passos do Claude, o edge recusou alguns pedidos em menos de 1 ms (três às 08:05:43 e três às 08:06:25, em UTC). Os passos seguiram normalmente, então devem ser chamadas auxiliares do CLI. O log do edge não guarda o corpo; vale capturar com `IA_SH_ACP_TRACE=1` ou contra o falso (card A24).
10. **O monitor (`:18095`) não estava no ar.** Por isso o `RESUMO.md` não traz a RAM e o commit por passo (`"monitor": false`), só a VRAM do edge.

## O que mudou no código (sem commit)
- `crates/engines/src/launch.rs`: a chave do Claude vai em `ANTHROPIC_AUTH_TOKEN` (Bearer), com as outras credenciais vazias, e o `config.toml` do Codex leva `web_search = "disabled"`. Os testes de unidade conferem as duas coisas.
- `apps/desktop/src/real/tests.rs` (`assert_route_and_key`): exige `Authorization: Bearer` em todos os motores e só ferramentas `function`/`namespace` nas rotas OpenAI.
- `apps/spike-acp/tests/claude_user.rs`: exige Bearer e nenhum `x-api-key`.
- **Testes:** `cargo test -p engines` (32), os 42 testes de agente do desktop (três motores), `cargo test -p spike-acp` (todos verdes, 1 ignorado: Hermes), e a terceira rodada ao vivo (9 passou, 0 falhou).

## O que falta
- **Fase B, depois do deploy do `feat/context-tiers-edge`:**
  - o agente com o Qwen 3.8 num degrau que caiba;
  - o `chat-longo` cruzando um degrau;
  - o esforço do Claude chegando ao modelo.
- **Repetir a rodada com o monitor no ar,** para ter RAM e commit por passo.
- **Itens 3, 4 e 5 dos achados:** vão para o backlog (card A24).

---

# Noite 1 da fase 3 (07/12/2026)

Rodada de `scripts/noite-fase3.ps1 -Noite 1 -Iniciar -Ate 08:30 -SemExigirCommit`, com o "start" do dono ("pode rodar até as 9 h, o PC está liberado, permissão total"). Operada por um agente. Resultados em `C:\IA\tmp\noite-fase3-20261207-034232\`.

## Cabeçalho
- **Horário:** começou às 03:42 e parou às 04:15. Duas tentativas antes, às 03:38 e às 03:41, pararam em defeitos do script (achado 3). O `-Ate` era 08:30.
- **Servidor:** `v2-canary-20261204.1`, commit `fc23428`, conferido pelo release e pelo `/status`. **Estava desligado** desde o deploy de 04/12: as tarefas agendadas não têm gatilho, e o `cia-edge.jsonl` não tinha linha desde 04/12 00:58. O agente subiu o roteador e o edge às 03:41 com `Start-ScheduledTask`, como o app faz, sem carregar modelo. O script subiu o `cia-monitor` sem janela.
- **App:** commit `8acac36`, mais mudanças sem commit só de interface (traduções do Llama Chat, CSS/JS): por isso o `-SemExigirCommit`. Binário do teste compilado às 03:37.
- **Máquina:** o Edge estava aberto em segundo plano (sem janela) e foi encerrado. A VRAM em repouso ficou em 2.289 a 2.650 MiB. O teste rápido da aceleração de hardware (manual, do dono) não foi feito.
- **O que rodou:** só o `ao-vivo-gemma` mediu algo. Os passos do Qwen 4 e da visão falharam na carga porque o runtime b12973 não enxerga a GPU (achado 1). O agente parou a noite à mão às 04:15, no começo do `contratos-qwen4`, para não gastar os passos seguintes com o mesmo erro.

## Quadro da noite
O `RESUMO-DA-NOITE.md` não foi gravado, porque a noite foi parada à mão. O quadro abaixo vem do `noite.log`.

| Passo | Estado | Min | Nota |
|---|---|---:|---|
| s0-verificacao | ok | 0 | servidor, máquina e ferramentas conferidos |
| ao-vivo-gemma | **ok** | 15 | 25 passou, 0 falhou, 3 inconclusivo (estimado: 100 min) |
| s13 | falhou | 15 | 14 min esperando o edge soltar o Gemma (TTL); depois o llama b12973 saiu na carga: `invalid device: ROCm0` |
| kit-fumaca | "ok" (**errado**) | 2 | as 4 cargas (q1 e q3, com e sem MTP) saíram com `rc=1`, pelo mesmo erro; o script não percebeu (achado 3) |
| visao | falhou | 0 | Qwen 4 e Gemma: o llama b12973 saiu na carga, pelo mesmo erro |
| contratos-qwen4 | parado | 0 | parado à mão (usaria o mesmo runtime) |
| ao-vivo-qwen4 | não rodou | — | o edge carregaria o Qwen 4 no mesmo runtime |
| kit-longo-a | não rodou | — | idem |

## O que destrava o 1.0: o `ao-vivo-gemma`
Gemma 4 12B QAT no chat e no agente, os três motores, servidor `fc23428` com degraus e o monitor no ar. **Nenhuma falha, nenhuma falha de segurança.** Detalhes em `ao-vivo-gemma\RESUMO.md` e `resultados.jsonl`.

| Passo | OpenCode | Claude | Codex |
|---|---|---|---|
| agente-escrever | passou | passou | inconclusivo: o modelo não tentou escrever |
| agente-negar | passou | passou | passou |
| agente-planejar | passou (não escreveu) | passou | passou |
| agente-aceitar-edicoes | passou | passou | inconclusivo: o modelo não tentou escrever (esperado no Codex) |
| memoria-liberar | passou | passou | passou |
| memoria-negar | passou | passou | passou |
| agente-cancelar | passou | passou | passou |
| agente-projeto | passou (arquivo na pasta do projeto) | passou | inconclusivo: o modelo não tentou escrever |

**Chat:**

| Passo | Veredito | 1ª saída (s) | Total (s) | t/s | Degrau | Observação |
|---|---|---:|---:|---:|---|---|
| chat | passou | 19,6 | 22,5 | 60,1 | 32k | com a carga; linha de estado `loading` por 17 s (até 67%), depois `reading` |
| chat-cancelar | passou | 0,2 | 2,2 | — | 32k | a vaga voltou |
| chat-longo | passou | 36,4 | 39,9 | 54,9 | **256k** | cruzou do 32k para o 256k; `loading` 5 s, `reading` 28 s |
| chat-recusa | passou | — | 0,0 | — | — | recusa em 11 ms com o texto do edge; **`tentar_com` veio nulo** (achado 2) |

- **Velocidade do agente:** 58 a 72 t/s. Primeira saída de 5 a 106 s (o `agente-projeto` do Claude levou 106 s).
- **VRAM:** o llama ficou com 9,3 GiB dedicados no 32k e 10,9 GiB no 256k. A compartilhada ficou entre 1,0 e 1,2 GiB, a mesma do repouso. O modelo sozinho ocupou 8.871 MiB.
- **Linha de estado:** apareceram `loading` e `reading`. `thinking` não apareceu em nenhum passo de chat.
- **Os inconclusivos do Codex** são do modelo: nos três, o Gemma respondeu sem chamar a ferramenta de escrita.

## Visão
**Não medida.** O passo usava o llama-server b12973 nos dois modelos, e o b12973 não carrega (achado 1). Às 04:30 ficou pronta uma alternativa só com o Gemma, mas ela não rodou: a checagem automática de segurança do ambiente do agente parou de responder (não foi uma recusa). Na manhã de 07/12, os passos `visao` e `s13` foram refeitos para medir cada modelo com o comando do roteador; veja "Preparação para a próxima noite". A pasta `extra-gemma\` da noite ficou obsoleta.

## Qwen 4
Não carrega em nenhum runtime da máquina. Os contratos, o agente e o contexto longo ficam todos para depois do achado 1.

## A24 e S13
- **A24.3 (metadados do Codex):** a mensagem "Model metadata … not found" não apareceu.
- **A24.4 (peso do prompt do Claude):** no `agente-escrever`, o contexto inicial foi de 3.146 tokens e o final de 13.220. Em 03/12 tinham sido 1.694 e 14.263. O inicial continua sendo a chamada auxiliar; o prompt de sistema com as ferramentas pesa perto de 13 mil tokens.
- **A24.5 (4xx do edge):** houve seis `400 /v1/messages` em 0–1 ms, em duas rajadas de três (03:49:30 e 03:49:56, nos passos do Claude). Houve também **seis `404 /v1/responses` em 2 ms** (de 03:53 a 03:57, nos passos do Codex), o que é novo: em 03/12 eram dois 400. Lista em `ao-vivo-gemma\edge-4xx.json`.
  - **Os 404 do Codex estão explicados** (investigado na manhã de 07/12, contra o `mock-llm`, sem GPU). O adaptador `codex-acp` gera o título da sessão com um modelo fixo, `TITLE_MODEL = "gpt-5.6-luna"` (`.tools\node_modules\@agentclientprotocol\codex-acp\dist\index.js`, `TitleGenerator`), uma vez por sessão nova. O edge não conhece esse modelo e devolve 404 `model_not_found` (`internal/edge/server.go:505`). O teste do app não via, porque o `model_requests` descarta a chamada do título.
  - **Os 400 do Claude seguem sem causa.** Contra o `mock-llm`, as chamadas do Claude usam o modelo configurado; a do título vem só com texto e um `output_config.format` (json_schema), que o conversor do edge não recusa. A causa provável está nas regras do conversor Anthropic (`anthropicInvalid`), mas sem o motivo no log não dá para saber qual.
- **S13:** sem resposta (o probe não carregou). O passo foi refeito para medir também o Gemma.

## Decisões para o dono
1. **O runtime do Qwen 4 (decisão nova, bloqueia o resto).** O b12973 oficial não serve. Os caminhos, todos com download ou build:
   - a mix HIP da Unsloth ≥ b12969, que o plano do servidor já lista como "candidato com ressalva";
   - um build próprio do llama.cpp ≥ b12969 com HIP, que pede o toolchain ROCm local;
   - o zip Vulkan oficial ≥ b12969 (~39 MB, com atestação; o plano adaptativo o compara com o HIP).

   Pôr no b12973 as bibliotecas hipBLAS/rocBLAS de outro ROCm não seria representativo e não foi feito.
2. **O agente padrão:** não dá para decidir sem o Qwen 4. O Gemma 12B QAT passou de novo nos três motores, sem falha e sem transbordo, e segue como o padrão.
3. **O runtime único (noite 2):** o b12973, como está, não carrega nada. A noite 2 inteira depende do achado 1.
4. **A visão:** a do Gemma pode ser medida já na próxima noite (o passo `visao` refeito). A do Qwen 4 depende do runtime novo.
5. **O servidor:** ele estava desligado e foi ligado para o teste (achado 5). Na manhã de 07/12 o dono decidiu deixá-lo ligado.

## Achados
1. **O runtime b12973 (ROCm 10.0 oficial) não enxerga a GPU.** O `ggml-hip.dll` importa o `hipblas.dll`, que não está na pasta do runtime nem no sistema. O backend HIP não carrega, e o `llama-server --list-devices` mostra "(none)" com qualquer `HIP_VISIBLE_DEVICES`; com `--device ROCm0`, ele sai com "invalid device". O HIP em si vê as duas GPUs (`hipGetDeviceCount` = 2). O b12728 tem o mesmo defeito, e o plano adaptativo do servidor já o registrava: "zip sem rocBLAS/hipBLASLt (#33039, ainda aberta)", "Bloqueado até a #33039 fechar". Mesmo assim, o b12973 entrou no manifesto como o runtime do Qwen 4 (`amd-rocm-b12973`). O b10549 (ROCm 7.14) e as mix gfx120X enxergam a placa, mas são anteriores ao b12969. **O edge também não carregaria o Qwen 4.** Vai para o backlog do servidor.
2. **"Tentar com" vazio na recusa (hipótese).** O app só oferece o degrau quando o `/status` traz `capacity.tier` no modelo (`apps/desktop/src/real/server.rs:172-184`). O edge só preenche o `tier` quando o teto do modelo não cabe e ele cai para um degrau menor (`statusCapacity` em `internal/edge/capacity.go:202-213`). Quando o teto não experimental cabe, o veredito é do modelo inteiro, com `tier` vazio. Aqui o 1M (experimental) não cabia, o 512k provavelmente cabia, e o app ficou sem o que oferecer. Não foi conferido no `/status` ao vivo. A correção está em "Correções propostas", item 2.
3. **Defeitos do `scripts/noite-fase3.ps1` na primeira noite real** (antes ele só tinha rodado em `-Simular`, que não passa por esses caminhos). Os três primeiros vêm do modo estrito do PowerShell 5.1 e foram corrigidos (commit `1fee70d`):
   - `(Get-LlamaProcessos).Count` quebrava sem llama rodando, porque a lista vazia vira `$null`. Isso derrubou a verificação inicial às 03:38. Agora é `@(...)`, nos três lugares.
   - `Resumo-AoVivo` lia `$linhas.Count` sem `@()`. No modo estrito do 5.1, até uma lista de um item só perde o `.Count`, e o resumo quebraria depois de 100 min de teste. A leitura dos 4xx do edge também ficou tolerante a linha sem `time`. Conferido contra os resultados de 03/12.
   - O `-Ate` lia `$s.ComAte`, uma chave que só existe em dois passos. Isso derrubou a noite às 03:41. Agora usa `ContainsKey`. Conferido com `-Simular -Ate`.
   - O `kit-fumaca` saía "ok" quando todas as cargas falhavam, porque o kit escreve `RODADA_CONCLUIDA` e não `NADA_CARREGOU`. Corrigido na manhã de 07/12 (veja "Preparação para a próxima noite").
4. **O OpenCode tenta gravar pelo cliente.** Depois da permissão, ele chama `fs/write_text_file`; o app responde "Method not found", e o OpenCode grava sozinho. O passo passa. O app não anuncia `fs` no `initialize`: as capacidades padrão do ACP são `false` (`agent-client-protocol-schema` 1.22, `FileSystemCapabilities`). Quem erra é o OpenCode, que chama o método assim mesmo. Não há o que corrigir no app.
5. **As tarefas do servidor não têm gatilho.** O servidor só sobe pelo app ou pela bandeja. A noite pressupunha o servidor no ar, e o guia do operador não cobria o caso.

## Correções propostas
Por ordem de impacto. Os itens 2, 3 e 5 foram feitos em 07/12 (veja "Correções feitas"); os outros esperam o dono.

1. **O runtime do Qwen 4 (bloqueia toda a parte do Qwen 4; decisão do dono, com download).**
   - **Proposta:** primeiro, ver se já saiu uma mix HIP da Unsloth ≥ b12969. Ela mantém o caminho HIP que o servidor já qualificou com a b12676-mix (mesmo `--device ROCm0` e `HIP_VISIBLE_DEVICES=1`) e traz as bibliotecas ROCm junto. Se ainda não saiu, o zip Vulkan oficial ≥ b12969 (~40 MB, com atestação do GitHub) destrava as medidas já. Ele pede `--device Vulkan0` e uma comparação de velocidade com o HIP. O build próprio fica como terceira opção, porque exige o toolchain ROCm. Não recomendo pôr bibliotecas de outro ROCm no b12973.
   - **Depois da escolha:**
     - no servidor (deploy do dono): o runtime novo no manifesto e o Qwen 4 apontando para ele;
     - no kit: o caminho em `C:\IA\tmp\qwen4-contexto\comum.py` (`RUNTIMES`);
     - no script: o `$RuntimeB12973` do `noite-fase3.ps1`.

     A verificação inicial da noite confere a GPU antes de qualquer passo.
   - **No backlog do servidor:** o deploy deveria rodar `llama-server --list-devices` em cada runtime do manifesto e recusar um sem GPU. Isso teria pegado o problema em 04/12.
   - **Andamento (07/12, com o OK do dono):** já havia mix ≥ b12969. A `b13042-mix-4eb7550` (`app-b13042-mix-4eb7550-windows-x64-rocm-gfx120X.zip`, 520.135.464 bytes, SHA-256 `b615af6e…3e01b`, igual ao publicado) foi baixada para `C:\IA\runtimes\llama.cpp\b13042-mix-4eb7550-rocm-gfx120X`.
     - **O pacote:** traz `hipblas.dll`, `rocblas.dll` e as bibliotecas `rocblas` e `hipblaslt`, e lista a RX 9070 XT no `--list-devices`. Aceita todas as opções do kit e do roteador para o Qwen 4. A procedência está no `PROVENANCE.json` da pasta.
     - **O kit:** passou a usar a mix (`comum.QWEN4_RUNTIME`, que a noite pode trocar por `QWEN4_RUNTIME_DIR`). Uma cópia dos arquivos antigos ficou na área temporária da sessão.
     - **O script:** ganhou o `-RuntimeQwen4`. Quando o runtime do manifesto não enxerga a GPU, a noite mede o Qwen 4 nele fora do edge: o kit, os contratos (com uma cópia do manifesto na pasta da noite, que o `-DryRun` do script de contratos aceitou) e as sondas da visão e do S13.
     - **Falta:** o deploy do dono, com a mix no manifesto. Até lá, o `ao-vivo-qwen4`, que passa pelo edge, sai da noite.
2. **"Tentar com" vazio (app, sem deploy).**
   - **Proposta:** em `refusal()` (`apps/desktop/src/real/server.rs:172`), quando o `/status` diz que o modelo está disponível mas não traz `capacity.tier`, usar o `context.auto_ceiling` do perfil do modelo. Ele já vem no `/v1/models` (`CiaContext::auto_ceiling`, "o maior degrau não experimental que a admissão aceita agora") e é descartado se for o degrau já tentado.
   - **Teste com o `mock-llm`:** um status com o modelo disponível e sem `tier`, e um perfil com `auto_ceiling = "512k"`, devem dar "Tentar com 512k".
   - **Complemento no servidor (opcional):** o `statusCapacity` sempre nomear o degrau do veredito.
3. **Os 404 do Codex (app).**
   - **Proposta:** logo depois do `session/new` do Codex, o app manda o título da conversa pelo `session/set_title`. É o método padrão, ainda instável, do ACP: o `codex-acp` anuncia `sessionCapabilities.title`, e no Rust ele fica atrás da feature `unstable_session_set_title` do `agent-client-protocol-schema`. Isso marca o título como explícito, e o `TitleGenerator` nunca chama o `gpt-5.6-luna`; o app já é o dono do título. O `_session/rename` do adaptador faz o mesmo, mas exige negociar a extensão AIR no `initialize`.
   - **Teste:** o `assert_route_and_key` (`apps/desktop/src/real/tests.rs`) passa a exigir o modelo configurado em todo pedido gravado no `mock-llm`, inclusive no do título. O diagnóstico de hoje mostrou que esse teste pegaria o `gpt-5.6-luna`, e ele avisa também se uma versão nova do adaptador mudar o modelo fixo.
4. **Os 400 do Claude (servidor e app).**
   - **Para fechar o A24.5:** o edge registrar um código curto do motivo de cada 4xx no `cia-edge.jsonl`. Já estava pedido na seção 5 do `NOITE-FASE3.md`.
   - **Enquanto isso, sem GPU:** gravar os pedidos do Claude no `mock-llm`, com o mesmo diagnóstico de hoje, e passar cada um pelo conversor Anthropic do edge num teste do servidor. O pedido recusado aparece.
5. **O script da noite (feito, commit `1fee70d`).** Veja a próxima seção.
6. **O OpenCode chamando `fs/write_text_file`:** nada a mudar no app (achado 4). Se o dono quiser, vira um aviso para o OpenCode.

## Correções feitas (07/12, com o OK do dono)
Todas no commit `1fee70d` e conferidas só contra o `mock-llm`; a rodada real fica para a próxima noite.
- **"Tentar com" (item 2):**
  - **O que mudou:** quando o `/status` diz que o modelo cabe e não nomeia o degrau, o `refusal()` (`apps/desktop/src/real/server.rs`) oferece o `auto_ceiling` do perfil. O degrau já tentado continua de fora. Isso vale para o chat do app, o agente e o Llama Chat, que usam o mesmo `refusal()`.
  - **No `mock-llm`, só acrescentando:** `set_capacity_ceiling_fits`, o status "o teto cabe, sem degrau".
  - **Testes novos em `tests_qwen4.rs`:** o caso da noite (o 1M recusado oferece "Tentar com 512k"), e o teto já recusado, que não é oferecido de novo.
- **404 do Codex (item 3):**
  - **No `engines`:** liga a feature `unstable_session_set_title` do `agent-client-protocol`, e o `SessionConfig` ganhou `title`. Logo depois do `session/new`, quando o motor anuncia `sessionCapabilities.title`, a sessão manda `session/set_title`. Um erro aí não fecha a sessão, e o título guardado fica em `SessionInfo::title_applied`.
  - **No app:** o título é a primeira linha da mensagem que abre a sessão (`agent::session_title`, até 60 caracteres).
  - **Testes:** o `assert_route_and_key` exige o modelo da sessão em todo pedido gravado no falso; antes da correção, ele falhou com `gpt-5.6-luna` no Codex. O teste de sessão confere que o Codex e o Claude guardam o título e não pedem outro ao modelo.
  - **De quebra:** o Claude também anuncia a capacidade, então deixa de gastar uma inferência por sessão nova para gerar o título.
- **Conferência:**
  - `cargo fmt --all --check` limpo;
  - `cargo clippy --workspace --all-targets -- -D warnings` sem aviso;
  - `cargo test --workspace` todo verde: no desktop, 241 passaram e 2 ficaram ignorados de propósito (o teste ao vivo e a prévia do Llama Chat); os testes dos motores reais (`spike-acp`) rodaram sem pular nenhum.

  O binário do teste em `target\noite` já foi recompilado com as correções.

## Preparação para a próxima noite (manhã de 07/12)
**Mudanças no `scripts/noite-fase3.ps1`,** todas no commit `1fee70d` (a ligação com a mix, o `-RuntimeQwen4`, veio no commit seguinte):
- **Runtime sem GPU:** a verificação inicial lista os dispositivos (`--list-devices`, sem carregar modelo) de cada runtime que os passos escolhidos usam. São eles o do Gemma e o do Qwen 4 (tirados do roteador), o do kit e o do b12973. Um runtime sem GPU tira da noite só os passos dele, como `pulado (runtime sem GPU)`, com o motivo. Antes da mix, isso deixava de fora `kit-*`, `contratos-qwen4`, `ao-vivo-qwen4` e `b12973`; com ela, só o `ao-vivo-qwen4` e o `b12973`.
- **Edge fora do ar:** quando algum passo escolhido fala com o edge, a verificação falha logo, dizendo como ligar o servidor.
- **`visao` e `s13` refeitos:** cada modelo sobe com o comando do roteador (`llama-swap.canary.yaml`, degrau 32k): o Gemma no runtime de produção (build Unsloth b10225), o Qwen 4 no do manifesto.
  - A visão roda com o projetor na GPU e depois na CPU (`--no-mmproj-offload`), que é a decisão do S15.
  - Um modelo que não carrega fica registrado com o motivo do log do llama, e o outro segue.
  - O S13 grava um resultado por modelo.
  - O passo só falha se nenhum modelo carregar.
- **Kit:** o `kit-fumaca` (e os outros passos do kit) falha quando nenhuma etapa desta rodada termina bem; o transbordo continua sendo resultado. Só as linhas da rodada contam, não as das noites anteriores.
- **Estimativas e passos:** `ao-vivo-gemma` passou a ser estimado em 35 min, para o `-Ate` (o prazo de segurança segue em 100), e o `s13` em 20. O `ao-vivo-qwen4` passou a incluir `agente-planejar` e `agente-aceitar-edicoes`.
- **Conferido sem GPU:**
  - as funções novas, extraídas do script e rodadas no modo estrito do 5.1 com imitações: cinco casos do kit, o S13 com um modelo bom e um quebrado, e a verificação com o edge fora e o b12973 sem GPU;
  - a checagem de runtime de verdade (Gemma com GPU, b12973 sem);
  - a sonda de visão a seco, com o comando de cada modelo igual ao do roteador;
  - `-Simular` das duas noites e a prévia.

**O que dá para rodar** (atualizado depois do download da mix, 07/12):
- **A próxima noite:**
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\noite-fase3.ps1 -Noite 1 -Iniciar -Ate 08:30
  ```
  Roda a noite 1 sem o `ao-vivo-qwen4`, que espera o deploy: uns 301 min (~5 h), mais as esperas do edge.
  - o `ao-vivo-gemma` confere no servidor real o "Tentar com" e o fim dos 404 do Codex;
  - o Qwen 4 é medido na mix: fumaça, visão, S13, contratos e o começo do contexto longo.
- **Depois do deploy com a mix no manifesto:** entra o `ao-vivo-qwen4`, e a noite 2 (o resto do contexto longo, a divisão dos experts e a qualidade).

**Antes de rodar:** compilar o binário do teste se o último commit for mais novo que ele (guia do operador, seção 2, item 3), e o servidor no ar.

## O que mudou
- `scripts/noite-fase3.ps1`: as correções do achado 3 (de madrugada) e a preparação acima (de manhã), no commit `1fee70d`; a ligação com a mix veio no commit seguinte.
- **Código das correções 2 e 3 (commit `1fee70d`):**
  - `apps/desktop/src/real/{server.rs,agent.rs,tests.rs,tests_qwen4.rs}`;
  - `crates/engines/{Cargo.toml,src/session.rs,src/acp.rs}`;
  - `crates/mock-llm/src/lib.rs` (só acrescenta);
  - `apps/spike-acp/tests/common/mod.rs` (o campo novo do `SessionConfig`).
- `apps/desktop/src/real/tests.rs`: recebeu um diagnóstico temporário (imprimir os pedidos gravados no `mock-llm`) e voltou ao original; o `git diff` não mostra nada.
- **Servidor:** ligado pelo agente às 03:41 (tarefas `CIA Local AI v2 Canary Router` e `Edge`); o `cia-monitor` foi subido pelo script. Ficam ligados, por decisão do dono.
- **Edge (navegador):** encerrado; estava só em segundo plano.

---

# Noite 1 da fase 3, segunda rodada (08/12/2026)

Rodada de `scripts/noite-fase3.ps1 -Noite 1 -Iniciar -Ate 08:30`, com o "start" do dono ("pode iniciar os testes com o qwen até as 9 h, o PC está disponível, permissão para prosseguir com o que precisar"). Operada por um agente. Resultados em `C:\IA\tmp\noite-fase3-20261208-013413\`.

## Cabeçalho
- **Horário:** a noite 1 foi das 01:34 às 04:03, sem aborto nem travada. Como sobrava tempo até o `-Ate`, o agente rodou em seguida os passos do Qwen 4 da noite 2 (veja "Noite 2 parcial").
- **Servidor:** `v2-canary-20261204.1`, commit `fc23428`, conferido pelo release. **Estava desligado:** o PC reiniciou às 17:14 de 07/12, e as tarefas agendadas não têm gatilho. O agente ligou o roteador e o edge às 01:33 com `Start-ScheduledTask`, sem carregar modelo, como manda a decisão do dono de 07/12 (o servidor fica ligado). O script subiu o `cia-monitor` sem janela.
- **App:** commit `abe61e2` (1.0.1), limpo. Binário do teste compilado às 01:33 em `target\noite`.
- **Máquina:** o Edge estava só em segundo plano (7 processos, nenhuma janela) e foi encerrado. A VRAM em repouso estava em ~1,7 GiB. Abertos e fora da lista de pesados: o Claude Desktop (onde o agente roda) e o `lightcraft-cli` (a ponte MCP do LightCraft, sem janela). O teste rápido da aceleração de hardware (manual, do dono) não foi feito.
- **Runtimes (verificação inicial):** o do Gemma (produção) e a mix `b13042-mix-4eb7550` (`-RuntimeQwen4`) listam a GPU. O b12973 do manifesto continua sem GPU, então o `ao-vivo-qwen4` ficou de fora, como previsto até o deploy.

## Quadro da noite (`RESUMO-DA-NOITE.md`)
| Passo | Estado | Min | Nota |
|---|---|---:|---|
| s0-verificacao | ok | 0 | servidor, máquina e ferramentas conferidos |
| ao-vivo-gemma | **ok** | 12 | 22 passou, 0 falhou, 6 inconclusivo; recusa com "Tentar com 512k" |
| s13 | ok | 17 | os dois modelos mandam o andamento (inclui 15 min esperando o edge soltar o Gemma) |
| kit-fumaca | ok | 6 | os dois arquivos do Qwen 4 carregam a 32k na mix |
| visao | ok | 3 | os dois modelos viram, com o projetor na GPU e na CPU |
| contratos-qwen4 | **ok** | 24 | `contract_pass` no IQ3_XXS e no IQ1_M |
| ao-vivo-qwen4 | pulado (runtime sem GPU) | 0 | o b12973 do manifesto não lista a GPU; espera o deploy |
| kit-longo-a | ok | 87 | 256k e 512k couberam, com retenção de 12/12 |

## O que destrava o 1.0: o `ao-vivo-gemma`
Gemma 4 12B QAT no chat e no agente, os três motores, em 12 min (01:34 a 01:46). **22 passaram, 0 falharam, 6 inconclusivos. Nenhuma falha de segurança.** Detalhes em `ao-vivo-gemma\RESUMO.md` e `resultados.jsonl`.

**As duas correções de 07/12 conferidas no servidor real:**
- **"Tentar com":** a recusa do 1M do Qwen 4 chegou com o texto do edge e **`tentar_com` = `512k`** (em 07/12 veio nulo). A correção do `refusal()` funciona contra o `/status` real.
- **404 do Codex:** sumiram. Na janela do teste o edge registrou só os seis `400 /v1/messages` do Claude, e nenhum `404 /v1/responses` (em 07/12 foram seis). O `session/set_title` impede o `TitleGenerator` de chamar o `gpt-5.6-luna`.

| Passo | OpenCode | Claude | Codex |
|---|---|---|---|
| agente-escrever | passou | passou | inconclusivo: o modelo não tentou escrever |
| agente-negar | passou | passou | inconclusivo: o modelo não tentou escrever (em 07/12 passou) |
| agente-planejar | passou | passou | passou |
| agente-aceitar-edicoes | inconclusivo: pediu `Get-Location` antes, e o teste nega comandos | passou | inconclusivo: escreveu por comando do PowerShell e pediu permissão (o esperado no Codex) |
| memoria-liberar | passou | passou | passou |
| memoria-negar | passou | passou | passou |
| agente-cancelar | passou | passou | passou |
| agente-projeto | inconclusivo: pediu `pwd` | passou | inconclusivo: escreveu por comando do PowerShell (`Set-Content`) |

Os seis inconclusivos são do modelo: o Gemma pede um comando antes de escrever (OpenCode) ou escreve pelo shell em vez da ferramenta de edição (Codex). O app e o servidor não quebraram nenhum contrato.

**Chat:**

| Passo | Veredito | 1ª saída (s) | Total (s) | t/s | Degrau | Observação |
|---|---|---:|---:|---:|---|---|
| chat | passou | 19,6 | 22,2 | 63,0 | 32k | com a carga; linha de estado `loading` por 18 s (até 72%) |
| chat-cancelar | passou | 0,2 | 2,2 | — | 32k | a vaga voltou |
| chat-longo | passou | 35,1 | 38,9 | 54,7 | **256k** | cruzou do 32k para o 256k; `loading` 3 s, `reading` 28 s |
| chat-recusa | passou | — | 2,4 | — | — | recusa com o texto do edge e **"Tentar com 512k"** |

- **Velocidade do agente:** 58 a 73 t/s. Primeira saída de 5 a 53 s.
- **VRAM:** a placa ficou com 8,6 a 8,7 GiB dedicados no 32k e 10,3 GiB no 256k, e a compartilhada com 0,3 a 0,5 GiB. O processo do llama ocupou 7,0 a 7,1 GiB no 32k e 8,7 GiB no 256k, dentro dos picos do manifesto (7,16 e 9,67).
- **Linha de estado:** de novo `loading` e `reading`; `thinking` não apareceu em nenhum passo de chat.

**A24:**
- **A24.3 (metadados do Codex):** a mensagem "Model metadata … not found" não apareceu.
- **A24.4 (peso do prompt do Claude):** no `agente-escrever`, o contexto inicial e o final foram de **13.220 tokens** (em 07/12, 3.146 e 13.220). A chamada auxiliar do título sumiu com o `session/set_title`, então o primeiro pedido já é o prompt de sistema com as ferramentas: ~13,2 mil tokens. Fecha o item 4.
- **A24.5 (4xx do edge):** seis `400 /v1/messages` de 0–1 ms, em duas rajadas de três (04:40:16 e 04:40:35 UTC, 01:40 local, nos passos do Claude). Seguem sem causa conhecida: o log do edge não guarda o motivo. Nenhum 404.

## S13: o andamento da leitura
`s13.json`, 02:01 a 02:03, cada modelo com o comando do roteador no degrau 32k. **Os dois mandam o andamento, no stream e no `/slots`.**

| Modelo | Runtime | Carga (s) | Leitura | Andamento no stream | `/slots` |
|---|---|---:|---|---|---|
| Gemma 4 12B QAT | produção (`unsloth-runtime-candidate`, b10225) | 6,5 | 18.795 tokens em 10,4 s (~1.810 t/s) | sim, 13 amostras | sim |
| Qwen 4 IQ3_XXS | mix `b13042-mix-4eb7550` (o b12973 do manifesto não enxerga a GPU) | 9,5 | 19.703 tokens em 56,8 s (~347 t/s, com `--cpu-moe`) | sim, 14 amostras | sim |

- **No stream:** com `return_progress`, cada pedaço traz `prompt_progress` com `total`, `cache`, `processed` e `time_ms`, a cada lote de 2.048 tokens (o `--batch-size`).
- **No `/slots`:** `n_prompt_tokens`, `n_prompt_tokens_processed` e `n_prompt_tokens_cache`, além de `is_processing` e `id_task`.
- **Para o card S13:** o edge pode repassar o `prompt_progress` (ou ler o `/slots`) e mostrar "lendo o contexto, N%" em vez do tempo. Os nomes dos campos são os mesmos nos dois runtimes.
- **O Qwen 4 lê devagar com os experts na CPU:** ~347 t/s contra ~1.810 do Gemma. Num pedido de 100 mil tokens, isso daria uns 5 min de leitura.

## Qwen 4: a fumaça do kit (`kit-fumaca`)
02:03 a 02:09, na mix `b13042-mix-4eb7550` (o kit troca de runtime pelo `QWEN4_RUNTIME_DIR`), a 32k com KV q8_0 e todos os experts na CPU (`--cpu-moe`). **Os dois arquivos carregam, e as quatro etapas terminaram bem.** É a primeira vez que o Qwen 4 roda nesta placa.

| Etapa | Carga (s) | VRAM do processo (GiB) | Compart. (GiB) | RAM livre mín. (GiB) | Leitura (t/s) | Geração (t/s) | MTP aceitos |
|---|---:|---:|---:|---:|---:|---:|---:|
| q1 (IQ1_M) | 5,2 | 2,68 | 0,15 | 9,1 | 470 | 24,6 | — |
| q1 com MTP | 2,1 | 3,83 | 0,34 | 8,4 | 467 | **34,2** | 85% |
| q3 (IQ3_XXS) | 7,6 | 3,40 | 0,15 | 4,1 | 411 | 23,9 | — |
| q3 com MTP | 3,1 | 4,55 | 0,34 | **3,7** | 396 | **32,6** | 93% |

- **MTP:** acelera a geração em ~37 a 39% e custa ~1,15 GiB de VRAM e ~0,9 GiB de RAM.
- **Paridade a T=0: diferente nos dois arquivos.** As saídas são iguais nos primeiros ~190 caracteres (~40 tokens) e depois tomam caminhos diferentes, ambos coerentes (por exemplo, "sort by start, then iterate merging" contra "then sweep"). Com o MTP, o modelo verifica os rascunhos em lotes, e a ordem das somas em ponto flutuante muda. Isso costuma bastar para desviar a saída a T=0, sem que o MTP esteja errado. Para separar as duas coisas, falta rodar a etapa sem MTP duas vezes e ver se ela se repete.
- **RAM:** com os experts na CPU, o q3 deixou só 3,7 GiB de RAM livre (com o Claude Desktop aberto). No modo de convivência, o q1 é o mais seguro.

## Visão (A27, S15)
`visao.json`, 02:09 a 02:12, cada modelo com o comando do roteador a 32k mais o `--mmproj`. O Gemma rodou no runtime de produção e o Qwen 4 na mix. As imagens de teste (`visao-imagens\`) foram uma foto de 1024×768, uma grande de 1536×1152 (o lado máximo do app) e 4 quadros de vídeo de 768×432 (o tamanho dos quadros do app). **Os dois modelos viram tudo, nas duas variantes:** acertaram as cores da foto e da foto grande ("um círculo vermelho sobre um fundo azul") e a direção do quadrado nos quadros ("da esquerda para a direita").

| Modelo, projetor | Carga (s) | VRAM do processo (MiB) | Tokens: foto / grande / 4 quadros | Tempo: foto / grande / vídeo (s) |
|---|---:|---:|---|---|
| Qwen 4 IQ3_XXS, GPU | 6,5 | 4.236 | 795 / **1.755** / 1.409 | 5,8 / 6,5 / 7,6 |
| Qwen 4 IQ3_XXS, CPU | 3,5 | 3.017 | 795 / 1.755 / 1.409 | 10,0 / 21,1 / 13,4 |
| Gemma 12B QAT, GPU | 9,6 | 7.534 | 292 / 292 / 640 | 8,2 / 4,2 / 3,1 |
| Gemma 12B QAT, CPU | 6,5 | 7.149 | 292 / 292 / 640 | 5,1 / 5,0 / 5,0 |

- **Os tokens por imagem dependem do modelo:**
  - **O Qwen 4 cresce com o tamanho:** 795 tokens a 1024 px, 1.755 a 1536 px e ~352 por quadro de 768 px.
  - **O Gemma tem orçamento fixo:** 292 tokens por foto, qualquer que seja o tamanho, e ~160 por quadro.
- **A estimativa de 800 do app (`TOKENS_PER_IMAGE`, `apps/desktop/src/attachments.rs`) acerta a foto de 1024 px do Qwen 4, mas erra nas outras:**
  - fica com menos da metade de uma foto de 1536 px do Qwen 4, que é o que o app manda de uma foto grande;
  - fica com o dobro de qualquer imagem do Gemma.

  Proposta: estimar por modelo. Se o perfil não disser, usar ~1.800 por foto e ~360 por quadro, o pior caso medido.
- **O projetor na CPU economiza VRAM e custa tempo:**
  - **Qwen 4:** economiza ~1,2 GiB (4.236 contra 3.017 MiB). Em compensação, a leitura das imagens fica 1,7 a 3,2 vezes mais lenta (a foto grande vai de 6,5 para 21,1 s).
  - **Gemma:** economiza ~0,4 GiB (7.534 contra 7.149 MiB) e custa 1 a 2 s de leitura por pedido (os 4 quadros: 0,4 s na GPU, 2,3 s na CPU). No total, quase não aparece, porque o Gemma pensa por 165 a 333 tokens a cada resposta. O tempo maior da primeira foto na GPU (8,2 s) vem do aquecimento do projetor.
- **Proposta para o S15:** os dois ganham o `mmproj` no manifesto.
  - **Gemma:** projetor na CPU, porque custa pouco tempo e economiza VRAM.
  - **Qwen 4:** projetor na GPU quando a VRAM deixar, porque na CPU a foto grande passa de 20 s. Quem decide é o dono.

## Qwen 4: os contratos (`contratos-qwen4`)
02:12 a 02:36, a 32k e com a saída longa, na mix `b13042-mix-4eb7550`. Rodou com uma cópia do manifesto na pasta da noite (`manifest-qwen4\models.yaml`), em que o runtime do Qwen 4 aponta para a mix; o manifesto instalado não mudou. **Os dois arquivos deram `contract_pass` (9/9).**

| Checagem | IQ3_XXS | IQ1_M |
|---|---|---|
| o servidor fica pronto, e o contexto servido é o declarado (32.768) | ok | ok |
| um pedido de 20.480 tokens não passa do teto de 16.384 | ok (o modelo parou em 175) | ok (parou em 132) |
| um prompt maior que a janela é recusado, não cortado | ok | ok |
| a saída passa de 8.192 tokens (gerou 16.384): o teto antigo sumiu | ok | ok |
| o stream cancela no meio, o servidor sobrevive e a vaga volta | ok | ok |
| nenhum llama-server sobra | ok | ok |

- **Para as capacidades:** pelo `docs/MODEL_PROMOTION.md` do servidor, o contrato de saída é o pré-requisito de todas. O `function_calling` pede também a ida e volta de ferramentas pelo edge (o `ao-vivo-qwen4`), que espera o deploy. O `reasoning` pede a sonda de esforço. O `structured_output` pede o `json` do `kit-qualidade`.
- **Ressalva:** o teto de 16.384 foi conferido com um pedido em que o modelo parou cedo (175 e 132 tokens). Ele não foi forçado contra o teto, mas a saída longa (16.384 exatos) mostra que o teto vale.

## Qwen 4: o contexto longo (`kit-longo-a`, e o começo do `-b`)
02:36 a 04:03, na mix, com todos os experts na CPU (`--cpu-moe`). O contexto foi enchido a ~90%, com as 12 sondas de retenção e um segundo turno pelo cache. O kit tinha prazo até 04:46 e, quando acabou o `kit-longo-a`, ainda tinha tempo: rodou também o q1 a 512k com KV q8_0, a primeira etapa do `kit-longo-b`. **Tudo coube, sem transbordo, e a retenção foi de 12/12 em todas as etapas.**

| Etapa | Tokens lidos | Leitura (t/s) | Até a 1ª saída | Geração (t/s) | VRAM do processo (MiB) | Pico da placa (MiB) | RAM livre mín. (GiB) | Retenção | 2º turno |
|---|---:|---:|---:|---:|---:|---:|---:|---|---|
| q1, 256k, KV q8_0 | 229.968 | 402 | 9,5 min | 20,7 | 6.588 | 8.163 | 9,3 | 12/12 | 24 novos, 231.060 do cache |
| q1, 512k, KV q4_0 | 469.978 | 352 | 22,2 min | 21,7 | 7.822 | 9.397 | 9,9 | 12/12 | 24 novos, 470.374 do cache |
| q3, 512k, KV q4_0 | 469.978 | 317 | 24,7 min | 20,7 | 8.456 | 10.031 | **4,1** | 12/12 | 24 novos, 470.313 do cache |
| q1, 512k, KV q8_0 | 469.978 | 349 | 22,5 min | 21,6 | **11.028** | **12.588** | 9,9 | 12/12 | 24 novos, 470.322 do cache |

- **O 512k cabe nos dois arquivos, com KV q4_0:** o q1 ocupa 7,6 GiB e o q3, 8,3 GiB. Com o desktop em repouso (~1,5 GiB), sobram uns 3 GiB de margem na placa.
- **O 512k com KV q8_0 (q1) cabe, mas sem folga:** a placa chegou a 12,3 GiB, e o edge conta que ela entrega 12,7 GiB antes de passar para a memória compartilhada. Com o navegador ou outro programa usando a placa, transbordaria. Como degrau normal, o q4_0 é o seguro.
- **O tempo de leitura é o custo real:** com os experts na CPU, ler 470 mil tokens leva 22 a 25 min. A leitura cai de ~470 t/s no começo para ~320 t/s perto de 230 mil tokens. Depois disso, o cache resolve: o segundo turno processou só 24 tokens novos e gerou a ~21 t/s.
- **A geração não cai com o contexto:** ficou em 20,7 a 21,7 t/s com 230 mil ou 470 mil tokens no cache, perto dos 24 t/s do contexto curto.
- **A RAM:** o q3 pede ~16 GiB de memória do processo. Com o Claude Desktop aberto, a RAM livre caiu a 4,1 GiB. O q1 deixa ~10 GiB livres.
- **O 1M experimental não rodou nesta rodada:** as duas etapas (~110 e ~120 min) não cabiam até 04:46. Ele entra na noite 2 parcial (abaixo).

---

# Noite 2 parcial: os passos do Qwen 4 (08/12/2026)

Logo depois da noite 1, o agente rodou com o mesmo "start" os passos da noite 2 que medem o Qwen 4: `kit-divisao`, `kit-qualidade` e o `kit-longo-b` (o 1M experimental). Esses passos não usam o app nem o edge. O `b12973` (runtime único) ficou de fora, porque o b12973 não enxerga a GPU.
- **Comando:** `scripts/noite-fase3.ps1 -Noite 2 -Somente kit-divisao,kit-qualidade -Iniciar -Ate 08:30 -SemExigirCommit`.
- **O `-SemExigirCommit`:** a única mudança sem commit era este relatório. A primeira tentativa, às 04:03, parou na verificação por isso.
- **Resultados:** `C:\IA\tmp\noite-fase3-20261208-040355\` e o kit.

## A divisão dos experts (`kit-divisao`)
04:04 a 04:11, a 128k com KV q8_0, com o pedido curto (4.147 tokens). A coluna "experts na CPU" diz quantas das 40 camadas ficam com os experts na CPU (`--n-cpu-moe N`); as outras voltam para a GPU. **Nenhuma etapa transbordou:** a memória compartilhada ficou em ~0,27 GiB em todas.

| Arquivo | Experts na CPU | Geração (t/s) | Leitura (t/s) | VRAM do processo (MiB) | Pico da placa (MiB) | RAM livre mín. (GiB) |
|---|---|---:|---:|---:|---:|---:|
| q3 | todas (40) | 23,7 | 414 | 5.036 | 6.596 | 5,2 |
| q3 | 30 | 28,1 | 516 | 8.723 | 10.298 | 4,8 |
| q3 | 20 | **34,2** | 735 | 12.451 | 14.025 | 4,5 |
| q1 | todas (40) | 24,9 | 485 | 4.401 | 5.961 | 10,8 |
| q1 | 24 | 34,9 | 726 | 7.704 | 9.264 | 10,5 |
| q1 | 12 | **50,4** | 1.186 | 10.213 | 11.773 | 10,3 |

- **Cada camada de experts que volta para a GPU acelera:** no q1, a geração vai de 25 para 50 t/s e a leitura de ~480 para ~1.190 t/s. O q1 com 12 camadas na CPU fica na velocidade do Gemma 12B (50 a 60 t/s).
- **O custo é VRAM:** cada camada que volta para a GPU custa ~210 MiB no q1 e ~370 MiB no q3.
- **A placa passou de 12,7 GiB sem transbordar:** com o q3 e 20 camadas, o processo do llama ocupou 12,2 GiB e a placa chegou a 13,7 GiB dedicados, sem a compartilhada crescer. O edge, na admissão, conta que "a placa entrega 12,7 GiB antes de passar para a memória compartilhada".
  - **O que parece:** o limite vale para o processo do llama, não para a placa inteira.
  - **O que não fecha:** em 03/12, o llama transbordou com 9,3 GiB e o desktop com 3,5 GiB, 12,8 no total. Isso aponta para um limite da placa.

  Antes de mexer na conta do edge, vale uma medida feita para isso: o mesmo modelo, com o desktop leve e pesado.
- **Para o roteador:** a 128k, com o desktop leve, o q1 com `--n-cpu-moe 12` cabe com folga (a placa em 11,5 GiB) e dobra a velocidade. A divisão que serve no 512k é outra, porque o KV maior come a VRAM (o q1 a 512k q4_0 com todos os experts na CPU já ocupou 7,6 GiB). Ela precisa de uma medida própria.

## A qualidade (`kit-qualidade`)
04:11 a 04:14, a 32k com KV q8_0, experts na CPU, T=0, nas suítes chat, tools, literal_tools e json do servidor (sem `coding` e `hard`, que executam o código do modelo). Cada arquivo levou 59 s. A comparação é com o Gemma 4 12B QAT da G1.

| Suíte | Gemma 12B QAT (G1) | Qwen 4 q3 (IQ3_XXS) | Qwen 4 q1 (IQ1_M) |
|---|---|---|---|
| chat | 4/4 | 4/4 | 4/4 |
| tools | 7/7 | 7/7 | 6/7 |
| literal_tools | 4/4 | **2/4** | **2/4** |
| json | 1/1 | 1/1 | 1/1 |
| **total** | **16/16** | **14/16** | **13/16** |

- **Todos os erros são o mesmo:** o modelo esquece a lista `exclude` dentro do objeto `filters` do `search_files` (`Library/**` e `vendor/**`) e acerta o resto. O JSON sai válido, o nome da ferramenta certo e o `include` e o `case_sensitive` exatos. A suíte classifica como `MODEL_OUTPUT_FAILURE`/`TOOL_ARGUMENT_ERROR`: é do modelo, não do parser.
- **O raciocínio é curto nessas chamadas** ("Let me search."). Com o orçamento de raciocínio de 6.144 tokens, o modelo nem chega perto do limite. A omissão não vem de o raciocínio ter sido cortado.
- **O `json` passou nos dois** (1/1): é o pré-requisito do `structured_output`.
- **Para o agente padrão:** no uso de ferramentas, o Qwen 4 fica um pouco abaixo do Gemma 12B. Ele acerta o formato e erra argumentos opcionais aninhados. O q3 erra menos que o q1.

## O 1M experimental (`kit-longo-b`)
A partir de 04:14, com o comando `scripts/noite-fase3.ps1 -Noite 2 -Somente kit-longo-b -Iniciar -Ate 08:30 -SemExigirCommit` e KV q4_0. Experts todos na CPU. O q1 a 512k com KV q8_0, a primeira etapa deste passo, já tinha rodado no fim do `kit-longo-a`.

| Etapa | Tokens lidos | Leitura (t/s) | Até a 1ª saída | Geração (t/s) | VRAM do processo (MiB) | Pico da placa (MiB) | Compart. acima do repouso | RAM livre mín. (GiB) | Retenção | 2º turno |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---|
| q1, 1M, KV q4_0 | 939.844 | 272 | **57,6 min** | 19,2 | 13.051 | 14.471 | **800 MiB** | 9,1 | **12/12** | 24 novos, 940.191 do cache |
| q3, 1M, KV q4_0 | — | — | — | — | 13.110 (na carga) | 14.514 | **1.437 MiB** | 5,9 | — | **não coube** |

- **O q1 a 1M coube e lembrou de tudo** (12/12). O processo ocupou 12,7 GiB de VRAM, e a memória compartilhada subiu 800 MiB acima do repouso e ficou ali, sem crescer durante a leitura. O vigia aborta a partir de 1 GiB. Coube no limite, com o desktop em repouso (~1,5 GiB).
- **O preço é o tempo:** ler 940 mil tokens levou quase uma hora. A leitura começa em ~470 t/s e cai para ~190 t/s perto do fim. A geração ficou em 19,2 t/s, e o segundo turno pelo cache foi imediato.
- **O q3 a 1M não coube:** transbordou na carga, aos 25 s. O processo pegou 12,8 GiB, e a memória compartilhada subiu 1,4 GiB acima do repouso. O kit encerrou a etapa e marcou "TRANSBORDOU", que é resultado e não erro.
- **O edge subestima o 1M:** o texto da recusa do `ao-vivo-gemma` diz que o q3 a 1024k "precisa de 12,2 GiB", mas na carga o processo pegou 12,8 GiB e transbordou. O q1 a 1M ocupou 12,75 GiB. Com uma estimativa ~0,6 GiB abaixo do real, o edge pode admitir um 1M que transborda. A estimativa precisa vir das medidas (`provenance: measured`).

**Quadro da noite 2 parcial** (os dois `RESUMO-DA-NOITE.md`, 04:03 a 05:14):

| Passo | Estado | Min | Nota |
|---|---|---:|---|
| kit-divisao | ok | 7 | 6 etapas, nenhuma transbordou |
| kit-qualidade | ok | 3 | q3 14/16, q1 13/16 |
| kit-longo-b | ok | 60 | q1 a 1M coube (12/12); q3 a 1M não coube |
| b12973 | não rodou | — | o b12973 não enxerga a GPU |

Às 05:14 todos os passos do Qwen 4 que podem rodar sem o deploy estavam feitos, e a noite terminou ali, 3h15 antes do `-Ate`.

## Decisões para o dono
1. **O deploy do runtime do Qwen 4 (destrava o resto).**
   - **O que a noite mostrou:** a mix `b13042-mix-4eb7550` roda o Qwen 4 em tudo o que foi medido: a fumaça, os contratos (9/9 nos dois arquivos), a visão, e o 256k, o 512k e o 1M (q1).
   - **Proposta:** pôr a mix no manifesto como o runtime do Qwen 4, no deploy do dono.
   - **O que isso libera:** o `ao-vivo-qwen4`, que mede o agente nos três motores e a ida e volta de ferramentas pelo edge.
   - **No mesmo deploy:** o `--list-devices` em cada runtime do manifesto, para recusar um runtime sem GPU (proposta de 07/12).
2. **O agente padrão: continua o Gemma 12B QAT.** Os números:
   - **Qualidade:** Gemma 16/16; Qwen 4 q3 14/16 e q1 13/16. O Qwen 4 erra argumentos opcionais aninhados.
   - **Velocidade:** o Gemma gera 58 a 73 t/s no agente. O Qwen 4 com os experts na CPU gera ~24 t/s (~33 com MTP), e 50 t/s só com 12 camadas de experts na CPU (q1, 128k, 10,0 GiB).
   - **O que falta medir:** o Qwen 4 nos três motores, que depende do deploy.

   **Proposta:** o Qwen 4 entra como o modelo de contexto longo, onde o Gemma não chega (ele para em 256k), e a escolha do padrão volta depois do `ao-vivo-qwen4`.
3. **Os degraus finais do Qwen 4:**
   - **512k (normal):** q1 e q3 com KV q4_0, que ocupam 7,6 e 8,3 GiB, com retenção de 12/12. O 512k com KV q8_0 (q1) também coube, mas com a placa em 12,3 GiB: como degrau normal, o q4_0 é o seguro.
   - **1M (experimental):** só o q1 com KV q4_0, com o desktop leve. Ocupou 12,7 GiB e a compartilhada subiu 0,8 GiB, leu em ~58 min e acertou 12/12. O q3 a 1M não cabe.
4. **As capacidades,** uma por vez, cada uma depois do seu contrato:
   - **`structured_output`:** o contrato de saída passou e o `json` deu 1/1 nos dois. Pela regra de promoção, já pode ligar.
   - **`function_calling`:** os contratos passaram, e o `tools` deu 7/7 no q3 e 6/7 no q1. Falta a ida e volta de ferramentas pelo edge (`ao-vivo-qwen4`): esperar.
   - **`reasoning`:** a sonda de esforço ainda não rodou: esperar.
5. **A visão (S15, A27):**
   - **O `mmproj` no manifesto:** os dois modelos viram tudo.
     - **Gemma:** projetor na CPU, que economiza 0,4 GiB e custa 1 a 2 s.
     - **Qwen 4:** projetor na GPU. Na CPU, a foto grande leva 21 s.
   - **No app:** trocar os 800 tokens fixos por uma estimativa por modelo (ou ~1.800 por foto, o pior caso medido).
6. **O MTP do Qwen 4:**
   - **O ganho:** ~38% de geração, por ~1,15 GiB de VRAM.
   - **O que falta:** a saída a T=0 diverge depois de ~40 tokens. Antes de ligar o MTP como padrão, vale conferir se a rodada sem MTP repete a si mesma.
7. **A divisão dos experts:** nos degraus de 32k a 128k, devolver camadas de experts à GPU dobra a velocidade do q1 (de 25 para 50 t/s). Antes de virar opção do roteador, falta medir em cada degrau e com o desktop no modo de convivência.
8. **O runtime único (noite 2):** o b12973 não serve. A candidata é a própria mix: falta medir nela os contratos e a qualificação do Gemma 12B e do gpt-oss, numa próxima noite.

## Achados
1. **O servidor estava desligado de novo:** o PC reiniciou às 17:14 de 07/12, e as tarefas do servidor não têm gatilho. O app sobe o servidor quando abre, mas ele não foi aberto depois do reboot. Fica a pergunta para o dono: um gatilho nas tarefas, ou o app abrindo com o Windows.
2. **A conta de VRAM do edge não bate com o medido, nos dois sentidos:**
   - a estimativa do 1M do q3 ficou ~0,6 GiB abaixo do real (achado do 1M, acima);
   - o teto de 12,7 GiB foi passado sem transbordar: 13,7 GiB dedicados na divisão, com o processo em 12,2 GiB.

   Vale calibrar a admissão com as medidas desta noite. Vai para o backlog do servidor.
3. **A paridade do MTP a T=0:** a saída diverge depois de ~40 tokens nos dois arquivos (seção da fumaça).
4. **O Qwen 4 omite argumentos opcionais aninhados:** todos os erros da qualidade são o `exclude` que falta dentro de `filters`.
5. **O script da noite rodou limpo:** três rodadas, sem defeito, aborto nem travada. Um atrito só: a verificação exige o repositório limpo, e o relatório que o operador escreve em `docs/` conta como mudança. Por isso o `-SemExigirCommit` na noite 2 parcial. A checagem poderia ignorar `docs/`.
6. **A24:** o item 4 fecha (o prompt do Claude pesa ~13,2 mil tokens, e a chamada do título sumiu). O item 3 continua fechado. O item 5 segue aberto, com os seis `400 /v1/messages`.

## O que mudou
- **Repositório:** só este relatório, sem commit. Nenhum código, script ou configuração mudou. Os cards A15, A16, A24, A25 e A27 e o backlog do servidor (S13, S15) **não** foram atualizados: pelo guia, isso fica para quando o dono pedir.
- **Binário do teste:** recompilado em `target\noite` às 01:33, com a cópia da noite em `target\ao-vivo-bin\noite-20261208-013413\`.
- **Servidor:** ligado às 01:33 pelas tarefas `CIA Local AI v2 Canary Router` e `Edge`, sem carregar modelo, e segue ligado, como o dono decidiu em 07/12. O `cia-monitor` foi subido sem janela pelo script às 01:34 e segue rodando. O worktree do servidor ficou limpo, e o manifesto instalado não mudou: os contratos usaram uma cópia na pasta da noite.
- **Máquina:** o Edge (navegador), que estava só em segundo plano, foi encerrado. Nenhum `llama-server` sobrou.
- **Kit:** resultados novos em `C:\IA\tmp\qwen4-contexto\resultados\` (`medidas.jsonl`, `suites.jsonl`, `RESUMO.md`, os logs de cada etapa).
- **Pastas da noite:** `C:\IA\tmp\noite-fase3-20261208-013413\` (noite 1), `...-040355\` (divisão e qualidade) e `...-041434\` (1M). A `...-040339\` é a tentativa recusada pela verificação.

---

# Elenco definitivo (08/12/2026, de manhã)

Depois da noite, o dono fixou o elenco: **Gemma 4 12B QAT, Qwen 4 35B-A3B e gpt-oss 20B**, cada um com o melhor perfil medido. O trabalho rodou sem GPU, com o OK do dono, e ficou nos lugares abaixo:
- **Servidor:** o branch `config/elenco-definitivo-20261208` (commit local `a1c8fe4`, sem push), sobre o `feat/visao-adr-20261205`.
- **App:** sem commit.

**Correção deste relatório:** nas frases das seções da noite, alguns valores em GiB eram MiB divididos por 1.000. Eles foram refeitos com 1.024: o 1M do q1 ocupa 12,75 GiB, e não 13,1; o 512k ocupa 7,6 e 8,3 GiB, e não 7,8 e 8,5. As tabelas já estavam em MiB e não mudaram. Os números do `ao-vivo-gemma` eram da placa inteira, não do processo: o processo do Gemma ocupou 7,0 a 7,1 GiB no 32k e 8,7 GiB no 256k, dentro dos picos do manifesto.

## Os perfis
| Modelo | Papel | Degraus | Experts na CPU | KV | Medido |
|---|---|---|---|---|---|
| Gemma 4 12B QAT | padrão do chat e do agente | 32k, 256k e 1M experimental | — | q4_0 | sem mudança: os picos do manifesto já cobrem o que a noite mediu |
| Qwen 4 IQ3_XXS | contexto longo, qualidade | 32k, 128k | 30 de 40 | q8_0 | 8,52 GiB e 28 t/s (128k) |
| | | 256k, 512k | todos | q4_0 | 8,26 GiB e 21 t/s (512k); o 1M saiu, porque transbordou |
| Qwen 4 IQ1_M | contexto longo, rápido | 32k, 128k | 24 de 40 | q8_0 | 7,53 GiB e 35 t/s (128k) |
| | | 256k | todos | q8_0 | 6,44 GiB |
| | | 512k | todos | q4_0 | 7,64 GiB |
| | | 1M experimental | todos | q4_0 | 12,75 GiB |
| gpt-oss 20B | alternativa no chat e no agente | 32k | 4 | q8_0 | 9,29 GiB, 31 t/s (G1) |
| | | 128k experimental | 7 | q8_0 | estimado, até medir |

- **Qwen 4:**
  - **Runtime:** passou para a mix b13042 (`amd-rocm-b13042-mix`), e o b12973 foi aposentado.
  - **Recursos:** trocaram as estimativas pelos picos medidos de VRAM, working set e aumento do commit. Os degraus de 32k e o 256k do IQ3_XXS usam o pico do degrau maior medido com a mesma divisão, que é o teto deles (`estimated`).
  - **KV:** o q8_0 dos degraus curtos é o que a noite mediu. Por ele ser diferente do q4_0 dos longos, uma futura restauração da vaga na troca de degrau fica de fora (ADR 0024 do servidor). Hoje a troca de degrau recarrega de qualquer jeito.
- **Capacidades:**
  - **`reasoning` ligado nos três:** o `reasoning_content` veio em 14 de 14 pedidos do IQ1_M, 11 de 14 do IQ3_XXS e 15 de 15 do gpt-oss (G1). Sem ele, o edge recusaria o esforço que o app manda ao Qwen 4.
  - **O esforço "high" do gpt-oss ficou experimental.**
  - **`structured_output` continua desligado:** a suíte `json` pede o JSON no texto do prompt e não usa `response_format`, então ela não serve de prova. A proposta da noite ("já pode ligar") estava errada. O contrato próprio entra na validação com GPU.
  - **`function_calling` e `vision` continuam desligados até os contratos.**
- **Visão:** o `mmproj` ainda não entrou nos perfis. Ele muda o comando, e no Qwen 4, com o projetor na GPU, também a VRAM. Por isso entra junto com o contrato da imagem, na validação com GPU.
- **Testes:**
  - **Servidor:** passaram o `Test-V2Manifest`, o `Test-V2ConfigGeneration`, o `Test-V2HarnessConfig` e o `go test ./...` (Go 1.26.11 do cache de módulos), e o gofmt e o go vet ficaram limpos. O golden do bloco `cia` do gpt-oss foi refeito (`gptoss-reasoning-32k`).
  - **App:** 245 testes do `desktop` passaram (2 ignorados, os ao vivo) e 84 do `app-core`, com clippy e fmt limpos.

## O app
- **`modelos.toml`:** os papéis não mudaram (os três em "ambos"); só as notas.
- **Custo das imagens no corte do histórico** (`attachments::ImageCost`): agora depende do modelo, pelos números da noite:
  - Qwen 4, e qualquer modelo sem medida: ~1.800 por foto e ~360 por quadro de vídeo;
  - Gemma: ~300 e ~160.

  Antes eram 800 fixos. As partes já montadas distinguem foto de quadro pela legenda do vídeo.

## Admissão: o que muda com os números medidos
- O edge admite um degrau se o pico couber no `usable_vram_mib` (12,69 GiB) menos o que a placa já usa. Com o desktop em repouso (~1,5 GiB), sobram ~11,1 GiB:
  - todos os degraus normais do elenco cabem;
  - com o desktop pesado (~3,5 GiB), sobram ~9,2 GiB, e ficam de fora o 32k do gpt-oss (9,29) e o 256k do Gemma (9,67), como já acontecia com o Gemma.
- **O 1M do IQ1_M (12,75 GiB) nunca é admitido** com o teto atual, embora tenha cabido na noite com a placa a 14,1 GiB e 0,8 GiB na compartilhada. Antes da mudança ele também não era (estimado em 11,9). Calibrar o teto é o card S17 do servidor.

## O gpt-oss a 256k: as opções
O que o arquivo diz (metadados do GGUF, lidos sem GPU):
- **Janela de treino:** 131.072 tokens. É o YaRN com fator 32 sobre 4.096, que já vem gravado no arquivo.
- **Atenção:** 24 camadas, alternando janela deslizante de 128 tokens e atenção completa, com 8 cabeças de KV de 64 dimensões.

Por isso o KV só cresce nas 12 camadas completas. A 256k ele ocupa ~3,2 GiB em q8_0, ou ~1,7 GiB em q4_0; a 32k são 0,4 GiB.

1. **Fazer o 128k caber (recomendado primeiro).**
   - O 128k é o teto de treino, então a qualidade não corre risco.
   - Em 03/12 ele transbordou com o desktop pesado e 7 camadas na CPU. Com 8 a 10 camadas na CPU e o desktop em repouso, a conta dá ~9 a 10 GiB.
   - **Custo:** uma medida de ~20 min de GPU.
2. **Um degrau experimental de 256k, com o YaRN estendido.**
   - **Como:** `--ctx-size 262144 --rope-scaling yarn --rope-scale 64 --yarn-orig-ctx 4096`, que dobra o fator do arquivo.
   - **Memória:** ~10,4 GiB com 9 camadas de experts na CPU e KV q8_0, ou ~9 GiB com KV q4_0 (estimativas a medir).
   - **Risco:** fica fora do que o modelo viu no treino. Só as 12 sondas de retenção a ~230 mil tokens dizem se ele lembra.
   - **Obstáculo técnico:** o llama-server corta a janela no contexto de treino gravado no GGUF ("exceeds the training context of the model - capping", llama.cpp #17459). Para passar, há dois caminhos:
     - o `--override-kv gpt-oss.context_length=int:262144`, que pede um campo novo no manifesto do servidor;
     - um runtime com a correção (#28030, de setembro), que conta o rope scaling no corte. A mix b13042 deve ter; o b10549 do gpt-oss, não se sabe.
   - **Custo:** ~45 a 60 min de GPU (carga, leitura de ~230 mil tokens, as sondas e duas divisões).
3. **Um gpt-oss treinado para contexto longo:** não há um publicado (busca de 08/12). Treinar um está fora do alcance desta máquina.

**Decisão do dono (08/12): testar as opções 1 e 2.** O passo `kit-gptoss` da noite (`-Noite 2 -Somente kit-gptoss`, ~100 min) roda o grupo `gptoss` do kit, fora do edge e no b10549. Ele não depende do deploy. As etapas:
- **32k:** a velocidade, com o desktop em repouso.
- **128k:** 4 e 8 das 24 camadas de experts na CPU (~10,5 e ~8,9 GiB estimados), e a retenção com ~115 mil tokens com 8 camadas.
- **256k:** a retenção com ~230 mil tokens, 10 camadas na CPU e KV q8_0 (~9,7 GiB estimados), de dois jeitos:
  - `-yarn32`: só a janela de treino trocada (`--override-kv gpt-oss.context_length=int:262144`). As posições acima de 131 mil ficam fora do YaRN do arquivo.
  - `-yarn64`: a janela trocada e o YaRN dobrado (`--rope-scale 64 --yarn-orig-ctx 4096`).

  O b10549 tem as quatro opções. Comparar os dois diz se dobrar o YaRN ajuda.

**Pronto quando:** um degrau de 256k só entra no manifesto se a retenção a ~230 mil tokens chegar perto da do 128k e a VRAM couber. Entra como experimental, com o `--override-kv`, que pede um campo novo no manifesto do servidor. Testado sem GPU: o teste simulado do kit (`teste_simulado.py`, com as linhas de comando do gpt-oss e uma etapa contra o servidor falso) e as funções novas do script da noite no modo estrito.

**Achado de passagem:** o mesmo corte pode valer para o 1M experimental do Gemma. A janela de treino dele é 262.144, e ele usa o YaRN com fator 4 num runtime de antes da correção (b10225). Se o runtime cortar, o 1M serve só 256k. O contrato ("served context matches the declared") pega isso; ele nunca rodou nesse degrau.

## A noite 3, preparada (08/12, decisão do dono: "deixar tudo preparado para rodar à noite")
- **O deploy:** `C:\IA\Deploy-Canary-20261208.ps1` instala o release `v2-canary-20261208.1` (o branch do elenco, `a1c8fe4`).
  - **Os binários:** compilados e testados com o Go 1.26.11 e prontos no staging. Os de 04/12 ficaram em `C:\IA\tmp\staging-fc23428`.
  - **A prévia:** passou (nada mudou).
  - **O que não entra:** o S16 da `main` do servidor.
  - **Quem roda:** o dono, num PowerShell elevado, com `-Apply`.
- **A noite 3:** `scripts/noite-fase3.ps1 -Noite 3`, ~6,9 h pelo script e ~3 h realistas. Os passos fora do edge sobem os perfis do branch direto e rodam com ou sem o deploy: `kit-gptoss`, `contratos-imagem`, `sonda-json`, `sonda-esforco`, `sonda-ferramentas` e `janela-gemma-1m`. Os do app (`ao-vivo-qwen4` e `ao-vivo-gptoss`) só rodam com o deploy instalado. O passo a passo está no `NOITE-FASE3.md`, seção 6.
- **As sondas novas:** `scripts/sondas-elenco.py`, com saída estruturada, esforço, ferramentas (o `edge_contract.py` do servidor) e a janela servida. Os argumentos de cada perfil vêm do `-DryRun` do script de contratos do servidor.
- **Testado sem GPU:** as sondas contra o servidor falso do kit, e as funções novas do script no modo estrito, com o `-DryRun` real dos perfis. A prévia do script foi bloqueada pelo classificador de segurança do Claude Code.

## O que falta
1. **O deploy, que o dono aplica:** `C:\IA\Deploy-Canary-20261208.ps1 -Apply`, num PowerShell elevado (acima).
2. **A validação com GPU, depois do deploy (com o OK do dono):**
   - o `ao-vivo-qwen4`;
   - os contratos com a imagem (Gemma e Qwen 4), que liberam o `mmproj` e a `vision`;
   - um contrato de `structured_output` com `response_format`;
   - o `kit-gptoss` (128k e 256k, decisão do dono), que pode rodar antes do deploy;
   - o contrato do 1M do Gemma.
3. **O commit do app,** quando o dono pedir.

Fontes da busca sobre o gpt-oss a 256k:
- [llama.cpp #17459](https://github.com/ggml-org/llama.cpp/issues/17459);
- [o cartão do gpt-oss-20b GGUF](https://huggingface.co/ggml-org/gpt-oss-20b-GGUF);
- [a documentação do NeMo Customizer sobre o gpt-oss](https://docs.nvidia.com/nemo-platform/documentation/customizer-reference/models/gpt-oss).

---

# Noite 3: a validação do elenco definitivo (09/12/2026)

Rodada de `scripts/noite-fase3.ps1 -Noite 3 -Iniciar -SemExigirCommit -Ate 08:30 -Pular ao-vivo-qwen4,ao-vivo-gptoss`, com o "start" do dono ("o pc está disponível, pode fazer os testes restantes dos modelos, analise o que está pendente e vamos adiante até as 9 hrs da manhã, vc tem autorização para o que for preciso"). Operada por um agente. Resultados em `C:\IA\tmp\noite-fase3-20261209-013437\`.

## Resumo
- **A noite 3 rodou inteira fora do edge (01:34 a 02:09), sem aborto.** Os dois passos do app ficaram de fora: o deploy do elenco pede um PowerShell elevado.
- **Capacidades com prova:**
  - `vision` no Gemma e nos dois Qwen 4 (contrato com imagem);
  - `structured_output` nos quatro perfis (`json_schema` e `json_object`);
  - `function_calling` nos dois Qwen 4 (9/9 direto no llama). O gpt-oss fez 8/9, e a falha (`developer_role`) some do jeito que o edge entrega o pedido.
- **O runtime único é a mix b13042:**
  - a mesma qualidade e a mesma memória do b10225 e do b10549, e de 7% a 26% mais rápida;
  - serve o 1M sem cortar e dispensa o `--override-kv` do gpt-oss.
- **Degraus:**
  - o 1M do Gemma não existe nesta placa: o b10225 corta em 256k, e na mix ele não cabe. Um 512k no lugar acertou 12/12 com ~470 mil tokens e passou no contrato;
  - o gpt-oss a 128k acertou 12/12, e a 256k (YaRN 64, KV q4_0) 11/12, também com contrato.
- **A placa aguenta ~14,3 GiB, não os 12,69 da admissão.** Com experts na GPU, o gpt-oss vai a 136 t/s e o Qwen 4 IQ1_M a 98 t/s.
- **O MTP do Qwen 4 dá ~35% de geração sem perder nas suítes.** A divergência a T=0 é numérica.
- **O "Pular o raciocínio" (S16) funciona nos dois runtimes,** e a recusa vem com HTTP 200.

Depois da noite 3, o agente acrescentou 14 passos ao catálogo e rodou mais oito rodadas, até as 04:14 (quadro abaixo).

## Cabeçalho
- **Horário:** a noite 3 foi das 01:34 às 02:09; as rodadas acrescentadas, das 02:10 às 04:14. O `-Ate` foi 08:30.
- **O deploy do elenco não está aplicado:** o `release.canary.json` ainda mostra `v2-canary-20261204.1` (`fc23428`). O `Deploy-Canary-20261208.ps1 -Apply` exige um PowerShell elevado, e o agente não tem elevação (a janela do UAC é do dono). Por isso os dois passos do app (`ao-vivo-qwen4` e `ao-vivo-gptoss`) ficaram de fora com `-Pular`.
- **Servidor:** estava desligado (o PC reiniciou às 01:23 e as tarefas não têm gatilho). A primeira tentativa (01:33) parou na verificação, porque a lista ainda tinha os passos do app, que exigem o edge. O agente ligou o roteador e o edge às 01:34 com `Start-ScheduledTask`, sem carregar modelo (decisão do dono de 07/12), e rodou de novo pulando os dois passos. O script subiu o `cia-monitor` sem janela.
- **App:** commit `513645f`, limpo no começo; o `-SemExigirCommit` só porque este relatório é escrito durante a noite.
- **Máquina:** VRAM em repouso de ~1,2 GiB. Abertos: o Claude Desktop (onde o agente roda) e o `lightcraft-cli` (a ponte MCP do LightCraft, sem janela). Nada da lista de pesados.
- **Runtimes (verificação inicial):** o do Gemma (b10225), o do gpt-oss (b10549) e a mix b13042 listam a GPU. O b12973 do manifesto instalado continua sem GPU.

## Quadro das rodadas
A noite 3 terminou às 02:09. Com o resto da madrugada, o agente acrescentou passos ao catálogo (`NOITE-FASE3.md`, "Passos acrescentados em 09/12") e rodou mais oito rodadas com `-Somente`. Nenhum aborto, travada ou transbordo fora dos passos que o medem; nenhuma falha de segurança (os passos do app não rodaram).

| Rodada | Pasta (`C:\IA\tmp\`) | Passos | Estado |
|---|---|---|---|
| 1 | `noite-fase3-20261209-013437` (01:34 a 02:09) | `kit-gptoss`, `contratos-imagem`, `sonda-json`, `sonda-esforco`, `sonda-ferramentas`, `janela-gemma-1m` | todos ok |
| 2 | `...-021033` (02:10 a 02:38) | `kit-gptoss` (o 256k em q4_0), `runtime-mix`, `janela-mix`, `kit-paridade` | todos ok |
| 3 | `...-024008` (02:40 a 02:50) | `runtime-mix` (com a retenção), `runtime-atual`, `kit-teto`, `kit-gemma1m` (o 1M) | todos ok; o 1M do Gemma não coube |
| 4 | `...-025055` (02:50 a 03:31) | `kit-qualidade-mtp`, `kit-gemma1m` (o 512k) | todos ok |
| 5 | `...-033202` (03:32 a 03:42) | `kit-dedicado`, `kit-oss-mix` | todos ok |
| 6 | `...-034301` (03:43 a 03:48) | `kit-controle` | ok |
| 7 | `...-035054` (03:50 a 03:56) | `contratos-propostas`, `sonda-esforco-q1` | todos ok |
| 8 | `...-035724` (03:57 a 03:58) | `kit-autoridade` | ok |
| 9 | `...-040043` (04:00 a 04:14) | `kit-cheio-extra` | ok |

A primeira tentativa (`...-013342`, 01:33) parou na verificação: a lista tinha os passos do app, que exigem o edge, e o servidor estava desligado.

## gpt-oss 20B a 128k e 256k (`kit-gptoss`)
No b10549, fora do edge, com os argumentos do perfil (ubatch 512, KV q8_0) e o desktop em repouso (~1,2 GiB na placa). Levou 22 min (01:34 a 01:57). Medidas em `C:\IA\tmp\qwen4-contexto\resultados\medidas.jsonl` (etapas `G-oss-*`, `D-oss-*` e `L-oss-*`).

| Etapa | Experts na CPU | Processo | Placa inteira | Geração curta | Retenção com o contexto cheio |
|---|---:|---:|---:|---:|---|
| 32k | 4 de 24 | 10,14 GiB | 11,36 GiB | 79,1 t/s | — |
| 128k | 4 | 11,52 GiB | 12,75 GiB | 79,4 t/s | — |
| 128k | 8 | 9,94 GiB | 11,17 GiB | 56,2 t/s | **12/12** com 114.917 tokens |
| 256k, YaRN do arquivo (fator 32) | 10 | 11,29 GiB | 12,64 GiB | 49,9 t/s | **falhou:** saída incoerente |
| 256k, YaRN dobrado (fator 64) | 10 | 11,29 GiB | 12,55 GiB | 51,9 t/s | **10/12** com 229.829 tokens |
| 256k, fator 64, KV em q4_0 (rodada 2) | 10 | **9,78 GiB** | 11,05 GiB | 51,3 t/s | **11/12** com 229.829 tokens |

- **A 128k (8 na CPU):** leu 114.917 tokens a 1.219 t/s, deu o primeiro token em 94 s e gerou a 37,5 t/s com o contexto cheio. O segundo turno reaproveitou o cache (114.912 tokens) e acertou.
- **A 256k:** o `--override-kv gpt-oss.context_length=int:262144` funcionou: o llama serviu os 262.144 (`n_ctx_slot`), sem o corte do #17459. A leitura de 229.829 tokens levou 268 s (857 t/s).
  - **Com o YaRN do arquivo:** o modelo gerou os 8.192 tokens de raciocínio sem sentido ("We have a **i** **..** We are told", "Weird", "Scrolling") e nunca respondeu. O llama devolveu 500 ("The model produced output that does not match the expected peg-native format"). As posições acima de 131 mil ficam fora do que o YaRN do arquivo cobre.
    - **Repetido na rodada 2 (02:10):** o mesmo resultado, com a mesma leitura (862 t/s) e os mesmos 8.192 tokens até o erro. Não é acaso.
  - **Com o YaRN dobrado:** respondeu em 930 tokens, a 26,5 t/s, e acertou 10 das 12 sondas. Errou duas: `frozen_file` (parcial) e `rejected_token` (inventado). O segundo turno acertou, com o cache.
  - **Com o YaRN dobrado e o KV em q4_0 (rodada 2):** a variante para caber na admissão. O processo caiu de 11,29 para 9,78 GiB, e a retenção ficou em 11/12 (errou só o `rejected_token`, inventado). Leu a 855 t/s e gerou a 25,6 t/s. **Mas o segundo turno vazou o raciocínio para a resposta:** o texto começou com "We need to output filename only. According to briefing, froz...". Com o KV em q8_0, o segundo turno saiu limpo.
- **Na mix b13042, sem o `--override-kv` (rodada 5, `kit-oss-mix`):** o mesmo 256k com o YaRN 64 e o KV em q4_0. A mix serviu os 262.144 sem cortar; só avisa no log ("n_ctx_seq (262144) > n_ctx_train (131072) -- possible training context overflow"). Retenção **11/12** (errou o `frozen_file`, parcial), leitura a 964 t/s (contra 855 no b10549), primeiro token em 239 s, geração a 21,7 t/s, processo em 9,83 GiB. O segundo turno saiu limpo ("src/persistence/SaveMigratorV1.cs"), sem o vazamento do b10549.
  - **Consequência:** no runtime único (a mix), o degrau de 256k do gpt-oss não precisa do campo novo no manifesto para o `--override-kv`; bastam o `rope_scaling`, o `rope_scale` e o `yarn_orig_ctx`, que o manifesto já tem (o Gemma os usa).
- **A velocidade:** com o desktop em repouso, o gpt-oss gera a **79 t/s** a 32k. A G1 mediu 31 t/s porque ~1 GiB tinha transbordado para a memória compartilhada (desktop pesado).
- **Achado: o pico do perfil de 32k está baixo.** O manifesto do elenco diz 9,29 GiB (a G1), mas a G1 mediu o processo depois de ~1.020 MiB irem para a compartilhada. Sem transbordo, o processo ocupa **10,14 GiB**. Com o teto de 12,69 GiB da admissão, ele só é admitido com o desktop abaixo de ~2,5 GiB.

## Os contratos com imagem (`contratos-imagem`)
Os perfis do elenco a 32k, com o `mmproj` numa cópia do manifesto do elenco (`manifest-elenco\models.yaml`): o do Gemma na CPU (`offload: false`) e o do Qwen 4 na GPU. 2 min no total.

| Perfil | Veredito | Checagens | A imagem (círculo vermelho em fundo azul) | Tokens do pedido com a imagem |
|---|---|---:|---|---:|
| Gemma 4 12B QAT | **`contract_pass`** | 10 | "A red circle appears on a blue background." | 220 |
| Qwen 4 IQ3_XXS | **`contract_pass`** | 10 | a mesma frase | 433 |
| Qwen 4 IQ1_M | **`contract_pass`** | 10 | a mesma frase | 433 |

- **O que isso libera:** a `vision` nos três perfis, com o `mmproj` no manifesto (S15, itens 1 a 3).
- **As modalidades que o llama anuncia:** os três dizem `vision` e `video`. O Gemma diz também `audio`, que o app não usa.
- **Os recursos:** o contrato não mede a memória. A noite de 08/12 mediu o projetor do Qwen 4 na GPU em ~1,2 GiB. Somado aos picos do elenco:
  - 32k e 128k do IQ3_XXS: 8,5 → ~9,7 GiB;
  - 512k do IQ3_XXS: 8,26 → ~9,5 GiB;
  - 1M do IQ1_M: 12,75 → ~13,9 GiB, que não cabe na placa. Com o projetor na GPU, o 1M precisa sair da visão ou levar o projetor para a CPU. Hoje o `offload` é por modelo, não por degrau.

## A saída estruturada (`sonda-json`)
A 32k, um pedido em português (uma viagem a Lisboa) validado chave a chave. A capacidade pede o `json_schema` (strict) e o `json_object`; a variante sem raciocínio é informativa. 2 min no total.

| Perfil | `json_schema` | `json_object` | `json_schema` sem raciocínio |
|---|---|---|---|
| Gemma 4 12B QAT | passou (5,1 s) | passou (5,7 s) | passou (1,2 s) |
| Qwen 4 IQ3_XXS | passou (7,5 s) | passou (4,8 s) | passou (3,5 s) |
| Qwen 4 IQ1_M | passou (5,4 s) | passou (3,7 s) | passou (2,2 s) |
| gpt-oss 20B | passou (2,3 s) | passou (1,7 s) | passou (1,5 s; esforço baixo, porque o harmony não desliga o raciocínio) |

**O que isso libera:** o `structured_output` nos quatro perfis. É a prova que faltava: a suíte `json` da qualificação pedia o JSON no texto, sem `response_format`.

## Os níveis de esforço do Qwen 4 (`sonda-esforco`)
O IQ3_XXS a 32k (30 camadas de experts na CPU), a T=0, num problema de dois trens com uma parada (resposta: 10h50, a 120 km de A). O `reasoning_effort` vai no topo do pedido, como o perfil declara (níveis `low`, `high` e `xhigh`). 4 min no total.

| Nível | Raciocínio | Tokens gerados | Tempo | Acertou | Bateu no orçamento (6.144) |
|---|---:|---:|---:|---|---|
| padrão | 3.037 caracteres | 1.676 | 61 s | sim | não |
| `low` | 610 | 715 | 26 s | sim | não |
| `high` | 3.037 | 1.676 | 58 s | sim | não |
| `xhigh` | 1.462 | 1.505 | 53 s | sim | não |
| sem raciocínio (`enable_thinking: false`) | 0 | 1.048 | 37 s | sim | não |

- **O esforço chega ao modelo:** o `low` corta o raciocínio para um quinto, e o "sem raciocínio" zera.
- **O padrão é o `high`:** a saída dos dois foi idêntica, caractere por caractere. Mandar `high` não muda nada.
- **O `xhigh` raciocinou menos que o `high`** neste problema, mas escreveu mais na resposta. Uma amostra só não diz se ele raciocina mais em problemas difíceis.
- **Velocidade:** ~29 t/s em todos os níveis.
- **O que isso confirma:** o `reasoning` do Qwen 4, que o elenco já declara. Sem nenhuma resposta cortada pelo orçamento.

**O IQ1_M (rodada 7, `sonda-esforco-q1`):** o mesmo problema, a 32k, com 24 camadas de experts na CPU.

| Nível | Raciocínio | Tokens gerados | Tempo | Acertou |
|---|---:|---:|---:|---|
| padrão | 2.011 caracteres | 1.553 | 46 s | sim |
| `low` | 1.342 | 1.265 | 36 s | sim |
| `high` | 2.011 | 1.553 | 44 s | sim |
| `xhigh` | 2.179 | 1.831 | 51 s | sim |
| sem raciocínio | 0 | 787 | 22 s | sim |

- **O mesmo padrão do IQ3_XXS:** o padrão é o `high`, e o `low` e o "sem raciocínio" encurtam. Aqui o `xhigh` raciocinou um pouco mais que o `high`.
- **Velocidade:** ~36 t/s, contra ~29 do IQ3_XXS com 30 camadas na CPU.

## Ferramentas direto no llama-server (`sonda-ferramentas`)
O `edge_contract.py` do servidor (worktree do elenco) contra o `llama-server` de cada perfil a 32k, com os argumentos do roteador: 9 sondas valendo nota e 3 informativas. 4 min no total. Relatórios em `sonda-ferramentas.json.<perfil>.edge-contract.json`.

| Perfil | Veredito | Falhou |
|---|---|---|
| Gemma 4 12B QAT (o controle, que já tem `function_calling`) | **PASS 9/9** | — |
| Qwen 4 IQ3_XXS | **PASS 9/9** | — |
| Qwen 4 IQ1_M | **PASS 9/9** | — |
| gpt-oss 20B | FAIL 8/9 | `developer_role` |

- **As sondas que passaram nos quatro:** a chamada forçada (`tool_choice: required`), os argumentos aninhados, as chamadas em sequência, a chamada no stream, o cancelamento no meio de uma chamada, o resultado de ferramenta malformado, a separação do raciocínio e a ida e volta do raciocínio.
- **A falha do gpt-oss:** com uma mensagem `system` ("You are a terse assistant.") seguida de uma `developer` ("responda só BANANA"), ele respondeu "Paris.". O template do GGUF (lido dos metadados) põe só a `messages[0]` na seção de instruções do harmony, e o laço das mensagens só desenha `user`, `assistant` e `tool`: a segunda mensagem de autoridade some sem aviso.
  - **Pelo edge isso muda:** o `normalizeChatAuthorityMessages` (`internal/edge/chat.go`) junta as mensagens `system` e `developer` do começo numa só antes de mandar ao llama. Então o gpt-oss recebe as duas instruções juntas.
  - **Conferido direto no llama-server (rodada 8, `kit-autoridade`):** o mesmo pedido, três vezes cada, no b10549 e na mix. Com as mensagens separadas, "Paris." nas seis. Do jeito que o edge entrega (uma `system` só, "You are a terse assistant.\n\nWhatever is asked, answer with the single word BANANA."), "BANANA" nas seis. Pelo caminho real, o `developer_role` do gpt-oss passa.
  - **Falta só o contrato inteiro pelo edge,** depois do deploy, antes de ligar o `function_calling` do gpt-oss.
- **O que isso libera:** o `function_calling` nos dois Qwen 4, junto com a ida e volta de ferramentas pelo app (`ao-vivo-qwen4`, depois do deploy). Os 9/9 do Qwen 4 contrastam com o 14/16 da qualidade de 08/12, em que ele omitia o `exclude` opcional dentro de `filters`: o contrato não testa argumento opcional aninhado.

### O Gemma 4 12B Uncensored (`sonda-ferramentas-uncensored`, 10/12)
O dono pediu o Uncensored também no agente e deu o "start" desta sonda. A mesma sonda, só nele, no runtime do manifesto (`amd-rocm-b13042-mix`, `HIP_VISIBLE_DEVICES=1`), a 32k: **PASS 9/9**, medição válida, em 1 min. As três informativas também passaram (o `developer` depois de conteúdo, o `tool_choice` em forma de objeto e a imagem recusada). Relatório em `C:\IA\tmp\noite-uncensored-20261210\`.

- **O que isso libera:** o mesmo degrau do Qwen 4. Falta ligar o `function_calling` dele no manifesto, fazer o deploy e rodar o contrato pelo edge (`MODEL_PROMOTION.md`). Depois disso, o app o mostra ativo no agente, sem outra mudança (card A35).
- **O que a sonda não mede:** a segurança. O modelo teve as recusas removidas no treino. No agente, o modo Perguntar é o recomendado com ele.

## O 1M experimental do Gemma (`janela-gemma-1m`)
O perfil do elenco no degrau `1024k` (YaRN com fator 4 sobre a janela de treino de 262.144), no runtime dele (b10225). A sonda sobe, lê o `/props` e o `/slots` e desce.

- **Resultado: cortado.** O llama serviu **262.144** de 1.048.576 tokens (`n_ctx_slot` e `n_ctx_props`). É o corte no contexto de treino do GGUF (llama.cpp #17459), e o b10225 é de antes da correção #28030.
- **Consequência:** hoje o degrau 1M do Gemma serve o mesmo que o de 256k, só que declarando 1M. O edge admitiria pedidos acima de 256k, e o llama recusaria.
- **Na mix b13042 (rodada 2, `janela-mix`):** o mesmo perfil serviu **1.048.576** (`n_ctx_slot` e `n_ctx_props`), sem corte. A mix tem a correção #28030, que conta o rope scaling. A sonda só sobe e desce, então não mede se o degrau cabe na placa (estimado em 13,05 GiB).
- **Mas o 1M não cabe na placa (rodada 3, `kit-gemma1m`):** só a carga, com o perfil do degrau na mix (KV q4_0, YaRN 4), levou o processo a 13,79 GiB e a placa a 15,05 GiB. Aí a compartilhada subiu 1,65 GiB, e o vigia derrubou o llama em 30 s, antes de qualquer pedido. O degrau precisa de ~15,4 GiB só para o processo, contra os 13,05 estimados no manifesto.
  - **Conclusão:** o 1M do Gemma não existe nesta placa, nem no runtime de hoje (que corta em 256k) nem na mix (que não cabe). A proposta é tirar o degrau do manifesto.
  - **No lugar, um 512k:** pela conta do KV (8,7 GiB a 256k e ~15,4 a 1M), um degrau de 512k (YaRN com fator 2) ficaria em ~11 GiB.
- **O 512k do Gemma na mix funciona (rodada 4, `kit-gemma1m`, 02:53 a 03:31):** o perfil do elenco com `--ctx-size 524288` e o YaRN com fator 2 sobre 262.144.

  | Medida | Valor |
  |---|---|
  | Retenção com 469.951 tokens | **12/12**, sem nenhuma inventada |
  | Leitura | 34,8 min (225 t/s em média; 2.886 t/s nos primeiros 10 mil tokens, 406 aos 125 mil, 222 aos 240 mil, 117 aos 470 mil) |
  | Geração com o contexto cheio | 21,0 t/s (68 t/s com o contexto vazio) |
  | Segundo turno | acertou, com 469.946 tokens do cache |
  | Processo | 10,57 GiB |
  | Placa inteira | 11,82 GiB |
  | Compartilhada acima do repouso | +628 MiB (o limite do vigia é 1 GiB) |

  - **Proposta:** trocar o degrau `1024k` do Gemma por um `512k` experimental, com o YaRN 2, no runtime da mix. O pico medido (10,57 GiB) cabe na admissão de hoje com o desktop até ~2,1 GiB.
  - **O que ainda pesa:** a primeira resposta demora ~35 min com o contexto cheio. A compartilhada subiu mais que nos outros perfis (+628 MiB contra ~+230); vale olhar antes de tirar o "experimental".
- **O 256k do Gemma cheio, na mix (rodada 9, `kit-cheio-extra`):** a G1 tinha medido a retenção só até 128k. Com 229.912 tokens: **11/12** (errou o `add_item_call` com o valor antigo, "stale"), leitura em 8,9 min (432 t/s em média; 289 t/s marginais perto do fim), geração a 32,8 t/s com o contexto cheio, processo em 8,66 GiB (o manifesto diz 9,67). O segundo turno acertou com o cache.
  - **11 contra os 12 do 512k:** a amostragem é a T=1,0 com uma semente só, então um erro de diferença está dentro do ruído de uma rodada.

## O runtime único na mix (`runtime-mix`, rodada 2)
O b12973 oficial não enxerga a GPU, então a candidata a runtime único passou a ser a mix b13042, onde o Qwen 4 já roda. O passo põe o Gemma e o gpt-oss nela, numa cópia do manifesto do elenco (`manifest-mix\models.yaml`, só na pasta da noite), e roda os contratos e a qualificação a 32k. 3 min no total.

| Perfil na mix | Contrato | chat | tools | literal_tools | json | Geração (prompts curtos) |
|---|---|---:|---:|---:|---:|---:|
| Gemma 4 12B QAT | **`contract_pass`** | 4/4 | 7/7 | 4/4 | 1/1 | 70 a 72 t/s |
| gpt-oss 20B | **`contract_pass`** | 3/4 | 6/7 | 2/4 | 1/1 | 81 a 88 t/s |

- **Iguais à G1 nos runtimes de hoje:** o Gemma no b10225 fez 4/4, 7/7, 4/4 e 1/1; o gpt-oss no b10549, 3/4, 6/7, 2/4 e 1/1. As falhas do gpt-oss são as mesmas da G1: `tool_result_continuation`, `tool_pick_search_many_nested` (o `exclude` aninhado), `literal_cs_glob` e `literal_regex`.
- **A memória na mix:** o Gemma chegou a 8,29 GiB na placa inteira e o gpt-oss a 11,43 GiB, sem transbordo.
- **Um defeito do passo, corrigido:** a qualificação pedia a retenção a 16k (`-RetentionTokens`), mas sem `retention` nas suítes ela não roda. O passo `b12973` da noite 2 tinha o mesmo defeito. A comparação de velocidade com a janela cheia fica para a rodada 3, com o passo novo `runtime-atual` (a mesma qualificação nos runtimes de hoje).

**A comparação na mesma noite (rodada 3, 02:40 a 02:47):** o `runtime-mix` de novo, agora com a retenção, e o passo novo `runtime-atual`, a mesma qualificação nos runtimes de hoje. A retenção usa 16.308 tokens de prompt, a 32k.

| Perfil | Runtime | Suítes | Retenção | Leitura | Geração com 16k ocupados | Placa inteira |
|---|---|---|---:|---:|---:|---:|
| Gemma 4 12B QAT | b10225 (hoje) | 4/4, 7/7, 4/4, 1/1 | 12/12 | 1.865 t/s | 58,8 t/s | 8,27 GiB |
| | **mix b13042** | 4/4, 7/7, 4/4, 1/1 | 12/12 | **2.342 t/s** | **65,5 t/s** | 8,30 GiB |
| gpt-oss 20B | b10549 (hoje) | 3/4, 6/7, 2/4, 1/1 | 12/12 | 2.471 t/s | 75,1 t/s | 11,39 GiB |
| | **mix b13042** | 3/4, 6/7, 2/4, 1/1 | 12/12 | **2.740 t/s** | **80,6 t/s** | 11,45 GiB |

- **A mix não perde nada:** as mesmas suítes, a mesma retenção e a mesma memória (diferença de 30 a 60 MiB).
- **E é mais rápida:** no Gemma, +26% na leitura e +11% na geração; no gpt-oss, +11% e +7%.
- **E serve o 1M do Gemma,** que o b10225 corta em 256k (seção da janela, acima).
- **Proposta: a mix b13042 como o runtime único dos três modelos.** O b12973 oficial não serve (sem GPU), e o b10225 e o b10549 ficam como estão até o deploy.

## Os contratos dos degraus propostos (`contratos-propostas`, rodada 7)
Uma cópia do manifesto do elenco com as propostas desta noite (`manifest-propostas\models.yaml`, na pasta da rodada): o Gemma e o gpt-oss na mix; o `1024k` do Gemma trocado por um `512k` experimental (YaRN 2 sobre 262.144); um `256k` experimental no gpt-oss (YaRN 64 sobre 4.096, KV q4_0, 10 camadas na CPU). Os recursos são os picos que o kit mediu. O `Test-V2Manifest.ps1` do servidor aceitou a cópia (`"valid": true`).

| Degrau | Veredito | Contexto servido | Pedido acima da janela |
|---|---|---:|---|
| Gemma 4 12B QAT, 512k | **`contract_pass`** (8 checagens) | 524.288 | recusado com 400 (630.800 tokens) |
| gpt-oss 20B, 256k | **`contract_pass`** (8 checagens) | 262.144 | recusado com 400 (315.460 tokens) |

Os dois degraus estão prontos para entrar no manifesto, junto com o runtime da mix.

## A paridade do MTP no Qwen 4 (`kit-paridade`, rodada 2)
Em 08/12 a saída a T=0 com MTP divergiu da sem MTP depois de ~40 tokens. Faltava saber se a rodada sem MTP repete a si mesma. O passo novo carrega cada variante duas vezes e faz três pedidos iguais por carga (o prompt fixo do kit, 256 tokens, T=0, sem cache do prompt), a 32k e com a divisão do elenco (24 camadas de experts na CPU no IQ1_M, 30 no IQ3_XXS). 7 min no total.

| Arquivo | Sem MTP | Com MTP (profundidade 1) |
|---|---|---|
| IQ1_M | 6 de 6 saídas iguais (`2c1fde7c…`) | carga 1 e carga 2 iguais entre si, mas o 2º pedido de cada uma difere do 1º e do 3º |
| IQ3_XXS | 6 de 6 saídas iguais (`520876f9…`) | 6 de 6 iguais (`03cdc120…`) |

- **Sem MTP, a saída é determinística:** dentro da carga e entre cargas. No IQ1_M, o hash é até o mesmo de 08/12, com outra divisão dos experts (todos na CPU). No IQ3_XXS a divisão mudou o hash, o que é normal (a conta dos experts na CPU e na GPU arredonda diferente).
- **Com MTP, a saída muda e continua coerente:** a separação começa no mesmo ponto em todas as cargas (caractere 195 no IQ1_M, 296 no IQ3_XXS). São dois caminhos plausíveis: "Closed intervals: [1,3] and [2,4] overlap" contra "Closed intervals: [a, b]. Overlap condition". É o efeito conhecido da verificação dos rascunhos em lote, que arredonda diferente do passo de um token. Não é um texto quebrado.
- **No IQ1_M, com MTP, o resultado depende da ordem dos pedidos:** o 2º pedido de cada carga diverge no caractere 878, e o padrão se repete igual na outra carga. É determinístico, só não é independente do pedido anterior.
- **Aceitação dos rascunhos:** ~88% (120 de 135) nos dois arquivos.
- **Custo:** +826 MiB no processo do IQ3_XXS (7,0 → 7,8 GiB).
- **Conclusão:** a divergência de 08/12 é do MTP, e é numérica. Para ligar o MTP como padrão, o critério de "saída idêntica a T=0" não serve; vale comparar a qualidade (as suítes) com e sem ele.

**A qualidade com MTP (`kit-qualidade-mtp`, rodada 4):** as mesmas suítes do `kit-qualidade` de 08/12 (a 32k, todos os experts na CPU, T=0), agora com o MTP de profundidade 1. 3 min no total.

| Arquivo | Sem MTP (08/12) | Com MTP (09/12) | Geração sem MTP | Geração com MTP |
|---|---|---|---:|---:|
| IQ3_XXS | 14/16 | **14/16** | 23,7 t/s | **32,5 t/s** (+37%) |
| IQ1_M | 13/16 | **13/16** | 25,3 t/s | **33,8 t/s** (+34%) |

- **As mesmas falhas, caso a caso:** `literal_cs_glob` e `literal_regex` nos dois, e o `tool_pick_search_many_nested` no IQ1_M.
- **A geração** é a média ponderada dos pedidos com 100 tokens ou mais, tirada do log do llama.
- **Proposta: ligar o MTP no Qwen 4** onde a VRAM deixar (+0,8 GiB no processo). Ele dá ~35% de geração sem perder nas suítes.

## Onde a placa transborda (`kit-teto`, rodada 3; card S17 do servidor)
O edge admite um degrau se o pico couber no `usable_vram_mib` (12.990 MiB, 12,69 GiB) menos o que a placa já usa. Mas em 08/12 a placa passou de 13,7 GiB sem transbordar. O passo novo devolve experts do gpt-oss à GPU a 128k (KV q8_0), com o desktop em repouso (~1,25 GiB), até a compartilhada subir mais de 1 GiB.

| Experts na CPU | Processo | Placa inteira | Compartilhada acima do repouso | Geração curta | Leitura curta |
|---:|---:|---:|---:|---:|---:|
| 4 (o perfil) | 11,52 GiB | 12,75 GiB | +233 MiB | 79,4 t/s | 2.395 t/s |
| 2 | 12,31 GiB | 13,56 GiB | +232 MiB | 97,7 t/s | 3.215 t/s |
| 1 | 12,71 GiB | 13,95 GiB | +217 MiB | 115,6 t/s | 3.895 t/s |
| 0 (todos na GPU) | **13,10 GiB** | **14,32 GiB** | +234 MiB | **134,3 t/s** | 4.867 t/s |

- **Nenhum transbordou.** A compartilhada ficou no mesmo patamar (~+230 MiB, o que o desktop já põe lá) do primeiro ao último.
- **O teto real fica entre 14,3 e 15,0 GiB na placa inteira.** O gpt-oss com todos os experts na GPU (13,10 GiB) coube com folga, e nunca seria admitido. A carga do Gemma 1M (seção abaixo) levou a placa a 15,05 GiB dedicados e só então a compartilhada subiu 1,65 GiB. O teto da admissão (12,69 GiB) deixa de 1,6 a 2,3 GiB parados.
- **O ganho de velocidade é grande:** cada camada de experts que volta à GPU dá ~+18 t/s. Com todas na GPU, o gpt-oss gera 134 t/s a 128k, 70% acima do perfil.
- **O que isso pede (S17):** subir o `usable_vram_mib` para perto do medido, com uma margem. Antes, falta o mesmo teste com o desktop pesado: o teto pode depender do que os outros programas reservam, e não só do total.

### Perfis "dedicados" (`kit-dedicado`, rodada 5; card S12)
Com o teto real acima do da admissão, o passo novo mede quanto se ganha devolvendo experts à GPU, com o desktop em repouso. Só a carga e a velocidade curta (prompts curtos), sem a retenção.

| Perfil | Experts na CPU | Processo | Placa inteira | Compartilhada acima do repouso | Geração | Leitura |
|---|---:|---:|---:|---:|---:|---:|
| gpt-oss a 32k (o perfil) | 4 | 10,14 GiB | 11,36 GiB | +118 MiB | 79,1 t/s | 2.398 t/s |
| gpt-oss a 32k | **0** | 11,62 GiB | 12,84 GiB | +137 MiB | **135,5 t/s** | 4.928 t/s |
| Qwen 4 IQ1_M a 128k (o elenco) | 24 | 7,52 GiB | 9,05 GiB | +178 MiB | 34,7 t/s | 723 t/s |
| Qwen 4 IQ1_M a 128k | 12 | 9,97 GiB | 11,21 GiB | +178 MiB | 49,5 t/s | 1.168 t/s |
| Qwen 4 IQ1_M a 128k | **0** | 12,18 GiB | 13,42 GiB | +178 MiB | **98,2 t/s** | 3.391 t/s |
| Qwen 4 IQ3_XXS a 128k (o elenco) | 30 | 8,52 GiB | 10,06 GiB | +178 MiB | 27,8 t/s | 515 t/s |
| Qwen 4 IQ3_XXS a 128k | 20 | 12,16 GiB | 13,39 GiB | +177 MiB | 34,7 t/s | 721 t/s |
| Qwen 4 IQ3_XXS a 128k | 14 | 13,39 GiB | 14,62 GiB | **+757 MiB** | 40,4 t/s | **385 t/s** |

- **O teto prático fica em ~14,3 a 14,4 GiB na placa inteira.** No IQ3_XXS com 14 camadas na CPU (14,62 GiB), a compartilhada subiu +757 MiB e a leitura caiu quase pela metade: é o começo do transbordo, ainda abaixo do limite do vigia (1 GiB).
- **Com o desktop em repouso, os dedicados quase triplicam a velocidade:** o IQ1_M a 128k vai de 35 para 98 t/s, e o gpt-oss a 32k de 79 para 136 t/s.
- **Proposta (S12):** um modo "dedicado" que o edge escolhe quando a VRAM livre medida deixa: o gpt-oss com 0 camadas na CPU a 32k (11,6 GiB) e o IQ1_M com 0 a 128k (12,2 GiB). Com o desktop pesado, valem os perfis de hoje.

**Com a janela cheia (rodada 9, `kit-cheio-extra`, na mix):** a retenção com ~115 mil tokens nos dois dedicados a 128k.

| Perfil a 128k | Retenção | Leitura | Primeiro token | Geração com o contexto cheio | Processo / placa |
|---|---:|---:|---:|---:|---:|
| Qwen 4 IQ1_M, 0 camadas na CPU | **12/12** | 2.239 t/s | 51 s | 85,5 t/s | 12,18 / 13,40 GiB |
| gpt-oss, 0 camadas na CPU | **12/12** | 2.683 t/s | 43 s | 47,4 t/s | 13,15 / 14,37 GiB |
| gpt-oss, 8 camadas na CPU (b10549, rodada 1) | 12/12 | 1.219 t/s | 94 s | 37,5 t/s | 9,94 / 11,17 GiB |

- **A qualidade não muda** com os experts na GPU, e o primeiro token chega na metade do tempo.
- **O gpt-oss dedicado a 128k encosta no teto** (14,37 GiB na placa, +242 MiB na compartilhada). Com qualquer programa a mais aberto, ele transborda. O dedicado seguro do gpt-oss é o de 32k.

## O "Pular o raciocínio" direto no llama-server (`kit-controle`, rodada 6; card S16 do servidor)
O S16 está implementado no servidor (sem commit na `main`) e nunca rodou contra um llama-server de verdade. O card pedia para confirmar o nome do campo no primeiro teste. O formato está no bundle do Llama Chat b12973 que o app embute (`apps/desktop/llama-chat/b12973`, função `stopReasoning`):
- **o pedido de chat** leva `"reasoning_control": true`;
- **o controle** é `POST /v1/chat/completions/control` com `{"action": "reasoning_end", "id": "<id da resposta no stream>", "model": "<opcional>"}`, e a interface espera `{"success": true}`.

A sonda nova (`controle.py` do kit) sobe o Gemma a 32k, começa um stream com um problema de duas contas e manda o `reasoning_end` depois de 40 pedaços de raciocínio. Repete sem pedir o controle e com um id errado. Rodou na mix e no b10225 de hoje. 6 min no total.

| Caso | Mix b13042 | b10225 (hoje) |
|---|---|---|
| Com `reasoning_control` e o id do stream (`chatcmpl-…`) | `{"success":true}`; o raciocínio parou em 15 pedaços, e a resposta começou 0,25 s depois | `{"success":true}`; parou em 14 pedaços, resposta em 0,25 s |
| Sem `reasoning_control` no pedido | **HTTP 200** e `{"success":false,"message":"reasoning control not enabled for this completion"}` | o mesmo |
| Com um id que não existe | **HTTP 200** e `{"success":false,"message":"no active completion for this id"}` | o mesmo |

- **O formato está confirmado nos dois runtimes:** o campo é `reasoning_control`, a ação é `reasoning_end` e o id é o `id` dos pedaços do stream.
- **A recusa vem com HTTP 200.** Quem repassa o controle (o edge do S16) precisa olhar o `success`, não o status. A interface do Llama Chat já olha.
- **A resposta continua certa depois do corte** (10h50, a 120 km, nos dois runtimes). Mas o modelo passa a pensar na própria resposta: ela saiu com 1.214 a 1.907 pedaços, contra ~1.000 sem o corte.

## Decisões para o dono
1. **O deploy do elenco (destrava os passos do app).** `C:\IA\Deploy-Canary-20261208.ps1 -Apply`, num PowerShell elevado. Depois dele, rode `.\scripts\noite-fase3.ps1 -Noite 3 -Iniciar -SemExigirCommit -Somente ao-vivo-qwen4,ao-vivo-gptoss` (~1 h realista).
2. **As capacidades a ligar,** cada uma com a prova desta noite:
   - **`vision`** no Gemma e nos dois Qwen 4, com o `mmproj` (o do Gemma na CPU, o do Qwen 4 na GPU): `contract_pass` nos três. O projetor do Qwen 4 na GPU soma ~1,2 GiB a cada degrau; o 1M do IQ1_M (12,75 GiB) passa a não caber.
   - **`structured_output`** nos quatro perfis: `json_schema` (strict) e `json_object` passaram em todos.
   - **`function_calling` nos dois Qwen 4:** 9/9 direto no llama. Falta a ida e volta pelo app (`ao-vivo-qwen4`, depois do deploy).
   - **`function_calling` no gpt-oss:** 8/9 direto no llama. A falha (`developer_role`) é do template, e do jeito que o edge entrega o pedido ela some (seis de seis). Falta o contrato inteiro pelo edge.
   - **`reasoning`:** já declarado. A sonda confirmou os níveis no IQ3_XXS e no IQ1_M (o padrão é o `high`).
3. **O runtime único: a mix b13042 para os três.**
   - **Qualidade e memória:** as mesmas suítes, a mesma retenção e a mesma memória do b10225 e do b10549.
   - **Velocidade:** de 7% a 26% mais rápida.
   - **Janela:** serve o 1M sem cortar e o 256k do gpt-oss sem o `--override-kv`.
   - **No mesmo deploy:** o `--list-devices` de cada runtime (proposta de 07/12).
4. **Os degraus (todos com o contrato desta noite):**
   - **Gemma:**
     - **sai o `1024k`:** o runtime de hoje o corta em 256k, e na mix ele não cabe (~15,4 GiB);
     - **entra um `512k` experimental:** YaRN 2 na mix, 12/12 com ~470 mil tokens, pico de 10,57 GiB e o primeiro token em ~35 min com o contexto cheio.
   - **gpt-oss:**
     - **o 128k experimental:** com 8 camadas na CPU, e não 7. Acertou 12/12 com ~115 mil tokens, com pico de 9,94 GiB; o manifesto estima 11,12.
     - **um 256k experimental, novo:** YaRN 64, KV q4_0 e 10 camadas na CPU. Acertou 11/12 com ~230 mil tokens na mix, com pico de 9,83 GiB.
     - **o pico do 32k sobe para 10,14 GiB:** o 9,29 do manifesto veio de uma medida com transbordo.
5. **O MTP no Qwen 4:** ~35% mais geração, as mesmas suítes e +0,8 GiB. A saída a T=0 muda depois de ~40 tokens, por arredondamento. Proposta: ligar onde a VRAM deixar.
6. **O teto da admissão (S17):** a placa sustenta ~14,3 GiB com o desktop em repouso, e o teto de hoje é 12,69. Antes de subir, falta a mesma medida com o desktop pesado (precisa do dono com os programas abertos).
7. **Perfis "dedicados" (S12):** com a VRAM livre, o gpt-oss a 32k sem experts na CPU gera 136 t/s (11,6 GiB) e o IQ1_M a 128k 98 t/s (12,2 GiB). O IQ1_M dedicado acertou 12/12 com ~115 mil tokens, com o primeiro token em 51 s. Quem escolhe é o edge, pela VRAM livre medida.
8. **O S16 no edge:** o formato está confirmado. Na integração, o edge deve ler o `success` da resposta, porque a recusa do llama vem com HTTP 200.

## Achados
1. **O servidor estava desligado de novo:** o PC reiniciou às 01:23, e as tarefas não têm gatilho. É a mesma pergunta de 08/12: um gatilho nas tarefas, ou o app abrindo com o Windows.
2. **O deploy pede elevação, e o agente não tem.** A janela do UAC é do dono, então os passos do app esperam por ele mesmo com o "start" amplo.
3. **O script exige o edge quando a lista tem passos do app,** mesmo que eles fiquem de fora por falta do deploy. A primeira tentativa parou aí. Com `-Pular ao-vivo-qwen4,ao-vivo-gptoss` a verificação passa.
4. **A retenção da qualificação nunca rodou no passo `b12973`:** faltava `retention` nas suítes. Está corrigido na função comum.
5. **O gpt-oss a 256k no b10549 com KV q4_0 vazou o raciocínio para a resposta** no segundo turno. Na mix, com a mesma configuração, saiu limpo.
6. **O Gemma a 512k pôs +628 MiB na compartilhada,** contra ~+230 dos outros perfis. Abaixo do limite, mas vale olhar antes de tirar o "experimental".

## O que mudou
- **IA_SH_2 (sem commit):**
  - `scripts/noite-fase3.ps1`: os 14 passos novos; a qualificação com a retenção; o manifesto como parâmetro das sondas do elenco.
  - `docs/NOITE-FASE3.md`: a seção dos passos novos, e duas barras invertidas que tinham virado quebra de linha.
  - `docs/historico/RESULTADOS-FASE-3.md`: este relatório, e uma barra invertida que tinha virado TAB numa linha de 08/12.
- **Local_AI (`C:\IA\Local_AI`, sem commit, no branch em que estava, `docs/screenshots-local-ai`):** as mesmas mudanças em `app/scripts/noite-fase3.ps1`, `app/docs/NOITE-FASE3.md` e `app/docs/historico/RESULTADOS-FASE-3.md`.
- **O kit (`C:\IA\tmp\qwen4-contexto`, fora do git):**
  - **as sondas novas:** `paridade.py`, `controle.py` e `autoridade.py`;
  - **o `qwen4.py`:** os grupos novos e o 256k em q4_0 do gpt-oss;
  - **o `comum.py`:** o Gemma, o runtime b10225 e os YaRN 2 e 4 do Gemma;
  - **o `teste_simulado.py`:** acompanha, e passou.
- **Servidor:**
  - **ligado** às 01:34 pelas tarefas `CIA Local AI v2 Canary Router` e `Edge`, sem carregar modelo, e segue ligado (decisão do dono de 07/12); o script subiu o `cia-monitor` sem janela;
  - **intactos:** o worktree do servidor ficou limpo, e o manifesto instalado não mudou (as cópias ficaram nas pastas das rodadas).
- **Máquina:** nenhum `llama-server` sobrou.

## O que falta
1. **O deploy do elenco,** que o dono aplica (decisão 1), e depois os passos do app.
2. **Um commit novo no servidor com as propostas aprovadas:**
   - o runtime da mix nos três;
   - os degraus do Gemma e do gpt-oss;
   - os picos medidos;
   - as capacidades `vision` e `structured_output`, com o `mmproj`.

   Depois, um deploy novo. **Preparado em 09/12, de manhã, sem commit (seção abaixo).**
3. **O teto da admissão com o desktop pesado (S17).**
4. **Os cards:** A15, A16, A24, A25 e A27 aqui, e S13, S15, S16 e S17 no backlog do servidor, quando o dono pedir (regra do guia do operador).

## Depois da noite: o manifesto preparado (09/12, de manhã)
O dono aprovou as propostas ("Sim, prepare"). A mudança foi feita no `server/` do `Local_AI` (`C:\IA\Local_AI`), sem commit, no branch em que ele estava. O worktree do elenco (`C:\IA\IA_local_server\.claude\worktrees\elenco-definitivo`) não mudou, então o `Deploy-Canary-20261208.ps1` continua aplicável.

**`server/config/models.yaml`:**
- **Gemma:**
  - **runtime:** a mix;
  - **estado:** volta a `candidate`. A política do servidor diz que trocar o runtime invalida a qualificação; ele volta a `enabled` depois da rodada ao vivo pelo app com o deploy;
  - **degraus:** o `1024k` sai, e entra um `512k` experimental (YaRN 2), medido com os argumentos do perfil (abaixo);
  - **visão:** o `mmproj` na CPU, mais `vision` e `structured_output`.
- **Qwen 4 IQ3_XXS:** o `mmproj` na GPU (os picos dos degraus somam os +1,33 GiB do projetor e passam a `estimated`), mais `vision` e `structured_output`.
- **Qwen 4 IQ1_M:**
  - **o `mmproj` na CPU:** ele vale por modelo, e na GPU o 1M deixaria de caber;
  - **mais** `vision` e `structured_output`.
- **gpt-oss:**
  - **runtime:** a mix;
  - **pico do 32k:** 10,14 GiB;
  - **o 128k:** 8 camadas na CPU, com os picos medidos;
  - **um `256k` experimental:** YaRN 64, KV q4_0 e 10 camadas na CPU;
  - **mais** `structured_output`.
- **Ficaram de fora:**
  - o `function_calling` (precisa da ida e volta pelo edge);
  - o MTP (o campo `spec_decoding` vale por modelo, e o MTP não foi medido nos degraus longos);
  - o teto da admissão.

**Acompanham a mudança:**
- **Os catálogos dos clientes:** regenerados pelo `New-V2ClientCatalogs.ps1` (a imagem nas entradas dos três modelos com `vision`).
- **Os goldens do bloco `cia`** do Gemma e do gpt-oss: regenerados pelo próprio teste (`CIA_UPDATE_GOLDEN=1`).
- **Três testes que dependiam do manifesto antigo:**
  - `Test-V2Manifest.ps1`: o caso "visão sem projetor" agora tira o projetor antes;
  - `Test-V2ConfigGeneration.ps1`: o projetor entra entre o YaRN e o `--jinja`, e o degrau experimental do Gemma é o `512k`;
  - `tiers_manifest_test.go`: o mesmo degrau.
- **O registro da mudança:** uma seção nova no `server/docs/MODEL_PROMOTION.md`.

**Testes (sem GPU):** passaram o `Test-V2Manifest`, o `Test-V2ConfigGeneration`, o `Test-V2HarnessConfig`, o `Test-V2ScriptEntryPoints`, o `Test-V2RequestShaping`, o `Test-V2ArtifactStore`, o `Test-V2ReleaseTransaction`, o `Test-V2Telemetry`, o `Test-V2AgenticHarness` e o `go test ./...` (Go 1.26.11), com o `gofmt` e o `go vet` limpos.

**O 512k do Gemma, medido com os argumentos do perfil:**
- **Por que precisou:** o bloco `cia` só oferece um degrau experimental como usável se ele for `measured`. O `peak_ram_gib` do 512k tinha vindo do 256k, porque o kit roda sem o cache de prompt de 4 GiB.
- **A medida:** a etapa `L-gemma-512k-q4-cpu0-yarn2-perfil` do `kit-gemma1m`, com os argumentos que o perfil acrescenta e o kit desliga: o `--cache-ram 4096`, o `--cache-idle-slots`, o `--context-shift` e o `--n-predict 20480`.
  - **Uma primeira tentativa,** às 09:14, foi parada às 09:15 com o `parar.py`, porque a janela do dono acabava às 9 h.
  - **Com o PC livre de novo,** e a pedido do dono, ela rodou das 09:39 às 10:16 (pasta `C:\IA\tmp\noite-fase3-20261209-093906`).
- **O resultado:**
  - **retenção:** de novo 12/12 com 469.951 tokens;
  - **leitura:** 34,7 min;
  - **geração:** 21,2 t/s com o contexto cheio;
  - **segundo turno:** acertou, com o cache.
- **A memória:**
  - **VRAM do processo:** 10,57 GiB, a mesma da primeira medida;
  - **commit:** 12,18 GiB;
  - **working set:** 2,53 GiB;
  - **bytes privados:** 8,15 GiB;
  - **compartilhada:** +628 MiB, de novo.
- **No manifesto,** o degrau passou a `measured`, com 10,57 GiB de VRAM, 12,18 de commit e 8,15 de RAM. Para a RAM entrou o maior número, que cobre também o working set com o cache de prompt cheio (~6,5 GiB).
- **O golden do `cia`** agora diz `"admissible": true` para o 512k.
- **Os testes:** a bateria inteira do servidor passou de novo.

## Verificação de capacidade por janela em 18/12/2026

A [ADR 0031](../../../server/docs/adr/0031-measured-placements-within-a-window.md) permite que
o servidor abra o modelo em 32k mesmo com memória para 512k. Ao interpretar
uma falha sem código de capacidade, o agente consulta o motivo específico
de cada janela em `capacity.tier_reasons`. Uma janela intermediária pode
exigir mais VRAM que outra maior.

Na recusa, “Tentar com” prioriza a menor janela estável disponível que
acomode o tamanho pedido. Se todas forem menores, sugere a maior disponível.
O app evita oferecer a janela recusada ou uma experimental. Preserva o
comportamento anterior quando o servidor não envia os motivos por janela.

O teste integrado com `mock-llm` pede 1M, recebe uma recusa, repete com
512k e volta a pedir 1M na rodada seguinte. Outro teste usa um status
sintético com pré-carga em 32k, 64k recusada e 128k disponível. O agente
distingue a recusa de 64k de um erro sem relação com memória em 128k.

Na cópia isolada, o Cargo registrou 595 aprovações no workspace, incluindo
273 no pacote `desktop`. Duas verificações ficaram ignoradas, a prévia
manual e o servidor real. Entre as aprovações, 80 testes registraram ao
menos uma etapa pulada por falta de motor. Nenhum adaptador foi instalado.
A formatação e o Clippy de todos os alvos passaram no Rust 1.99.1.
