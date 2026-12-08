# Motor de inferência adaptativo: auditoria, estado da arte e plano

Data: 2026-11-27 (consultas externas feitas neste dia). Máquina: RX 9070 XT 16 GB (gfx1201), Ryzen 7 7700X, 32 GB DDR5-6000, Windows 11.
Estado: **somente pesquisa e planejamento.** Nenhum modelo foi carregado, nenhum benchmark rodou na GPU, nada foi baixado,
instalado ou executado de terceiros, e nada foi commitado. Os metadados de GGUF vieram da leitura do cabeçalho dos arquivos
(sem carregar pesos), e as opções dos runtimes vieram das strings dos binários instalados (sem executá-los).

Este plano **complementa** `C:\IA\tmp\plano-servidor-20261125\PLANO-SERVIDOR.md` (fases 0–5, roster, orçamento de 24 GiB,
atualização do llama.cpp) e não o substitui. Onde os dois tratam do mesmo assunto, este documento aponta a fase de lá.

## Como ler as evidências

| Marca | Significado |
|---|---|
| **[medido]** | Medição nesta máquina, com relatório ou log no repositório ou em `C:\IA\tmp` |
| **[código]** | Lido no código-fonte (deste repositório ou de um PR), sem executar |
| **[binário]** | String presente no binário instalado; prova que a opção existe, não que funciona |
| **[upstream]** | Relatado num PR, issue ou release do llama.cpp, em outro hardware salvo indicação |
| **[fornecedor]** | Model card, README de quantizador ou projeto de terceiros; não reproduzido aqui |
| **[calculado]** | Conta minha sobre números medidos ou metadados |
| **[hipótese]** | Precisa de teste antes de virar decisão |

Disponibilidade, nas tabelas da seção 5: **E** = estável (está na v1.1.0 = b12776 ou num runtime instalado);
**U** = upstream recente (master depois da v1.1.0); **PR** = PR aberto; **F** = só em fork; **P** = só em pesquisa;
**H** = hipótese nossa. Confiança: **A** alta, **M** média, **B** baixa.

---

## 0. Resumo executivo

