# Resultados da Fase 3: a primeira rodada com modelos reais (03/12/2026)

Fase A do [`ROTEIRO-TESTES-LLM.md`](ROTEIRO-TESTES-LLM.md): o teste ao vivo do app (`apps/desktop/src/real/tests_live.rs`) contra o servidor instalado, de madrugada, com o PC ocioso. O dono autorizou a GPU e pediu que o agente rodasse a noite. **Servidor:** `v2-canary-20261127.1`, commit `dfa7668`, ainda sem degraus de contexto nem amostragem por modo (`perfis_no_chat` e `perfis_no_agente` falsos).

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
