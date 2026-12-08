# Plano — painel cia-monitor: qualidade de vida, inteligência e redesign

Data: 2026-11-27 · Base: `main` em `e59337e` · Escopo: `internal/monitor` (página + backend), pequenos
ajustes em `internal/edge`, documentação e release.

**Status (2026-11-27):** implementado na branch `feat/monitor-ux` — Fases 1, 2 (itens 2.1–2.5), 3 (direção
"Cockpit + abas") e 4 (fixtures por build tag, testes Go e jsdom). Os opcionais 2.6 (trocar quando terminar) e
2.7 (SSE) ficaram de fora, como previsto; decisão registrada na ADR 0023. Falta a Fase 5 (release canary).

Este plano parte da investigação de 2026-11-27 (painel ao vivo + código). Os achados que o motivam estão
resumidos na seção 1; as fases 1–5 dizem o que muda, onde, e como se verifica.

---

## 0. Princípios (valem para todas as fases)

1. **A lente segue o contexto.** Todo número de admissão/capacidade diz *de qual modelo* é. A ordem de
   prioridade é: operação em andamento → modelo carregado → modelo escolhido no seletor → modelo público.
2. **Explicar, não só recusar.** Toda recusa vem com o número que falta e, quando houver, o que liberar.
3. **O DOM é estável.** Um card é criado uma vez por id e atualizado no lugar; nada que o operador possa
   clicar, focar ou expandir é recriado por causa de um número que oscilou.
4. **Nada some sem rastro.** Resultado de operação, recusa, troca de modelo e queda do edge vão para uma
   linha do tempo que sobrevive a 15 s, à troca de aba e ao recarregamento da página.
5. **As garantias atuais não mudam:** CSP `default-src 'none'; script-src 'self'; style-src 'self'`
   (sem CDN, sem fonte web, sem `style=""` no HTML), nenhum `innerHTML` (`TestTheScriptNeverParsesDataAsMarkup`),
   loopback apenas, confirmação nativa do Windows para toda mutação, o monitor não guarda segredo nem
   conteúdo de prompt/resposta. Textos novos vindos do backend chegam como **códigos + números**, e a
   página os traduz (mesmo padrão de `ACTION_ERRORS`).
6. **Aditivo.** O snapshot só ganha campos; nenhum campo existente muda de significado, para que uma página
   antiga e um monitor novo (ou o contrário) continuem funcionando durante a troca de release.

---

## 1. Achados que o plano resolve

| # | Achado | Onde | Fase |
|---|---|---|---|
| A1 | `status.capacity` e `status.ready` são só do modelo público; a página os usa na pílula ("Não pronto" enquanto outro modelo gera), no aviso "modelo público não pode ser admitido", nas etiquetas RAM/Commit e no "requer X GiB" | `edge/server.go:699,742`; `app.js:654,714,745,870,583` | 1 |
| A2 | Grade da aba Modelos recriada a cada ~2 s (6× em 12 s): clique em "Carregar" pode se perder, foco/hover/`<details>` resetam | `app.js:1559,1402` | 1 |
| A3 | Card de estado ignora a operação pendente; durante uma troca pode piscar "Ocioso · o modelo público carrega na primeira requisição" | `app.js:526-585` | 1 |
| A4 | Recusa genérica ("sem capacidade", "Sem memória agora") apesar de o snapshot ter requerido vs folga | `app.js:325,1811` | 1 |
| A5 | Resultado da operação some em 15 s; backend guarda só a última operação | `app.js:1728`; `control.go:139,211` | 1 (paliativo) + 2 |
| A6 | Confirmação sem contagem; botão diz "Carregar" quando é troca | `index.html:113`; `app.js:1942` | 1 |
| A7 | Card Segurança e `MONITOR.md` falam em duas ações; há três (encerrar processo de outra ferramenta) | `index.html:321`; `docs/MONITOR.md` | 1 |
| A8 | Sem progresso real de carregamento (só barra indeterminada), sem tempo decorrido nem estimativa | `app.js:630` | 2 |
| A9 | `recent_events` do edge descartado; no edge, o anel de 100 eventos é inundado pelo polling de `/api/v1/status` | `monitor/edge.go`; `edge/server.go:235` | 2 |
| A10 | Interferências invisíveis: AMDRSServ.exe com 45% do motor de vídeo e 1,5 GiB de VRAM em ocioso; RAM ocupada por apps impedindo 3 de 4 modelos | (não existe) | 2 |
| A11 | Histórico de 2 min, tabela de 12 linhas, sem marcador de sessão nem exportação — pouco para rodadas noturnas | `collector.go:23`; `app.js:1269` | 2 |
| A12 | Visual: layout centrado em ~1280 px em telas largas, cards vazios grandes, hierarquia plana | `app.css` | 3 |

