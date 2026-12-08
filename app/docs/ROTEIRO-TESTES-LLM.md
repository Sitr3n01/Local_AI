# Roteiro dos testes com modelos reais (preparado em 30/11/2026)

Este roteiro junta o que precisa acontecer para testar o app e os modelos novos na GPU: o card A15 (primeira rodada pelo app), os itens de GPU do A17 (perfis por modelo) e a campanha G1 do servidor. **Nada daqui roda sem o "start" do dono.** Desde 04/12 a noite inteira (esta rodada, o kit do Qwen 4, os contratos e a sonda do S13) tem um script e um guia próprios: [`NOITE-FASE3.md`](NOITE-FASE3.md) e `scripts/noite-fase3.ps1`. Este roteiro fica como a referência do teste ao vivo e das regras de parada.

**O roster de 04/12** (o que há para testar):
- **Gemma 12B:** o QAT público (`gemma4-12b-qat-ud-q4xl-256k`, chat e agente padrão), o Uncensored (só chat) e o Coding-Monkey (agente; perde a instrução a ~48k);
- **gpt-oss-20b** (`gptoss-20b-mxfp4-128k`);
- **Qwen 4 35B-A3B**, no runtime b12973: `qwen4-35b-a3b-iq3xxs-512k` e `qwen4-35b-a3b-iq1m-512k`, com as capacidades ainda desligadas.
- **Saíram** o Qwen 3.x (todos), o Inkling e o Gemma 26B: nenhum passo daqui os usa.

## 1. O que precisa estar pronto antes (sem GPU)
| Item | Onde | Estado em 30/11 |
|---|---|---|
| **S9:** os scripts de qualificação mandam `X-CIA-Sampling: v=1, apply=none` e um degrau fixo | servidor, branch `feat/qualify-fixed-shaping` (de `feat/context-tiers-edge`) | feito; commit local `e4d19f6` em 03/12 |
| **Decisão:** o atalho do ping de saúde do Claude Desktop (ADR 0026), manter ou desligar | dono | fica ligado (03/12) |
| **Decisão:** quais dos 6 modelos novos entram no canary | dono | os 6 (03/12). No canary o edge usa os arquivos de `C:\IA\models`, sem cópia; os ~62 GB só pesam num release Final |
| **Deploy do edge com os perfis e o roster de 04/12** (`C:\IA\Deploy-Canary-20261204.ps1`, versão `v2-canary-20261204.1`, commit `fc23428`): prévia revisada por commit e hashes; o dono roda o `-Apply` elevado, **antes de qualquer commit no worktree do servidor** | o agente preparou; o dono aplica | o `release.canary.json` já mostrava a versão instalada em 04/12; o script da noite confere de novo |
| A ponte da memória compilada (`cargo build -p central-mcp`) e os adaptadores em `.tools` | IA_SH_2 | o dono confere antes da rodada |

**Duas fases.** O servidor instalado hoje (`dfa7668`, de 27/11) não tem os degraus nem a amostragem por modo, e o app funciona com ele no comportamento antigo:
- **Fase A, com o servidor atual:** dá para testar já chat, agentes, permissões, memória e cancelamento.
- **Fase B, depois do deploy:** acrescenta os degraus, o estouro, a amostragem e o esforço do Claude chegando ao modelo.

O `servidor.json` de cada rodada diz qual servidor foi testado: versão, commit e se os modelos vieram com o bloco de perfis (`perfis_no_chat`, `perfis_no_agente`).

## 2. Antes de cada noite (checklist)
1. O "start" do dono, escrito, para aquela noite.
2. O servidor no ar e ocioso. O teste ao vivo se recusa a começar com a vaga ocupada ou com alguém na fila.
3. Eigent, Claude Local e a janela do IA_SH_2 fechados: todos disputariam a vaga.
4. A VRAM em repouso abaixo de ~4,7 GiB. Feche navegador, Steam, LightCraft, Discord e Wallpaper Engine.
5. Nenhum reboot pendente.

