# Plano mestre "arrumar a casa": servidor local de IA (27/11/2026)

## Contexto

O servidor local (repo `C:\IA\IA_local_server` = Sitr3n01/local-ai-provider, instalação em `C:\IA\local-ai-v2`) acumulou problemas de três tipos:
- **Uso.** O PC fica restrito quando um modelo roda.
- **Medição.** O Qwen 3.8 HauhauCS decodifica a 7,7–10,6 t/s porque o KV transborda para a RAM.
- **Higiene.** O canary instalado roda commits que não estão no GitHub, há noites de teste mortas ou nunca rodadas, branches e worktrees soltos, 21 GiB de lixo num `.git` acidental e documentação desatualizada.

Este plano junta o diagnóstico de hoje (`C:\IA\tmp\ram-otimizacao-20261127\DIAGNOSTICO-RAM.md`), três levantamentos (repo e disco, código, pendências de planos e testes) e uma revisão crítica.

O objetivo é resolver os pontos abertos em fases curtas, cada uma com verificação e rollback.

**Decisões suas que valem para todo o plano**
1. Prioridade: **PC utilizável primeiro**. Modelos grandes só no modo "dedicado".
2. Faxina: listar e propor. Cada remoção passa por você.
3. GPU: só à noite e só com o seu "start". A noite3 **não** roda hoje.
4. Push, merge, deploy e download: sempre com o seu OK. Os deploys você roda elevado (`Deploy-*.ps1`, com prévia e APLICAR).

Não existe uma skill `/debug` nesta sessão. Usei o método de depuração direto: sintoma, causa (com o nível de evidência), correção e verificação.

## 1. Problemas no formato de depuração

Nível de evidência: **M** = medido, **C** = calculado ou lido no código, **H** = hipótese.