---

## 2. Fase 1 — Comportamento do frontend (sem mudar a API)

Arquivos: `internal/monitor/web/assets/app.js`, `index.html`, `app.css`, `docs/MONITOR.md`.
Pode ser um PR isolado e é o de maior retorno por linha.

### 1.1 Lente contextual (A1)
- Nova função `lensModel(snap)` → `{ id, why: 'operation'|'loaded'|'selected'|'public' }`.
- `admission()` passa a ler `modelStatus(status, lens.id).capacity` em vez de `status.capacity`.
  Com modelo carregado, os cards RAM/Commit/VRAM descrevem **o processo carregado** e mostram o veredito
  do **modelo escolhido** só como etiqueta nomeada ("Qwen 3.8 agent: faltam 3,4 GiB").
- Pílula: estados "Servindo · <modelo>", "Gerando", "Carregando", "Pronto para carregar", "Edge offline".
  `status.ready` (público) deixa de ter precedência sobre a fase; vira uma dica secundária só quando
  nada está carregado.
- Aviso "modelo público não pode ser admitido" só aparece quando nenhum modelo está carregado **e** o
  operador não escolheu outro; caso contrário o aviso fala do modelo da lente.
- Subtítulo ocioso: "Nenhum modelo carregado · próximo pedido carrega <público>" só quando o público é
  admissível; senão diz o que impede.

### 1.2 DOM estável (A2)
- Helper `keyedList(container, items, idOf, create, update)`: cria um nó por id uma vez, atualiza campos
  com `setText`/`setTone`, remove só ids que sumiram, reordena com `insertBefore` quando a ordem muda.
- Aplicar em: grade de modelos, fontes de inferência (Monitor e Modelos), tabela de processos, tabela de
  requisições (novas linhas entram no topo com animação discreta, respeitando `prefers-reduced-motion`).
- `<details>` "Instalados": estado aberto/fechado guardado por id da fonte (memória da página).
- Teste manual de regressão: segurar o mouse sobre "Carregar" por 10 s e clicar; foco por teclado
  (Tab) permanece no botão por 10 s.

### 1.3 Recusas com números (A4)
- `refusalDetail(entry)` por motivo:
  - `insufficient_physical_memory` → "faltam X GiB de RAM física (requer R, livre L)".
  - `insufficient_commit_headroom` → "faltam X GiB de commit (requer R, folga L)".
  - `insufficient_vram_budget` → "não cabe na VRAM declarada (requer R de D GiB)" — **não** é "agora".
  - `resource_profile_incomplete` → "perfil incompleto: falta <campo>" — não é memória.
  - `artifact_*` → mantém as frases atuais.
- Opções do seletor: "Qwen 3.8 27B · faltam 3,4 GiB RAM" (desabilitada, mas legível); tooltip completo.
- Quando o motivo é RAM e existe uma fonte externa encerrável, a frase aponta para ela (já existe o dado).

### 1.4 Card de estado reflete a operação (A3, A6)
- Se `currentOperation()` está pendente, ela manda no card de estado:
  - `awaiting_confirmation` → título "Confirme no Windows", contagem regressiva de 45 s a partir de
    `requested_at` (relógio do servidor via `generated_at`, para não depender do relógio do navegador),
    barra que esvazia.
  - `running` + troca → etapas "Descarregando <atual>" → "Carregando <novo>" (a partir do
    `process_state` do edge), com tempo decorrido.
  - terminou → cartão de resultado ("<modelo> carregado em 41 s" / motivo da falha) que fica até ser
    dispensado ou até a próxima operação (paliativo de A5 até a Fase 2).
- Botão principal: "Carregar <modelo>" quando nada está carregado; "Trocar para <modelo>" quando há
  outro; linha de consequência visível abaixo ("descarrega Gemma 4 12B primeiro").