1. **O caminho de atenção do Inkling mudou upstream nas últimas 72 horas, e nenhum runtime instalado aqui tem a mudança.**
   O [#33063](https://github.com/ggml-org/llama.cpp/pull/33063) (flash attention com viés indexado em CUDA/HIP) entrou na
   **b12803** em 26/11. O [#32898](https://github.com/ggml-org/llama.cpp/pull/32898) (o mesmo no Vulkan) entrou na **b12809**
   em 27/11. Antes disso, o Inkling no HIP montava uma máscara densa de viés por cabeça, ou usava o kernel "banded" escalar da
   Unsloth com conversão do KV para f16 a cada ubatch. Isso explica a leitura que cai linearmente com a profundidade
   (~300 t/s a 12k, ~62 t/s a 100k) **[medido + código]**. Os 18 minutos para ler 112k tokens medidos em 26/11 descrevem um
   caminho de código que já está obsoleto.
   **Consequência imediata para a rodada noturna planejada (noite2):** o grupo `inkling` mede a b12676 e vai repetir esse
   caminho antigo. Recomendo rodar os grupos `qwen`, `gemma`, `sessao` e `lastro` como planejado e adiar o grupo `inkling`
   até haver um runtime ≥ b12809 (decisão de download, seção 11).
2. **O Inkling não é mais lento porque decodifica mal, e sim porque lê o contexto mal.** A decodificação medida é parecida com
   a do Qwen 3.6 (~38–40 t/s com 32k todo na GPU, contra ~40 t/s do Qwen 3.6 a 60k com 8 camadas de experts na CPU)
   **[medido]**. A diferença está no prefill em profundidade. Ele tem 1,8× mais computação por token
   (5,4B de parâmetros ativos efetivos contra 3B) **[fornecedor]** e ~5,7 mil lançamentos de kernel por token decodificado
   (medido em CUDA antes das fusões) **[upstream]**. Mas a atenção global dele custa **menos** FLOPs que a do Qwen 3.6 na
   mesma profundidade **[calculado]**. O que pesa é o kernel usado, e não a matemática (seção 4).
3. **O maior gargalo estrutural é a VRAM disputada com o desktop.** A reserva estática do edge é de 3,0 GiB
   (`internal/edge/capacity.go:34`). Já o uso real em repouso variou entre 1,9 e 7,0 GiB e estava em 6,1 GiB hoje **[medido]**.
   Quando o modelo passa do limite, o driver pagina sem erro e o prefill cai de 2 a 5 vezes. O desenho de "placements medidos,
   escolhidos na carga" (Fase 3 do plano de 25/11) é o remédio certo. Aqui ele ganha os termos de modelo de rascunho e de KV
   de rascunho.
4. **A alavanca grande que nunca foi testada é a decodificação especulativa, e uma parte dela não exige download.** Os dois
   GGUFs do Qwen 3.8 em disco têm a cabeça MTP (`blk.64`) em Q6_K/Q8_0 **[medido no cabeçalho]**. Ela passa o portão
   "≥ Q5_K" do projeto, mas nunca foi medida pelo `llama-server` (`docs/reports/CONSOLIDATION-qwen38-profiles-20260821.md:265`).
   Para o Inkling, o DSpark (rascunho Q8_0 de 372 MB da Unsloth) foi medido **nesta mesma GPU** (Linux/RADV) com +68% em código
   e −35% em prosa **[upstream, n=1 por célula]**. Mudar o tamanho do rascunho a cada passo custa ~25 ms de reconstrução do
   grafo. Por isso a adaptação tem de ser liga/desliga com profundidade fixa, nunca profundidade variável.
5. **Boa parte do que o pedido lista já existe no upstream ou no projeto e não deve ser reimplementado:** cache de experts MoE
   com política LRFU/MQ (`--moe-cache-mib`, v1.1.0), KV quantizado com rotação automática (desde abril, ativa por padrão),
   cache de prompt e checkpoints (medidos nas Gates B/C/D), admissão por commit/RAM/VRAM, telemetria por requisição (TTFT,
   prefill, decode, tokens em cache), sensores de potência da GPU, o portão de forks (`cia-fork-gate`) e a transação de release.
6. **Rejeitados com motivo** (seção 7): adotar o `SaloQT/rdna4-amd-infer` (sem licença, cinco dias de vida, um autor,
   resultados autodeclarados e parcialmente medidos em variantes "Uncensored"), TurboQuant (PRs fechados sem merge), Paged
   Attention, batching contínuo (o servidor é single-user por invariante), Medusa e Lookahead (sem implementação mantida),
   classificador de carga por conteúdo, autoajuste online em produção, compactação de contexto no servidor (a regra do projeto
   é que o harness é dono do histórico) e kernels próprios.
7. **O que muda no código é incremental.** São campos novos no manifesto (`backend`, `placements[]`, tipos de especulação e
   artefato de rascunho), o gerador de linha de comando, a escolha de placement e a política de especulação no edge, e campos
   novos de telemetria. Nenhum componente é reescrito (seção 9).

---

## 1. Diagnóstico da arquitetura atual

### 1.1 Topologia e responsabilidades

```text
Codex / Claude / OpenCode ──► cia-edge (dados :18090 / controle :18091 + pipe admin)
                                 │  admissão (commit, RAM física, VRAM estática), capacidades, adaptadores de rota,
                                 │  fila 1 ativo + fila limitada, telemetria por requisição, dreno
                                 ▼
                              llama-swap v240 (1 modelo carregado, TTL 900 s, concurrencyLimit 1)
                                 ▼
                              llama-server (um processo por modelo; comando gerado do manifesto)
cia-tray (IA Local) ── inicia tarefas Router/Edge; abre cia-monitor (:18095, só leitura + ações aprovadas)
```

| Peça | Onde | Observação da auditoria |
|---|---|---|
| Fonte da verdade | `config/models.yaml` + `config/models.schema.json` | 4 perfis ativos (Gemma 256k público, Qwen3.8 deep-32k, Qwen3.8 agent-128k, Qwen3.6 huge-256k); 3 runtimes; **nenhum perfil do Inkling**; `spec_decoding` existe no schema e nenhum perfil o usa |
| Gerador do comando | `scripts/v2/Common.ps1:735-907` (`New-V2LlamaServerArguments`, `New-V2LlamaServerCommand`) | `--device ROCm0`, `--split-mode none` e `--flash-attn on` fixos; não emite `--load-mode`/`--no-mmap`, artefato de rascunho, tipo de KV do rascunho nem `--moe-cache-mib` |
| Backend | `config/models.schema.json:342-344` | `device.backend` é `const "ROCm"`; `ROCm0` aparece fixo em 20 lugares de `scripts/`, `internal/` e `cmd/` **[código]**. Hoje o Vulkan não pode ser selecionado pelo manifesto |
| Admissão | `internal/edge/capacity.go` | Reservas fixas: commit 4,0, RAM física 2,0 e VRAM 3,0 GiB. Os picos vêm do manifesto. O VRAM é comparado com o orçamento estático do dispositivo, não com a VRAM livre no momento |
| VRAM ao vivo | `internal/edge/gpumemory.go`, `gpumemory_windows.go` | Lê os contadores PDH de dedicada/compartilhada do adaptador. **Só observa, nunca admite nem recusa** (comentário nas linhas 28–33). Limiares: ocupação 0,95 e compartilhada 1.024 MiB |
| Telemetria por requisição | `internal/edge/inference.go:130-283, 470-560` | TTFT, duração, tokens de prompt/cache/saída e taxas vindas de `timings`. **Não lê `draft_n`/`draft_n_accepted`**, que o runtime já devolve **[binário]** |
| Monitor | `internal/monitor/` (`collector.go`, `sensors*.go` via ADL PMLog, `gpucounters.go`, `llamalog.go`, `ledger.go`) | Potência, temperatura, clocks, processos por VRAM, motores de GPU e timings de logs de terceiros. Redesign em andamento na branch `feat/monitor-ux` (74ff4f5, sem push): não tocar; mudanças futuras em `internal/monitor` precisam ser coordenadas com ela |
| Runtimes de fork | `internal/forkgate`, `cmd/cia-fork-gate`, `scripts/v2/Build-V2ForkRuntime.ps1`, ADR 0010 | Mecanismo pronto para "patch isolado" com proveniência (repositório, commit de 40 hex, alvo de GPU) |
| Isolamento de rede | `scripts/v2/Set-V2Firewall.ps1` | Bloqueia a saída de rede dos executáveis dos runtimes do manifesto, então um runtime novo herda o bloqueio |
| Benchmarks | `scripts/v2/Invoke-V2ProfileQualification.ps1`, `Invoke-V2ThroughputSweep.ps1`, `Invoke-V2KvContextMatrix.ps1`, `Measure-V2ContextFootprint.ps1`, `Measure-V2MemoryProfile.ps1`, `Measure-V2AgenticReuse.ps1`, `scripts/v2/eval/*.py` (qualify, edge_contract, edge_overhead, gguf_probe, coding_tasks, fixture_corpus) e os kits noturnos fora do repo (`C:\IA\tmp\plano-servidor-20261125\noite`, `noite2`) | Infra rica. O kit noturno (guardas, detecção de contaminação, `validar.py`, `teste_simulado.py`) é melhor que os scripts do repo e ainda vive em `C:\IA\tmp` |
| Testes | 76 arquivos `_test.go` com 425 `func Test*` em `internal/` e `cmd/`; testes Python em `scripts/v2/eval/test_*.py`; testes jsdom do frontend; CI em `.github/workflows/{ci,codeql,release}.yml` | Não há teste que verifique se as opções emitidas pelo gerador existem no runtime fixado. Isso é feito à mão nos kits noturnos (`validar.py`) |

### 1.2 Versões efetivas do llama.cpp

| Runtime (manifesto / disco) | Base | Uso | Situação |
|---|---|---|---|
| `amd-rocm-qwen38` = `C:\IA\runtimes\llama.cpp\b10549-rocm-7.14` | upstream b10549, `b2e5e9b28` | Qwen 3.8 e Qwen 3.6 em produção | ~2.260 builds atrás da b12811 (a última, de 27/11) |
| `unsloth-runtime-candidate` = `~\.unsloth\llama.cpp\...\Release` | Unsloth 10225, `d2a74a4a3` | Gemma em produção | Fora de `C:\IA`; a Unsloth pode sobrescrever |
| `amd-rocm-baseline` (b8407) | — | nenhum perfil ativo | sobra no manifesto |
| `b12649-mix-c7059d6-rocm-gfx120X` / `-vulkan` | Unsloth "mix" sobre b12649 | laboratório do Inkling | Contém o [#32735](https://github.com/ggml-org/llama.cpp/pull/32735) (SCALE não contíguo no Vulkan); **não contém** #32740, #33053, #33063 nem #32898 |
| `b12676-mix-c32dcc8-rocm-gfx120X` | Unsloth mix sobre b12676 | laboratório (noites de 25 e 26/11) | Contém o #32740 (o contrato); **não contém** o #33053 (o grafo), o #33063 (HIP) nem o #32898 (Vulkan) **[upstream, comparação de commits]** |
| `b12728-rocm-10.0` (oficial) | upstream | rejeitado | zip sem rocBLAS/hipBLASLt ([#33039](https://github.com/ggml-org/llama.cpp/issues/33039), ainda aberta); cai para CPU sem avisar |

Fatos dos binários instalados **[binário]**:
- A b12676 tem `draft-mtp`, `draft-dspark`, `draft-dflash`, `draft-dflash2`, `draft-eagle3`, `ngram-mod/simple/map-k/cache`,
  `--spec-draft-type-k/-v`, `--spec-draft-n-max`, `--spec-draft-p-min`, `--moe-cache-mib`, `--load-mode`, `--fit-target`
  e `--swa-checkpoints`. A b10549 tem o mesmo conjunto, menos `draft-dspark/dflash*` e `--moe-cache-mib`.
- O `ggml-hip.dll` das três builds HIP referencia `hipGraphLaunch` (grafos HIP compilados) e não importa
  `hipMemAddressReserve/hipMemMap`. Ou seja, **não há pool VMM, só o pool legado** (`ggml_cuda_pool_leg`), que é o mecanismo do
  crescimento de 1,055× diagnosticado em 25/11.
- O `llama.dll` da b12676 contém `LLAMA_ATTN_ROT_DISABLE`, e o log do Vulkan de 23/11 mostra `init_rotation`. A rotação do
  KV quantizado ([#21038](https://github.com/ggml-org/llama.cpp/pull/21038), abril) **já está ativa** nos perfis com KV q4_0/q8_0.
- O servidor devolve `draft_n` e `draft_n_accepted` em `timings` e publica as métricas `llamacpp:spec_decode_num_*`.

### 1.3 Documentação desatualizada encontrada

| Onde | Diz | Fato atual |
|---|---|---|
| `docs/TUNING.md:288-294` | A issue #23658 (aceitação do MTP desaba em certos `ctx-size`) "está sem correção" | Fechada em 2026-05-26 |
| `docs/BENCHMARKS.md`, "Gate zero" | `GATED_DELTA_NET` no Vulkan cai para a CPU | Há implementação chunked no Vulkan ([#30207](https://github.com/ggml-org/llama.cpp/pull/30207)) e replay ([#32721](https://github.com/ggml-org/llama.cpp/pull/32721)) na v1.1.0 |
| `docs/ARCHITECTURE.md:21-31` | llama-swap v240 e o runtime buun como "canary agêntico" | Nenhum perfil usa o buun; o reuso foi medido no upstream (Gates B/C/D) |
| Memória de 25/11 | O #33053 está aberto | Foi mergeado em 25/11 e está na v1.1.0 |
| Três limiares de "spill" diferentes | `gpumemory.go` 1.024 MiB; detector noturno 700 MiB; aceite do plano 400 MiB | Precisam de um número só, com justificativa medida (Sprint 2) |

---

## 2. Inventário das otimizações que já existem

| Otimização | Onde está | Evidência |
|---|---|---|
| Offload de experts por camada (`--n-cpu-moe`) e por tensor (`-ot`) | `moe_offload`, `tensor_overrides` no schema; `Common.ps1:804-866` | Censos do Qwen 3.6 e do Ornith (agosto), placement loop-aware do Inkling (blocos 0–5 e 18–23 na CPU) **[medido]** |
| KV q4_0/q8_0 independentes, com rotação automática | `cache_type_k/v`; rotação upstream | Qualidade do Inkling 64k q8_0 = 31,25/34 contra 128k q4_0 = 29,0 (contexto diferente, efeitos misturados) **[medido]** |
| Flash attention ligado | `Common.ps1:764` | Para o Inkling na b12676, o "FA" não era fused com o viés (seção 4) |
| Cache de prompt em RAM, slots ociosos e checkpoints | `cache_ram_mib` 4096, `cache_idle_slots`, `ctx_checkpoints` 32, `checkpoint_min_step` 8192 | Gates B/C/D aprovadas na b10549 até ~257k **[medido 28/09]** |
| Orçamento de raciocínio separado do teto de saída | `n_predict`, `reasoning_budget` | Qwen 3.6 27→31/34; Gemma 26→31/34 **[medido]** |
| `ubatch` fora da faixa morta | schema (65..256 recusado); 288 Qwen, 512 Inkling | TUNING §1.6; Inkling: ub512 quase dobra o prefill raso **[medido]** |
| Admissão por commit, RAM física e VRAM, com crédito do modelo que sai | `capacity.go` | Gemma recusado com 8 GiB de cache → PR #19 (4096) **[medido]** |
| VRAM ao vivo (observação) | `gpumemory.go` | — |
| Telemetria por requisição e de máquina | `inference.go`, `internal/monitor` | — |
| Limiar de compactação por modelo para o harness | `compact_threshold_tokens` → catálogos | — |
| Template de chat corrigido por artefato | `chat_template_file` | Ornith: `developer` de 500 para 12/12 **[medido]** |
| Portão de MTP ≥ Q5_K | `scripts/v2/eval/gguf_probe.py`, TUNING §1.3 | O Qwen 3.8 em disco passa (Q6_K/Q8_0) |
| Bloqueio de rede de saída dos runtimes | `Set-V2Firewall.ps1` | — |
| Runtime de fork com proveniência e portão | `cia-fork-gate`, ADR 0010 | — |
| Kit noturno com guardas e detecção de contaminação | `C:\IA\tmp\plano-servidor-20261125\noite*` | Rodadas de 25 e 26/11 |

O que **não** existe: placements múltiplos por modelo, escolha de configuração na carga, especulação em produção, backend
Vulkan selecionável, telemetria de especulação, percentis P95/P99, energia por token, salvamento e restauração de slot entre
trocas de modelo, e um perfil do Inkling.

---

## 3. Gargalos mais prováveis (em ordem de impacto esperado)

| # | Gargalo | Evidência | Camada |
|---|---|---|---|
| G1 | **Disputa de VRAM com o desktop.** A reserva estática de 3,0 GiB contra 1,9–7,0 GiB reais faz configurações "admitidas" transbordarem para a memória compartilhada em silêncio. O prefill cai de 2 a 5 vezes; a decodificação quase não muda até o KV transbordar | TUNING §1.6; noites de 25 e 26/11 (degraus de compartilhada: +350 MiB de buffer de computação, depois KV inteiro); 6,1 GiB em repouso hoje **[medido]** | Orquestração |
| G2 | **Caminho de atenção do Inkling no AMD.** Até a b12802 não há FA fused com viés relativo no HIP. A máscara densa de viés por cabeça custa `n_kv × n_ubatch × n_head` e o kernel banded escalar converte o KV quantizado para f16 no pool legado, o que dá o crescimento em série de 1,055 | `fattn-banded.cu` da Unsloth; PRs #32740, #33053 e #33063 **[código]**; prefill marginal de 300→62 t/s entre 12k e 100k **[medido/calculado]** | Runtime (corrigido upstream, falta adotar e medir) |
| G3 | **Lançamentos de kernel e número de ops no Inkling.** São 48 aplicações de camada por token, cada uma com conv curta, clip L2, controlador de loop, mistura de profundidade, sinks e viés | #33060: 5.745 → 2.584 lançamentos por token em CUDA (+28–31% de decodificação) **[upstream]**; no Windows/HIP o custo de cada lançamento é maior **[hipótese]** | Runtime |
| G4 | **Runtimes defasados.** A b10549 está ~2.260 builds atrás e perde as melhorias de MMVQ RDNA4 no Vulkan (#31804), GDN no Vulkan, `tool_choice` nomeado (#31564), o refactor de slots e as correções de restauração do cache de prompt | release v1.1.0 **[upstream]** | Operação (Fase 1/4 do plano de 25/11) |
| G5 | **Pesos fora da VRAM.** Experts do Qwen 3.6 a 256k (`n_cpu_moe 8`) e FFNs do Qwen 3.8 (blocos 52–63 na CPU a 64k). A decodificação fica limitada pela banda da DDR5 (~62 GB/s contra 640 GB/s) | TUNING §1; Qwen 3.8 64k: 13,8 t/s a 46k **[medido]** | Orquestração (placement, quantização, especulação) |
| G6 | **Especulação nunca ligada.** O MTP do Qwen 3.8 está nos arquivos e nunca foi medido pelo servidor | `models.yaml` sem `spec_decoding`; cabeçalho GGUF **[código/medido]** | Orquestração |
| G7 | **Re-prefill ao trocar de modelo.** Uma frio de 112k leva 18 min (Inkling, runtime antigo); 249k levam 1.359 s (Qwen 3.6). A restauração de um estado salvo de 111k levou 1,26 s | E4 de 26/11; Gate D **[medido]** | Orquestração (slot save/restore) |
| G8 | **Contabilidade de RAM inflada pelo mmap.** `peak_ram_gib` inclui páginas do GGUF mapeado; recusas falsas | Noite de 26/11 (WS ≈ tamanho do GGUF com overrides) **[medido]** | Orquestração (`--load-mode none` + nova medição) |
| G9 | **Backend fixo em ROCm.** Não dá para comparar o Vulkan pelo caminho de produção | schema, `Common.ps1` **[código]** | Orquestração |
| G10 | **Suíte de qualidade saturada.** Os 34 casos dão empate de ±1 entre Inkling e Qwen 3.6 e não separam modelos nem quantizações | memória de 23 a 26/11 **[medido]** | Benchmark |

---

## 4. Comparação arquitetural: Inkling 2 Mini × Qwen 3.6 35B-A3B

Fontes: cabeçalho dos GGUFs em disco **[medido]**, [model card do Inkling 2 Mini](https://huggingface.co/thinkingmachines/Inkling-2-Mini)
**[fornecedor]** e descrição pública do Qwen 3.6 **[fornecedor]**.

| | Inkling 2 Mini (`inkling2_loop`, UD-IQ3_XXS 11,66 GB) | Qwen 3.6 35B-A3B (`qwen35moe`, UD-Q2_K_XL 12,29 GB) |
|---|---|---|
| Parâmetros | 26,4B no total, 3,4B ativos, **5,4B ativos efetivos** (3 passadas) | 35B no total, ~3B ativos |
| Camadas | 24 físicas; **blocos 6–17 rodam 3×** → 48 aplicações por token | 40 (30 Gated DeltaNet + 10 atenção completa) |
| Atenção | Híbrida: janela deslizante de 1.024 em 5 de cada 6 camadas; globais nas físicas 5, 11, 17 e 23, que dão **8 aplicações globais** por token (11 e 17 estão no loop). 24 cabeças Q, 8 KV, dim 128. **Sem RoPE**: viés relativo indexado (16 faixas, extensão 1.024), sinks, clip QK e escala log da posição | 10 camadas com 16 cabeças Q, 2 KV, dim 256, RoPE; 30 camadas lineares (estado de 128, sem custo crescente com a profundidade) |
| Estado recorrente | Conv curta (`l_cache` 4) em K/V e nas saídas: estado pequeno, mas impede voltar atrás sem checkpoint | Estado GDN por camada linear (mesma restrição de rollback) |
| MoE | 128 experts, 8 ativos, dim 1.152, gate+up fundidos; experts em IQ2_S/IQ2_XS/IQ3_XXS (gate_up) e **NVFP4**/IQ4_NL (down) | 256 experts, 8 ativos + 1 compartilhado, dim 512; IQ2_XS (gate/up), IQ3_XXS (down) |
| KV por token, f16 | 8 × 8 × 128 × 2 × 2 B = **32 KiB** (+ SWA limitado: 106 MiB a 64k q8_0) | 10 × 2 × 256 × 2 × 2 B = **20 KiB** |
| KV a 128k (f16 / q8_0 / q4_0) | 4,0 / 2,1 / 1,1 GiB **[calculado; bate com os 1.088 MiB medidos a 64k q8_0]** | 2,5 / 1,3 / 0,7 GiB **[calculado]** |
| FLOPs da atenção global por token à profundidade L | 8 × 24 × 128 × 4 = **98.304·L** | 10 × 16 × 256 × 4 = **163.840·L** **[calculado]** |
| FLOPs de matmul por token | ~10,8 GFLOP (2 × 5,4B) | ~6 GFLOP (2 × 3B) **[calculado]** |
| Cabeças especulativas disponíveis | DSpark (Unsloth, 372 MB) e DFlash2 (incoai; suporte no [#33073](https://github.com/ggml-org/llama.cpp/pull/33073), 26/11) | Nenhuma no nosso GGUF; existem `unsloth/Qwen3.6-35B-A3B-MTP-GGUF` (arquivo novo) e rascunhos DFlash2/DSpark de terceiros |

### Por que o Inkling parece mais lento aqui

- **Decodificação:** parecida. Inkling: ~38–40 t/s com 32k todo na GPU; 45,7 t/s raso e 33,7 t/s a 46k com 64k q8_0 e 6 blocos na CPU.
  Qwen 3.6: ~40 t/s a 60k **[medido]**. O loop explica a computação extra (1,8×), mas a decodificação de MoE pequeno nesta GPU é
  dominada pela latência de lançamento e não por FLOPs ou banda. São ~1,9 GB lidos por token contra ~500 GB/s úteis, um teto
  > 250 t/s **[calculado]**. É isso que o #33060 ataca com fusões, e é o que o `rdna4-amd-infer` diz ter atacado (2.222 → 585
  lançamentos por passo) **[fornecedor, autodeclarado]**.
- **Prefill em profundidade:** é aqui que perde. A atenção global do Inkling custa **40% menos FLOPs** que a do Qwen 3.6, e mesmo
  assim o prefill marginal cai de 300 para 62 t/s entre 12k e 100k, com tempo por token linear na profundidade **[medido]**.
  A causa é o caminho do kernel: máscara densa de viés por cabeça, ou kernel banded escalar com conversão do KV a cada ubatch,
  sem WMMA. O Qwen 3.6 tem só 10 camadas globais com GQA 8:1, e as 30 lineares não crescem com a profundidade.
- **Memória:** o crescimento de 7,7 GiB aos 112k era o pool legado do HIP guardando cópias f16 do KV **[código + medido]**. KV f16
  zerou o crescimento (E1/E3), e restaurar um estado cheio logo após a carga também (E4).

**O que muda com a b12803+ (HIP):** o viés indexado passa a ser atendido pelos kernels **tile** (prefill) e **vec** (decode).
O MMA/WMMA continua de fora: "the mma kernel does not" ([#33063](https://github.com/ggml-org/llama.cpp/pull/33063), em
`fattn.cu`). A máscara densa some. Com KV quantizado, porém, o kernel tile **ainda converte K/V para f16 no pool**
(o comportamento padrão do upstream, descrito no [#31234](https://github.com/ggml-org/llama.cpp/pull/31234)), e no HIP sem VMM o
crescimento em série pode continuar **[hipótese forte]**. Daí a recomendação: no HIP, Inkling com **KV f16** até o #31234 entrar.
Esse PR lê q4_0/q8_0 nativamente no tile e só tem tabela ajustada para a gfx1201.
**No Vulkan (b12809+):** o FA lê K/V quantizado no próprio shader, então não deve haver cópia nem crescimento **[hipótese]**.
Parte do ganho medido em Linux/RADV pode não aparecer no driver da AMD para Windows: dois shaders de FA estão desligados ou
alterados nele ([#32415](https://github.com/ggml-org/llama.cpp/pull/32415), [#32466](https://github.com/ggml-org/llama.cpp/pull/32466)).
A comparação Vulkan × ROCm de 23/11 **não serve**: o Vulkan rodou com `--no-op-offload` e ubatch 128, uma configuração
comprovadamente pior **[medido]**.

---

## 5. Estado da arte, técnica por técnica

Colunas: Disp. (E/U/PR/F/P/H); Compat. = RDNA4 · Windows · Inkling · Qwen3.6; Desempenho; VRAM/RAM; Qualidade;
Complexidade/Regressão; Confiança; Recomendação.

### 5.1 MoE e arquiteturas recorrentes

| Técnica | Disp. | Compat. | Desempenho | VRAM/RAM | Qualidade | Compl./Regr. | Conf. | Recomendação |
|---|---|---|---|---|---|---|---|---|
| Cache dinâmico de experts (`--moe-cache-mib`, LRFU/MQ em 8 classes; [#30966](https://github.com/ggml-org/llama.cpp/pull/30966), [#31233](https://github.com/ggml-org/llama.cpp/pull/31233)) | E | ? · ? · **não** ([#32744](https://github.com/ggml-org/llama.cpp/issues/32744): pesos guardados 3× em modelo com loop; [#33130](https://github.com/ggml-org/llama.cpp/pull/33130) aberto) · sim | Alto quando a CPU é o gargalo (exemplo do autor em CUDA: 24 → 65 t/s com 93% de acerto) | Consome VRAM que disputa com KV e camadas residentes | Nenhum (exato) | Baixa (flag) / média (código novo) | B (nada em AMD/Windows) | **Testar só no Qwen 3.6** (Sprint 5), com o script `moe-cache-tune.py` do upstream, **depois** dos placements. No Inkling, nada até o #33130 |
| Hot/cold por camada e offload seletivo | E | sim · sim · sim · sim | Já explorado nos censos | — | — | já existe | A | Manter; virar `placements[]` medidos |
| Offload consciente do loop (núcleo 6–17 na GPU) | E (manual); [#32777](https://github.com/ggml-org/llama.cpp/pull/32777) PR para o `--fit` | sim · sim · sim · n/a | #32777: 7,6 → 13,8 t/s numa RX 6750 XT **[upstream]**; aqui já é feito à mão | — | — | nenhuma (já manual) | A | Manter manual; o `--fit` não é usado (o gerador fixa `--gpu-layers 99`) |
| Prefetch e sobreposição de experts | E (dentro do moe-cache: #31888, #32100) | ? | Só com moe-cache | — | — | — | B | Vem junto com o moe-cache; não implementar |
| LRU/LFU/SLRU próprios | P/F (SLRU do upstream substituído; SLRU próprio no rdna4-amd-infer) | — | — | — | — | Alta / alta | — | **Rejeitar** implementação própria |
| Fusão do roteamento, grouped GEMM (`MUL_MAT_ID`) e fusões do Inkling | E / U ([#32948](https://github.com/ggml-org/llama.cpp/pull/32948) E; [#33060](https://github.com/ggml-org/llama.cpp/pull/33060) U, b12793) | sim · sim · sim · sim | +28–31% de decodificação em CUDA; **no HIP, [hipótese]**: os fontes `ggml-cuda` compilam para HIP, mas não verifiquei guardas `GGML_USE_HIP` | — | — | nenhuma (vem com o runtime) | M | Adotar com a atualização do runtime; medir A/B |
| Sparse GEMM (esparsidade de ativação) | P | — | — | — | Risco | Alta | B | **Rejeitar** |
| Reaproveitar pesos entre passadas do loop | E (ponteiro compartilhado, [#32704](https://github.com/ggml-org/llama.cpp/pull/32704)); reaproveitamento em cache: kernel | — | Os experts do loop (~400 MB por camada) não cabem no Infinity Cache de 64 MB | — | — | Kernel | B | Nada a fazer na orquestração |
| Menos transferências CPU→GPU (op-offload) | E | sim | `--no-op-offload` foi **pior** (64k ub512: 594 → 293 t/s) **[medido]** | — | — | — | A | Manter o padrão |
| Quantização diferenciada das camadas do loop | P/H | — | Erros no núcleo se acumulam 3× **[hipótese]** | — | Possível ganho | Alta (precisa de fonte BF16; o Inkling nativo é NVFP4/MXFP8) | B | **Rejeitar por ora** |

### 5.2 Otimizações para RDNA 4 (gfx1201)

| Técnica | Disp. | Compat. | Desempenho | Compl./Regr. | Conf. | Recomendação |
|---|---|---|---|---|---|---|
| Ajustes de MMVQ/MMQ para RDNA4 | E no Vulkan ([#31804](https://github.com/ggml-org/llama.cpp/pull/31804): Q3_K, Q5_K, IQ4_XS); PR no HIP ([#25940](https://github.com/ggml-org/llama.cpp/pull/25940), [#18816](https://github.com/ggml-org/llama.cpp/pull/18816), [#24386](https://github.com/ggml-org/llama.cpp/pull/24386)) | sim | Por quant e por backend | Vem com o runtime | M | Adotar via runtime; lista de vigilância |
| WMMA no FA (HIP) | Parcial: o MMA FA usa WMMA em RDNA para alguns formatos (GQA); D=256 não ([#26419](https://github.com/ggml-org/llama.cpp/pull/26419) PR); sem máscara ([#32930](https://github.com/ggml-org/llama.cpp/pull/32930) PR); **o viés indexado não usa MMA** | sim | Prefill profundo do Qwen 3.6/3.8 (head_dim 256) e do Inkling ainda no kernel tile | Kernel | M | Vigiar #26419, [#33193](https://github.com/ggml-org/llama.cpp/pull/33193) (MMA com viés indexado, CUDA) e #31234; contribuir com medições na gfx1201 se você quiser |
| Cooperative matrix no Vulkan (KHR_coopmat) | E ([#31323](https://github.com/ggml-org/llama.cpp/pull/31323), FA de prefill para RDNA3/4) | RDNA4 sim · **Windows parcial** (#32415, #32466) | Relatado em R9700/Strix Halo, quase todo em Linux | Vem com o runtime | M | Medir no Windows antes de acreditar |
| Fusão de dequant + matmul (FA com KV quantizado nativo no tile) | PR ([#31234](https://github.com/ggml-org/llama.cpp/pull/31234), ajustado **só para gfx1201** numa R9700) | sim · ? · sim · sim | Elimina a cópia f16 do KV e o crescimento do pool no HIP | Kernel; candidato a **patch isolado** via `cia-fork-gate` | M | Vigiar; se você quiser antes do merge, montar como runtime de fork com portão (Sprint 3) |
| VGPR/SGPR, LDS, wavefronts, ocupação, coalescência, menos sincronizações | Kernel (upstream e forks) | — | O `rdna4-amd-infer` mostra espaço para ganhar **[fornecedor]** | Muito alta | B | **Rejeitar** como trabalho nosso; contribuir com dados |
| Reuso de grafo e grafos HIP (command buffer reuse) | E (reuso de grafo do llama; `hipGraphLaunch` no binário) | sim · ? | Mudar o tamanho do lote reconstrói o grafo do Inkling (~25 ms, ~12.800 nós) **[upstream #32773]** | Configuração | M | Manter formatos de lote estáveis (profundidade de rascunho fixa); A/B com `GGML_CUDA_DISABLE_GRAPHS=1` para confirmar se os grafos HIP estão ativos no Windows **[hipótese]** |
| Memória host pinned | E (padrão; `GGML_CUDA_NO_PINNED` desliga) | sim | Só importa com op-offload | — | B | Nada a fazer |
| ReBAR / Smart Access Memory | Plataforma | sim | Não medido; os uploads do op-offload usam DMA | Nenhuma | B | Conferir no Adrenalin se o SAM está ativo (1 minuto, sem risco); não é prioridade |

**Vulkan × HIP nesta máquina**

| Aspecto | HIP (ROCm) | Vulkan |
|---|---|---|
| Empacotamento no Windows | Zip oficial quebrado (#33039); Unsloth mix 519 MB, só SHA-256, sem atestação | Zip oficial ~39 MB (`llama-b12811-bin-win-vulkan-x64.zip` = 39.329.285 bytes), atestação de artefato do GitHub **[hipótese: confirmar no download]**; usa o driver Adrenalin direto. O zip ROCm oficial da b12811 tem 298 MB, perto dos 285 MB da b12728 quebrada, então a #33039 provavelmente continua |
| Viés indexado (Inkling) | b12803+: kernels tile/vec, sem MMA | b12809+ (#32898) |
| KV quantizado no FA | tile converte para f16 no pool (crescimento sem VMM) até o #31234 | Leitura nativa no shader **[hipótese]** |
| GDN (Qwen 3.6/3.8) | sim | sim (chunked, v1.1.0) |
| Drivers | Bibliotecas HIP no zip | Bugs do driver AMD no Windows contornados em shaders de FA |
| Seleção de dispositivo | `HIP_VISIBLE_DEVICES=1` obrigatório por causa da iGPU gfx1036 | `--device Vulkan0` é a 9070 XT no log de 23/11 (fixar explicitamente) |
| Variante de CPU para experts | `ggml-cpu-zen4.dll` presente | O zip Vulkan da mix não tem `zen4` (cai para outra variante AVX-512) **[binário]** |
| Dado comparável aqui | Nenhum: a única comparação está contaminada | Nenhum |

**Só configuração:** escolha de backend e runtime, placement, ubatch, tipo de KV, especulação, threads, `--load-mode`.
**Exige mudança no runtime:** WMMA no FA com viés, KV quantizado nativo no tile, fusões, ajustes de MMQ, pool VMM no HIP para
Windows.

### 5.3 Decodificação especulativa

| Técnica | Disp. | Compat. (RDNA4 · Win · Inkling · Qwen3.6 · Qwen3.8) | Ganho | VRAM extra | Qualidade | Compl./Regr. | Conf. | Recomendação |
|---|---|---|---|---|---|---|---|---|
| **DSpark** ([arXiv 2607.05147](https://arxiv.org/abs/2607.05147); `draft-dspark`; Inkling no [#32218](https://github.com/ggml-org/llama.cpp/pull/32218), v1.1.0) | E [binário] | sim · ? · **sim** · rascunhos de terceiros · rascunhos de terceiros | 9070 XT/RADV, 184k: código **+68%** (n_max 4); prosa **−35%**; raciocínio de 0 a +28% conforme T e n_max; n_max 7 **desaba** para 17 t/s ([#32773](https://github.com/ggml-org/llama.cpp/pull/32773)) | 372 MB de modelo + KV do rascunho (f16 padrão: 720 MiB a 184k → usar q4_0/q8_0) + buffer | Exata (o alvo verifica) | Baixa (flags + artefato) / média | M (um autor, n=1 por célula, Linux) | **Sprint 4**, Inkling primeiro (precisa de OK para baixar 372 MB) |
| DFlash / DFlash2 | U (`draft-dflash2`; Inkling DFlash2 no #33073, 26/11) | ? · ? · sim · rascunhos de terceiros · `z-lab/Qwen3.8-27B-DFlash2-GGUF` | Não medido em AMD | Rascunho maior que o DSpark | Exata | Média | B | Segunda onda, depois de DSpark e MTP |
| **MTP** (`draft-mtp`) | E | sim · sim · n/a · **não no nosso GGUF** · **sim (`blk.64` Q6_K/Q8_0)** | TUNING §1.1 modela 1,8–3× com profundidade 2–3 quando há offload; o Ornith (cabeça Q4_0, n_cpu_moe 16) perdeu 19% **[medido]** | Cabeça já no arquivo; buffers do rascunho | Exata | Baixa | M | **Sprint 1** (sem download): varrer profundidade {0, 1, 2, 3} no agent-128k e no candidato 64k |
| N-gram (`ngram-mod`, `ngram-simple`, `ngram-map-k`) | E | sim · sim · sim · sim · sim | Útil em edição de código, eco de ferramenta e JSON repetido; somado ao DSpark só atrapalhou (#32773) | Nenhuma | Exata | Baixa | B | **Sprint 4**: A/B isolado no Qwen 3.6 (que não tem cabeça) com replay agêntico |
| Modelo de rascunho separado (`--spec-draft-model`) | E | — | Exige vocabulário igual; custa VRAM demais em 16 GB | Alta | Exata | Média | M | **Rejeitar** em favor de cabeças (MTP/DSpark/DFlash) |
| EAGLE-3 (`draft-eagle3`) | E | ? | Precisa de cabeça EAGLE por modelo; não procurei uma para os nossos | — | Exata | Média | B | Fora do escopo por ora |
| Self-speculative (layer skip), Medusa, Lookahead | P / sem implementação mantida no servidor | — | — | — | — | — | — | **Rejeitar** |
| Especulação por histórico/sufixo (SAM, como no rdna4-amd-infer) | F | — | — | — | — | Alta | B | **Rejeitar**; o análogo upstream é `ngram-map-k` |
| **Especulação adaptativa** | Parcial: pausa por EMA proposta no #32773 (rascunho); nada mergeado | — | Pausar reduziu a perda em prosa de −35% para −12% e devolveu parte do ganho em código | — | Exata se só ligar/desligar | Média | M | Desenho na seção 8.3 |

**Correção da amostragem.** No `llama-server`, a verificação amostra do alvo em cada posição e aceita o token do rascunho só
quando ele coincide. A saída segue a distribuição do alvo; com temperatura 0, é idêntica. Uma política que só **liga, desliga ou
fixa a profundidade** não mexe nos parâmetros de amostragem e preserva essa propriedade. O #32773 não checou paridade
token a token, então isso entra no portão (seção 10).

**Quando a especulação piora:** aceitação baixa (prosa, francês); profundidade grande ou variável (reconstrução do grafo);
KV do rascunho que estoura a VRAM e pagina o alvo (#32773: um prompt de 48 tokens passou de 245 ms para 1.550 ms); parte do
modelo na CPU com profundidade alta (TUNING §1.1); cabeça MTP abaixo de Q5_K.

### 5.4 Quantização

| Técnica | Disp. | Situação aqui | Recomendação |
|---|---|---|---|
| Mista por tensor e imatrix (Unsloth UD) | E | Todos os GGUFs ativos são UD | Manter; comparar só por **bytes iguais** (lição do Ornith) |
| K-quants e I-quants | E | Q3_K_XL do Qwen 3.8: tg 23,1 contra 16,0 do IQ4_XS a 32k, porque o IQ4_XS precisa de offload **[medido]**. O kernel por quant depende do backend: o Vulkan tem MMVQ ajustado para Q3_K, Q5_K e IQ4_XS em RDNA4 | Escolher por medição do par (quant, backend); nunca supor que menor é mais rápido |
| Quantização por tamanho-alvo (`--target-size`, [#15550](https://github.com/ggml-org/llama.cpp/pull/15550), v1.1.0) | E | Piloto planejado para o Qwen 3.8 (memória de 25/11); **excluídos** Inkling (experts NVFP4, sem GGUF BF16) e Gemma (QAT Q4_0) | Manter o piloto do plano de 25/11; trava `blk.64` ≥ Q5_K |
| Experts e camadas recorrentes com bits diferentes | P/H | Ver 5.1 | Rejeitar por ora |
| Preservação de tensores sensíveis | E | Inkling: atenção em Q8_0/Q6_K e saída em Q5_K; Qwen 3.8: MTP em Q6_K/Q8_0 **[medido]** | Portão do `gguf_probe.py` já cobre o MTP |
| INT4/INT8/FP8/FP16/BF16 | RDNA4 tem WMMA FP16/BF16/INT8/INT4 e FP8/BF8 ([GPUOpen](https://gpuopen.com/learn/using_matrix_core_amd_rdna4/), [ISA RDNA4](https://amd.com/content/dam/amd/en/documents/radeon-tech-docs/instruction-set-architectures/rdna4-instruction-set-architecture.pdf)) | O llama.cpp não usa FP8 WMMA para tipos GGUF; NVFP4 não é nativo no RDNA4 e passa por dequant genérico | Nada a fazer na orquestração; vigiar kernels NVFP4 no HIP |

**Comparativo de quantizações do Inkling** (KLD contra UD-Q8_K_XL, [card da Unsloth](https://huggingface.co/unsloth/Inkling-2-Mini-GGUF))
**[fornecedor]**:

| Quant | GB | KLD média | Mesmo token top-1 | Observação aqui |
|---|---:|---:|---:|---|
| UD-Q2_K_XL | 9,14 | 0,0595 | 91,6% | — |
| **UD-IQ3_XXS** (em disco) | 11,66 | 0,0269 | 94,7% | 31,25/34 a 64k q8_0 **[medido]** |
| UD-Q3_K_XL | 13,63 | 0,0174 | 96,3% | Cabe só com ~2 GiB a mais de experts na CPU |
| UD-IQ4_XS | 15,73 | 0,0109 | 97,7% | Não fica residente com o desktop de hoje |
| UD-Q4_K_M | 16,61 | 0,0108 | 97,9% | — |
| UD-Q4_K_XL | 17,63 | 0,0107 | 98,0% | — |

Pedidos sem dado: **IQ3_S, Q3_K_M e Q4_K_M** "puros" (sem UD) não existem para o Inkling na Unsloth. Para o Qwen 3.6, o ladder
medido em agosto foi UD-Q2_K_XL / UD-Q3_K_S / UD-Q3_K_XL / UD-IQ4_XS (`benchmarks/REPORT-qwen36-35b-a3b-gfx1201-20260822.md`).
Nenhum IQ3_XXS ou IQ3_S puro foi medido. Recomendação: **nenhum download novo de pesos** até o runtime ser atualizado e a
suíte ficar discriminante. Depois, Inkling UD-Q3_K_XL só se a suíte nova separar IQ3_XXS de Q3_K_XL.

### 5.5 KV cache e atenção

| Técnica | Disp. | Compat. | Recomendação |
|---|---|---|---|
| Flash attention | E | Sempre ligado | Manter; para o Inkling, exigir runtime ≥ b12803 (HIP) ou ≥ b12809 (Vulkan) |
| Compact bias FA ([#32740](https://github.com/ggml-org/llama.cpp/pull/32740)) + viés indexado ([#33053](https://github.com/ggml-org/llama.cpp/pull/33053), #33063, #32898) | E (contrato e grafo); U (kernels) | Só o Inkling usa | **Sprint 1**, ponto central do Inkling |
| Paged attention | não existe no llama.cpp | Slot único, sem ganho | **Rejeitar** |
| K e V quantizados de forma independente; q8_0/q4_0 | E | Em uso | Manter; no Inkling/HIP, f16 até o #31234 |
| KV rotacionado (Hadamard) | E, automático (#21038, #21513) | Ativo | Nada a fazer; não contar como ganho novo |
| TurboQuant / TQ3_0 / E8 | PRs fechados sem merge ([#23157](https://github.com/ggml-org/llama.cpp/pull/23157), [#24050](https://github.com/ggml-org/llama.cpp/pull/24050), [#25352](https://github.com/ggml-org/llama.cpp/pull/25352)) | — | **Rejeitar** |
| Cache de prompt e prefixos, checkpoints | E | Medido até ~257k no Qwen | Manter; medir conversas alternadas (nunca medido) e `--swa-checkpoints` no Inkling |
| Compactação de contexto | Harness (`compact_threshold_tokens`) | — | **Rejeitar no servidor** (invariante 7 da ARCHITECTURE) |
| Sliding window | Nativo (Gemma, Inkling) | `--swa-full` desligado = KV de SWA pequeno | Manter |
| Prefixos compartilhados entre sessões | Slot único + `cache_ram` | Restauração a partir do cache em RAM | Medir; dimensionar `cache_ram_mib` pelo dado |
| Salvar e restaurar slot entre trocas (`--slot-save-path`) | E | E4: salvar 111k em 1,65 s, restaurar em 1,26 s, arquivo de 2,07 GiB **[medido]** | **Sprint 6**, com desenho de privacidade (o arquivo é a conversa) |
| Alocação dinâmica do KV (crescer sob demanda) | Só fork (rdna4-amd-infer) | O llama.cpp aloca na carga | **Rejeitar**; usar placements por faixa de contexto |
| Offload seletivo do KV (`--no-kv-offload`) | E | KV na RAM pelo PCIe | **Rejeitar**, salvo emergência |
| Quantizar só as camadas globais (como o "q4rot global" do rdna4-amd-infer) | F | No llama.cpp o SWA do Inkling já é pequeno (106 MiB a 64k) | Sem ganho relevante aqui |

Contextos-alvo: **32k e 64k** são viáveis hoje nos quatro modelos **[medido]**. **128k** no Inkling depende do runtime novo e de
KV f16 (HIP) ou do Vulkan. **256k** fica com o Gemma (medido) e o Qwen 3.6 (Gate D); no Inkling, só se o runtime novo eliminar
o crescimento e a soma couber em 24 GiB.

### 5.6 Runtime e sistema

| Técnica | Latência (1 usuário) ou vazão (vários) | Situação | Recomendação |
|---|---|---|---|
| Threads e afinidade (`--threads`, `--cpu-mask`, `--prio`, `--poll`) | Latência, só com pesos na CPU | 8 threads nos perfis com offload; 7700X tem um CCD só | Varrer {6, 8, 16} só em placements com CPU; não mexer em prioridade (afeta o desktop) |
| batch / ubatch | Latência (prefill) | Medido por modelo | Varrer por placement, uma variável por vez |
| Offload total ou parcial | Latência | Placements | Fase 3 |
| mmap (`--load-mode none` / `--no-mmap`) | Afeta a contabilidade de RAM, não a velocidade (a medir) | Inflação medida em 26/11 | **Sprint 1**: medir e refazer `peak_ram_gib` |
| Buffers persistentes e pool de memória | Latência e estabilidade | Pool legado do HIP (sem VMM) | Contornar com KV f16 / #31234; build HIP com VMM no Windows só como **[hipótese]** de fork |
| Batching contínuo | **Só vazão** | `--cont-batching` emitido, com `parallel` 1 | **Rejeitar** para o objetivo single-user |
| Builds para Zen 4 / RDNA4 | Latência na parte em CPU | Zips oficiais já trazem `ggml-cpu-zen4.dll` e gfx120X | Sem build próprio, salvo patch via fork-gate |
| AVX2 / AVX-512 | Latência na parte em CPU | Zen 4 tem AVX-512 (double-pumped) | Conferir no log qual variante de CPU carregou |
| Overhead da API | Latência | `scripts/v2/eval/edge_overhead.py` existe | Medir na Sprint 0 (custo do edge por requisição) |
| Processo persistente | Latência | TTL de 900 s no llama-swap; carga ~11 s (Inkling) | Manter; avaliar o TTL pelo uso real |
| Custo de trocar de modelo | Latência | Dominado pelo re-prefill de contexto longo | Salvar/restaurar slot (Sprint 6) |
| Higiene da VRAM do desktop | Latência | 6,1 GiB hoje; AMDRSServ 1,5 GiB (já desligado) | Checklist "modo inferência" no RUNBOOK e alerta no monitor; nunca fechar apps do usuário sozinho |

---

## 6. Matriz de compatibilidade por backend e modelo

Legenda: ✅ medido aqui · 🟡 suportado no código, não medido aqui · ⚠️ suportado com problema conhecido · ❌ não suportado ·
— não se aplica.

| Recurso | Inkling / HIP b12676-mix (hoje) | Inkling / HIP ≥ b12803 | Inkling / Vulkan ≥ b12809 | Qwen 3.6 / HIP b10549 (produção) | Qwen 3.8 / HIP b10549 (produção) | Gemma / Unsloth 10225 (produção) |
|---|---|---|---|---|---|---|
| Carrega e serve | ✅ | 🟡 | 🟡 | ✅ | ✅ | ✅ |
| FA com viés indexado | ❌ (banded escalar) | 🟡 tile/vec | 🟡 | — | — | — |
| KV q8_0 sem crescimento | ⚠️ (série de 1,055; contorno: estado restaurado no E4) | ⚠️ [hipótese] | 🟡 [hipótese] | ✅ | ✅ | ✅ |
| KV f16 | ✅ (E1/E3) | 🟡 | 🟡 | 🟡 | 🟡 | 🟡 |
| Experts na CPU | ✅ (núcleo 6–17 na GPU) | 🟡 | 🟡 | ✅ | ✅ (FFN) | — |
| `--moe-cache-mib` | ⚠️ #32744 | ⚠️ | ⚠️ | ❌ (b10549 não tem) | — | — |
| MTP | — | — | — | ❌ (GGUF sem cabeça) | 🟡 (cabeça Q6_K) | ❌ (GGUF sem cabeça) |
| DSpark / DFlash2 | 🟡 (DSpark na b12676) | 🟡 | 🟡 (DSpark medido em Linux) | ❌ na b10549 | ❌ na b10549 | ❌ |
| N-gram | 🟡 | 🟡 | 🟡 | 🟡 | 🟡 | 🟡 |
| Checkpoints e reuso no slot | ✅ (segundo turno: 17 tokens processados) | 🟡 | 🟡 | ✅ Gates B/C/D | ✅ Gates B/C | ✅ (200k) |
| Salvar/restaurar slot | ✅ (E4) | 🟡 | 🟡 | 🟡 | 🟡 | 🟡 |
| `tool_choice` nomeado | 🟡 (≥ #31564) | 🟡 | 🟡 | ❌ (o edge recusa por limitação da b10549) | ❌ | ❌ |
| Chamada de ferramenta | ⚠️ #32966 (ferramenta não declarada); texto no lugar de lista em 11/12 a 128k q4_0 | 🟡 | 🟡 | `function_calling: false` | ✅ | `false` |

O `rdna4-amd-infer` não entra na matriz: não é candidato à produção (seção 11).

---

## 7. Custo-benefício

Ordenado por (ganho esperado × confiança) ÷ custo. "Sem GPU" = pode ser feito de dia.

| # | Item | Ganho esperado | Custo | Pré-requisito | Veredito |
|---|---|---|---|---|---|
| 1 | Runtime ≥ b12809 para o Inkling (HIP e Vulkan), com portões de perplexidade e retenção | Prefill profundo e memória do Inkling: o maior ganho em aberto **[hipótese forte]** | 1 noite + download (~39 MB do zip Vulkan oficial; mix HIP ≥ b12803 quando sair, ou build própria) | OK de download | **Fazer primeiro** |
| 2 | Placements medidos + escolha pela VRAM livre na carga (Fase 3) | Acaba com o spill silencioso (G1) | Código médio, sem GPU para os testes | — | **Fazer** (já planejado) |
| 3 | Varredura de MTP no Qwen 3.8 | 1,3–2× na decodificação [modelado]; pode ser negativo com offload | 1 noite, sem download | — | **Fazer** |
| 4 | `--load-mode none` e nova medição de `peak_ram_gib` | Menos recusas falsas; orçamento de 24 GiB correto | 1 noite curta | — | **Fazer** |
| 5 | Telemetria de especulação, runtime e placement + P50/P95/P99 + energia | Decide os itens 3, 6 e 7 com dados | Código pequeno, sem GPU | — | **Fazer** |
| 6 | DSpark no Inkling | +68% em código / −35% em prosa **[upstream, Linux]** | Download de 372 MB + 1 noite | Itens 1 e 5 | **Fazer** se o item 1 passar |
| 7 | Política adaptativa liga/desliga | Recupera parte da perda em prosa | Código médio | Itens 5 e 6 | **Fazer** depois do 6 |
| 8 | Backend Vulkan selecionável no manifesto | A/B honesto e saída do lock-in | Schema + gerador + testes, sem GPU | — | **Fazer** |
| 9 | Salvar/restaurar slot entre trocas | Elimina re-prefill de minutos | Código médio + desenho de privacidade | — | **Fazer** (Sprint 6) |
| 10 | Cache de experts no Qwen 3.6 | Incerto (a VRAM é escassa) | 1 noite | Runtime novo para o Qwen | **Testar**, sem compromisso |
| 11 | N-gram no Qwen 3.6 | Incerto; bom em edição | 1 noite | Item 5 | **Testar** |
| 12 | #31234 como runtime de fork | KV quantizado no Inkling/HIP sem crescimento | Build + fork-gate | Item 1 | **Só se** o Vulkan não resolver |
| 13 | Suíte de qualidade discriminante | Decide quantizações e modelos | Trabalho de fixture, sem GPU | — | **Fazer** |
| — | Kernels próprios, adotar o rdna4-amd-infer, classificador por conteúdo, autoajuste online, TurboQuant, Paged Attention, batching contínuo, Medusa, Lookahead, compactação no servidor | — | Alto ou inviável | — | **Rejeitar** |

---

## 8. Arquitetura proposta

Princípio: **o motor adaptativo é uma camada fina sobre o que existe.** O edge continua sendo o único lugar que decide carga e
admissão. O manifesto continua sendo a fonte da verdade. O llama-server continua sendo o único motor de inferência. Toda
adaptação escolhe entre variantes **já medidas**; nada é inventado em produção.

### 8.1 Componentes pedidos × módulos existentes

| Componente pedido | Onde fica | O que é novo |
|---|---|---|
| Detector de capacidades de hardware | **Offline:** etapa do `Update-V2Runtime.ps1` (Fase 4 do plano de 25/11), que grava no manifesto o que o runtime oferece (dispositivos listados, conjunto de opções do `--help`, tipos de especulação). **Ao vivo:** `gpumemory.go` + `internal/monitor/hardware*.go` | Campo `runtimes[].capabilities` (lista fechada, sem texto livre); validação "toda opção emitida existe no runtime" no `Test-V2ConfigGeneration.ps1` |
| Camada de abstração de backend | `runtimes[].device.backend` ∈ {`ROCm`, `Vulkan`}; o `selector` passa a ser usado pelo gerador | Só o llama-server. A API, o streaming, as ferramentas e o cancelamento não mudam, porque o motor é o mesmo. **Runtimes não-llama.cpp ficam fora da produção** |
| Gerenciador de orçamento de memória | `capacity.go` + `placements[]` + `provider.memory_budget` (Fase 3 do plano de 25/11) | Termos novos: modelo de rascunho, KV do rascunho, VRAM do desktop medida na carga, verificação depois da carga (compartilhada ≤ limiar único) |
| Gerenciador de especulação adaptativa | Manifesto (`spec_decoding` por placement) + `internal/edge/speculation.go` (novo) | Estado por modelo (seção 8.3); só liga/desliga; nunca mexe na amostragem |
| Gerenciador de contexto | O que já existe (checkpoints, cache de prompt, limiar de compactação) + salvar/restaurar slot entre trocas | Sem compactação no servidor |
| Classificador de carga | `internal/edge/speculation.go`, **só sinais estruturais**: rota, presença de `tools`, histórico de ferramenta, tamanho do pedido, esforço de raciocínio | Não lê o conteúdo do prompt; não muda modelo nem amostragem; serve à especulação e à telemetria |
| Telemetria | `inference.go` + `internal/monitor` | `draft_n`, `draft_n_accepted`, runtime, placement, VRAM do desktop no início, delta de compartilhada, percentis, J/token aproximado |
| Autoajuste | **Offline:** o kit noturno promovido para `scripts/v2/tune/` | Gera placements candidatos e um relatório; a promoção é humana (MODEL_PROMOTION); chave de invalidação: SHA-256 do runtime, versão do driver, SHA-256 do GGUF e hash das opções |

### 8.2 Visão de componentes

```mermaid
flowchart LR
  subgraph Clientes
    H[Codex / Claude / OpenCode]
  end
  subgraph Edge["cia-edge (único ponto de decisão)"]
    R[Rotas e capacidades]
    A[Admissão<br/>capacity.go]
    P[Seletor de placement<br/>novo]
    S[Política de especulação<br/>speculation.go, novo]
    T[Telemetria<br/>inference.go]
    G[VRAM ao vivo<br/>gpumemory.go]
  end
  subgraph Manifesto["models.yaml (verdade)"]
    M1[runtimes: backend, capabilities]
    M2[models: placements, spec_decoding, draft artifact]
    M3[provider.memory_budget]
  end
  subgraph Execução
    LS[llama-swap]
    LH[llama-server HIP]
    LV[llama-server Vulkan]
  end
  subgraph Offline
    U[Update-V2Runtime<br/>detector de capacidades]
    K[scripts/v2/tune<br/>autoajuste noturno]
    Q[Qualificação + suíte]
  end
  MON[cia-monitor]
  H --> R --> A --> P --> LS
  G --> P
  S --> R
  T --> S
  LS --> LH & LV
  M1 & M2 & M3 --> A & P & S
  U --> M1
  K --> Q --> M2
  T --> MON
  G --> MON
```

### 8.3 Especulação adaptativa: máquina de estados por (modelo, placement)

Regras de desenho tiradas da evidência:
- **Profundidade fixa** por placement (DSpark n_max 2–4; MTP 1–3 com offload). Nunca variar passo a passo, porque cada tamanho
  novo de lote reconstrói o grafo (~25 ms no Inkling).
- **Liga/desliga** por requisição **se** o runtime fixado aceitar controle por requisição. O binário expõe
  `speculative.types` e métricas, mas **não confirmei** um `n_max` por requisição: é **[hipótese]** a verificar no código da
  build fixada. Se não houver, a adaptação fica no nível de placement (variante com e sem especulação), e trocar custa recarga.
  Nesse caso, a política só **recomenda** a troca no monitor, sem fazê-la sozinha.
- A taxa de aceitação vem de `timings.draft_n_accepted / draft_n`, por requisição.

```mermaid
stateDiagram-v2
  [*] --> Desligado: placement sem spec_decoding
  [*] --> Sondando: placement com spec_decoding
  Sondando --> Ligado: >= 8 requisições e aceitação EMA >= limiar_alto
  Sondando --> Pausado: >= 8 requisições e aceitação EMA < limiar_baixo
  Ligado --> Pausado: EMA < limiar_baixo
  Pausado --> Sondando: após N requisições ou rota com ferramentas/código
  Ligado --> Desabilitado: erro do runtime, VRAM compartilhada acima do limiar ou paridade falhou
  Pausado --> Desabilitado: idem
  Desabilitado --> [*]: só volta com recarga ou ação do operador
```

Os limiares e a meia-vida da EMA saem das medições da Sprint 4. Os números do #32773 (0,33 / 64 tokens / 8 amostras) foram
escolhidos à mão pelo autor e não servem como padrão.

### 8.4 Carga com escolha de placement e verificação

```mermaid
sequenceDiagram
  participant C as Cliente
  participant E as cia-edge
  participant G as gpumemory (PDH)
  participant L as llama-swap
  participant S as llama-server
  C->>E: POST /v1/chat/completions (model=X)
  E->>G: VRAM dedicada/compartilhada agora
  E->>E: orçamento = min(teto do painel, livre − reservas)
  E->>E: escolhe o melhor placement medido de X que cabe (ou recusa com o motivo)
  alt troca de modelo
    E->>L: (opcional) salvar slot do modelo atual
    E->>L: unload
    E->>G: medir de novo depois do unload
  end
  E->>L: requisição para o id da variante (X@placement)
  L->>S: inicia com as opções do placement
  S-->>E: resposta com timings (incl. draft_n)
  E->>G: verificação pós-carga: compartilhada − repouso
  alt acima do limiar único
    E->>E: marca o placement como apertado e recomenda o de baixo no monitor
  end
  E-->>C: resposta (o id público não muda)
```

### 8.5 Perfis adaptativos por modelo e backend

Os quatro modos viram **ids de perfil por modelo**, o padrão que o projeto já usa (`deep-32k`, `agent-128k`, `huge-256k`), cada
um com seus `placements[]`. Não há preset global. Os valores abaixo são **pontos de partida para medir**, não metas.

| Modelo | Performance | Balanced | Quality | Long Context |
|---|---|---|---|---|
| Inkling 2 Mini (IQ3_XXS) | 32k, tudo na GPU se o desktop permitir, KV f16 (HIP) ou q8_0 (Vulkan), DSpark n_max 2–4 | 64k, KV q8_0 (Vulkan) ou f16 (HIP), núcleo 6–17 na GPU (mediu 31,25/34) | UD-Q3_K_XL, se a suíte nova justificar o download | 128k, KV f16 + 12 blocos externos na CPU (E3), ou q8_0 no Vulkan; 256k só se o crescimento sumir e couber em 24 GiB |
| Qwen 3.6 (UD-Q2_K_XL) | 32k com o menor `n_cpu_moe` admissível do censo de 22/08; n-gram ou MTP-GGUF como candidatos | 128k q4_0 com o `n_cpu_moe` do censo | UD-IQ4_XS (17,7 GB, fora do disco; passou o `unity_impl`) | Atual `huge-256k` (fallback estável, Gate D) |
| Qwen 3.8 27B | `agent-128k` + MTP (profundidade a medir) | Candidato 64k Q3 q4_0 com FFN dos blocos 52–63 na CPU (13,8 t/s a 46k) | `deep-32k` (IQ4_XS, KV q8_0) | `agent-128k` |
| Gemma 4 12B | 32k do mesmo arquivo, se houver uso | Público atual a 256k | Igual | 256k (b12676: 490/35,3 t/s a 200k) |

- **Configuração manual avançada:** o próprio manifesto, mais os `models.lab.yaml` de laboratório que já existem em
  `benchmarks/campaign-inkling2-mini-20261123/`.
- **Fallback estável:** cada modelo mantém um placement "conservador" medido com o desktop pesado (6–7 GiB). O runtime anterior
  fica instalado até a promoção seguinte (Fase 4 do plano de 25/11). Sem `placements[]`, o comportamento é idêntico ao de hoje.

---

## 9. Arquivos e módulos a modificar

| Arquivo | Mudança | Sprint |
|---|---|---|
| `config/models.schema.json` | `device.backend` enum {ROCm, Vulkan}; `runtimes[].capabilities`; `placements[]`; `spec_decoding.type` ∈ {draft-mtp, draft-dspark, draft-dflash2, ngram-mod}; `spec_decoding.draft_artifact`, `draft_cache_type_k/v`; `load_mode`; `provider.memory_budget` | 2–4 |
| `config/models.yaml` | Runtime(s) novo(s); perfis do Inkling; especulação nos placements aprovados | 1–4 |
| `scripts/v2/Common.ps1` (`New-V2LlamaServerArguments`, `New-V2LlamaBenchArguments`) | Seletor de dispositivo vindo do runtime; `--load-mode`; opções de rascunho; `--moe-cache-mib` | 1–4 |
| `scripts/v2/New-V2Config.ps1` | Um bloco do llama-swap por placement (id interno `modelo@placement`); ambiente por runtime | 2 |
| `scripts/v2/Test-V2Manifest.ps1`, `Test-V2ConfigGeneration.ps1` | Invariantes novos; "toda opção emitida existe no runtime" | 1–2 |
| `internal/edge/config.go`, `manifest.go` | Ler os campos novos | 2 |
| `internal/edge/capacity.go` | Seleção de placement por VRAM livre; termos de rascunho; reserva de VRAM dinâmica com piso | 2 |
| `internal/edge/gpumemory.go` (+ `scripts/v2/Telemetry.ps1`, que precisa concordar) | Limiar único de spill, justificado por medição | 2 |
| `internal/edge/inference.go` | `draft_n`, `draft_n_accepted`, runtime, placement e VRAM no início em cada registro | 2 |
| `internal/edge/speculation.go` (novo) + testes | Máquina de estados; sinais estruturais | 4 |
| `internal/edge/server.go` | Status por placement e estado da especulação | 2–4 |
| `internal/monitor/*` | Percentis, J/token, cartão de especulação. **Coordenar com `feat/monitor-ux`** | 2–4 |
| `cmd/cia-tray`, `internal/adminpipe` | Teto de orçamento no painel (Fase 3 do plano de 25/11) | 2 |
| `scripts/v2/eval/edge_contract.py`, `qualify.py` | Contrato de `timings` (campos esperados); paridade com especulação a T=0; suíte nova | 0–4 |
| `scripts/v2/tune/` (novo, a partir de `C:\IA\tmp\...\noite2`) | Kit noturno versionado | 7 |
| `docs/TUNING.md`, `BENCHMARKS.md`, `MODEL_PROMOTION.md`, `RUNBOOK.md`, `ARCHITECTURE.md`, `CHANGELOG.md`, `model-test-matrix.json` | Correções da seção 1.3; regras novas | 1–8 |
| ADRs novos (**0024+**; o 0023 está proposto na branch `feat/monitor-ux`) | Backend selecionável; placements; especulação adaptativa; salvar/restaurar slot | 2–6 |

---

## 10. Plano de benchmarking reproduzível

Base: o protocolo de `docs/BENCHMARKS.md` e os kits `noite`/`noite2` (guardas de RAM/commit, detecção de contaminação,
`validar.py`, `teste_simulado.py`, `lastro.py`).

### 10.1 Camadas, da mais barata à mais cara

| Camada | O quê | Corta |
|---|---|---|
| L0, sem GPU | Hash e atestação do runtime; `--list-devices` mostra a 9070 XT; toda opção emitida existe no `--help`; metadados do GGUF | Runtime quebrado ou sem GPU (o caso da b12728) |
| L1, corretude | Perplexidade/KLD do mesmo GGUF contra a build de referência (GPU, CPU com `--no-op-offload` e `-ub 1`); retenção pelo **endpoint de chat** a 4 profundidades (pega o #30884); sondas de contrato do edge; com especulação, **paridade token a token a T=0** | Regressões como a #32938 ou a #30884, e especulação incorreta |
| L2, carga | Carregar cada placement candidato e medir VRAM do processo e compartilhada contra o repouso, **antes** de qualquer teste longo | Tudo que transborda (descarte imediato) |
| L3, desempenho raso | 3 repetições a 4k: prefill, decode, TTFT; manter a **fronteira de Pareto** (prefill, decode, VRAM) | Configurações dominadas |
| L4, profundidade | **Um enchimento só**, com sondas acrescentadas a 8k, 16k, 32k, 64k e 128k; taxa marginal por faixa tirada de `timings` | Evita vários enchimentos frios (horas) |
| L5, qualidade | Suíte de 34 casos ×4 (T=0 + 3 sementes) + **suíte nova discriminante** + ferramentas pelo edge | Só para quem passou L2–L4 |
| L6, agente | Replay de sessão agêntica com fixture sintética: tempo de parede até a resposta correta e tokens consumidos por tarefa | Decide promoção |

### 10.2 Matriz inicial (podada)

| Eixo | Valores | Poda |
|---|---|---|
| Modelo | Inkling IQ3_XXS; Qwen 3.6 Q2_K_XL; (Qwen 3.8 só para MTP) | — |
| Backend | HIP ≥ b12803 · Vulkan ≥ b12809 · referência (b12676-mix / b10549) | O rdna4-amd-infer fica de fora (seção 11) |
| Contexto | 4k (raso), sondas até 64k; 128k só para quem passou 64k | L4 em um enchimento |
| KV | f16, q8_0 (Inkling); q4_0 (Qwen 3.6) | f16 só no HIP para o Inkling; q4_0 do Inkling só se q8_0 não couber |
| Offload | Inkling: 0 / 6 / 12 blocos externos; Qwen 3.6: os vizinhos do censo | Começar pelo mínimo admissível no L2 |
| Especulação | desligada / DSpark n_max {2, 3, 4} / MTP {1, 2, 3} / ngram-mod | Uma família por noite; nunca combinadas no primeiro passo |
| ubatch | 512 (Inkling), 288 (Qwen) e, nos sobreviventes, {1024, 2048} a 100k | Só depois de fixar placement e KV |

**Uma variável por vez** (TUNING §4). A ordem é runtime → placement → KV → ubatch → especulação. A configuração vencedora de
cada etapa vira a base da seguinte.

### 10.3 Métricas e condições

- **Desempenho:** prefill e decode (t/s) dos contadores nativos; TTFT pelo edge (`ttft_ms`) e pelo servidor (`prompt_ms`), sempre
  identificados; TPOT; latência total; P50/P95/P99 com **≥ 20 requisições curtas** por configuração (com n=3 não há percentil);
  pico de VRAM do processo e do adaptador; compartilhada contra o repouso; RAM privada **e** working set; commit; J/token
  aproximado (potência do ADL integrada na janela da requisição, marcada como aproximada); aceitação e comprimento médio
  aceito da especulação; estabilidade (deriva de VRAM em sessão de ≥ 1 h).
- **Qualidade:** suíte de 34 casos (código, difícil, ferramentas, literal_tools, JSON, retenção); suíte nova discriminante
  (a de 34 saturou); validade de JSON; chamadas de ferramenta corretas pelo edge; retenção longa (redação neutra, e não o
  bloco "secrets"); tokens até concluir cada tarefa.
- **Objetivo:** tempo até a resposta correta, e não t/s. Precedente: o Ornith foi 3,5× mais rápido de ponta a ponta com 5–17%
  de diferença por token.
- **Condições:** VRAM do desktop registrada; rodada inválida se a deriva do repouso passar de 300 MiB; "lastro" para simular
  desktop de 3,0 / 4,7 / 6,1 GiB; cache frio = processo novo, sem slot salvo e sem cache de prompt; cache quente = segundo
  turno da mesma conversa; prompts e fixtures versionados por hash; amostragem fixa (T=0 e T=1 com sementes 0/1/2); aquecimento
  descartado.
- **Não comparar** resultados de runtimes, desktops ou opções diferentes como se fossem a mesma coisa. Toda tabela leva o hash
  do runtime e a VRAM em repouso.

### 10.4 Custo estimado em noites

| Noite | Conteúdo |
|---|---|
| N1 | noite2 sem o grupo `inkling` (Qwen, Gemma, sessões, lastro), como já preparado |
| N2 | Inkling: L0–L4 em HIP ≥ b12803 e Vulkan ≥ b12809 contra a referência |
| N3 | MTP no Qwen 3.8 + `--load-mode none` |
| N4 | Inkling: L5 nas duas melhores; DSpark (se aprovado o download) |
| N5 | Replay agêntico (L6) dos candidatos a promoção |

---

## 11. Segurança para runtimes e artefatos externos

### 11.1 Checklist obrigatório antes de qualquer adoção

1. Procedência: repositório, autor, idade, atividade, outros contribuidores.
2. Licença compatível com uso e redistribuição (o repositório é público).
3. Binário: SHA-256 do publicador **e** atestação de artefato quando existir (`gh attestation verify`); identidade no
   manifesto = repositório + commit + SHA-256 + backend + alvo de GPU (invariante 11).
4. Scripts de instalação: nenhum `pip install`, instalador ou download automático; leitura do script antes.
5. Rede: o runtime não precisa de saída; o `Set-V2Firewall.ps1` bloqueia; escuta só em loopback; credencial por
   `--api-key-file` (nunca na linha de comando).
6. Isolamento: execução pelo `cia-supervisor` em Job Object; ACL do artefato de produção (ADR 0013).
7. Correção: portões L0–L1 da seção 10 antes de qualquer teste de desempenho.
8. Patch nosso: só pelo fluxo de fork (ADR 0010, `cia-fork-gate`, `Build-V2ForkRuntime.ps1`), com commit fixado.

### 11.2 Vereditos

| Candidato | Veredito | Motivo |
|---|---|---|
| Zip oficial Vulkan do llama.cpp (≥ b12809) | **Candidato** (~39 MB; precisa do seu OK) | Publicador oficial; atestação a confirmar; sem bibliotecas extras |
| Zip oficial ROCm | **Bloqueado** até a #33039 fechar | Bibliotecas faltando; cai para CPU sem avisar |
| Unsloth mix HIP (≥ b12803, quando publicada; a última é b12776-mix, 27/11) | **Candidato com ressalva** | Precedente aceito (b12676-mix); SHA-256 sem atestação; traz patches próprios da Unsloth |
| Build própria do upstream fixado (HIP), pelo fluxo de fork | **Alternativa** se a mix demorar ou se o #31234 for necessário | Exige toolchain ROCm local; reproduzível pelo commit |
| `SaloQT/rdna4-amd-infer` | **Rejeitado para adoção; permitido como fonte de ideias** | Sem licença (o upstream `hanw/amd.c` também não tem): sem direito de integrar ou redistribuir. Criado em 22/11/2026, 33 commits de um autor, 12 estrelas. `hip.c` com 837 KB, impossível de auditar à mão. Build no Windows via `pip install rocm-sdk-*` e MinGW. Números autodeclarados, parte medida em variantes "Uncensored/Abliterated". O servidor próprio não cumpre o contrato do edge (sem Responses) e usa 8090 como porta padrão do serviço, igual ao edge final. O `serve.c` escuta em 127.0.0.1 por padrão e não tem chamadas de saída **[código, leitura parcial]** |
| `hanw/amd.c` | Rejeitado | Sem licença; 1 estrela; parado desde 22/10 |
| Rascunhos DSpark/DFlash2/MTP | **Só** de Unsloth, z-lab, incoai ou RedHatAI, com revisão e SHA-256 fixados | **Rejeitar** variantes abliterated/uncensored/heretic e mesclas com nomes de outros modelos |

O que se aproveita do rdna4-amd-infer, como hipótese a validar no llama.cpp: (a) a decodificação no Windows/HIP é limitada
por lançamentos de kernel; (b) manter o núcleo do loop e as camadas densas na VRAM e só os experts externos na RAM;
(c) quantizar só o KV global; (d) DSpark com rascunho em Q4/Q8. Nenhum código, kernel ou binário dele entra no projeto.

---

## 12. Roadmap incremental

Dependências com o plano de 25/11: Fase 1 (runtime) = Sprints 0–1 aqui; Fase 3 (orçamento) = Sprint 2; Fase 4 (atualização
contínua) = Sprints 1 e 7; Fase 5 (release) entra em cada sprint que muda o manifesto.

```mermaid
flowchart LR
  S0[Sprint 0<br/>baseline] --> S1[Sprint 1<br/>runtime, MTP, mmap]
  S1 --> S2[Sprint 2<br/>telemetria e placements]
  S1 --> S3[Sprint 3<br/>backend Vulkan]
  S2 --> S4[Sprint 4<br/>especulação adaptativa]
  S3 --> S4
  S2 --> S5[Sprint 5<br/>MoE cache, Qwen 3.6]
  S2 --> S6[Sprint 6<br/>contexto e slots]
  S4 & S5 & S6 --> S7[Sprint 7<br/>autoajuste offline]
  S7 --> S8[Sprint 8<br/>hardening]
```

| Sprint | Objetivo | Dependências | Tarefas principais | Arquivos |
|---|---|---|---|---|
| **0, Discovery & Baseline** | Linha de base confiável | Este plano; sua aprovação | Rodar N1 (noite2 sem `inkling`); medir o custo do edge (`edge_overhead.py`); medir a distribuição da VRAM do desktop por 1 semana (o monitor já coleta); decidir os downloads | nenhum (laboratório) |
| **1, Low-Hanging Fruit** | Runtime novo para o Inkling; MTP; mmap | OK de download | L0–L4 do Inkling em HIP ≥ b12803 e Vulkan ≥ b12809; KV f16 × q8_0; MTP do Qwen 3.8 em {0, 1, 2, 3}; `--load-mode none` + `peak_ram_gib` novo; correções da documentação (seção 1.3) | `models.yaml` (lab), `docs/*` |
| **2, Observability & Memory** | Medir tudo que vai decidir; acabar com o spill silencioso | Sprint 1 | Campos de telemetria; percentis; J/token; limiar único de spill; `placements[]` + seleção por VRAM livre + verificação pós-carga (Fase 3) | `schema`, `capacity.go`, `gpumemory.go`, `inference.go`, `server.go`, `New-V2Config.ps1`, `Common.ps1`, monitor |
| **3, Backend Abstraction** | Vulkan e HIP selecionáveis e comparáveis | Sprint 1 | `backend` enum; seletor vindo do runtime; entrada Vulkan; testes de geração; (opcional) #31234 como runtime de fork | `schema`, `Common.ps1`, `Test-V2*.ps1`, `forkgate` |
| **4, Adaptive Speculative Decoding** | Especulação onde ganha, desligada onde perde | Sprints 2 e 3 | DSpark no Inkling (download 372 MB); n-gram no Qwen 3.6; paridade a T=0; verificar o controle por requisição; `speculation.go` | `schema`, `Common.ps1`, `speculation.go`, `edge_contract.py` |
| **5, Advanced MoE** | Testar o cache de experts do upstream | Sprint 2 | `moe-cache-tune.py` no Qwen 3.6; Inkling só depois do #33130; nada próprio | `models.yaml` (lab) |
| **6, Context Optimization** | Tirar o re-prefill das trocas | Sprint 2 | Salvar/restaurar slot no unload/load, com arquivo cifrado ou em ACL restrita e apagado no TTL; medir conversas alternadas; `cache_ram_mib` pelo dado; `--swa-checkpoints` no Inkling | `capacity.go`, `server.go`, ADR |
| **7, Automated Tuning** | Placements candidatos gerados sem trabalho manual | Sprints 4–6 | Kit noturno promovido para `scripts/v2/tune/`; chaves de invalidação; relatório de promoção | `scripts/v2/tune/*` |
| **8, Validation & Hardening** | Release estável | Todos | Regressão completa; segurança; uma semana de observação; documentação; limpeza (com OK item a item) | todos |

---

## 13. Critérios de aceitação por sprint

| Sprint | Aceita se |
|---|---|
| 0 | Baseline com n ≥ 3 e hash do runtime em toda célula; VRAM em repouso registrada; nenhuma contaminação; custo do edge medido |
| 1 | Runtime novo: perplexidade dentro do erro da referência (GPU e CPU); retenção 12/12 pelo chat a 4 profundidades; contrato 9/9. Inkling: prefill a 100k **melhor que o da b12676 com n=3**, sem meta numérica arbitrária; crescimento ≤ 0,5 GiB até 112k. MTP: adotado só se o decode a 32k e a 46k melhorar com n=3 e a paridade a T=0 for idêntica |
| 2 | Testes simulam desktop leve, normal e pesado e escolhem o placement certo; sem `placements[]` o comportamento fica byte a byte igual; telemetria nova não loga conteúdo (teste) |
| 3 | O mesmo GGUF passa L0–L1 nos dois backends pelo caminho de produção; o gerador recusa opção inexistente no runtime |
| 4 | Ganho líquido no replay agêntico de código (tempo até a resposta correta) com n=3; perda em prosa ≤ 5% com a política ligada; paridade a T=0; nenhum spill com o rascunho carregado |
| 5 | Ganho ≥ ruído (n=3) no Qwen 3.6 sem perder contexto ou placement; senão, documentar e encerrar |
| 6 | Troca e volta com 100k+ tokens: re-prefill trocado por restauração (< 10 s) com resposta idêntica; arquivo de estado apagado no TTL; nenhum caminho com conteúdo em log |
| 7 | Uma noite gera placements candidatos e relatório sem intervenção; mudar runtime ou driver invalida os perfis afetados |
| 8 | CI verde; govulncheck limpo; deploy com rollback testado; uma semana sem regressão |

---

## 14. Riscos e rollback

| Risco | Mitigação | Rollback |
|---|---|---|
| Runtime novo corrompe texto (#32938) ou contexto longo (#30884) | L1 antes de qualquer número de desempenho | O runtime anterior fica instalado; o manifesto volta com uma edição |
| Cópia f16 do KV no tile continua crescendo no HIP | KV f16 no Inkling/HIP; preferir Vulkan; #31234 via fork | Placement com estado restaurado (E4) |
| Driver AMD para Windows sem o ganho do Vulkan visto em RADV | Medir no Windows; não extrapolar | Ficar no HIP |
| Especulação lenta ou instável | Profundidade fixa; liga/desliga; KV do rascunho q4_0/q8_0; estado "Desabilitado" | `spec_decoding` sai do placement |
| Controle de especulação por requisição não existe | Adaptação no nível de placement | Placement sem especulação |
| Escolha de placement errada pelo ruído do contador de VRAM | Mediana de amostras, piso de reserva, histerese | Sem `memory_budget` = comportamento atual |
| Arquivo de slot salvo vaza conversa | ACL, apagar no TTL, nunca fora de `state\`, opcional por perfil | Desligar o recurso |
| Conflito com a branch `feat/monitor-ux` | Mudanças no monitor só depois do merge dela | — |
| API de viés do FA em mudança ([#33178](https://github.com/ggml-org/llama.cpp/pull/33178), limpeza da API) | Fixar build; L0 detecta opção nova ou removida | Build anterior |
| Download corrompido ou malicioso | Hash + atestação + firewall de saída | Apagar o diretório (o artefato candidato nunca é tocado pelo deploy) |

---

## 15. Referências primárias (consultadas em 2026-11-27)

**llama.cpp (ggml-org/llama.cpp):**
- Release v1.1.0, alvo `074f1f3f7`, publicada em 2026-11-26 = b12776: https://github.com/ggml-org/llama.cpp/releases/tag/v1.1.0 . Última build vista: b12811 (2026-11-27 11:14Z).
- [#32735](https://github.com/ggml-org/llama.cpp/pull/32735) vulkan: SCALE não contíguo, mergeado em 2026-11-22, `8a97fa98a` (já na b12649).
- [#32740](https://github.com/ggml-org/llama.cpp/pull/32740) ggml: compact bias no FLASH_ATTN_EXT, 2026-11-23, `239242322` (na b12676).
- [#32777](https://github.com/ggml-org/llama.cpp/pull/32777) fit: priorizar camadas MoE do loop na memória do dispositivo, **aberto**.
- [#33053](https://github.com/ggml-org/llama.cpp/pull/33053) viés indexado no grafo do Inkling 2, 2026-11-25, `2d5b3ddde` (v1.1.0).
- [#33016](https://github.com/ggml-org/llama.cpp/pull/33016) CPU aceita o viés indexado (v1.1.0).
- [#33063](https://github.com/ggml-org/llama.cpp/pull/33063) CUDA+HIP: FA com viés indexado, 2026-11-26, `2a335259c`, primeira build **b12803**.
- [#33060](https://github.com/ggml-org/llama.cpp/pull/33060) CUDA: fusões do Inkling 2, 2026-11-26, `0e4e925e8`, primeira build b12793.
- [#32898](https://github.com/ggml-org/llama.cpp/pull/32898) vulkan: compact bias para o Inkling 2 Mini, 2026-11-27, `f89a243d5`, primeira build **b12809**.
- [#33073](https://github.com/ggml-org/llama.cpp/pull/33073) DFlash2 do Inkling-2-Mini, 2026-11-26.
- [#32218](https://github.com/ggml-org/llama.cpp/pull/32218) Inkling 2 DSpark (v1.1.0); [#32773](https://github.com/ggml-org/llama.cpp/pull/32773) medições de DSpark em 16 GB (rascunho, aberto).
- [#31234](https://github.com/ggml-org/llama.cpp/pull/31234) KV q4_0/q8_0 nativo no `flash_attn_tile` (aberto; tabelas só para gfx1201).
- [#26419](https://github.com/ggml-org/llama.cpp/pull/26419) MMA FA para D=256 em RDNA (aberto); [#32930](https://github.com/ggml-org/llama.cpp/pull/32930) MMA sem máscara em RDNA (aberto); [#33193](https://github.com/ggml-org/llama.cpp/pull/33193) MMA com viés indexado (aberto); [#33178](https://github.com/ggml-org/llama.cpp/pull/33178) limpeza da API de viés do FA (aberto).
- [#31323](https://github.com/ggml-org/llama.cpp/pull/31323) Vulkan: FA de prefill para RDNA3/4 (2026-11-14); [#32415](https://github.com/ggml-org/llama.cpp/pull/32415) e [#32466](https://github.com/ggml-org/llama.cpp/pull/32466) contornos para o driver AMD no Windows; [#31804](https://github.com/ggml-org/llama.cpp/pull/31804) MMVQ RDNA4 no Vulkan (2026-11-21).
- [#30207](https://github.com/ggml-org/llama.cpp/pull/30207) e [#32721](https://github.com/ggml-org/llama.cpp/pull/32721) GDN no Vulkan.
- [#30966](https://github.com/ggml-org/llama.cpp/pull/30966), [#31233](https://github.com/ggml-org/llama.cpp/pull/31233), [#31853](https://github.com/ggml-org/llama.cpp/pull/31853), [#31888](https://github.com/ggml-org/llama.cpp/pull/31888), [#32157](https://github.com/ggml-org/llama.cpp/pull/32157), [#33133](https://github.com/ggml-org/llama.cpp/pull/33133) cache de experts MoE; [#33130](https://github.com/ggml-org/llama.cpp/pull/33130) deduplicação para loop (aberto).
- [#21038](https://github.com/ggml-org/llama.cpp/pull/21038) rotação de ativações para quantizar melhor (2026-04-01); [#21513](https://github.com/ggml-org/llama.cpp/pull/21513) rotação em iSWA; [#28498](https://github.com/ggml-org/llama.cpp/pull/28498) metadados de rotação ao restaurar.
- [#15550](https://github.com/ggml-org/llama.cpp/pull/15550) `--target-size`/`--target-bpw`.
- Issues: [#32710](https://github.com/ggml-org/llama.cpp/issues/32710), [#32744](https://github.com/ggml-org/llama.cpp/issues/32744), [#32966](https://github.com/ggml-org/llama.cpp/issues/32966), [#30884](https://github.com/ggml-org/llama.cpp/issues/30884), [#33039](https://github.com/ggml-org/llama.cpp/issues/33039), [#32938](https://github.com/ggml-org/llama.cpp/issues/32938), [#32707](https://github.com/ggml-org/llama.cpp/issues/32707), [#24055](https://github.com/ggml-org/llama.cpp/issues/24055) (abertas); [#22107](https://github.com/ggml-org/llama.cpp/issues/22107) e [#23658](https://github.com/ggml-org/llama.cpp/issues/23658) (fechadas).
- PRs fechados sem merge (TurboQuant e afins): [#23157](https://github.com/ggml-org/llama.cpp/pull/23157), [#24050](https://github.com/ggml-org/llama.cpp/pull/24050), [#25352](https://github.com/ggml-org/llama.cpp/pull/25352).

**Unsloth:** releases do fork `unslothai/llama.cpp` (a mais recente é `b12776-mix-ef2df21`, 2026-11-27 00:23Z, com `rocm-gfx120X` de 519 MB e `vulkan` de 29 MB): https://github.com/unslothai/llama.cpp/releases ; card `unsloth/Inkling-2-Mini-GGUF` (KLD por quant; `Mainline_Support/README.md` exige b12611+): https://huggingface.co/unsloth/Inkling-2-Mini-GGUF

**Modelos:** [thinkingmachines/Inkling-2-Mini](https://huggingface.co/thinkingmachines/Inkling-2-Mini) (Apache-2.0; 26,4B / 3,4B ativos / 5,4B efetivos; limitações: laços de raciocínio repetitivos e suporte local novo); Qwen 3.6 35B-A3B (visão geral da arquitetura: https://sebastianraschka.com/llm-architecture-gallery/models/qwen3-6-35b-a3b/ ; números confirmados pelo cabeçalho do GGUF local).

**Pesquisa:** DSpark, arXiv 2607.05147 (https://arxiv.org/abs/2607.05147); visão do vLLM sobre DSpark: https://docs.vllm.ai/projects/speculators/en/latest/user_guide/algorithms/dspark/

**AMD:** matrix cores no RDNA 4 (https://gpuopen.com/learn/using_matrix_core_amd_rdna4/); guia de WMMA para RDNA 4, partes 1–3 (https://gpuopen.com/learn/wmma-guide-amd-rdna-4-gpus-part-1/ , `-part-2/`, `-part-3/`); ISA RDNA4 (https://amd.com/content/dam/amd/en/documents/radeon-tech-docs/instruction-set-architectures/rdna4-instruction-set-architecture.pdf); tipos do rocWMMA (https://rocm.docs.amd.com/projects/rocWMMA/en/docs-7.2.4/api-reference/api-reference-guide.html).

**Terceiros auditados:** https://github.com/SaloQT/rdna4-amd-infer (README e `engine/src/serve.c` lidos pela API do GitHub; sem execução); https://saloqt.github.io/rdna4-amd-infer/ (painel do mesmo ledger do README; não reproduzido); https://github.com/hanw/amd.c (metadados).

**Evidência local:** `docs/reports/INKLING2-MINI-E1-E4-20261126.md`, `docs/reports/QWEN38-64K-20261126.md`, `docs/TUNING.md`,
`benchmarks/agentic-reuse-b10549-20260928/`, `C:\IA\tmp\plano-servidor-20261125\PLANO-SERVIDOR.md`,
`C:\IA\tmp\inkling2-mini-tests\20261123-claude-accuracy\` (perf.jsonl, perf-64k-vulkan.log), cabeçalhos dos GGUFs em `C:\IA\models`
e strings dos binários em `C:\IA\runtimes\llama.cpp`.

---

## 16. Adendo (27/11, tarde): Strata Inkling e quants GSQ-RCO da ISTA-DASLab

### 16.1 Quants GSQ-RCO da ISTA-DASLab ([repositório](https://huggingface.co/ISTA-DASLab/Inkling-2-Mini-GSQ-RCO-GGUF), revisão `f0da1097`, publicado em 26/11)

O que são: GGUFs **com tipos padrão** (IQ1_S…IQ3_S, Q2_0, IQ4_NL, IQ4_XS, Q4_K…Q8_0). O tipo de cada tensor sai de uma busca
com restrição de tamanho (RCO), e cada tensor é quantizado com o GSQ. Os autores são do laboratório do Dan Alistarh (GPTQ, AQLM).
Licença Apache-2.0. Exigem a b12611+, e o DSpark deles exige a b12720+. O `Q2_0` tem kernels no HIP e no Vulkan dos binários
instalados **[binário]**.

| Build | Na GPU | Embedding (RAM) | Recuperação da média de tarefas (AIME25, GPQA-D, LCB v6; effort xhigh) **[fornecedor]** |
|---|---:|---:|---:|
| IQ2_S | 8,05 GB | 0,93 GB | 94,3% |
| Q2_K_XL | 8,86 GB | 0,93 GB | 98,0% |
| IQ3_XXS | 9,68 GB | 0,93 GB | 97,7% |
| **IQ3_S** | **10,50 GB** | 0,93 GB | **99,2%** |
| *Unsloth UD-IQ3_XXS (em disco)* | *~11,40 GB [calculado]* | *0,26 GB (Q4_K)* | *KLD 0,0269 / top-1 94,7% contra a Q8_K_XL [fornecedor]* |

**A favor:** a IQ3_S põe ~0,9 GB **a menos** na GPU que o nosso arquivo, com recuperação declarada de 99,2%. Os experts `down`
deixam de ser NVFP4 (sem suporte nativo no RDNA4) e passam a IQ4_NL/Q2_0, que têm kernels maduros. Esse ganho de velocidade é
**[hipótese]**. Entra no pipeline sem mudança de código (só uma entrada nova no manifesto) e traz o rascunho DSpark de 404 MB.

**Contra e riscos:**
- A avaliação do fornecedor é só de raciocínio em contexto curto, com AIME perto do teto e ordem não monotônica
  (Q2_K_XL 86,83 > IQ3_XXS 86,59). Diferenças abaixo de ~1 ponto são ruído.
- Não há KLD, contexto longo, chamada de ferramenta nem comparação direta com a Unsloth.
- A atenção fica em precisão menor que na Unsloth (IQ3_S: 10 IQ4_XS e 22 Q4_K entre 121 tensores densos, contra Q8_0/Q6_K
  na Unsloth). É risco para a retenção em 64k–128k e precisa de teste.
- Mesmo a IQ3_S tem 3 camadas de experts em IQ1_S.
- O embedding em BF16 ocupa +0,93 GB de RAM, que viram RAM privada com `--load-mode none`.
- Publicado há 1 dia.

**Veredito:** candidato forte para o perfil Balanced/Long do Inkling; **precisa ganhar no nosso teste**. Comparar contra o
UD-IQ3_XXS no mesmo runtime e com o mesmo placement: memória, velocidade, suíte de 34 casos ×4, ferramentas pelo edge e
retenção a 46k e 112k. Adota se a média da suíte ficar ≥ a da Unsloth − 0,5, a retenção der 12/12 e a VRAM for menor.

### 16.2 Strata, motor `strata-inkling` ([Niko1221/Strata](https://github.com/Niko1221/Strata), v0.2.22 de 25/11, MIT)

Mudou desde a análise de 28/09: agora tem builds HIP para Windows (gfx1201 "maintainer-tested") e um motor próprio para o
Inkling. Esse motor lê os GGUFs da Unsloth e os pacotes próprios `.strata` (SQ-10 10,5 GB, SQ-15 14,3 GB, SQ-20 19,3 GB) e traz
DSpark embutido. O DSpark fica ligado só onde mede ≥ 10% de ganho na máquina, o que confirma o desenho da seção 8.3.

**A favor:** relato de usuário numa RX 9070 XT com Windows ([issue #7022](https://github.com/Niko1221/Strata/issues/7022)):
SQ-15 a 128k com 56–57 t/s em chat e 82,6 t/s em benchmark direto, depois de ajustar à mão a divisão de experts VRAM/RAM.
A divisão automática dava ~25 t/s, e com 32k caía para 7–10 t/s. É mais que os ~40–46 t/s rasos do llama.cpp b12676
**[upstream, n pequeno]**. Declara não ter telemetria e o motor não tem código de rede.

**Contra e riscos (bloqueiam a adoção hoje):**
- **Correção:** a [#6878](https://github.com/Niko1221/Strata/issues/6878) (aberta) mostra que, no HIP e na gfx1201, os logits
  ficam errados em prompts com mais de 1.024 tokens, porque o anel do KV de janela deslizante sobrescreve chaves. Top-1 de 51,6%
  a 1.982 tokens, contra 89,8% na CPU. Todo uso de agente passa de 1.024 tokens.
- A [#6864](https://github.com/Niko1221/Strata/issues/6864) (aberta) relata eco do contexto a partir de ~2,5k tokens.
- O pacote `strata-inkling` HIP para Windows (rx9070) saiu das releases v0.2.19–v0.2.21 e **não está na v0.2.22**.
- O DSpark dele não é bit a bit igual à decodificação comum ("pode diferir depois de algumas dezenas de tokens").
- É outro motor, com outra API e outro formato (`.strata`). Não entra no llama-swap nem no contrato do edge sem um adaptador
  e uma qualificação inteira.
- Os instaladores recomendados são `irm … | iex` / `curl | sh`, e o app baixa motores e rascunhos sozinho. Isso contraria a
  regra de não executar scripts nem permitir downloads automáticos (a instalação manual do pacote é possível).

**Veredito:** **não adotar agora; vigiar.** Reavaliar quando a #6878 fechar e houver de novo um pacote Windows rx9070.
Aí, só como comparação de laboratório, isolada (pacote baixado à mão com hash, bloqueio de saída no firewall, loopback) e com o
mesmo GGUF da Unsloth. As ideias aproveitáveis já estão no plano: placement por faixa de contexto, DSpark decidido por medição,
KV de 8 bits no HIP.

### 16.3 Efeito na rodada noturna

- Entra: Inkling **ISTA IQ3_S × Unsloth UD-IQ3_XXS** no runtime novo (seção 10, camadas L0–L5), se você liberar o download de
  11,4 GB. Opcional: ISTA IQ3_XXS (10,6 GB), que pode caber inteiro na GPU a 64k com desktop ≤ ~5 GiB **[calculado]**.
- Não entra: Strata.

## 17. Andamento (27/11, ~11h)

Aprovado por você: implementar e testar à noite, com o ISTA IQ3_S incluído.

**Feito hoje, sem GPU:**
- Runtime `C:\IA\runtimes\llama.cpp\b12811-vulkan` instalado. Zip oficial com SHA-256 e atestação verificados, build 12811 =
  `00d5c142c`. `Vulkan0` é a 9070 XT e `Vulkan1` a iGPU.
- Modelo `C:\IA\models\Inkling-2-Mini-GSQ-RCO-GGUF\Inkling-2-Mini-GSQ-RCO-IQ3_S.gguf`. Revisão `f0da1097`, SHA-256 conferido
  contra o LFS, `PROVENIENCIA.txt` ao lado.
- Kit `C:\IA\tmp\plano-servidor-20261125\noite3`:
  - grupos `runtime`, `inkling`, `profundo`, `mtp` e `suite` (26 etapas);
  - `validar.py` passou, com todas as opções aceitas pelos binários reais;
  - `teste_simulado.py` passou, de ponta a ponta, com servidor falso;
  - **agendado**, esperando até 23:30 e sem começar etapa que passe das 07:30.
- Branch `feat/adaptive-inference` (worktree `.claude/worktrees/adaptive-s1`, **sem commit**):
  - backend Vulkan selecionável (`device.llama_device`), com testes de geração e de manifesto;
  - `draft_tokens`/`draft_accepted_tokens` no edge, com teste;
  - documentação corrigida (seção 1.3) e CHANGELOG.
  - `go test ./...`, `go vet` e os testes PowerShell do CI passaram (no Windows PowerShell 5.1; o `pwsh` 7 do CI não está
    instalado aqui).

**Depende da noite:**
- Entrada do runtime Vulkan no manifesto: só se passar o portão L1.
- Perfil do Inkling (Unsloth ou ISTA).
- `spec_decoding` no Agent 128k: só se o MTP ganhar com paridade.

**Próxima fatia de código (Sprint 2):** `placements[]` + `provider.memory_budget` + escolha pela VRAM livre e verificação
pós-carga, com ADR 0024. Usa os números desta noite como os primeiros placements medidos.

## Apêndice A. Decisões que são suas

1. **Rodada noturna planejada (noite2):** rodar sem o grupo `inkling` e deixá-lo para um runtime ≥ b12809? *Recomendo sim.*
2. **Downloads da Sprint 1:** zip oficial Vulkan ≥ b12809 (~39 MB) agora; mix HIP da Unsloth ≥ b12803 quando for publicada
   (~519 MB) ou build própria. *Recomendo o Vulkan já e esperar a mix.*
3. **Download do DSpark do Inkling** (372 MB, Unsloth) na Sprint 4. *Só depois da Sprint 1 aprovada.*
4. **Ordem dos sprints** como na seção 12, com a Sprint 2 (código, sem GPU) rodando de dia em paralelo às noites da Sprint 1.
5. **Contribuir upstream** com as medições na gfx1201/Windows (pool legado no HIP, #31234, comparação Vulkan × HIP)? Opcional.

## Apêndice B. O que este trabalho não fez

- Não executou nenhum runtime (nem `--help`), não carregou modelo e não usou a GPU.
- Não leu o código completo de `hip.c`/`gen.c` do rdna4-amd-infer, nem o painel em JavaScript dele.
- Não confirmou se as fusões do #33060 compilam para HIP, nem se o servidor aceita `n_max` de especulação por requisição.
- Não verificou a atestação do zip Vulkan (exige o download).
- Não alterou código, manifesto, notas de memória nem as branches existentes. Este arquivo é o único artefato novo, sem commit.