| # | Sintoma | Causa (evidência) | Correção (fase) | Como verificar |
|---|---|---|---|---|
| P1 | Decode a 7,7–10,6 t/s, piorando com o contexto | O KV de 128k (2,25 GiB) transborda para a memória compartilhada. A inclinação dá ~14 GB/s, que é PCIe (C). O modelo precisa de 14,3–14,8 GiB e há 10–12 livres com o desktop em 4–4,6 GiB (M) | Desktop com menos VRAM (2.1), perfil de convivência (F4), contexto menor no dedicado | `Medir-Memoria.ps1`: `llama_vram_shr_mib` abaixo de ~1 GiB; t/s a 40k |
| P2 | PC trava ao carregar o modelo | O mmap mapeia 12,5 GiB, e o Windows apara e comprime os apps (M: pico de 2,4 GB no pagefile) | `load_mode` none ou dio (2.3, N1) | Na N1: standby, hard faults e RAM privada durante o load |
| P3 | Com os apps abertos, nenhum modelo é admitido | O `peak_ram_gib` está inflado pelo mmap (WS ≈ tamanho do GGUF), e a reserva física é de 2 GiB (C) | Admissão por `peak_private` medido, atrás de um flag (2.3, só depois da N1) | `capacity_test.go` e `/status` com os apps abertos |
| P4 | A admissão deixa passar perfis que transbordam | A reserva de VRAM é fixa em 3,0, mas o desktop real usa 4–4,6 (C+M). Os recursos do HauhauCS são ESTIMADOS: 11,67 declarado contra 14,3–14,8 calculado | Reserva medida atrás de flag (2.3) e `provenance` dos recursos (F1) | Teste de semântica recusando `estimated` + `enabled` |
| P5 | `healthy=false` enquanto um modelo serve | `ready`/`healthy` olham só o modelo PÚBLICO (Gemma) em `internal/edge/server.go:742,777` (C) | Prontidão por modelo em serviço, mais um mapa `models_ready` (2.2) | Go test; `/status` com o Agent servindo |
| P6 | "no device VRAM budget declared" quando ocioso | O orçamento vem do modelo ATIVO em `gpumemory.go:150` (C). O help da métrica diz "0 = unknown", mas o valor é -1 | Cair para o `vram_mib` do runtime; corrigir o help (2.2) | Go test |
| P7 | 429 no segundo agente do Eigent e no health check do Claude Local | O gate tem 1 ativo e espera 120 s, sem FIFO nem prioridade (`config.go:23-28`, `gate.go`) (C+M) | FIFO por ticket e espera por cliente (2.2) | Go test e logs |
| P8 | O Eigent nunca compacta e vai bater no limite de contexto | O CAMEL 0.2.91a7 usa `token_limit` 999.999.999 para ids desconhecidos (`camel/models/base_model.py:1030-1039` só lê `model_type`) e não trata erro de contexto. O Eigent não passa `token_limit` (C) | Patch local versionado no Eigent (2.4) | Replay de uma tarefa longa (N2) |
| P9 | Turnos de até 533 s contra o timeout de 600 s | O Eigent chama sem streaming e com `init_params.setdefault("timeout",600)` (`app/agent/agent_model.py:457`) (C+M) | `extra_params`: timeout 1800, max_retries 1; esforço medium (2.1) | O próximo uso real do Eigent |
| P10 | Não há log do llama para diagnosticar | `-DisableLog` é sempre passado (`Common.ps1:887/905`); os timings ficam só na memória (`inference.go`) (C) | Gravar `logs/edge-inference.jsonl` e um `--log-file` por modelo (2.3) | Uma linha por requisição, nenhuma de poll |
| P11 | O canary roda código que não está no GitHub | `74ff4f5` e `dfa7668` existem só localmente, e `v2-canary-20261127.1` foi usado por duas releases (M) | Tags, bundle e PRs com merge commit (F0, F1), mais uma guarda de versão no `Release.ps1` | `git merge-base --is-ancestor dfa7668 origin/main` |
| P12 | Override do dono fora do portão de promoção | Gemma e Huge com `function_calling=true` sem teste; HauhauCS (uncensored) `enabled` com recursos estimados (C) | Bloco `owner_override` + `resources.provenance` + regras de semântica + ADR 0025 (F1) | `Test-V2Manifest.ps1` |
| P13 | A noite3 não rodou; a noite2 nunca rodou | O processo de espera (pid 8684) morreu às 10:39 (M). O kit chama b12676 de "produção", mas a produção usa b10549 (C) | Campanha N1–N4 (F3) | Um RESUMO por noite |
| P14 | 21 GiB de blobs GGUF em `C:\IA\.git` | `C:\IA` virou repositório git por acidente. Alguma ferramenta fez `git add` de modelos (22/08 e hoje 14:02–14:05). Hipótese: o Codex rodando em `C:\IA` | Achar o autor e depois remover o `.git` inteiro (F5) | `C:\IA` deixa de ser um repo; os blobs não voltam |
| P15 | Reinícios do router contados como crash | 0x40010004 = os seus próprios desligamentos (eventos 1074 e 6006) (M) | O supervisor trata isso como desligamento, sem backoff (2.2) | Teste do supervisor |

## 2. Fases

### F0: deixar o estado atual seguro (sem GPU, de dia)
1. Criar tags locais anotadas: `rel/canary-20261127T152428Z-90c8bfbb` em `74ff4f5` e `rel/canary-eigent-models-20261127` em `dfa7668`.
2. Fazer `git bundle create C:\IA\backup\git\local-ai-provider-20261127.bundle --all` e conferir com `git bundle verify`.
3. Rodar `git branch --unset-upstream` em `feat/adaptive-inference`, `feat/inkling2-mini-profile` e `base/20260930-consolidated`, que hoje apontam por engano para `origin/main`.
4. Guardar intactos até o próximo deploy: o worktree `C:\IA\IA_local_server-eigent-models-20261127` (o marcador do deploy aponta para ele), `local-ai-v2\state\releases` e `Deploy-Eigent-Models-20261127.ps1`.
5. Investigar, só lendo, quem gravou os GGUF em `C:\IA\.git`: data dos objetos, o cwd das sessões do Codex e ferramentas com auto-snapshot.
6. **OK seu:** fazer o push de `feat/monitor-ux` e do branch do Eigent. Antes, decida se o manifest público vai citar "HauhauCS Uncensored Aggressive". Se não, publique só o monitor-ux e deixe o branch do Eigent no bundle até sair o PR de governança.

