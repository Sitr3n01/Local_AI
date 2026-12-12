# Evidências

*[English](EVIDENCE.md)*

Cada número que o [README](../README.pt-BR.md#resultados) cita, com a data, o documento que registra como foi medido e onde estão os dados brutos. Tudo foi medido na [máquina de referência](../README.pt-BR.md#hardware): Ryzen 7 7700X, 32 GB DDR5, Radeon RX 9070 XT de 16 GB.

Os dados brutos de julho a dezembro de 2026 são o arquivo `benchmarks-2026.zip` do [release de evidências](https://github.com/Sitr3n01/Local_AI/releases/tag/evidence-2026-12), com o índice em [`server/benchmarks/`](../server/benchmarks/README.md). As noites de validação de dezembro registraram os números nos próprios relatórios; os arquivos de trabalho delas ficaram fora do repositório.

## O elenco atual

| Número | Data | Fonte |
|---|---|---|
| Rodada ao vivo do app: Gemma 4 12B QAT no chat e no agente pelo edge, no OpenCode, no Claude Agent e no Codex: 22 aprovados, 0 falhas, 6 inconclusivos nas escolhas do próprio modelo; nenhuma falha de segurança | 08/12/2026 | [Fase 3 do app](../app/docs/historico/RESULTADOS-FASE-3.md) |
| Qwen 4 35B-A3B: retenção de fatos plantados 12/12 em 512k (UD-IQ3_XXS) e em 256k, 512k e 1M (UD-IQ1_M) | 08/12/2026 | [Promoção de modelos, elenco definitivo](../server/docs/MODEL_PROMOTION.md#definitive-roster-2026-12-08) (em inglês) |
| Gemma 4 12B QAT: retenção 12/12 com cerca de 470k tokens no degrau de 512k, em duas rodadas; 10,57 GiB de VRAM | 09/12/2026 | [Promoção de modelos, noite de 09/12](../server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| Gemma 4 12B: retenção 59/60 até 240k tokens na janela de 256k | 25/08/2026 | [Elenco final](../server/docs/history/reports/FINAL-ROSTER-20260825.md#retention-up-the-ramp) |
| gpt-oss 20B: retenção 12/12 em 128k (8 camadas de especialistas na CPU) e 11/12 em 256k (YaRN 64) | 09/12/2026 | [Promoção de modelos, noite de 09/12](../server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| Um runtime (`b13042-mix`) para os três modelos: decode do Gemma de 58,8 → 65,5 tok/s e do gpt-oss de 75,1 → 80,6 tok/s com 16k ocupados, nas mesmas suítes dos runtimes antigos | 09/12/2026 | [Promoção de modelos, noite de 09/12](../server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| Decode do Qwen 4: 35 tok/s (UD-IQ1_M) e 28 tok/s (UD-IQ3_XXS) em 32k e 128k, com parte dos especialistas na CPU | 08/12/2026 | [Promoção de modelos, elenco definitivo](../server/docs/MODEL_PROMOTION.md#definitive-roster-2026-12-08) |
| Contratos de ferramentas direto no `llama-server`: 9/9 no Gemma e em cada arquivo do Qwen 4, 8/9 no gpt-oss (a única falha vem do template do GGUF e some pelo edge); imagens e saída com JSON schema passam nos três | 09/12/2026 | [Promoção de modelos, noite de 09/12](../server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) · [Fase 3 do app, noite 3](../app/docs/historico/RESULTADOS-FASE-3.md) |

Medido nas mesmas noites, mas fora do deploy (o MTP do Qwen 4, o teto real de VRAM da placa, os perfis "dedicados"): [Measured, not deployed](../server/docs/experimental/MEASURED-NOT-DEPLOYED.md) (em inglês).

## O servidor

| Número | Data | Fonte |
|---|---|---|
| Custo do edge: p95 de 18,2 ms em 30 pares de requisições curtas e quentes, contra um limite de 50 ms; diferença de vazão de −0,085% | 01/10/2026 | [Revisão de prontidão](../server/docs/history/reports/2026-10-01-deploy-readiness.md#evidence-completed-in-this-review) |
| Builds reprodutíveis: edge e MCP administrativo recompilados com SHA-256 idêntico | 01/10/2026 | [Revisão de prontidão](../server/docs/history/reports/2026-10-01-deploy-readiness.md#evidence-completed-in-this-review) |
| Validação do canary: Responses nativo, streaming SSE, Chat Completions, zstd, chamada de funções, fila cheia, cancelamento, TTL e descarga, descoberta MCP, reinícios, contenção em Job Object | 07/2026 a 10/2026 | [Validação do canary](../server/docs/history/reports/2026-07-20-canary-validation.md) · [Revisão de prontidão](../server/docs/history/reports/2026-10-01-deploy-readiness.md) |

## Testes

| Número | Data | Fonte |
|---|---|---|
| Servidor: 915 testes e subtestes Go no Windows, o detector de corrida no Linux, onze suítes de autoteste em PowerShell (no pwsh e no Windows PowerShell 5.1) e sete autotestes em Python | 12/12/2026 | [server-ci](../.github/workflows/server-ci.yml) |
| App: 592 testes, inclusive os de motores e de modos de permissão contra o `mock-llm` com os motores presos instalados; `clippy -D warnings`, `rustfmt`, `cargo-deny` | 12/12/2026 | [app-ci](../.github/workflows/app-ci.yml) |

## Elencos anteriores (aposentados)

| Número | Data | Fonte |
|---|---|---|
| Qwen3.6 35B-A3B: 120/120 verificações em dez níveis de ocupação, até 240k tokens; decode de 50,4 tok/s com 120k e 32,9 tok/s com 240k | 25/08/2026 | [Elenco final §C e §D](../server/docs/history/reports/FINAL-ROSTER-20260825.md#c-retention) |
| O Codex no perfil Agent de outubro rodou um teste Go que falhava, corrigiu o código e deixou a suíte passando em 114 s, sem mexer nos testes originais | 01/10/2026 | [Revisão de prontidão](../server/docs/history/reports/2026-10-01-deploy-readiness.md#real-model-contracts) |
| 27 e 28 verificações de contrato de protocolo nos perfis de outubro (Responses nativo, ferramentas com namespace, SSE, cancelamento, recuperação) | 01/10/2026 | [Revisão de prontidão](../server/docs/history/reports/2026-10-01-deploy-readiness.md#real-model-contracts) |

O método e o formato da evidência estão em [Benchmarks](../server/docs/BENCHMARKS.md); o que cada campanha concluiu, nos [relatórios](../server/docs/history/reports/).