- "Descarregar" ganha o nome do modelo.

### 1.5 Texto e estados vazios (A7)
- Segurança: "Três ações: carregar, descarregar, e encerrar o processo de modelo de outra ferramenta".
  Ajustar `docs/MONITOR.md` ("Controls") e o comentário de `control.go`.
- "Fontes de inferência" vazia vira uma linha compacta em vez de um card alto com parágrafo.

**Aceite da Fase 1:** com Qwen carregado e Gemma público, nenhum texto da página cita Gemma exceto o
seletor/aba Modelos; a pílula diz "Servindo · Qwen…"; nenhum nó da grade é recriado em 30 s sem mudança
de roster/estado; toda opção desabilitada diz quanto falta.

---

## 3. Fase 2 — Backend do monitor (+ ajustes pequenos no edge)

Todos os campos novos são aditivos no snapshot. Cada item tem teste Go próprio.

### 2.1 Diário de operações (A5)
- `controller` passa de `current *operationView` para um anel de 32 operações (`history`), com
  `requested_at`, `confirmed_at`, `started_at`, `finished_at`, `outcome`, `error`, `duration_ms`.
- `snapshot.control.history` (últimas 10) e `snapshot.control.load_stats[model] = {count, p50_ms, last_ms}`
  calculado só de operações `succeeded` do tipo switch.
- Em memória; persistência em disco fica fora (o monitor não escreve estado hoje — manter assim).
- Testes: ordem, limite do anel, estatística ignora falhas/recusas, reinício zera.

### 2.2 Progresso real de carregamento (A8)
- Edge (pequeno): incluir `artifact.bytes` em `model_statuses[].artifact` e `reserve_vram_gib` já existe
  no JSON do edge — adicionar o campo em `edgeCapacity` do monitor (`monitor/edge.go`).
- Monitor: `activity.progress` enquanto a fase for `loading` (por operação **ou** cold start):
  - `stage`: `unloading` | `reading` | `warming`.
  - `vram_mib` do processo do modelo (`hardware.model_process`) vs alvo = `required_vram_gib − reserve`;
    para modelos com MoE na CPU, também `private_bytes` vs `required_physical_gib − reserve`.
  - `elapsed_ms` e `eta_ms` (de `load_stats`, quando houver ≥1 carga anterior desse modelo).
  - `ratio` = máximo entre as frações acima, limitado a 0,99 até o router dizer `ready`.
- Testes: estimador com amostras sintéticas (VRAM crescendo, MoE, sem processo, sem histórico).

### 2.3 Linha do tempo de eventos (A5, A9)
- `timeline.go`: o coletor compara snapshot anterior e atual e emite eventos com **código + parâmetros**:
  `model_loaded{model, by: operation|cold_start, ms}`, `model_unloaded{model}`, `operation_*`,
  `edge_down`, `edge_up`, `vram_pressure{state}`, `request_failed{status, model}`,
  `capacity_changed{model, available, reason}` (só para lente/público, com histerese de 10 s para não
  piscar na fronteira), `external_started/stopped{label}`, `temp_high{c}`.
- Anel de 200 em memória; snapshot leva os 50 mais recentes.
- Edge (pequeno): não gravar no anel `recent_events` os GETs bem-sucedidos de `/api/v1/status`, como já
  é feito para a telemetria (`edge/server.go:235`); teste espelhando o existente.

### 2.4 Avisos inteligentes e pré-voo (A10)
- `advisories.go` produz `snapshot.advisories[] = {code, severity, params}`:
  - `gpu_foreign_vram` — processo sem ferramenta de inferência com > 1 GiB de VRAM (ex.: AMDRSServ 1,5 GiB).
  - `gpu_video_engine_busy` — motor `VideoCodec/VideoEncode` > 10% por mais de 30 s (gravação/Instant
    Replay). Requer agregar `engtype_*` em `gpucounters.go` (o padrão do contador já tem o tipo).
  - `ram_short_for_lens` — RAM livre abaixo do exigido pelo modelo da lente, com os maiores consumidores.
  - `vram_paging`, `gpu_hot`, `edge_status_stale`.
- `snapshot.memory_consumers` (top 5 por memória privada, nome + bytes) a partir da tabela de processos
  que `hardware_windows.go` já lê; nenhum argumento de linha de comando, nenhum caminho.