Não mexer no checkout main durante as noites: o kit noturno usa `scripts/v2/eval` e `Telemetry.ps1` dele (`noite3/comum.py:17-19`).

**Verificação:** `git tag --contains dfa7668`, `bundle verify` OK e `git branch -vv` sem `[origin/main]` indevido.

### F1: integrar os branches (PRs, sem deploy)
**Ordem:** monitor-ux → Eigent → governança → Dependabot → rebase do adaptive.

- **PR A** (`feat/monitor-ux`): merge commit, não squash, para que `74ff4f5` entre na história do main.
- **PR B** (o branch do Eigent, `dfa7668` intacto): se o PR A for squash, fazer `git rebase --onto origin/main 74ff4f5`.
- **PR C, governança.** Deixa os perfis servíveis, mas fora do portão:
  - Em `config/models.schema.json`: `owner_override {by, date, reason, scope:["canary"], fields}` e `resources.provenance: measured|estimated`.
  - Em `Assert-V2ManifestSemantics` (`scripts/v2/Common.ps1:330`):
    - `estimated` proíbe `final` e `enabled`;
    - um override exige deployments só `canary`;
    - `function_calling` sem teste exige um override que nomeie o campo.
  - Os três perfis voltam a `candidate` com o override. Nenhum estado novo entra no enum.
  - ADR 0025 trata do override e da regra contra artefatos uncensored/abliterated.
  - CHANGELOG Unreleased: o monitor redesenhado, o roster do Eigent, o override e as duas releases de 27/11.
  - Guarda em `scripts/v2/Release.ps1`: recusar uma versão que já esteja em `state/releases/history.json`.
- **Dependabot:** #11, #12, #16, #17 e #20, um OK por PR. No #11, conferir `klauspost/compress ≥ 1.20.2`. O #15 fica bloqueado até diagnosticar o check Go que falha.
- **PR D:** rebase de `feat/adaptive-inference` (worktree `adaptive-s1`) no main novo. Conflitos esperados: `internal/edge/inference_test.go`, CHANGELOG e docs. O conflito de manifest/schema é pequeno.
- Antes de qualquer pull no checkout main (só depois das noites): os arquivos não rastreados `docs/plans/*.md` são idênticos aos que os branches adicionam e abortariam o merge. Remova-os ou mova-os primeiro, e restaure o ajuste `.gguf_file` do schema, que já está guardado em `wip/inkling-campaign-20261123`.

**Verificação:** CI verde (`.github/workflows/ci.yml`), `Test-V2Manifest.ps1` recusando o fixture `estimated` + `enabled`, `go test ./...`.

### F2: convivência sem GPU

**2.1 Ajustes seus, sem código (o ganho mais barato)**
- Desligar o AMD Instant Replay (~0,9–1,5 GiB de VRAM) e pausar o Wallpaper Engine enquanto um modelo roda.
- No Eigent:
  - esforço medium nos workers, em vez de XHigh;
  - no `extra_params` do modelo: `timeout: 1800` e `max_retries: 1`;
  - `stream: true` só depois de testar à noite (tool calls com streaming no CAMEL ainda são risco).

**2.2 Correções no edge (PRs pequenos, cobertos por `go test`)**
- `internal/edge/server.go` (~654-660, 699, 742, 777): `ready`/`healthy` passam a olhar o modelo em serviço, e entra um mapa `models_ready` por id.
- `internal/edge/gpumemory.go:150` (`deviceVRAMBudgetMiB`): sem modelo ativo, usar o `vram_mib` do runtime. Corrigir o help da métrica de pressão.
- Gate (`gate.go`, `config.go`):
  - fila FIFO por ticket;
  - espera configurável por cliente: identificar pela chave ou pelo User-Agent (verificar o que cada cliente envia); o Eigent espera 900 s, os interativos 120 s;
  - `Retry-After` realista.
  - Sem `parallel 2`. Para o health check do Claude Local, ver primeiro se aceita `/v1/models`. Resposta sintética só com ADR.