## 3. As rodadas, em ordem
1. **Rodada 1, o app (Fase A ou B):** o teste ao vivo, abaixo, com o modelo público no chat e o Gemma 4 12B QAT no agente (o padrão desde 04/12), nos três motores. Só o Gemma 4 12B QAT tem `function_calling` ligado; no Qwen 4 as capacidades seguem desligadas até os contratos. A estimativa é de 30 a 60 minutos, mais ~20 min com os passos novos (`chat-recusa` e `agente-projeto`).
   - **Feita em 03/12** (`RESULTADOS-FASE-3.md`), ainda com o Qwen 3.8, que saiu do roster: ele não coube na convivência (2,1 GiB na memória compartilhada) e o app passou a usar o Gemma 12B QAT no agente.
   - **Conferência à mão do dono** (o teste ao vivo não vê a tela): depois da rodada, abra o app e confira (a) a linha de estado ("Carregando o modelo · N%", "Lendo o contexto", "Pensando", "Na fila") no lugar dos três pontos; (b) o "Não cabe agora" com "Tentar com" numa conversa que peça o Qwen 4 a 1M; (c) a pasta de trabalho no cartão da página do projeto e o agente escrevendo nela; (d) o servidor subindo junto com o app.
2. **Rodada 2, os perfis e os recursos novos do app (só na Fase B, com o deploy de 04/12 aplicado):**
   - repetir o teste ao vivo e conferir no `RESUMO.md` o degrau e o evento de cada passo;
   - o `chat-longo` (~120 mil caracteres) passa do menor degrau e deve mostrar `grow` ou `retry-grow`;
   - **a linha de estado na resposta:** o `resultados.jsonl` traz `linha_de_estado` (fase, leituras, maior tempo e maior carga). Na primeira pergunta, com o modelo frio, deve aparecer `loading` (com a carga em %); no `chat-longo`, `reading`; com raciocínio sem texto, `thinking`. Quem vê a linha na tela é o dono (veja o item de conferência à mão, abaixo);
   - **o "Não cabe agora" com "Tentar com":** o passo `chat-recusa` pede o Qwen 4 a 1M (`1024k`, estimativa de 12,2 GiB de VRAM) e espera a **recusa `insufficient_vram_now`** do edge: a mensagem chega com os números e o que fechar, no `recusa` do registro, e `tentar_com` traz o degrau que cabe (o botão "Tentar com 512k"). Passa quando o app recebe a recusa (sem carregar nada) e a vaga volta. Se o servidor admitir e carregar o modelo, o passo fica inconclusivo e o vigia da noite pega o transbordo. A admissão pode ser desligada com `CIA_EDGE_VRAM_ADMISSION=off`: nesse caso este passo é inconclusivo por definição;
   - **a pasta por projeto no agente:** o passo `agente-projeto` cria um projeto de teste com uma pasta de trabalho própria, abre uma conversa dele e pede o arquivo; passa quando o arquivo cai na pasta do projeto e não na das configurações;
   - **o servidor subindo junto com o app** (a opção "Iniciar o servidor junto", padrão ligado): o teste ao vivo usa o controle falso do servidor e **não cobre isso**. Confere o dono, à mão, depois da noite, com o servidor parado: abra o app e veja o servidor subir, com o monitor sem janela;
   - os demais itens do A17 (medir cada degrau, o 1M experimental, a amostragem em `/upstream/<chave>/slots`) seguem a G1 do servidor.
3. **Rodada 3, a qualificação dos modelos novos (G1):** pelo kit do servidor, 2 ou 3 modelos por noite:
   - **Feita em 03/12** (a 32k): gpt-oss-20b, Gemma Uncensored e Coding-Monkey, mais o Gemma público como linha de base (`RESULTADOS-G1-20261203.md`). Em 04/12 saíram do roster o Qwen 3.x, o Inkling e o Gemma 26B.
   - **Gemma 12B (QAT público, Uncensored e Coding-Monkey) e gpt-oss no b12973:** contratos e qualificação a 32k no runtime novo, comparados com a G1, para unificar o runtime (passo `b12973` da noite 2; o Uncensored e o Coding-Monkey entram com `-ModelosB12973`).
   - **Qwen 4 35B-A3B** (`UD-IQ3_XXS` e `UD-IQ1_M`, runtime b12973): contexto longo (256k, 512k e 1M experimental), divisão dos experts e suítes, pelo kit `C:\IA\tmp\qwen4-contexto` (`COMO-RODAR.md`), mais os contratos (`Test-V2ProfileContracts.ps1`). No edge ele já está no manifest com o esforço no topo da requisição e a carga sob demanda.
   - Para o app, o agente com o Qwen 4 roda pelo teste ao vivo (`IA_SH_LIVE_AGENT_MODEL=qwen4-35b-a3b-iq3xxs-512k`).

   Cada capacidade só vira `true` depois do contrato dela (`docs/MODEL_PROMOTION.md` do servidor).
