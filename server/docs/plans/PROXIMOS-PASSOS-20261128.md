# Próximos passos do servidor local de IA (backlog para agentes, 28/11/2026)

> **Passagem de 29/11:** o resumo completo para quem continua está em `C:\Users\Sitr3n\Documents\Github\IA_SH_2\docs\PASSAGEM-20261129.md`. Ele cobre o estado dos branches, o que está em produção, os perfis por modelo e a ordem dos próximos passos. O branch mais completo é o **`feat/context-tiers-edge` (`aeb4ff1`)**, que já contém o roster, a fila FIFO e os degraus. **Antes de qualquer noite de GPU, faça o S9.**

Este arquivo é o ponto de entrada para quem for trabalhar no `local-ai-provider` (este repositório) e na campanha com GPU. O plano completo, com o diagnóstico de cada problema (P1–P15) e as fases F0–F6, está em [`PLANO-MESTRE-ARRUMAR-A-CASA-20261127.md`](PLANO-MESTRE-ARRUMAR-A-CASA-20261127.md). O app central que consome este servidor é outro repositório: `C:\Users\Sitr3n\Documents\Github\IA_SH_2`, e o backlog dele está em `docs/PROXIMOS-PASSOS.md`.

## Regras (valem para todos os cards)
1. **GPU e campanhas noturnas** só com o "start" do dono, uma noite por vez. Antes de cada noite:
   - edge drenado;
   - Eigent e Claude Local fechados;
   - nenhum reboot pendente;
   - limites de aborto ativos.
2. **Push, PR, merge, deploy e download** só com o OK do dono. Quem roda os deploys é o próprio dono, elevado, com `C:\IA\Deploy-*.ps1`: primeiro a prévia, depois APLICAR, sempre com uma versão nova e única.
3. **Não mexa** no checkout `main` durante uma noite (o kit noturno usa `scripts/v2/eval` e `Telemetry.ps1` dele), nem em `C:\IA\local-ai-v2` (a instalação ativa), salvo pelo script de deploy.
4. **Manifest:**
   - Toda capacidade nova entra como `false` até o contrato dela passar (`docs/MODEL_PROMOTION.md`).
   - Recursos não medidos são estimativas e precisam aparecer como tal.
   - Proibido: `parallel 2`, `mlock` e `context_shift` em agentes.
5. **Ferramentas e verificações:**
   - Go: `C:\IA\toolchains\go1.26.5\go\bin\go.exe` (a pasta tem esse nome, mas o binário reporta go1.26.11, igual ao `go.mod`).
   - Antes de entregar: `gofmt`, `go vet ./...`, `go test ./...` e os scripts PowerShell que a CI roda (`.github/workflows/ci.yml`: `Test-V2Manifest.ps1`, `Test-V2ConfigGeneration.ps1` etc.).
   - Não há gcc, então `-race` não roda aqui.

## Estado em 28/11
- **O que o canary roda:** `dfa7668` (tag `rel/canary-eigent-models-20261127`), que contém `74ff4f5` (monitor-ux, tag `rel/canary-20261127T152428Z-90c8bfbb`). Nenhum dos dois está no `origin/main`. Há um backup completo em `C:\IA\backup\git\local-ai-provider-20261127.bundle`.
- **Worktrees** (em `.claude/worktrees/`):

| Worktree | Branch | O que tem | Commit? |
|---|---|---|---|
| `edge-gate-fifo` | `feat/edge-gate-fifo` (de `dfa7668`) | Gate FIFO por ticket, espera por cliente, `Retry-After` estimado, `context_length` em `/v1/models`, fila no status, atalho do ping de saúde do Claude Desktop, ADR 0026 (Proposed) | sim, local (`7532728`, 29/11) |
| `roster-20261128` | `config/roster-20261128` (de `dfa7668`) | 5 candidatos novos no manifest, catálogos do Codex e do OpenCode regenerados, relatório `docs/reports/ROSTER-CANDIDATES-20261128.md`, correção de dois testes que já falhavam no `dfa7668` | sim, local (`3f2bad4`, 29/11) |
| `context-tiers` | `feat/context-tiers-manifest` (do roster) | Degraus de contexto (placements) e perfis de amostragem no schema, no gerador e nos dados; Coding-Monkey novo; ADR 0024 (Proposed) | sim, local (`20cc964` código, `5e84bfd` dados) |
| `context-tiers-edge` | `feat/context-tiers-edge` (manifest + fifo) | **Contém tudo acima.** Mais o edge: escolha de degrau (automática e manual), subida no estouro, moldagem de amostragem (`X-CIA-Sampling`), bloco `cia` em `/v1/models`, status do degrau e da recarga; ADR 0027 (Proposed) | sim, local (`34ae38a` merge, `aeb4ff1`) |
| `monitor-ux` | `feat/monitor-ux` (`74ff4f5`) | Redesenho do cia-monitor | sim, falta o push |
| `../IA_local_server-eigent-models-20261127` | `codex/eigent-model-roster-20261127` (`dfa7668`) | Roster do Eigent (HauhauCS etc.) | sim, falta o push. Guarde até o próximo deploy: o marcador do deploy aponta para ele |
| `adaptive-s1` | `feat/adaptive-inference` | Plano adaptativo, contagem de drafts | sim, falta o rebase |
| `inkling-profile` | `feat/inkling2-mini-profile` | Perfil do Inkling 2 Mini | o Inkling fica no roster (decisão do dono, 28/11) |

- **Modelos novos baixados e conferidos** (tamanho e SHA-256, cada um com `PROVENANCE.json`) em `C:\IA\models`:
  - `gpt-oss-20b-GGUF`
  - `Swift-1.5-Qwen3.8-27B-GSQ-RCO-GGUF`
  - `Qwen3.8-27B-byteshape-GGUF`
  - `gemma-4-26B-A4B-agentic-GGUF`
  - `Gemma-4-12B-Uncensored-GGUF`
- **Classificação do dono (28/11):**
  - **Ambos:** gpt-oss-20b, Swift, byteshape, Qwen 3.6, Qwen 3.8.
  - **Agente:** gemma-26B-agentic.
  - **Só chat:** Gemma Uncensored, HauhauCS.
  - **Ficam:** Qwen 3.6, Qwen 3.8, HauhauCS, Inkling e o Gemma 4 12B QAT. O Gemma continua como modelo público até o gpt-oss passar nos testes.