- `/v1/models`: expor `context_length` (hoje `ContextTokens json:"-"` em `config.go:86`).
- `internal/supervisor/supervisor.go:231-238`: 0x40010004 com evento 1074 = desligamento, sem backoff.

**2.3 Depois do PR D (ele mexe em `Common.ps1` e `inference.go`)**
- **Schema e gerador:**
  - novos campos opcionais `load_mode` (`auto|none|mmap|dio`, sem `mlock`), `poll` e `prio` em `$defs.model` (`models.schema.json:530`);
  - emitir em `New-V2LlamaServerArguments` (`Common.ps1:733`), entre `--context-shift` e `--jinja`;
  - `Assert-V2CommandFlagsSupported` (`:610`) já recusa runtimes sem o flag (por exemplo, o 10225 do Gemma);
  - casos em `Test-V2ConfigGeneration.ps1` e `Test-V2Manifest.ps1`. Sem campo novo, o `llama-swap.canary.yaml` gerado não muda nem um byte.
- **Admissão** (`internal/edge/capacity.go`):
  - `peak_private_gib` e `measured_with {load_mode, runtime, data, desktop_vram_mib}`;
  - reserva de VRAM medida: `max(1,5; p95 do dedicado fora do llama em 5 min + 0,5)`, reusando os contadores de `internal/monitor/gpucounters.go`;
  - tudo atrás de `CIA_EDGE_VRAM_RESERVE=static|measured` e de um flag de RAM, com default estático, e ligado só depois da N1.
- **Observabilidade:**
  - `inference.go`, no fim de cada requisição: gravar em `logs/edge-inference.jsonl` (20 MB × 5) modelo, cliente, status, `queue_wait_ms`, `prompt_n`, `cache_n`, `predicted_n`, `prompt_ms` e `predicted_ms`, a VRAM dedicada e compartilhada do processo llama e a RAM disponível;
  - levar para o main o filtro de polls do monitor-ux;
  - unificar os limiares de spill (1024/700/400) numa constante com níveis;
  - trocar `-DisableLog` (`Common.ps1:905`) por `--log-file` por modelo, rotacionado pelo supervisor, e conferir o volume na N1.

**2.4 Limite de contexto no Eigent (P8)**
A opção sem patch não existe nesta versão do CAMEL: conferi no código.

A solução é um patch local versionado em `resources\backend\app\agent\agent_model.py`:
- ler `token_limit` de `extra_params` com `pop`, para não chegar ao SDK;
- passar `token_limit=` ao `ListenChatAgent`;
- limiar de resumo ~75%;
- um script com conferência de hash, que se reaplica depois de cada atualização do Eigent. Precisa do seu OK.

Regras: o `token_limit` tem que ser ≤ ao menor contexto para onde o modelo pode rotear (64k na convivência). Descartados: alias de id conhecido pelo CAMEL, compactação no servidor e `context_shift`.

### F3: campanha noturna (cada noite só com o seu "start"; nenhuma muda o manifest)

**Pré-condições de toda noite:**
- o kit apontado para um worktree fixo `tune-<data>`, nunca para o main mutável;
- edge drenado e Eigent/Claude Local fechados;
- nenhum reboot pendente;
- os limites de aborto do kit ativos (RAM livre < 2 GiB, commit).
- No COMO-RODAR, corrigir o rótulo: a produção do Agent é b10549. O MTP medido em b12676 só vale se o b12676 for promovido.