- Página: faixa de avisos no topo + painel "Pré-voo" (lista verde/âmbar/vermelha) para rodadas.
- Testes: cada regra com amostras sintéticas, histerese, nenhum campo de texto livre.

### 2.5 Histórico longo e modo rodada (A11)
- Segunda resolução no coletor: 1 h a cada 10 s (360 pontos, média e pico) para todas as séries.
- Novo `GET /api/history?range=1h` (somente leitura, mesmo host check, mesma CSP; `TestHandlerIsReadOnly`
  estendido). O snapshot de 1 s continua com 2 min.
- `maxMeteredRequests` 64 → 256.
- Página: "Marcar início da rodada" guarda um marcador local (localStorage) e mostra totais/médias desde
  ele; "Exportar CSV/JSON" gera o arquivo no navegador a partir do que o monitor tem em memória.

### 2.6 Trocar quando terminar (opcional, exige ADR)
- Novo estado `awaiting_idle`: a confirmação nativa acontece na hora; a execução espera o gate esvaziar
  por até 10 min; nova mutação `cancel` só cancela a operação pendente do próprio monitor.
- Revisão de segurança: a janela de confirmação precisa dizer "quando a requisição atual terminar".

### 2.7 Push em vez de polling (opcional)
- `GET /api/stream` (`text/event-stream`) enviando o snapshot codificado a cada tick; a página cai para
  polling se o stream falhar. `connect-src 'self'` já cobre. Ganho: transições sem atraso de 1 s.

**Aceite da Fase 2:** uma troca mostra etapas, % e ETA; o resultado continua visível depois de 10 min e
de um F5; com o Instant Replay ligado aparece um aviso nomeando AMDRSServ.exe; com Unity aberto, Qwen
mostra "faltam X GiB" e os maiores consumidores.

---

## 4. Fase 3 — Redesign visual

### Decisão (2026-11-27): Cockpit + abas

Das cinco direções da prévia (canvas "IA Local — 5 redesigns do painel"), a escolhida é a combinação:

| Aba | Base visual | O que ela faz |
|---|---|---|
| **Monitor** | Cockpit | Card de estado com etapas da operação e progresso real; faixa de avisos; quatro cards de "cabe/não cabe" (VRAM, RAM física, Commit, GPU com motores) comparando o uso atual com o pedido do modelo da lente; sensores compactos; requisições recentes + linha do tempo lateral |
| **Modelos** | Biblioteca | Lista de modelos com veredito por modelo ("cabe · margem 1,0 GiB" / "faltam 2,4 GiB de RAM"); clicar muda a lente; painel do modelo escolhido com ação contextual (carregar, trocar, descarregar, aguardar, bloqueado com os maiores consumidores de RAM); coluna "Esta máquina" com barras empilhadas de VRAM/RAM/commit por dono; "Em outras ferramentas" recolhido |
| **Rodada** | Rodada | Pré-voo, totais desde o marcador, linha do tempo em faixas (modelo, requisições, energia, VRAM, eventos), requisições com filtro, eventos, exportar CSV/JSON |
| **Conexão** | Cockpit | Endpoints, implantação, runtimes, segurança (texto corrigido para três ações) |

Regras de unificação:
- **Um só conjunto de tokens** (os do Cockpit) para as quatro abas. Tema escuro = paleta do Cockpit; tema claro
  derivado da paleta da Biblioteca. O botão de tema atual continua.
- **Cores categóricas por modelo** (da Rodada: azul para um, laranja para outro) usadas igualmente na faixa de
  modelo, nas requisições e nos pontos da linha do tempo. Estado continua com verde/âmbar/vermelho/azul.
- Não existe aba "Eventos" separada: a linha do tempo curta fica no Monitor e a completa na Rodada.
- A barra de prévia de estados das pranchas **não** entra no produto; vira o modo fixture de desenvolvimento
  (Fase 4).
- Elementos do Console e do Calmo que ficam: os códigos de evento com parâmetros (Console) servem de formato
  interno da linha do tempo; as frases do Calmo servem de texto do card de estado.