- **29/11: perfis por modelo** (plano aprovado; contrato em `C:\Users\Sitr3n\Documents\Github\IA_SH_2\docs\CONTRATO-PERFIS.md`):
  - **Degraus:**
    - Qwen 3.8 (original, Swift, byteshape, HauhauCS): 32k/64k/128k;
    - gpt-oss: 32k/128k;
    - Gemma 26B: 64k/128k;
    - Gemma 12B QAT: 32k/256k + **1M experimental**;
    - Gemma Uncensored: 32k/256k;
    - **Coding-Monkey 12B** (novo, baixado e conferido em `C:\IA\models\Coding-Monkey-Gemma-GGUF`): 32k/64k/256k + **1M experimental**;
    - Qwen 3.6: 128k/256k;
    - `deep-32k` continua fixo;
    - o Inkling fica para depois, porque o perfil dele está em outro branch.
  - **Esforço:**
    - nos pesados (27B), fica travado no padrão do modo; os níveis acima são experimentais e liberados pelo app;
    - nos leves, é livre.
  - **Recursos:** todos os de degrau são estimados até a noite de GPU (G1).
  - **Gemma 4 12B QAT:** passou a "ambos" no app.
  - **Coding-Monkey:** só chat e streaming ligados até passar nos contratos.

---

## Decisões do dono em 04/12
- **Fase 1 da migração, feita em 04/12 (local, sem push):**
  - **Onde:** commit `fc23428` no branch `feat/roster-qwen4-20261204` (worktree `.claude/worktrees/roster-qwen4`), sobre o `e4d19f6`.
  - **O que entrou:**
    - o roster abaixo;
    - o runtime `amd-rocm-b12973`;
    - o esforço `top_level`;
    - `load_mode`, `lazy_mode` e `native_context_tokens`;
    - a **parte 1 do S12**: a admissão pela VRAM livre medida (`device.usable_vram_mib` = 12990 e `CIA_EDGE_VRAM_ADMISSION`, ligada). A recusa `insufficient_vram_now` vem com os números, e o status e a bandeja caem para o maior degrau que cabe;
    - os catálogos regenerados;
    - o Codex com o Gemma como agente.
  - **Verificação:**
    - `go vet` e `go test ./...`;
    - as 9 suítes de PowerShell da CI e os 5 autotestes Python;
    - 13 testes Go novos.

    Os testes de moldagem trazem de volta os cartões aposentados como dados de teste (`retiredFixtures`).
  - **Deploy:** `C:\IA\Deploy-Canary-20261204.ps1` (`v2-canary-20261204.1`). A prévia passou em 04/12, com os 8 binários conferidos.
    - Os binários estão em `state\staging`; os do `e4d19f6` ficaram em `C:\IA\tmp\staging-e4d19f6`.
    - **Quem aplica é o dono**, num PowerShell elevado, com `-Apply`.
    - O `Deploy-Canary-20261203.ps1` não serve mais.
  - **Monitor:** fica como está. O app sobe o `cia-monitor` sem janela (fase 2 do plano do IA_SH_2), como o `OpenPanel` do `cia-tray`.