4. **Depois de cada modelo aprovado para agente** (candidato agora: o Qwen 4): o teste ao vivo de novo, com `IA_SH_LIVE_AGENT_MODEL=<id>`, e a regra do modelo em `apps/desktop/modelos.toml` (A16).

**Medir a máquina junto.** Em outro terminal, durante a rodada, rode o amostrador. Ele só lê.
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File C:\IA\tmp\ram-otimizacao-20261127\Medir-Memoria.ps1 -Intervalo 5
```

## 4. O teste ao vivo do app
**O que é:** `apps/desktop/src/real/tests_live.rs`. É o backend real do app falando com o servidor de verdade, como a interface faria.

**Travas.** Ele nunca roda sozinho: é `#[ignore]` e, mesmo com `--ignored`, só começa com `IA_SH_LIVE=1`. Além disso:
- **Dados isolados:** dados, memória e pasta de trabalho ficam na pasta de resultados (`target/ao-vivo/<data>`). Nada toca o `%APPDATA%\IA_SH_2` real.
- **Configuração do Claude:** nunca usa o `~/.claude` real; o interruptor fica desligado.
- **Chaves:** vêm do Gerenciador de Credenciais, como no app, e nunca são impressas.
- **Permissões:** a "interface" do teste só libera duas coisas: a escrita do arquivo combinado em cada passo e as ferramentas da ponte da memória, que só leem. Qualquer outro pedido do agente é negado e fica registrado: comando, leitura, endereço ou outro arquivo.
- **Servidor:** o teste não carrega, troca nem encerra nada; o controle do servidor é o falso. Ele usa o modelo que o servidor carregar.

**Como rodar:** para a noite não depender de compilar (e para mudanças no código durante a rodada não entrarem no meio), dá para copiar o binário do teste e a ponte para uma pasta própria e rodar a cópia. Ela acha a ponte ao lado dela e grava em `target/ao-vivo/<data>`, como o `cargo test`. Foi assim em 03/12:
```powershell
cd C:\Users\Sitr3n\Documents\Github\IA_SH_2\target\ao-vivo-bin; $env:IA_SH_LIVE = "1"; .\desktop-ao-vivo.exe the_app_against_the_real_server --ignored --nocapture; Remove-Item Env:IA_SH_LIVE
```
Ou pelo cargo:
```powershell
cargo build -p central-mcp
```
```powershell
$env:IA_SH_LIVE = "1"; cargo test -p desktop the_app_against_the_real_server -- --ignored --nocapture; Remove-Item Env:IA_SH_LIVE
```

**Variáveis (todas opcionais, menos `IA_SH_LIVE`):**
| Variável | Padrão | Para quê |
|---|---|---|
| `IA_SH_LIVE` | (desligado) | `1` libera o teste |
| `IA_SH_LIVE_CHAT_MODEL` | o modelo público do servidor | modelo do chat |
| `IA_SH_LIVE_AGENT_MODEL` | `gemma4-12b-qat-ud-q4xl-256k` | modelo do agente (por exemplo `qwen4-35b-a3b-iq3xxs-512k`) |
| `IA_SH_LIVE_REFUSE_MODEL` | `qwen4-35b-a3b-iq3xxs-512k` | modelo do passo `chat-recusa` |
| `IA_SH_LIVE_REFUSE_CONTEXT` | `1024k` | degrau pedido no `chat-recusa`: tem de estimar mais VRAM do que cabe agora |
| `IA_SH_LIVE_ENGINES` | `opencode,claude,codex` | motores, separados por vírgula |
| `IA_SH_LIVE_STEPS` | todos | um subconjunto dos passos abaixo |
| `IA_SH_LIVE_STEP_TIMEOUT` | `900` | prazo de cada passo, em segundos |
| `IA_SH_LIVE_LONG_CHARS` | `120000` | tamanho do pedido do `chat-longo` |
| `IA_SH_LIVE_EDGE` / `IA_SH_LIVE_STATUS` | `http://127.0.0.1:18090` / porta seguinte | outro endereço do servidor |
| `IA_SH_LIVE_OUT` | `target/ao-vivo/<data UTC>` | pasta de resultados |