| Noite | Conteúdo | Pré-requisito | Decide |
|---|---|---|---|
| N1, memória | O lastro primeiro (`noite3/lastro.py`, nunca rodou na GPU): ~4,6 GiB de VRAM + ~22 GiB de RAM sintéticos. Depois, com o Agent Q3_K_XL e o HauhauCS Q3_K_P: `load_mode` {mmap, none, dio}; ctx {64k, 96k, 128k} × blocos na CPU {0, 4, 8, 12, 20}; `--poll` {0, 50} × threads {4, 8} | Kit N1 montado de dia (extensão de `noite3/medir.py`); lastro estável por 15 min | Recursos medidos no lugar dos estimados; o maior ctx sem spill; se a reserva medida e a admissão por RAM privada podem ser ligadas |
| N2, quantizações de convivência | Download com OK: HauhauCS Q2_K_P (10,68 GB) e Unsloth UD-IQ3_XXS (10,93 GB). Cabe tudo na GPU com o lastro? Eval mais difícil + retention v2 (a suíte de 34 casos está saturada); replay de uma tarefa longa do Eigent com o patch 2.4; `stream: true` | Eval difícil pronto; patch 2.4 aplicado | O perfil de convivência e a quantização |
| N3, resto da noite3 | runtime (Vulkan b12811 contra HIP), mtp, suite; `profundo` e `inkling` opcionais | — | A entrada Vulkan no manifest; MTP só com ganho ≥1,3× e a mesma suíte; os primeiros placements (ADR 0024) |
| N4, resto da noite2 | Gemma: suíte + `function_calling` em b12676 contra 10225; ubatch; sessão longa no perfil escolhido | N1 e N2 decididas | Manter ou derrubar o override de `function_calling` no Gemma e no Huge; promover o b12676 |

### F4: perfis e modo convivência/dedicado
- **Perfis:**
  - `*-conv`: 64k, `cache_ram 2048`, ~6–8 checkpoints, e `load_mode`, `poll` e `threads` vindos da N1.
  - `*-ded`: Q3_K_P em 64–96k, não 128k, porque com os apps abertos o 128k transborda de qualquer jeito.
  - Os dois com `provenance: measured`.
- **O modo é política de roteamento no edge.**
  - O llama-swap estático tem os dois perfis.
  - `POST :18091/mode` e um alias estável (`agent`) resolvido pelo modo; a troca só acontece com o gate ocioso.
  - Na tray, um item de menu. No monitor, um selo e um checklist do dedicado (fechar o Firefox, desligar o Replay).
  - O Eigent aponta para o alias, com `token_limit` ≤ 64k.
- **Deploy:** você roda `C:\IA\Deploy-*.ps1` com prévia e APLICAR, com versão nova e única.

### F5: limpeza (lista para o seu OK item a item; depois das noites)