- **Roster:**
  - **Ficam:** os Gemma 12B (QAT público, Uncensored e Coding-Monkey) e o gpt-oss-20b.
  - **Saem:** Qwen 3.8 agent e deep, Qwen 3.6, HauhauCS, Swift-1.5, byteshape, Inkling 2 Mini e Gemma 26B A4B. Os arquivos foram apagados de `C:\IA\models` (111,8 GB); a origem de cada um está em `C:\IA\models\REMOVIDOS-20261203.json`.
  - **Entra:** o Qwen 4 35B-A3B.
    - **Arquivos:** `C:\IA\models\Qwen4-35B-A3B-GGUF`, UD-IQ3_XXS e UD-IQ1_M, com `PROVENANCE.json` e revisão `a1d33fca` do `unsloth/Qwen4-35B-A3B-GGUF`.
    - **Runtime:** o oficial b12973 ROCm 10.0, em `C:\IA\runtimes\llama.cpp\b12973-rocm-10.0`. O Qwen 4 entrou no b12969 (#33626), e o b10549 não o carrega.
- **O que quebrou com a remoção (precisa de commit, com o OK do dono):**
  - **Canary instalado (`dfa7668`):** ainda lista o `qwen38-27b-deep-32k`, o `qwen38-27b-agent-128k`, o `qwen36-35b-a3b-huge-256k` e o `qwen38-27b-hauhaucs-agent-128k`. Carregar qualquer um falha. O Gemma 4 12B QAT segue normal.
  - **Deploy da Fase B (`C:\IA\Deploy-Canary-20261203.ps1`):** não serve mais. O `models.yaml` do `e4d19f6` inclui os modelos apagados.

    Para refazer:
    1. um branch do `e4d19f6` com esses ids em `state: retired` e `deployments: []` (só dados);
    2. commit;
    3. binários e plano do harness de novo;
    4. um script de deploy com os hashes novos.
  - **Eigent:** o roster dele aponta para o HauhauCS.
- **Para o Qwen 4 entrar no manifest e no edge:**
  1. **Runtime:** a entrada do b12973 em `runtimes[]`, com `HIP_VISIBLE_DEVICES=1`.
  2. **Esforço:** um `reasoning_control.effort.via` para o `reasoning_effort` no topo da requisição, com o edge moldando assim. Os níveis são `off`, `low`, `high` (padrão) e `xhigh`. Só dentro do `chat_template_kwargs`, o llama.cpp responde 500 ("Conflicting thinking settings"), e o schema hoje só aceita `chat_template_kwargs`, `reasoning_budget` ou `none`.
  3. **Carga:** campos para `--lazy-mode on` e `--load-mode mmap`. A tabela de n-gramas (`per_layer_token_embd`) fica no SSD, lida sob demanda, e o `--lazy-mode` exige mmap. O `-ot per_layer_token_embd=CPU` cabe em `tensor_overrides`, e o MTP em `spec_decoding` (`draft-mtp`), que já existem.
  4. **Degraus e divisão:** `moe_offload` com os recursos medidos pelo kit `C:\IA\tmp\qwen4-contexto` (256k, 512k e 1M experimental). Esse teste espera o "start" do dono.
  5. **Amostragem:**
     - com raciocínio: temperatura 1,0, top-p 0,95 e top-k 20;
     - sem raciocínio: temperatura 0,7, top-p 0,8, top-k 20 e presence 1,5.

## Decisões do dono em 03/12
- **S9:** commit local `e4d19f6` no `feat/qualify-fixed-shaping` (os testes do S9 rodaram de novo antes: 36 em Python e as 230 checagens em PowerShell). Sem push.
- **S1:** o atalho do ping de saúde do Claude Desktop fica ligado. O rótulo do app está resolvido: o app e os motores mandam `X-CIA-Client: ia-sh`, que é o `clientCentralApp`.
- **Próximo deploy canary:** os 6 modelos novos entram (`deployments: [canary]`), com as capacidades desligadas até os contratos. No canary o gerador usa os arquivos de `C:\IA\models` (`artifact_source: candidate`), sem cópia; os ~62 GB só pesam num release Final.
- **Ordem da noite:** primeiro a Fase A do teste ao vivo do app, contra o servidor instalado (`dfa7668`). O script do deploy (de `e4d19f6`) é preparado depois, porque o `Build-V2Binaries.ps1` roda o `go test` e compila, e isso distorceria as medições.

## S9. Scripts de qualificação mandam `apply=none` e degrau fixo
- **Estado:** commit local `e4d19f6` em 03/12, no branch `feat/qualify-fixed-shaping` (de `feat/context-tiers-edge`, `aeb4ff1`), worktree `.claude/worktrees/qualify-fixed-shaping`. A G1 está desbloqueada.
- **Por quê:** sem isso, as campanhas recebem a amostragem do cartão e o degrau automático, e deixam de ser comparáveis com as anteriores.
- **O que mudou:**
  - `qualify.py`, `edge_contract.py`, `responses_contract.py`, `edge_overhead.py` e `Test-V2ProfileContracts.ps1` mandam em toda requisição, GET inclusive, `X-CIA-Sampling: v=1, apply=none` e `X-CIA-Context: <degrau>`.
  - **Degrau:** `--context-tier` (Python) ou `-ContextTier` (PowerShell). Sem ele, vale o maior degrau não experimental dos `placements`; um modelo sem degraus não manda `X-CIA-Context`. `auto` e um degrau que o modelo não tem são recusados antes de qualquer requisição.
  - **Resultados:** cada relatório grava o degrau pedido, de onde ele veio, os cabeçalhos enviados e, por linha e por rodada, `X-CIA-Context-Tier`, `-Window`, `-Event` e `X-CIA-Sampling-Applied`.
  - **Inválida** (`measurement_valid: false`): atendida por outro degrau, 2xx sem dizer o degrau, ou com conjunto, preset ou campos de cabeçalho aplicados. `edge_contract.py` e `responses_contract.py` dão veredito `INVALID`, `Test-V2ProfileContracts.ps1` dá `contract_invalid`, `edge_overhead.py` falha e `summarize_campaign.py` mostra a célula inválida. Uma resposta sem esses cabeçalhos (llama-server direto, edge antigo) continua válida.
  - `Test-V2ProfileContracts.ps1` sobe o llama-server já no degrau escolhido e ganhou `-DryRun`. `edge_overhead.py` pede o mesmo degrau ao roteador pela chave `<id>--<degrau>` (`--direct-model` sobrescreve).
  - **Regras comuns:** `eval/cia_shaping.py` e `RequestShaping.ps1`, presas à mesma tabela de casos (`eval/shaping-cases.json`). Testes novos: `eval/test_cia_shaping.py` (36 testes, servidor falso) e `Test-V2RequestShaping.ps1` (230 checagens, com servidor falso em TcpListener). Os dois entraram na CI.
- **Kit `noite3`:** nada nele passa pelo edge. Ele só fala com o próprio llama-server (19398) e com o do lastro (19396), por isso não mudou. Ele usa o `qualify.py` e o `edge_contract.py` do checkout `main`: depois do merge, passam a mandar só o `X-CIA-Sampling` (os aliases `noite-*` não estão no manifest), e o llama-server ignora o cabeçalho. A interface que o `medir.py` usa (`Server`, `_post`, `chat`, `context_window`) não mudou.
- **Conferido em 30/11, sem GPU e sem servidor real:** todos os testes de `scripts/v2/eval`, `gofmt`, `go vet ./...`, `go test ./...` e os scripts PowerShell da CI no Windows PowerShell 5.1: parse de todos, HarnessConfig, ConfigGeneration, ScriptEntryPoints, RequestShaping, ArtifactStore, ReleaseTransaction, Telemetry, AgenticHarness e Manifest com o `cia-manifest`. **Não rodou:** pwsh 7 (não há aqui; o `RequestShaping.ps1` trata os cabeçalhos do 7, mas só o 5.1 foi testado), staticcheck e govulncheck (pedem download) e `-race` (sem gcc). Nenhum código Go mudou.
- **O que ficou:**
  - O `qualify.py` não manda credencial e usa `/health`, `/props` e `/tokenize`, que o edge não serve. Hoje ele só mede o llama-server direto, onde os cabeçalhos não fazem efeito. Para rodar a suíte pelo edge, falta uma credencial e outro caminho para contar tokens.
  - O `Test-V2ProfileContracts.ps1` também só fala com o llama-server próprio.
  - Commit e merge quando o dono pedir.

## S10. Monitor e tray mostram o degrau e a recarga
- **Estado:** aberto. Amplia o S5.
- **O que fazer:** mostrar `models[].loaded_tier` e `gate.reloading` ("ampliando o contexto para 64k").
- **Atenção:** o `/running` do llama-swap agora lista chaves `<id>--<degrau>`. A descoberta do monitor precisa tratar isso.
- **Contrato com o app (29/11):** o painel "Servidor" do IA_SH_2 e a página completa dele leem o `/api/snapshot` do monitor (`edge.status` com `models`, `model_statuses`, `runtimes` e `deployment`; `edge.inference`; `activity.phase` e `activity.progress.ratio`; `hardware` com `gpu_processes` e `memory_consumers`; `machine`; `advisories`; `sources`; `requests`; `timeline`; `history`) e, sem o monitor, o `/api/v1/status` e o `/api/v1/inference` do edge. Mudanças nesses formatos devem só acrescentar. Veja o card A18 em `IA_SH_2\docs\PROXIMOS-PASSOS.md`.
- **Contrato com a bandeja do IA_SH_2 (29/11):** o app ganhou um ícone na bandeja do Windows que faz as ações da bandeja daqui (card A22 do IA_SH_2). Ele depende, sem mudar nada no servidor:
  - do pipe `\\.\pipe\cia-local-ai-admin-<ambiente>` (`adminpipe`: uma linha de JSON `{"operation","model_id"}` de ida e um `Response` de volta), conferindo que o dono do pipe é `C:\IA\local-ai-v2\bin\cia-edge.exe`. Só `load`, `switch` e `unload`; sem o fallback HTTP com a credencial `admin`;
  - das tarefas agendadas `CIA Local AI v2 <Canary|Final> Router` e `Edge`, que ele inicia (roteador antes) e encerra (edge antes), como o `windowsServerControl`;
  - do `cia-tray.exe --config <panel.json>` com `--claude-open`, `--claude-local` (o JSON `{action, result, error}`) e `--diagnose` (lê `snapshot.ClaudeAvailable`, `ClaudeGatewayOK` e `ClaudeDetail`, os nomes dos campos Go sem tag JSON);
  - de `status.ready`, `upstream.reachable`, `capacity.available`, `capacity.reason` e `deployment.environment`.
  Renomear esses campos, o pipe, as tarefas ou as flags quebra a bandeja do app.

## S12. Perfis por modo e divisão planejada para a RAM (caber modelos maiores)
- **Estado:** proposto em 03/12; espera o dono. A proposta está em `C:\Users\Sitr3n\Documents\Github\IA_SH_2\docs\PROPOSTA-MODELOS-MAIORES.md`. Junta o S4 (teto por modo), o S6 (`load_mode` e admissão pela VRAM medida) e a noite N1 do G2.
- **Por quê:**
  - o Windows deixa a 9070 XT chegar a ~13,0 GiB dedicados no total;
  - com o desktop ocupando 3,5 a 4,8 GiB, sobram 8,2 a 9,5 GiB para o llama;
  - na noite de 03/12, os Qwen 3.8 de 27B, o Gemma 26B a 64k, o gpt-oss a 128k e o Qwen 3.6 não couberam, e o edge instalado admitiu o Qwen 3.8 agent a 128k, que transbordou 2,1 GiB.
- **O que fazer:**
  1. **Varredura (uma noite, com o "start"):** para o Qwen 3.6 35B-A3B, o Gemma 26B A4B, o gpt-oss a 128k e o Qwen 3.8 a 32k, achar a menor divisão para a RAM que caiba na convivência com 0,5 GiB de margem. A divisão é `--n-cpu-moe` nos MoE e `-ot` de FFN nos densos, com `load_mode` `mmap` e `none`, medindo t/s, VRAM, RAM, commit e retenção.
  2. **Manifest:** cada degrau ganha a divisão "convivência" medida (`moe_offload` ou `tensor_overrides`, com `provenance: measured`), além da de hoje.
  3. **Edge:** escolhe a divisão pela VRAM livre medida na hora e **nunca carrega para transbordar**. Se nada couber, recusa com um motivo legível, que o app mostra (card A25 do IA_SH_2).
- **Os recursos medidos da G1** (Gemma 12B a 32k e 64k, o QAT público até 128k de ocupação) já podem substituir as estimativas: estão em `RESULTADOS-G1-20261203.md`.

## S13. O edge expõe o andamento da leitura do prompt
- **Estado:** aberto em 04/12, para conferir na fase 3 do plano de migração. Vem da linha de estado do IA_SH_2 (card A26 de lá).
  - **Item 1 conferido em 08/12, na noite da fase 3** (`RESULTADOS-FASE-3.md` do IA_SH_2, seção "S13"). Os dois runtimes mandam o andamento, com os mesmos nomes de campo: o de produção (b10225, Gemma) e a mix b13042 (Qwen 4).
    - **No stream, com `return_progress`:** cada pedaço traz `prompt_progress`, com `total`, `cache`, `processed` e `time_ms`, a cada lote de 2.048 tokens (o `--batch-size`).
    - **No `/slots`:** `n_prompt_tokens`, `n_prompt_tokens_processed`, `n_prompt_tokens_cache`, `is_processing` e `id_task`.
  - **Faltam os itens 2 e 3.**
- **Por quê:**
  - com 512k a 1M, a leitura do prompt leva de 15 min a 1 h;
  - o app mostra "Lendo o contexto" e o tempo, mas não quanto falta, porque o edge não sabe quantos tokens o `llama-server` já leu.
- **O que fazer:**
  1. Conferir no b12973 se o `llama-server` manda o andamento da leitura: no stream, com `return_progress`, ou no `/slots`. Anotar os nomes dos campos.
  2. O edge guarda o último andamento da rodada ativa e o publica no `/api/v1/inference`, com os tokens lidos, o total e os que vieram do cache. O monitor repassa isso no `activity.progress`.
  3. O stream de um cliente que não pediu o andamento não muda.
- **Contrato com o app:**
  - o `server_view` do IA_SH_2 lê o retrato do monitor e, sem ele, o `/api/v1/inference`;
  - com os números, a linha vira "Lendo o contexto · 120 mil de 470 mil";
  - os formatos só podem acrescentar campos.

## S14. ADR: o app IA_SH_2 abre no logon no lugar do `cia-tray`
- **Estado:** **feito em 05/12**, no commit local `d9fe894` do branch `feat/visao-adr-20261205` (worktree `.claude/worktrees/visao-s15`, sobre o `fc23428`, sem push), junto com o S15. É a ADR 0028, aceita, que emenda a 0021, item 1. O branch é separado para não mexer no worktree `roster-qwen4`, que a noite de testes usa.
- **O que o app faz:**
  - a opção "Abrir o IA_SH_2 com o Windows" grava a chave `Run` do usuário para o app (`--bandeja`);
  - ela desabilita a entrada `CIA Local AI v2 <Ambiente>` do `cia-tray` em `StartupApproved\Run`, com o mesmo código que o Gerenciador de Tarefas usa;
  - desligar a opção desfaz só o que o app gravou;
  - com "Iniciar o servidor junto", o app inicia as tarefas do roteador e do edge ao abrir, como o `cia-tray` fazia.
- **O que fazer:**
  - uma ADR curta registrando que a entrada do logon passa a ser o app;
  - o `Install-V2PanelStartup.ps1` continua válido: ele respeita a escolha feita no `StartupApproved` e não a muda.

## S15. Modelos que leem imagens (`mmproj` e a capacidade `vision`)
- **Estado:** aberto em 05/12. Vem do card A27 do IA_SH_2: o app já manda fotos e quadros de vídeo no chat, mas só para um modelo com `capabilities.vision: true` em `/v1/models`.
  - **Feito em 05/12:**
    - **Arquivos:** os dois `mmproj` foram baixados com o OK do dono, com o SHA-256 conferido e um `PROVENANCE-mmproj.json` ao lado de cada um:
      - Qwen 4: 899.283.200 bytes, revisão `85a51187`;
      - Gemma 4 12B QAT: 175.115.840 bytes, revisão `980b060c`.
    - **Mecanismo:** commit local `d9fe894`, no branch `feat/visao-adr-20261205`, que é a ADR 0029:
      - o campo `mmproj` e a capacidade `vision` no manifest;
      - o gerador emite `--mmproj` e o `--no-mmproj-offload`;
      - o canary confere o arquivo;
      - o edge recusa imagem a um modelo sem visão;
      - os catálogos seguem o manifest;
      - o contrato ganhou a checagem de imagem.

    Nenhum perfil declara projetor ainda, então nada muda no que está instalado.
  - **Noite de 08/12:** o passo `visao` passou nos dois modelos. Eles leram a foto, a foto grande e os 4 quadros, com o projetor na GPU e na CPU.
    - **Gemma 4 12B QAT:** 292 tokens por foto, de qualquer tamanho, e ~160 por quadro. O projetor na CPU economiza 0,4 GiB e custa 1 a 2 s: fica na CPU (`offload: false`).
    - **Qwen 4:** 795 tokens numa foto de 1024 px, 1.755 numa de 1536 px e ~352 por quadro. O projetor na GPU custa ~1,2 GiB; na CPU, a foto grande leva 21 s em vez de 6,5. Fica na GPU, e os recursos medidos precisam incluí-lo.
  - **Integração:** o branch `config/elenco-definitivo-20261208` (commit local `a1c8fe4`, sem push) fica sobre este, com o elenco definitivo do dono.
  - **Falta:**
    1. Pôr o `mmproj` nos perfis do Gemma e do Qwen 4, com o `offload` acima. A fonte e o SHA-256 estão nos `PROVENANCE-mmproj.json`.
    2. Rodar de novo os contratos desses perfis, agora com a checagem de imagem (GPU, com o OK do dono).
    3. Ligar `vision`.
    4. Fazer o deploy, que o dono aplica.
- **O que o app manda:**
  - a mensagem do usuário com `content` em partes do formato OpenAI: `{"type":"text"}` e `{"type":"image_url","image_url":{"url":"data:image/jpeg;base64,..."}}`;
  - fotos de até 1536 px e quadros de vídeo de até 768 px, com no máximo 11 MiB de imagens por pedido (o `DefaultMaxWireBytes` do edge é 16 MiB);
  - o vídeo vai como quadros, com uma legenda: o `llama-server` não precisa ler vídeo.
- **O que fazer:**
  1. **Arquivos (download com o OK do dono):**
     - o `mmproj` do Qwen 4 35B-A3B (uns 0,9 GB, do mesmo repositório da Unsloth);
     - o do Gemma 4 12B, que serve ao QAT e talvez aos ajustes (Uncensored e Coding-Monkey), se a arquitetura for a mesma;
     - a origem e o SHA-256 no `PROVENANCE.json`. O gpt-oss não lê imagens.
  2. **Manifest:** um campo opcional `mmproj` no perfil, que vira `--mmproj <arquivo>` na linha do `llama-server`. A VRAM a mais é medida, porque o projetor ocupa memória e muda a admissão.
  3. **`/v1/models`:** `capabilities.vision` = `true` só depois de um contrato com imagem (uma foto conhecida e a pergunta do que há nela), como as outras capacidades (`docs/MODEL_PROMOTION.md`).
  4. **Edge:** conferir que o conteúdo em partes da mensagem do usuário passa como está. As mensagens de autoridade continuam só texto, como nos testes de `normalizeChatAuthorityMessages`.

## S16. Controle do raciocínio e `/props` por modelo (Llama Chat)
- **Estado:** implementado em 06/12 na árvore `main` (sem commit). **Falta** o deploy, que o dono aplica, e o teste com GPU, também do dono. Nada disso rodou contra um `llama-server` de verdade: os testes usam um llama-swap falso (`httptest`).
- **Vem do app:** o Llama Chat (build b12973) tem o botão "Pular o raciocínio", que usa `POST /v1/chat/completions/control` do `llama-server`, e lê o `/props` do modelo.
- **O que entrou (`internal/edge/modelroutes.go`, `runtimeprobe.go`, `manifest.go`, `config.go`, `server.go`, `events.go`, `inference.go`):**
  1. **`GET /v1/models`:** cada modelo ganha `capabilities.reasoning_control` (omitido quando `false`, como as outras). É `true` quando o runtime do modelo tem a rota. O edge decide pelos bytes: lê o `artifact.path` do runtime no manifest e o `llama-server*.dll` ao lado, e procura o texto `/v1/chat/completions/control`. Sem executar nada; arquivo ilegível ou sem a rota dá `false`. O manifest não declara o campo (`yaml:"-"`), então o esquema não muda. O catálogo do Claude Desktop não recebe o campo, e `/api/v1/status` mostra `runtimes[].reasoning_control`.
  2. **`POST /v1/chat/completions/control`** (porta 18090, credencial de inferência): corpo `{"action":"reasoning_end","id":"<id da resposta>","model":"<id>"}`; `model` é opcional e, sem ele, vale o modelo do pedido que está com a vaga. Não entra na fila nem pega a vaga. Confere em `/running` que o modelo está `ready` e repassa a `/upstream/<modelo>/v1/chat/completions/control`. Parado ou carregando: 409 `model_not_running`. Desconhecido: 404. Modelo cujo runtime não tem a rota: 501. Só a ação `reasoning_end` passa.
  3. **`GET /v1/models/{id}/props`:** o `/props` do `llama-server`, sem o `model_path` (o edge não publica caminhos). Mesmas regras de 409 e 404, e nunca carrega. Não é inferência, não ocupa a vaga e um sucesso não vai para o registro de eventos.
- **Atenção para o deploy e o teste com GPU:**
  - **O pedido de chat precisa pedir o controle.** O `llama-server` b12973 (e o b10549) responde "reasoning control not enabled for this completion" a uma resposta que não nasceu com `reasoning_control` no corpo. O edge repassa esse campo sem mexer (há teste), mas o app tem de mandá-lo. Confirme o nome exato do campo no primeiro teste.
  - O nome da ação `reasoning_end` e o formato do `id` não puderam ser lidos dos binários (cadeias curtas ficam embutidas no código). O `id` que o cliente vê no stream (`chatcmpl-...`) passa pelo edge sem alteração, inclusive no caminho que reescreve ferramentas.
  - O `/upstream/` do llama-swap conta como atividade e renova o TTL de 900 s do modelo carregado. O edge não tem esse conceito, então um `/props` repetido pode manter o modelo na VRAM; o app deve consultá-lo com parcimônia.
  - Entre a checagem em `/running` e a chamada há uma janela curta em que o TTL pode descarregar o modelo, e a chamada o recarregaria. É o preço de não existir um "só se estiver carregado" no llama-swap v240.
  - Os cinco runtimes locais b10549 a b12973 e o `unsloth` (10225) têm a rota; o `amd-rocm-baseline` (b8407) não.
  - O código está na `main`; os branches de roster e degraus (`feat/roster-qwen4-20261204`, `feat/context-tiers-edge` e, desde 08/12, `config/elenco-definitivo-20261208`) precisam receber estes arquivos na integração (conflito esperado só em `server.go` e `config.go`).

## S17. Elenco definitivo e calibração da admissão de VRAM
- **Estado:** o elenco foi feito em 08/12 (decisão do dono), no commit local `a1c8fe4` do branch `config/elenco-definitivo-20261208`, sobre o `feat/visao-adr-20261205` e sem push.
  - **O que mudou:**
    - **Elenco:** Gemma 4 12B QAT, Qwen 4 35B-A3B e gpt-oss 20B, com os perfis medidos (`docs/MODEL_PROMOTION.md`, "Definitive roster (2026-12-08)").
    - **Runtime do Qwen 4:** a mix b13042 (`amd-rocm-b13042-mix`), e o b12973 foi aposentado.
    - **Recursos:** os medidos no lugar das estimativas.
    - **Raciocínio:** `reasoning` declarado nos três.
    - **gpt-oss:** o 128k ficou experimental.
  - **Testes:** passaram o `Test-V2Manifest`, o `Test-V2ConfigGeneration`, o `Test-V2HarnessConfig` e o `go test ./...`. O Go 1.26.11 está no cache de módulos (`%USERPROFILE%\go\pkg\mod\golang.org\toolchain@v0.0.1-go1.26.11.windows-amd64`); o de `C:\IA\toolchains` é o 1.26.5.
- **Deploy preparado (08/12):** `C:\IA\Deploy-Canary-20261208.ps1`, com o release `v2-canary-20261208.1` e o id `canary-elenco-definitivo-20261208`.
  - **Os binários:** compilados com o `Build-V2Binaries.ps1 -Apply` (Go 1.26.11 do cache de módulos, `go test` passando; log em `C:\IA\tmp\build-binaries-20261208.log`) e prontos no staging. Os de 04/12 ficaram em `C:\IA\tmp\staging-fc23428`.
  - **A prévia:** passou.
  - **O que não entra:** o S16.
- **Falta:**
  1. **O deploy**, que o dono aplica elevado: `C:\IA\Deploy-Canary-20261208.ps1 -Apply`.
  2. **A validação com GPU, depois do deploy (com o OK do dono):**
     - o `ao-vivo-qwen4`, com o agente nos três motores e as ferramentas pelo edge;
     - os contratos com a imagem (S15);
     - um contrato de `structured_output` com `response_format` nos três (a suíte `json` não o exercita);
     - o gpt-oss a 128k com mais experts na CPU e, por decisão do dono (08/12), a 256k experimental: o passo `kit-gptoss` do IA_SH_2, que não depende do deploy.
     - Se o 256k passar, ele pede um campo novo no manifesto para o `--override-kv gpt-oss.context_length=int:262144`. Sem isso, o llama-server corta a janela em 131.072 (llama.cpp #17459; o b10549 é de antes da correção #28030). O mesmo corte pode valer para o 1M experimental do Gemma (janela de treino de 262.144, no b10225).
  3. **Calibrar a admissão de VRAM.** O `usable_vram_mib` (12.990 MiB, 12,69 GiB) não bate com o medido:
     - **Passou sem transbordar:** na divisão dos experts, a placa chegou a 13,70 GiB dedicados, com o processo em 12,16 GiB.
     - **Fica de fora:** o 1M do Qwen 4 IQ1_M, medido em 12,75 GiB, coube no kit com o desktop em repouso, mas a admissão viva o recusa sempre.
     - **Antes de mudar o teto:** medir o mesmo modelo com o desktop leve e pesado. Em 03/12, o llama transbordou com 9,3 GiB e o desktop com 3,5 GiB.

## S11. Trava opcional de esforço para terceiros
- **Estado:** opcional.
- **O que fazer:** `CIA_EDGE_EFFORT_GUARD` cortaria níveis experimentais pedidos por clientes de fora do app (Eigent em xhigh, por exemplo).

---

## S1. Revisar e fechar o `feat/edge-gate-fifo`
- **Estado:** pronto para revisão. Os testes de `internal/edge` passam. O teste de contagem de modelos canary falha neste branch, mas a falha já existia no `dfa7668` e está corrigida no S2.
- **O que muda no comportamento:**
  - Fila em ordem de chegada, com 1 ativo e 16 na espera. Quem chega não fura a fila.
  - `Retry-After` = posição × média dos últimos 8 tempos de vaga, limitado a 1..300 s. Até haver medição, usa 20 s por posição. Agora vale também na rota Anthropic.
  - `context_length` em `/v1/models` e no catálogo do gateway do Claude.
  - O `gate` do `/api/v1/status` ganha `active_client`, `active_model`, `active_for_ms`, `oldest_wait_ms`, `mean_service_ms` e `agent_wait_timeout_seconds`.
  - Variáveis: `CIA_EDGE_QUEUE_WAIT` (120 s), `CIA_EDGE_QUEUE_WAIT_AGENT` (900 s para `eigent` e `openai-python`), `CIA_EDGE_QUEUE_WAIT_CLIENTS` (`rótulo=duração,...`) e `CIA_EDGE_HEALTH_PROBE_SHORTCUT` (padrão `true`).
  - O rótulo de cliente vem, nesta ordem, de `X-CIA-Client`, de um trecho do User-Agent, de `claude-local` na rota `/v1/messages`, ou fica `unknown` (`internal/edge/clients.go`).
- **Para fechar:**
  1. **Decisão do dono:** manter ou desligar o atalho que, com o gate ocupado, responde sem inferência ao ping de inicialização do Claude Desktop (um `POST /v1/messages` de 1 token com o texto `.`). É o único lugar em que o edge responde sem o modelo. Tem contador próprio (`cia_edge_health_probes_answered_total`) e está documentado na ADR 0026.
  2. **Combinar o rótulo do app central:** o servidor conhece `ia-sh` (`clientCentralApp`), e o app envia `X-CIA-Client: ia-sh-2`. Escolha um nome e mude de um dos lados. O card A8 do IA_SH_2 cobre também os motores.
  3. **O Eigent:** pode mandar `X-CIA-Client: eigent` pelos `default_headers` do provider. Hoje todo cliente do SDK Python da OpenAI ganha 900 s.
  4. Depois da revisão, commit no branch e PR na ordem do S3.
- **Riscos conhecidos:**
  - Os SDKs costumam ignorar `Retry-After` acima de ~60 s.
  - O monitor e a tray ainda não leem os campos novos (S5).

## S2. Revisar e fechar o `config/roster-20261128`
- **Estado:** pronto para revisão. `go test ./...`, `go vet` e os scripts PowerShell da CI passam (rodados no Windows PowerShell 5.1; a CI usa o pwsh).
- **Perfis novos:** todos `candidate`, `deployments: [canary]` e `context_shift: false`, com recursos estimados e as contas no relatório.

| id | ctx | KV | runtime | VRAM estimada |
|---|---|---|---|---|
| `gptoss-20b-mxfp4-128k` | 131072 | q8_0 | amd-rocm-qwen38 (b10549), `--n-cpu-moe 7` | 11,12 GiB |
| `qwen38-27b-swift15-iq3s-128k` | 131072 | q4_0 | amd-rocm-qwen38, FFN 60-63 na CPU | 11,39 GiB |
| `qwen38-27b-byteshape-iq3s-128k` | 131072 | q4_0 | amd-rocm-qwen38, idem | 11,39 GiB |
| `gemma4-26b-a4b-agentic-iq3m-128k` | 131072 | q8_0 | amd-rocm-qwen38, `--n-cpu-moe 9` | 11,05 GiB |
| `gemma4-12b-uncensored-q4km-256k` | 262144 | q4_0 | unsloth-runtime-candidate (b10225) | 10,29 GiB |

- **Pontos para o revisor:**
  - `function_calling`, `responses`, `structured_output` e `reasoning` estão `false`. Até a campanha G1 virar esses valores, o edge recusa ferramentas e raciocínio nesses ids.
  - **O próximo deploy canary publica os 5 artefatos (~55 GB).** Use `deployments: []` em quem não deve ir ainda.
  - Licença: o Swift Open License v1.0 tem teto de US$1M de receita. Não muda nada para uso pessoal.
  - O Gemma Uncensored é só chat. A regra contra uncensored e abliterated em perfis de agente está proposta na governança (S3, PR C).
- **Para fechar:** commit e PR na ordem do S3. Ele conflita com o S1 só em documentação (`CHANGELOG.md`, `README*.md`, `docs/RUNBOOK.md`).

## S3. Integrar os branches (fase F1 do plano mestre)
- **Estado:** bloqueado pelo OK de push do dono.
- **Mapeamento de 04/12:** a integração ficou simples.
  - O `e4d19f6` (`feat/qualify-fixed-shaping`) contém o `origin/main` (`e59337e`) e todos os branches da ordem abaixo: monitor-ux, Eigent, fila FIFO, roster, degraus e S9.
  - São 9 commits lineares à frente do `origin/main`, sem conflito, com os worktrees limpos. Só o `feat/adaptive-inference` (PR D) fica fora.
  - **Proposta:** um PR só, `feat/qualify-fixed-shaping` → `main`, com merge commit (não squash), CI verde. Ele substitui os PRs A, B, S1 e S2.
  - **Atenção, o repositório é público:**
    - o `dfa7668` põe o "HauhauCS Uncensored Aggressive" no manifest (a decisão 3 abaixo);
    - o `3f2bad4` põe os 5 candidatos, que a fase 1 de 04/12 aposenta.

    Com o push, os dois ficam no histórico público, e reescrever o histórico não é opção.
  - As tags `rel/*` só existem no repositório local.
  - **Decisão do dono (04/12): tudo local antes.**
    - A migração (fase 1 do plano do IA_SH_2) parte do `e4d19f6` num branch local, com commits locais e sem push.
    - O PR público fica para quando o dono quiser.
- **Ordem:**
  1. **PR A** `feat/monitor-ux`, com merge commit, não squash, para que `74ff4f5` entre no main.
  2. **PR B** `codex/eigent-model-roster-20261127` (`dfa7668`). Se o A for squash: `git rebase --onto origin/main 74ff4f5`.
  3. **S1 e S2:** um PR cada, empilhados sobre o B, porque partem do `dfa7668`.
  4. **PR C, governança:**
     - `owner_override` e `resources.provenance` no schema;
     - regras em `Assert-V2ManifestSemantics` (`scripts/v2/Common.ps1`);
     - ADR 0025, que cuida do override e da regra contra artefatos uncensored e abliterated.
  5. **Dependabot:** #11, #12, #16, #17 e #20, um OK por PR. No #11, confira `klauspost/compress ≥ 1.20.2`. O #15 fica bloqueado até diagnosticar o check Go que falha.
  6. **PR D:** rebase do `feat/adaptive-inference` no main novo.
- **Antes de qualquer pull no checkout `main`:** os `docs/plans/*.md` não rastreados que os branches também adicionam abortam o merge. Mova-os antes e restaure o ajuste `.gguf_file` do schema (guardado em `wip/inkling-campaign-20261123`).
- **Pronto quando:** a CI está verde, `dfa7668` é ancestral de `origin/main` e os testes de semântica cobrem o override e o provenance.

## S4. Restante das correções do edge (F2.2)
- **Estado:** aberto. Cada item é um PR pequeno, com `go test`.
- **Itens:**
  - **P5:** `ready` e `healthy` olham só o modelo público (`internal/edge/server.go` ~654-660, 699, 742, 777). O certo é olhar o modelo em serviço, com um mapa `models_ready` por id.
  - **P6:** `deviceVRAMBudgetMiB` (`internal/edge/gpumemory.go:150`). Sem modelo ativo, deve usar o `vram_mib` do runtime. O texto de ajuda da métrica diz "0 = unknown", mas o valor é -1.
  - **P15:** `internal/supervisor/supervisor.go:231-238`. O código 0x40010004 junto do evento 1074 é um desligamento pedido pelo dono, não um crash, e não deve cair no backoff.
- **Depende de:** nada. É melhor partir do branch do S1, porque mexe nos mesmos arquivos de `internal/edge`.

## S5. Monitor e tray mostram a fila nova
- **Estado:** aberto. Depende do S1.
- **Objetivo:** o cia-monitor (`internal/monitor`, porta :18095) e a tray mostram quem ocupa a vaga (`active_client`, `active_model`, `active_for_ms`) e a espera (`queued`, `oldest_wait_ms`). Sem expor chaves.
- **Pronto quando:** o monitor mostra "ocupado por <rótulo> há N s, M na fila", e os testes de `internal/monitor` cobrem isso.

## S6. Observabilidade e modos de carga (F2.3)
- **Estado:** bloqueado até o PR D do S3 (ele mexe em `Common.ps1` e `inference.go`).
- **Itens:**
  - `load_mode` (`auto|none|mmap|dio`), `poll` e `prio` no schema e no gerador (`New-V2LlamaServerArguments`, `Common.ps1:733`). Sem campo novo, o YAML gerado não muda um byte.
  - Admissão por RAM privada medida e reserva de VRAM medida, atrás de `CIA_EDGE_VRAM_RESERVE=static|measured`. Ligar só depois da N1.
  - Registro de cada requisição em `logs/edge-inference.jsonl` (20 MB × 5).
  - Trocar `-DisableLog` por `--log-file` por modelo.
- **Detalhes:** plano mestre, seção 2.3.

## S7. Patch de janela de contexto no Eigent (F2.4)
- **Estado:** precisa do OK do dono. Perde valor se o Eigent sair do fluxo de trabalho dele.
- **Resumo:**
  - Patch local versionado em `resources\backend\app\agent\agent_model.py`: tirar `token_limit` de `extra_params` com `pop`, passá-lo ao `ListenChatAgent` e resumir a ~75%.
  - Um script com conferência de hash reaplica o patch depois de cada atualização do Eigent.
- **Detalhes:** plano mestre, seção 2.4.

## S8. Deploy canary com o S1 e o S2
- **Estado:** depende do S1, do S2 e do OK do dono. Quem roda o deploy é o dono.
- **Pré-requisitos:**
  - edge ocioso, sem o Eigent gerando;
  - artefatos conferidos;
  - versão nova e única (o `Release.ps1` ainda não recusa versões repetidas; veja o plano mestre, F1).
- **Depois do deploy:**
  - conferir no `/api/v1/status` os rótulos reais de cada cliente;
  - conferir se `context_length` aparece em `/v1/models`;
  - conferir se o Claude Desktop parou de receber 429.

---

## G1. Campanha de qualificação dos 5 candidatos (GPU)
- **Estado:** primeira noite feita em 03/12 (das 02h às 05h), no modo de convivência. O relatório completo, com os dados brutos, está em `IA_SH_2\docs\RESULTADOS-G1-20261203.md` (dados brutos em `C:\IA\tmp\g1-20261203\`).
  - **Cabem na convivência:**
    - Coding-Monkey a 32k e 64k (7,8 a 8,0 GiB **medidos**, contra 9,3 a 9,5 estimados);
    - Gemma Uncensored a 32k (7,8 GiB);
    - Gemma 12B QAT público até 128k de ocupação (8,9 GiB, retenção perfeita);
    - gpt-oss a 32k, no limite (9,5 GiB).
  - **Não cabem (memória compartilhada acima de 1 GiB):**
    - os três Qwen 3.8 de 27B (agent, byteshape, Swift) em qualquer degrau, inclusive 32k;
    - Gemma 26B a 64k;
    - gpt-oss a 128k;
    - os 12B em Q4_K_M a 256k com prompt longo.
  - **Contratos de saída e cancelamento:** 8/8 em todos os que couberam.
  - **Qualidade:** o Gemma público acertou tudo (`chat` 4/4, `tools` 7/7, `literal_tools` 4/4, `json`). O Coding-Monkey e o gpt-oss erraram argumentos aninhados e a continuação depois de uma ferramenta, e o Coding-Monkey perde a instrução a 48k.
  - **Raciocínio:** o `reasoning_effort` do gpt-oss funciona (low, medium, high); o high gasta 8.192 tokens sem responder. O `enable_thinking: false` zera o raciocínio nos Gemma. O Coding-Monkey nunca emite raciocínio separado.
  - **Falta:**
    - a mesma campanha no modo dedicado, para os Qwen 3.8, o Gemma 26B e o gpt-oss a 128k;
    - a ida e volta de ferramentas pelo `namespace.go` do edge, que depende do deploy;
    - a suíte de código, que executa o código gerado e por isso pede alguém acordado;
    - passar os recursos medidos para o manifest.
- **Estado anterior:** bloqueado até o "start" do dono. Uma noite pode cobrir 2 ou 3 modelos. Depende do S9.
- **Acrescentado em 29/11 (perfis):** os 8 itens da seção de GPU do plano aprovado (`C:\Users\Sitr3n\.claude\plans\ok-considerando-todos-os-lazy-duckling-of-3a72a870-1e92-4f74-8c12-acfe8dd98512.md`):
  - medir cada degrau e o 1M experimental, que só é liberado depois da agulha no palheiro;
  - o estouro como 400 antes do SSE, também em b10549;
  - cada campo de amostragem conferido em `/upstream/<chave>/slots`;
  - o `reasoning_effort` do gpt-oss e do Qwen 3.8;
  - os testes de ponta a ponta pelo app;
  - os contratos e o raciocínio desligado do Coding-Monkey.
- **Base:** o kit noturno em `C:\IA\tmp\plano-servidor-20261125\noite3\` (leia `COMO-RODAR.md`; tem `medir.py`, `lastro.py`, `perplexidade.py` e `comparar_ppl.py`). Mais `scripts/v2/Test-V2ProfileContracts.ps1 -ModelId <id>` e o amostrador `C:\IA\tmp\ram-otimizacao-20261127\Medir-Memoria.ps1`.
- **Por modelo, nesta ordem:**
  1. **Carga:**
     - VRAM dedicada e compartilhada;
     - RAM privada;
     - commit;
     - tempo de carga.
     Os valores medidos substituem os estimados do S2. Critério: memória compartilhada da GPU no processo do llama abaixo de ~1 GiB.
  2. **Contratos** (`docs/MODEL_PROMOTION.md`): chat e streaming, cancelamento, raciocínio sem marcadores vazados e, para os de agente, `function_calling` com chamadas forçadas, argumentos exatos e ida e volta por `internal/edge/namespace.go`. Só então a capacidade vira `true`.
  3. **Velocidade:** t/s a 4k, 16k e 40k. Referência: o decode atual do Qwen 3.8 com transbordo fica em 7,7–10,6 t/s.
  4. **Qualidade:** a suíte compartilhada de 34 casos está saturada. Use a suíte mais difícil (a fazer) e retenção de contexto longo.
- **Comparações específicas:**
  - **byteshape IQ3_S contra o Unsloth UD-Q3_K_XL atual:** KLD e perplexidade no mesmo corpus (`perplexidade.py` e `comparar_ppl.py`). Se o byteshape ganhar no mesmo tamanho ou for menor com qualidade igual, troque o arquivo do perfil do Qwen 3.8.
  - **Swift-1.5 contra o Qwen 3.8:** tokens de raciocínio por tarefa (o cartão promete −58%) e Terminal-Bench, se der. A variante com MTP (`-mtp.gguf`, 12,1 GB) fica para depois e só entra com o runtime novo.
  - **gpt-oss-20b:** é o candidato a modelo público, no lugar do Gemma 4 12B QAT. Para trocar, ele precisa passar nos contratos e servir o `/local` modo leve (MCP `cia-local-inference`). Ainda não foi provado nesta placa:
    - o formato harmony;
    - o MXFP4 no ROCm;
    - os attention sinks com cache quantizado.
  - **gemma-4-26B-A4B-agentic:** o template de chat do Gemma 4, datado de 2026-07-09, ainda não foi provado.
- **Saída:**
  - um `RESUMO.md` por noite;
  - um PR com os recursos medidos e as capacidades que passaram;
  - a atualização dos papéis em `apps/desktop/modelos.toml` do IA_SH_2 (card A16 de lá).

## G2. Noites do plano mestre (N1–N4)
- **Estado:** cada noite depende do "start" do dono.
- **N1, memória:**
  - o lastro primeiro (`noite3/lastro.py`, que nunca rodou na GPU);
  - depois `load_mode` {mmap, none, dio} × ctx × blocos na CPU, e `--poll` {0, 50} × threads.
  - Decide os recursos medidos e se a admissão medida pode ser ligada.
- **N2, quantizações de convivência:**
  - O plano original previa baixar o HauhauCS Q2_K_P e o Unsloth UD-IQ3_XXS.
  - **Reavaliar com o dono:** o byteshape IQ3_S (11,0 GB) e o Swift IQ3_S (11,8 GB) já cobrem boa parte desse papel e estão em disco.
- **N3, o resto da noite3:** runtime Vulkan b12811 contra HIP, MTP e a suíte.
- **N4, o resto da noite2:** Gemma com a suíte e `function_calling` em b12676 contra 10225, ubatch, e uma sessão longa no perfil escolhido.
- **Detalhes:** plano mestre, F3.

## L1. Limpeza (F5)
- **Estado:** depois das noites. Cada item com o OK do dono, um por um.
- **Destaque:** `C:\IA\.git` tem ~21 GiB de blobs GGUF e nenhum commit. A causa provável é o Codex tirando snapshot de turno com cwd em `C:\IA`. Achar o autor antes de apagar, senão os blobs voltam. A lista completa está no plano mestre, F5.

---

## Decisões que esperam o dono
1. ~~O atalho do ping de saúde do Claude Desktop (S1)~~: fica ligado (03/12).
2. ~~O nome do rótulo do app central~~: `ia-sh`, nos dois lados (03/12).
3. O push de `feat/monitor-ux` e do branch do Eigent. Antes: o manifest público vai citar "HauhauCS Uncensored Aggressive"?
4. O "start" de cada noite de GPU (G1, G2).
5. N2: reaproveitar os candidatos em disco ou baixar os arquivos previstos.
6. O OK do patch do Eigent (S7).
7. A limpeza item por item (L1), começando pelo `C:\IA\.git`.
