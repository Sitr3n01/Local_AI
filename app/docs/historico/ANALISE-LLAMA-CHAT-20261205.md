# Análise: o Llama Chat b12973, o backend e a interface do IA_SH_2 (05/12)

Pedido do dono, 05/12: sondar tudo o que a interface padrão do llama.cpp (Llama Chat `b12973`) e o
backend (edge + llama-swap + llama-server) oferecem e dizer o que falta na interface do app.

> **Estado (05/12, mais tarde):** os itens 1, 3, 5 e 6 da seção 7 foram feitos no mesmo dia, a
> pedido do dono ("Pular o raciocínio" escondido, aviso da pesquisa por modelo, Voz, microfone e
> @-menções fora da vista, linha de estado no cabeçalho). Veja o
> [resultado](RESULTADOS-LLAMA-CHAT-20261205.md#terceiro-refino-linha-de-estado-e-o-que-não-funciona-fora-da-vista).
> Os itens 2 e 4 foram decididos pelo dono (esconder o "Compartilhar" e os seis campos de
> amostragem) e feitos no mesmo dia. Em 06/12, o item 7 foi feito no app, e os itens 9 e 10 no
> servidor (sem deploy). Também entraram o `/props` com os padrões, a pílula "Ampliando o contexto" e as
> traduções que faltavam. Seguem com o dono o item 8 (conferir no app real) e o 11 (deploy do A27).
> Veja o [quarto refino](RESULTADOS-LLAMA-CHAT-20261205.md#quarto-refino-as-pendências-0612).

**Método:** só leitura de código e configuração. Nada foi executado contra o servidor real, a GPU ou
o app real. Fontes:
- o pacote embutido `apps/desktop/llama-chat/b12973` (módulo principal `TtCsTxBZ.js`): o esquema dos
  ajustes, as rotas que ele chama, as ferramentas e os textos da interface;
- o que o app acrescenta: [`chat_ui.rs`](../../apps/desktop/src/real/chat_ui.rs),
  [`llama.js`](../../apps/desktop/llama-chat/ia-sh/llama.js),
  [`llama.css`](../../apps/desktop/llama-chat/ia-sh/llama.css),
  [`superficie.js`](../../apps/desktop/ui/superficie.js), [`painel.html`](../../apps/desktop/ui/painel.html),
  [`profiles.rs`](../../crates/app-core/src/profiles.rs);
- o servidor instalado: `C:\IA\local-ai-v2` (release `v2-canary-20261204.1`, commit `fc23428`), o
  `llama-swap.canary.yaml` (as flags do llama-server) e o `models.yaml` (as capacidades); o código do
  edge em `C:\IA\IA_local_server` nesse commit.

---

## 1. Resumo

1. **"Pular o raciocínio" está quebrado.** O botão aparece (traduzido) enquanto o modelo raciocina,
   mas chama `POST /v1/chat/completions/control`. O `chat_ui.rs` não tem essa rota: o pedido cai no
   `asset` e volta 405. O edge também não tem a rota.
2. **Metade da aba "Amostragem e penalidades" do Llama Chat não tem efeito.** O app manda sempre
   `X-CIA-Sampling: … apply=override`, e nesse modo o edge usa a ordem cabeçalho > preset > corpo.
   Temperatura, Top P, Top K, Min P, presença e repetição do Llama Chat perdem para o preset do
   modelo. Os outros campos (DRY, XTC, Typical P, temperatura dinâmica, ordem dos samplers,
   frequência, Repeat last N, backend sampling) passam ao llama-server. Há duas telas para o mesmo
   ajuste, e a do Llama Chat engana.
3. **A pesquisa na web só funciona com o Gemma 4 12B QAT.** No servidor instalado, só ele tem
   `function_calling`. Com Qwen 4, gpt-oss, Uncensored e Coding-Monkey, o `shape_request` tira as
   ferramentas do pedido sem avisar: o interruptor "Pesquisa na web" fica ligado e nada acontece.
   O mesmo vale para as ferramentas do navegador (data e hora, JavaScript, busca nas conversas).
4. **O "Compartilhar" do Llama Chat publica a conversa fora do computador**, num dataset do Hugging
   Face (`llama-chat-traces`, com login OAuth). Ele está na tabela de tradução ("Compartilhar") e o
   app não o esconde; não conferi em que condição o Llama Chat o mostra. A página do Llama Chat não
   tem CSP de rede: só `frame-ancestors`.
5. **Voz não funciona e a aba "Voz" aparece.** Ditado, mensagem de voz e transcrição pedem
   `/v1/audio/transcriptions` e `/v1/realtime`, que nem o app nem o edge têm, e nenhum modelo do
   roster tem entrada de áudio.
6. **Imagens e "PDF como imagem" não funcionam hoje.** O `/props` do app diz `vision` pelo
   `capabilities.vision` do servidor, e o manifesto instalado não tem visão em nenhum modelo
   (o mecanismo está no branch `feat/visao-adr-20261205`, ainda sem deploy).
7. **Sobre o Llama Chat, o app perdeu a linha de estado de 04/12** ("na fila", "carregando o
   modelo", "lendo o contexto"), o anel de contexto e o botão "Tentar com <degrau>". O Llama Chat só
   mostra "Preparando a resposta..." durante a fila do árbitro e a carga a frio do modelo, que pode
   levar minutos.

---

## 2. Como as peças se ligam hoje

```
Llama Chat (iframe, 127.0.0.1:18120, IndexedDB "LlamaUi")
  └─ chat_ui.rs (axum): /props, /v1/models, /v1/chat/completions, /v1/streams/lookup → [],
     /config.json → {}, /build.json, /ia-sh/conversas; /tools e /cors-proxy → 403; o resto → arquivos
       └─ árbitro (vaga única) → edge 127.0.0.1:18090 (fc23428)
            rotas: /v1/models, /v1/chat/completions, /v1/responses, /v1/messages,
                   /api/v1/status, /api/v1/inference, /livez, /readyz, /metrics (admin),
                   /api/v1/models/{id}:… e manutenção (admin)
            └─ llama-swap v240 → llama-server (b12973, unsloth 10225 ou b10549)
                 flags: --jinja --metrics --no-webui --parallel 1 --reasoning-budget 6144
                        --cache-ram 4096 --ctx-checkpoints 32; sem --mmproj, sem --tools
```

O edge deixa passar campos desconhecidos do corpo (o `validatePayload` só exige `model` e barra
`store`, `background` e `previous_response_id` no Responses). Por isso `timings_per_token`,
`return_progress`, `reasoning_format`, `reasoning_control`, `continue_final_message`, `samplers`,
`dry_*`, `xtc_*` e o "JSON personalizado" chegam ao llama-server.

---

## 3. Inventário do Llama Chat b12973 e o estado de cada item no app

Legenda: ✅ funciona · ⚠️ funciona com ressalva · ❌ não funciona · 🙈 escondido de propósito.

### 3.1 Conversa e mensagens (tudo local, no IndexedDB)

| Recurso | Estado | Observação |
|---|---|---|
| Enviar, parar, editar, apagar, copiar, gerar de novo | ✅ | |
| Ramos (versões anteriores/próximas de uma resposta) | ✅ | A cópia para o `conversas.db` leva só o ramo atual. |
| Ramificar a conversa (fork) | ✅ | |
| "Continuar" a resposta (experimental, desligado) | ⚠️ | Manda `continue_final_message`; passa pelo edge. Não testado. |
| Compactar ("Resumir para liberar contexto") | ✅ | Gera um pedido a mais pela vaga única. |
| Título por LLM (desligado; o padrão é a 1ª linha) | ✅ | Pedido a mais pela vaga. |
| Mensagem de sistema | ✅ | O edge junta as mensagens de sistema do início; recusa uma no meio. |
| Abas de conversas, grupos, fixar, busca, seleção em lote | ✅ | Os grupos não conversam com os Projetos do app. |
| Estatísticas (tokens/s, tempos, turnos de agente) | ✅ | Vêm dos `timings` do llama-server. |
| Progresso do prompt ("Processando 45%") | ✅ | `return_progress` passa pelo edge. |
| Markdown, código, Mermaid, SVG, HTML com prévia, saída crua | ✅ | |
| Retomar uma resposta depois de recarregar | ❌ | `/v1/streams/lookup` devolve `[]` e não há `/v1/stream`. Decisão consciente; o `estado.js` evita recarregar. |
| "Pular o raciocínio" | ❌ | `POST /v1/chat/completions/control` → 405 no `chat_ui.rs`. |
| Pré-carregar o cache depois da resposta (desligado) | ⚠️ | Se ligado, cada resposta gera outro pedido e segura a vaga única enquanto o dono lê. |

### 3.2 Anexos

| Recurso | Estado | Observação |
|---|---|---|
| Texto e código (dezenas de extensões), colar texto longo como arquivo | ✅ | |
| PDF como texto (pdf.js no navegador) | ✅ | |
| Imagens, PDF como imagem | ❌ hoje | Depende de `capabilities.vision`; nenhum modelo instalado tem. Volta com o deploy do A27. |
| Áudio (MP3, WAV) e vídeo (MP4, WebM, OGG) | ❌ | `/props` diz `audio: false` e `video: false`. A interface personalizada tira 8 quadros do vídeo; o Llama Chat não faz isso. |

### 3.3 Voz (aba "Voz")

| Recurso | Estado | Observação |
|---|---|---|
| Ditado, mensagem de voz, transcrição, microfone, idioma, ganho, eco, ruído | ❌ | Sem `/v1/audio/transcriptions` e `/v1/realtime` no app e no edge; nenhum modelo com áudio. A aba aparece em Configurações → Chat. |

### 3.4 Ferramentas e agente

| Recurso | Estado | Observação |
|---|---|---|
| Ferramentas do navegador: `get_datetime`, `read_media`, `run_javascript` (com nerdamer), `search_chats` | ⚠️ | Só com modelo com `function_calling` (hoje, só o Gemma 4 12B QAT). Nos outros, saem do pedido sem aviso. |
| MCP direto do navegador (Exa ligado na 1ª visita; Context7, GitHub, Hugging Face sugeridos), prompts e recursos MCP, OAuth | ⚠️ | Mesma condição. Sem `/cors-proxy`, um servidor MCP sem CORS não conecta. |
| Permissões das ferramentas (permitir uma vez, sempre) e limite de turnos | ✅ | |
| Ferramentas do servidor: `read_file`, `write_file`, `edit_file`, `exec_shell_command`, `grep_search`, `file_glob_search`, `get_info`, `background_task`, pasta de trabalho, @-menções a arquivos | ❌ | `/tools` → 403 (como um llama-server sem `--tools`). O @ responde "File search is unavailable on this server (started without --tools)", sem tradução, e o ajuste "Profundidade da busca de menções" fica na aba Agente. O modo agente do app cobre esse uso. |

### 3.5 Modelos e servidor

| Recurso | Estado | Observação |
|---|---|---|
| Seletor de modelos, gerenciador, carregar/descarregar, Descobrir modelos, downloads do Hugging Face, favoritos, famílias | 🙈 | Modo roteador; o `llama.js` esconde as opções. O modelo fica no menu do app (decisão do dono). |
| Esforço de raciocínio por conversa | 🙈 | O `llama.css` esconde o seletor; o esforço vai pelo menu de modelos do app. |
| Detalhes do modelo (template, n_ctx, vocabulário, embedding, slots, build, decodificação especulativa) | ⚠️ | O `/props` do app só traz `n_ctx`, nome e visão. O diálogo fica quase vazio. |
| Uso da janela de contexto | ✅ | Usa o `n_ctx` do `/props` (o degrau do perfil). |
| Chave da API, tema | 🙈 | O app cuida dos dois. |

### 3.6 Ajustes

| Parte | Estado | Observação |
|---|---|---|
| Geral | ✅ | Mensagem de sistema, Enter, prévia de markdown, colar como arquivo, PDF, título, compactação. |
| Exibição | ✅ | |
| Voz | ❌ | Ver 3.3. |
| Ferramentas e Agente (MCP) | ⚠️ | Ver 3.4. |
| Importar e exportar (ZIP com tudo, JSON dos ajustes) | ⚠️ | Local. O download dentro do WebView2 do Tauri não foi conferido (o app não trata `on_download`). |
| Amostragem e penalidades | ⚠️ | Seis campos sem efeito (ver 4.1); escondidos em 05/12, com uma linha que aponta para Modelos e agentes. O `/props` manda `params: {}`: a aba não mostra os padrões reais do modelo. |
| Avançado (JSON e CSS personalizados, raciocínio, cache) | ✅ | O JSON personalizado passa ao llama-server. |

### 3.7 Saídas para fora do computador

| Recurso | Estado | Observação |
|---|---|---|
| Pesquisa na web (Exa) | ✅ decidido | Explicado em Configurações → Chat. |
| Compartilhar no Hugging Face | 🙈 | Publica a conversa (ou até uma mensagem) num dataset. Escondido em 05/12 (decisão do dono). |
| Hugging Face Hub (dados dos modelos) | 🙈 | Escondido com o gerenciador. |
| Links das respostas e das fontes ("Abrir em nova aba") | ⚠️ | O app não trata novas janelas nem tem o opener; não conferido no app real. |

---

## 4. Conflitos entre o Llama Chat e o app

### 4.1 Duas fontes de amostragem
- O app: Configurações → Modelos e agentes → Ajustes por modelo (contexto, raciocínio, esforço e
  sete campos), enviados em `X-CIA-Sampling` com `apply=override`
  ([`profiles.rs`](../../crates/app-core/src/profiles.rs), `sampling_header`).
- O Llama Chat: a aba Amostragem, enviada no corpo.
- No edge (`sampling.go`, `fc23428`): com `override`, a ordem é cabeçalho > preset > corpo. Como todo
  modelo tem preset, os seis campos do corpo nunca valem. O `max_tokens` do corpo entra como um dos
  tetos.

### 4.2 Pesquisa na web × capacidade do modelo
O interruptor de Configurações → Chat não olha o modelo. A escolha de um modelo sem
`function_calling` desliga a pesquisa em silêncio, em [`chat_ui.rs`](../../apps/desktop/src/real/chat_ui.rs)
(`shape_request`).

### 4.3 Grupos do Llama Chat × Projetos do app
No Chat, a barra é a do Llama Chat, com grupos próprios. As conversas do Llama Chat não entram em
projetos e não aparecem nos Recentes (decisão do dono, 05/12). É coerente com a decisão, mas o dono
tem dois jeitos de organizar conversas, um por modo.

---

## 5. O que o backend oferece e a interface não mostra

### 5.1 Edge (já exposto, sem uso na interface do Llama Chat)
| Recurso | Onde | Uso possível |
|---|---|---|
| Telemetria `/api/v1/inference` (fila, carga, prompt, geração) | edge | A linha de estado de 04/12 por cima do Llama Chat (a pílula do cabeçalho já existe e hoje só diz "Servidor ocupado"). |
| Recusa por memória com o degrau que cabe | edge | O botão "Tentar com <degrau>" no Llama Chat; hoje ele mostra só o texto. |
| `X-CIA-Sampling-Applied` (de onde veio cada campo) | edge | Ninguém lê. Serviria para mostrar a amostragem que valeu. |
| `X-CIA-Context-*` (o degrau que atendeu) | edge | O app lê no chat próprio; no Llama Chat, não. |

### 5.2 llama-server (atrás do llama-swap; o edge não expõe)
| Recurso | Estado no servidor instalado | O que daria na interface |
|---|---|---|
| `/v1/chat/completions/control` (terminar o raciocínio) | b12973 tem; o edge não roteia | "Pular o raciocínio". O llama-swap alcança pelo `/upstream/<modelo>/…`, que o edge já usa para o `/health`. |
| `/props` por modelo (template, `chat_template_caps`, níveis de esforço, parâmetros padrão) | existe | Detalhes do modelo completos e os padrões reais na aba Amostragem. |
| `/tokenize`, `/detokenize`, `/apply-template` | existe | Contagem exata para o anel de contexto e para escolher o degrau antes de enviar. |
| `/slots`, `/metrics` do llama-server | `--metrics` ligado | Painel do servidor mais fino (cache, slots). |
| Saída estruturada (`json_schema`, gramática) | existe; `structured_output: false` em todos | Nada por agora. |
| `/v1/embeddings`, `/rerank`, `/infill`, LoRA | existe; nenhum modelo qualificado | Nada por agora (fora do escopo do chat). |
| Visão (`--mmproj`) | branch `feat/visao-adr-20261205` (A27) | Imagens e PDF como imagem no Llama Chat e no + do app. |
| Áudio (`/v1/audio/transcriptions`, `/v1/realtime`) | sem modelo com áudio | Voz. |
| Ferramentas do servidor (`--tools`) | desligado | Não recomendado: o modo agente cobre isso com permissões. |
| Orçamento de raciocínio | fixo em 6144 tokens por modelo (`--reasoning-budget`) | O esforço do app é traduzido pelo edge; não há ajuste fino na interface. |

### 5.3 Mecanismos do Llama Chat que o app não usa
- `ui_settings` (ou `webui_settings`) no `/props` e `/config.json`: o servidor pode mandar ajustes
  padrão e CSS. Hoje o `llama.js` grava a configuração da 1ª visita no `localStorage`. O
  `/config.json` do app responde `{}`.
- `default_generation_settings.params` no `/props`: preenchido com o perfil resolvido, a aba
  Amostragem mostraria os padrões reais do modelo.

---

## 6. O que a interface personalizada tinha e o Llama Chat não tem

| Recurso | Interface personalizada | Llama Chat |
|---|---|---|
| Linha de estado (fila, carregando o modelo, lendo o contexto, pensando) | ✅ | ❌ só "Preparando a resposta..." e o progresso do prompt |
| Anel de contexto e velocidade no cabeçalho | ✅ | ❌ escondidos (há estatísticas por mensagem) |
| "Tentar com <degrau>" na recusa por memória | ✅ | ❌ só o texto |
| Pílula "Ampliando o contexto para…" | ✅ | ❌ escondida |
| Vídeo como quadros | ✅ (com visão) | ❌ |
| Conversas em projetos e nos Recentes | ✅ | ❌ (decisão do dono) |

---

## 7. Recomendações, por ordem

Só no app (sem servidor nem GPU):
1. **"Pular o raciocínio":** esconder o botão no `llama.css` até o servidor ter a rota, ou rotear
   `POST /v1/chat/completions/control` no `chat_ui.rs` quando o edge tiver (item 9).
2. **Compartilhar no Hugging Face:** feito em 05/12 (o dono decidiu esconder). Era: pede decisão do dono. Recomendo esconder, como o gerenciador de
   modelos, porque é uma saída de dados sem aviso.
3. **Pesquisa na web:** mostrar "Indisponível com <modelo>: ele não usa ferramentas" no interruptor e
   avisar no Llama Chat quando as ferramentas saem do pedido.
4. **Amostragem:** feito em 05/12 com a opção (a), escolhida pelo dono. Era: pede decisão do dono entre (a) esconder os seis campos sem efeito na aba do Llama
   Chat e deixar o app como a fonte única, ou (b) mandar `apply=fill` nos pedidos do Llama Chat, para
   o que o dono puser lá valer. Nos dois casos, preencher `default_generation_settings.params` com o
   perfil resolvido.
5. **Esconder o que não funciona:** a aba Voz, o microfone e a pasta de trabalho/@-menções
   (ferramentas do servidor), enquanto não houver backend. Segue a regra "nada de recurso sem
   backend".
6. **Linha de estado por cima do Llama Chat:** usar a telemetria que o app já lê para a pílula do
   cabeçalho dizer "Na fila", "Carregando o modelo" e "Lendo o contexto" durante o pedido do Llama
   Chat.
7. **Recusa por memória:** a mensagem do `edge_message` já cita o menu; um botão "Tentar com
   <degrau>" pede um caminho do Llama Chat de volta ao app (mensagem `postMessage`).
8. **Conferir no app real** (com o dono): links "abrir em nova aba" e downloads da exportação dentro
   do WebView2.

No servidor (repositório `IA_local_server`; deploy é ação do dono):
9. Rota `POST /v1/chat/completions/control` no edge, pela vaga do pedido em andamento, via
   `/upstream/<modelo>/…` do llama-swap.
10. Um `/props` somente leitura por modelo no edge (template, `chat_template_caps`, parâmetros), para
    o `chat_ui.rs` repassar.
11. O deploy do A27 (visão) libera imagens e PDF como imagem nos dois chats.

Não recomendado: ligar `--tools` no llama-server (o modo agente já faz isso, com permissões) e
retomada de respostas (`/v1/stream`), que pede guardar o stream no app.

---

## 8. O que não foi verificado
- Nada foi executado: nem o app real, nem a prévia com o `mock-llm`, nem o servidor.
- O comportamento de links em nova janela e de downloads no WebView2.
- Se o OAuth do Hugging Face (MCP) completa dentro do iframe. O "Compartilhar" aparecia sempre,
  nas ações de cada resposta e no menu da conversa (visto ao escondê-lo, 05/12).
- O "Continuar" e a compactação contra o edge real.