- Entregas: `tokens.css` (paleta, tipografia, espaçamento, raios, sombras, tema claro/escuro),
  `components.css` (card, pílula, badge, barra, gauge, timeline, toast, botão), `app.css` (layout),
  `index.html` (estrutura nova), ícones no sprite atual.
- Fontes: só pilhas do sistema (Segoe UI Variable / Inter se instalada / system-ui; Cascadia Mono /
  Consolas para números), porque a CSP proíbe fontes externas.
- Layout fluido até 1920 px (sem a coluna fixa de ~1280 px), 16 px de margem no celular, foco visível,
  `aria-live` para mudança de fase, contraste AA nos dois temas, `prefers-reduced-motion`.
- Implementar **depois** das Fases 1–2, para o redesign já nascer com lente, progresso, linha do tempo e
  avisos — e não redesenhar duas vezes.

---

## 5. Fase 4 — Verificação

- Go: testes novos por item (diário, progresso, timeline, avisos, histórico, rota nova somente leitura,
  exclusão do anel no edge). `go test ./internal/monitor/... ./internal/edge/...` verde.
- Página: não há runner JS no repo. Proposta: modo **fixture** só em build de desenvolvimento
  (build tag `monitorfixtures`, nunca no binário de release) que serve snapshots gravados:
  ocioso, confirmando, trocando, gerando, bloqueado por RAM, ferramenta externa, edge offline,
  monitor sem resposta. Cada estado verificado no navegador (DOM + capturas claro/escuro/celular).
- Regressões específicas: CSP sem violações no console; `TestThePageNeedsNothingThePolicyForbids` e
  `TestTheScriptNeverParsesDataAsMarkup` continuam passando.

## 6. Fase 5 — Release

- Build pelo `Build-V2Binaries.ps1`, release canary, implantação elevada pelo operador (mesmo padrão dos
  `Deploy-Canary-*.ps1`), `Test-V2Installation.ps1`. Nunca durante uma noite de testes.
- Página e monitor da mesma release; como os campos são aditivos, a ordem edge→monitor não importa.

---

## 7. Ordem dos PRs

| PR | Conteúdo | Depende de | Tamanho |
|---|---|---|---|
| 1 | Fase 1 inteira (lente, DOM estável, recusas, card de estado, textos) | — | M |
| 2 | Edge: `artifact.bytes`, exclusão de `/api/v1/status` do anel; monitor lê `reserve_vram_gib` | — | P |
| 3 | Diário de operações + linha do tempo | 2 | M |
| 4 | Progresso de carregamento + ETA | 2, 3 | M |
| 5 | Avisos/pré-voo + consumidores de RAM + motores da GPU | 3 | M |
| 6 | Histórico longo, rota `/api/history`, modo rodada e exportação | 3 | M |
| 7a | Redesign: tokens únicos (escuro/claro) + aba Monitor no visual Cockpit + Conexão | 1, 3, 4 | M |
| 7b | Redesign: aba Modelos no visual Biblioteca (lente por clique, barras "Esta máquina", consumidores de RAM) | 1, 5, 7a | M |
| 7c | Redesign: aba Rodada (pré-voo, faixas, totais, exportação) | 5, 6, 7a | M |
| 8 | Opcionais: trocar-quando-terminar (com ADR) e SSE | 3 | M |

As funções de lógica do PR 1 (`lensModel`, `refusalDetail`, `keyedList`) são escritas para sobreviver ao
redesign: o PR 7 troca a marcação e o CSS, não a lógica.

ADR nova (0023 — "o monitor explica e acompanha") antes do PR 3: registra a lente contextual, o diário,
os avisos como códigos, a rota de histórico e o que continua proibido.

## 8. Riscos

- **Reconciliação de DOM** introduz bugs sutis de ordem/remoção → fixtures cobrindo entrada e saída de
  modelos/fontes.
- **Contadores PDH por motor** custam CPU → ler na mesma consulta que já existe; medir o custo do tick.
- **Histerese** mal calibrada gera eventos em rajada na fronteira de RAM (Gemma hoje tem ~1 GiB de margem).
- **Escopo:** 2.6 e 2.7 são opcionais e só entram se 1–6 estiverem estáveis.
- **Edge em uso por outras frentes** (worktrees `inkling-profile`, `release-20261125`): o PR 2 é pequeno e
  deve ser rebaseado sobre o que estiver em `main` no momento.