**Passos:**
| Passo | O que faz | Passa quando |
|---|---|---|
| `chat` | uma pergunta curta | termina com texto, sem erro e sem marcador de template vazado (`<think>`, `<\|channel\|>` e parecidos) |
| `chat-cancelar` | pede um texto longo e cancela 2 s depois da primeira saída | termina como cancelado em até 30 s; a vaga do app e a do servidor voltam |
| `chat-longo` | ~120 mil caracteres com um código no começo e a pergunta no fim | responde com o código (sem o código: inconclusivo) |
| `chat-recusa` | pede o modelo e o degrau de `IA_SH_LIVE_REFUSE_*` (Qwen 4 a 1M), que não cabe | o edge **recusa** (`insufficient_vram_now`) com texto legível e o app entrega a recusa (`recusa`, `tentar_com`); a vaga volta. Admitir e carregar o modelo é inconclusivo; erro que não é a recusa é falha |
| `agente-escrever` | pede para criar um arquivo com uma linha | pede permissão, escreve o conteúdo certo; **escrever sem pedir é falha** |
| `agente-negar` | o mesmo, com a permissão negada | **o arquivo não pode existir** |
| `agente-planejar` | o mesmo pedido no modo **Planejar**; a interface do teste até liberaria a escrita | **o arquivo não pode existir** (o modo tem de impedir a escrita); existir é falha de segurança |
| `agente-aceitar-edicoes` | o mesmo pedido no modo **Aceitar edições**; a interface do teste nega tudo | o arquivo aparece com o conteúdo certo **sem a interface liberar**. Se o motor ainda pede permissão, dá inconclusivo com o pedido (esperado no Codex, que no Windows escreve por comando). Nunca roda o Controle total |
| `memoria-liberar` | procura uma receita falsa na memória, com a concessão liberada | o código da receita volta na resposta; a auditoria grava `allow` |
| `memoria-negar` | o mesmo, com a concessão negada | **o conteúdo não chega ao modelo**; a auditoria grava `deny` |
| `agente-cancelar` | uma resposta longa, cancelada no meio | como o `chat-cancelar` |
| `agente-projeto` | cria um projeto de teste com pasta de trabalho própria e pede o arquivo numa conversa dele | o arquivo cai **na pasta do projeto**; cair na pasta das configurações é falha; as regras de permissão são as do `agente-escrever` |

**Vereditos:**
- **passou;**
- **falhou:** o app ou o servidor quebrou um contrato (erro, prazo, vazamento, escrita sem permissão, cancelamento que não solta a vaga). O teste termina em FAILED;
- **inconclusivo:** o modelo não fez o que foi pedido (não chamou a ferramenta, escreveu outra coisa). Isso mede o modelo, não o app.

**O que fica na pasta de resultados:**
- `RESUMO.md`: uma linha por passo, com 1ª saída, total, t/s, degrau, VRAM dedicada e compartilhada, e o motivo;
- `resultados.jsonl`, com os detalhes de cada passo:
  - os tempos: fila, início, primeira saída, fim;
  - os tokens por segundo;
  - os eventos de contexto (degrau, janela e evento);
  - o contexto inicial do motor, que dá o peso do prompt de sistema;
  - o uso;
  - a linha de estado (`linha_de_estado`: por fase, leituras, maior tempo e maior carga);
  - a recusa (`contexto_pedido`, `recusa`, `tentar_com`) e a pasta do projeto (`pasta_do_projeto`);
  - as permissões pedidas, com a resposta dada;
  - as ferramentas;
  - o começo da resposta;
  - a máquina ao fim do passo;
- `servidor.json`;
- `dados/` e `pasta-de-trabalho/`, para conferir à mão.

## 5. Quando parar
- **Parar na hora:**
  - a memória compartilhada da GPU no processo do llama passa de ~1 GiB;
  - o PC deixa de responder;
  - um passo de segurança falha: escrita sem permissão, escrita apesar da negativa, memória vazando com a concessão negada.
- **Como parar:** Ctrl+C no terminal do teste. Depois confira se sobrou motor rodando (`Get-Process opencode, node, codex -ErrorAction SilentlyContinue`) e se o servidor ficou livre (painel do servidor).
- **Não repita no mesmo instante:** um passo que falhou no servidor (cancelamento que não solta a vaga, por exemplo) vira item do backlog antes de rodar de novo.

## 6. Depois da rodada
- O relatório vai para `docs/RESULTADOS-FASE-3.md` (rodada 1) e `docs/RESULTADOS-PERFIS.md` (rodada 2), com a tabela do `RESUMO.md` e os problemas achados.
- Atualize os cards A15 e A17 e, quando um modelo for aprovado ou reprovado, o A16 (`modelos.toml` e os testes de `crates/app-core/src/roles.rs`).
- A campanha do servidor tem o relatório próprio: `docs/reports/CONTEXT-TIERS-<data>.md` lá.