| Item | Tamanho | Proposta |
|---|---|---|
| `C:\IA\.git` (blobs GGUF, sem nenhum commit) | ~21 GiB | Depois de achar o autor (F0.5), remover o `.git` inteiro |
| Worktrees `release-20261125`, `release-20261127`, `fase0-go`, `inkling-profile` | pequeno | Remover. Manter `eigent-models-20261127` e `adaptive-s1` |
| Branches já mesclados (9) + `feat/operator-console`, `round/20260825-final-roster` | — | Conferir com `git cherry` e apagar (estão no bundle) |
| Runtimes b12649-mix, b12649-vulkan, b12728-rocm-10.0 (quebrado) + zips | ~3,2 GiB | Apagar. b12676 e b12811 ficam até a N3 |
| Entrada `amd-rocm-baseline` (b8407) e a pasta `C:\IA\local-llama` | 2,2 GiB | PR tirando a entrada; depois apagar a pasta |
| Entrada retirada `qwen38-27b-huge-256k` (aponta para arquivo ausente) | — | PR removendo |
| `unsloth-catalog` Q4_0 sem uso | 6,5 GiB | Apagar |
| `toolchains\go1.26.5` | 1,3 GiB | Apagar (repo e CI usam 1.26.11) |
| `C:\IA\tmp` (rascunhos) | 1,5 GiB | Só depois das noites, mantendo os `resultados` |
| `state/releases` | 1,4 GiB | Manter as 3 últimas |
| 8 `Deploy-*.ps1` na raiz | — | Mover para `C:\IA\Deploy\arquivo\` |
| `benchmarks/campaign-*` e relatórios E1-E4 / QWEN38-64K não rastreados | pequeno | Commitar num PR de registros |
| Docs: CHANGELOG, `LOCAL_AI_ARCHITECTURE.md`, docs corrigidos só no adaptive, ADRs Proposed (retirar a 0010 é decisão sua), índice da memória | — | PR de docs depois do D; consolidar a memória |

### F6: adiado e fora do plano
- **Adiar:**
  - llama-swap v240→v275;
  - verificador de updates de runtime;
  - piloto de quantização dinâmica;
  - draft DSpark;
  - slot save/restore;
  - SSE e troca automática quando ocioso;
  - o perfil Inkling;
  - coerção de argumentos string→array;
  - `message_start input_tokens 0` (`anthropic.go:630`, barato, entra em qualquer PR).
- **Não fazer:**
  - Mem Reduct ou RAMMap esvaziando memória durante a inferência;
  - `mlock`;
  - `parallel 2`;
  - `context_shift` em agentes;
  - mudar a admissão sem medição;
  - deploy com o Eigent gerando;
  - várias variáveis num deploy só.
- **Só você:**
  - revogar a sessão Codex/OpenAI exposta no incidente de 20/07;
  - ajustes do Windows e do Radeon;
  - a decisão de mais RAM (64 GB).

## 3. Verificação de ponta a ponta
1. **F0/F1:** tags, bundle e CI verde; `dfa7668` ancestral de `origin/main`; testes de semântica cobrindo override e provenance.
2. **F2:** `go test ./...`, `Test-V2ConfigGeneration.ps1` e `Test-V2Manifest.ps1`. Sem campos novos, o `llama-swap.canary.yaml` gerado sai idêntico. O `/status` mostra `healthy` certo com o Agent servindo. O `edge-inference.jsonl` tem uma linha por requisição.
3. **F3:** um `resultados\RESUMO.md` por noite, com os números que substituem as estimativas.
4. **F4:** uma sessão real de dia com o Eigent e `C:\IA\tmp\ram-otimizacao-20261127\Medir-Memoria.ps1` rodando. Critérios: memória compartilhada da GPU do llama < ~1 GiB, nenhuma compressão em massa dos apps no load, decode ≥ ~18 t/s a 40k, nenhum 429 no Claude Local, nenhum timeout no Eigent.
5. **Rollback por fase:** revert do PR, flags `static` e `Rollback-V2Deployment.ps1`.

## 4. Riscos principais
1. **Perder a linhagem do deploy** (commits locais, squash, remoção de worktree). Mitigação: F0 inteira.
2. **A ferramenta que grava GGUF no `C:\IA\.git` volta a fazer isso.** Apagar sem achar a causa não resolve.
3. **Noites inválidas:** rótulo errado, kit preso a um checkout que muda, edge servindo durante o teste, lastro nunca validado, suíte saturada.
4. **Admissão alterada sem dados:** recusar tudo de dia, ou admitir demais e transbordar. Mitigação: flags `static` até a N1.
5. **O patch do Eigent quebrar** a cada atualização ou mascarar erros. Mitigação: script com conferência de hash e replay na N2.

## Arquivos principais
`scripts/v2/Common.ps1`, `config/models.schema.json`, `config/models.yaml`, `internal/edge/{server.go,capacity.go,gpumemory.go,gate.go,config.go,inference.go}`, `internal/supervisor/supervisor.go`, `scripts/v2/{Test-V2ConfigGeneration.ps1,Test-V2Manifest.ps1,Release.ps1}`, `C:\IA\tmp\plano-servidor-20261125\noite3\*` (base do kit N1), Eigent `resources\backend\app\agent\agent_model.py` (patch local).
