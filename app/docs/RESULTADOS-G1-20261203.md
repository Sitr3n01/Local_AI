# G1: qualificação dos candidatos na noite de 03/12/2026

O dono autorizou, antes de dormir, "todos os testes possíveis até as 9h". O agente rodou a campanha. Cada modelo subiu num llama-server próprio na porta 19399, com o comando do manifest do `e4d19f6` (`feat/qualify-fixed-shaping`, que contém o `feat/context-tiers-edge`). **Não passou pelo edge nem pelo llama-swap de produção.**

- **Ferramentas:** `Test-V2ProfileContracts.ps1` (contratos de saída e cancelamento), `Invoke-V2ProfileQualification.ps1` (suítes do `qualify.py`, com amostras de memória) e uma sonda de raciocínio própria (`sonda_raciocinio.py`).
- **Suíte `coding` e `hard`:** ficaram de fora, porque executam o código que o modelo escreve, e não havia ninguém acordado para olhar.
- **Vigia:** um processo à parte derrubava o llama se a memória compartilhada da GPU dele passasse de 1 GiB em duas leituras (regra do `ROTEIRO-TESTES-LLM.md`).
- **Máquina:** modo de convivência, com Steam, Edge, Wallpaper Engine e LightCraft abertos, ~3,5 GiB de VRAM em repouso e ~26 GiB de commit.

Os dados brutos ficam em `C:\IA\tmp\g1-20261203\` (fora do git; mova se quiser guardar):
- `contratos-*.json/.log` e `qualify-*.json`;
- `profile-*.json` (memória);
- `samples-*.jsonl`;
- `paradas-*.log` (cada parada do vigia);
- `sonda-*.json`;
- `noite*.log`.

Uma leva com erro meu está em `C:\IA\tmp\g1-20261203\descartado-igpu\` e não vale como medida: sem o `HIP_VISIBLE_DEVICES=1` do manifest, o `ROCm0` virou a GPU integrada.

## 1. O que cabe no modo de convivência
Com o desktop ocupando ~3,5 GiB, o processo do llama consegue **~9,3 a 9,5 GiB dedicados**. Passou disso, vai para a memória compartilhada.

| Modelo @ degrau | VRAM do processo (medida) | Estimada no manifest | Compartilhada | Cabe? |
|---|---:|---:|---|---|
| Coding-Monkey 12B @ 32k | 7.832 MiB | 9,31 GiB | ~130 MiB a mais no adaptador | **sim** |
| Coding-Monkey 12B @ 64k | 8.038 MiB | 9,45 GiB | idem | **sim** (até 32k de ocupação; ver qualidade) |
| Coding-Monkey 12B @ 256k | 8.354 MiB | 10,29 GiB | **1.510 MiB ao ler um prompt de 100k** | carrega, mas transborda com prompt longo |
| Gemma Uncensored 12B @ 256k | 8.315 MiB | 10,29 GiB | **1.510 MiB ao ler um prompt de 32k** | carrega, mas transborda com prompt longo |
| Gemma Uncensored 12B @ 32k | 7.822 MiB | 9,31 GiB | ~135 MiB | **sim** |
| Gemma 4 12B QAT (público) @ 32k | 7.196 MiB | 8,69 GiB | ~135 MiB | **sim** |
| Gemma 4 12B QAT (público) @ 256k | 8.879 MiB | 9,67 (medida antes) | ~360 MiB, estável até 128k | **sim, até 128k de ocupação** |
| gpt-oss-20b @ 32k | 9.505 MiB | 11,11 GiB | ~1.020 MiB a mais no adaptador | **no limite** |
| gpt-oss-20b @ 128k | — | 11,12 GiB | **1.865 MiB** | não |
| Gemma 26B A4B agentic @ 64k | — | 10,39 GiB | **1.264 MiB** | não |
| Qwen 3.8 byteshape IQ3_S @ 32k | — | 9,70 GiB | **1.136 MiB** | não |
| Qwen 3.8 Swift-1.5 IQ3_S @ 32k | — | 9,70 GiB | **2.390 MiB** | não |
| Qwen 3.8 agent UD-Q3_K_XL @ 32k | — | 9,70 GiB | **2.928 MiB** | não |
| Qwen 3.8 agent @ 128k (pelo edge, teste do app) | 9.334 MiB | 11,39 GiB | **2.184 MiB** | não |

- **Os Qwen 3.8 de 27B não cabem em nenhum degrau na convivência.** Eles só rodam no modo dedicado, com os programas fechados. Isso vale para o modelo de agente padrão do app e do roteiro.
- **Degrau de 256k:** só o QAT (6,7 GB) aguenta prompt longo; os dois em Q4_K_M (7,4 GB) transbordam ao ler o prompt.
- **As estimativas dos Gemma 12B estão ~1,5 GiB acima do medido.** Elas podem ser substituídas pelos valores medidos (`provenance: measured`).
- **Carga:** 4,6 a 6,6 s em todos.

## 2. Contratos de saída e cancelamento (`Test-V2ProfileContracts.ps1`)
| Modelo @ degrau | Resultado |
|---|---|
| Coding-Monkey @ 32k, 64k, 256k | 8/8 |
| Gemma Uncensored @ 32k | 8/8 |
| gpt-oss-20b @ 32k | 8/8 |
| Gemma 26B @ 64k | 4/4 antes da parada do vigia; o cancelamento falhou porque o vigia derrubou o servidor |

As 8 checagens:
- o servidor sobe;
- a janela é a declarada;
- não gera além do teto;
- recusa o prompt maior que a janela;
- cancela no meio;
- sobrevive ao cancelamento;
- libera a vaga;
- não sobra llama.

## 3. Qualidade (`qualify.py`, temperatura 0)
| Modelo @ 32k | chat | tools | literal_tools | json | Retenção a 16k (nota) |
|---|---|---|---|---|---|
| Coding-Monkey | 3/4 | 6/7 | 3/4 | 1/1 | 0,875 |
| Gemma Uncensored | 4/4 | — (só chat) | — | 1/1 | 1,0 |
| gpt-oss-20b | 3/4 | 6/7 | 2/4 | 1/1 | 1,0 |
| **Gemma 4 12B QAT (público, linha de base)** | **4/4** | **7/7** | **4/4** | 1/1 | 1,0 a 32k |

- **O modelo público acertou tudo**, então as falhas são dos candidatos e não da suíte:
  - `tool_result_continuation`: a chamada e os argumentos certos, mas a continuação depois do resultado não;
  - argumentos aninhados faltando: o `query` no Coding-Monkey e o `exclude` dos filtros no gpt-oss, em `tool_pick_search_many_nested`, `literal_cs_glob` e `literal_regex`.

**Retenção com a janela cheia** (12 sondas: agulhas a 5–90% de profundidade, restrição, estado mutável e memória negativa):

| Modelo | Ocupação | Nota | Decodificação | Leitura do prompt | 1ª saída |
|---|---:|---:|---:|---:|---:|
| Gemma 4 12B QAT (público) | 32k | 1,0 | 53,5 t/s | 1.420 t/s | 22 s |
| | 48k | 1,0 | 50,0 | 1.132 | 42 s |
| | 64k | 1,0 | 47,3 | 950 | 67 s |
| | 80k | 1,0 | 44,9 | 814 | 98 s |
| | 100k | 1,0 | 41,9 | 691 | 145 s |
| | 128k | 1,0 | 38,8 | 570 | 225 s |
| Coding-Monkey | 16k | 0,875 | 52,1 | 1.639 | 10 s |
| | 32k | 0,875 | 49,3 | 1.294 | 25 s |
| | **48k** | **0,0** | 47,0 | 1.060 | 45 s |
| | 100k (degrau 256k) | parado pelo vigia | — | — | — |
| Gemma Uncensored | 16k | 1,0 | 52,0 | 1.645 | 10 s |
| gpt-oss-20b | 16k | 1,0 | 31,3 | 715 | 22 s |

- **O Coding-Monkey perde a instrução a 48k.** Ele respondeu `{"count": 10}` em vez das 12 chaves. O modelo público, da mesma família, acertou tudo até 128k. Como agente, com o histórico crescendo, isso pesa.
- **O gpt-oss decodifica a ~31 t/s,** contra ~52 nos Gemma 12B. Ele tem 4 blocos de experts na CPU nesse degrau.

## 4. Raciocínio (itens 5 e 8 da G1)
Um problema de trem com resposta 11h02, temperatura 0 e teto de 8.192 tokens:

| Modelo | Variante | Raciocínio | Resposta | Observação |
|---|---|---:|---|---|
| gpt-oss-20b | padrão | 716 caracteres | 11:02 ✓ | 6,6 s |
| | `reasoning_effort: low` | 297 | 11:02 ✓ | 3,4 s |
| | `medium` | 842 | 11:02 ✓ | 6,3 s |
| | `high` (por `chat_template_kwargs` ou no topo) | 27–29 mil | **nenhuma** | gastou os 8.192 tokens pensando (~159 s) |
| Gemma 4 12B QAT | padrão / `enable_thinking: true` | ~2,0–2,5 mil | 11h02 ✓ | 60 t/s |
| | `enable_thinking: false` | 0 | 11h14 ✗ | o desligar funciona; a resposta piora |
| Gemma Uncensored | padrão / true | ~2,3–2,9 mil | 11:02 ✓ | 55 t/s |
| | false | 0 | 10h43 ✗ | idem |
| Coding-Monkey | padrão / true / false | **0 em todas** | 10h55 / 10h55 / 10h14 ✗ | não emite raciocínio separado |

- O `reasoning_effort` do gpt-oss funciona, pelos dois caminhos. O "high" precisa de um teto maior (o perfil tem `n_predict` 16384) ou fica como experimental.
- Nenhum marcador de template vazou para o texto, em nenhum modelo nem variante.
- O Coding-Monkey deve continuar com `reasoning: false`.

## 4b. Perplexidade dos três Qwen 3.8 (byteshape e Swift contra o arquivo de produção)
Mesmo corpus (`noite3\corpus-ppl.txt`), b10549 e 64 trechos de 512 tokens. O FFN dos blocos 20 a 63 foi para a CPU, para nenhum dos três transbordar; a perplexidade não depende disso. Os valores ficam em `C:\IA\tmp\g1-20261203\ppl.jsonl` e `ppl-*.log`.

| Arquivo | Tamanho | PPL | Pareado contra o Unsloth |
|---|---:|---:|---|
| Unsloth UD-Q3_K_XL (produção) | 13,1 GB | 8,212 ± 0,169 | — |
| byteshape IQ3_S | 11,0 GB | 8,516 ± 0,176 | **+3,7%** (8,4 erros-padrão; pior em 54 de 64 trechos) |
| Swift-1.5 IQ3_S | 11,8 GB | 8,480 ± 0,180 | +3,3% (8,0 EP; pior em 57 de 64) |

- **byteshape:** é 2,1 GB menor, mas a qualidade não é igual. Pela regra da G1 ("menor com qualidade igual"), ele **não** substitui o arquivo de produção. A vantagem dele é caber com mais folga no modo dedicado.
- **Swift:** é outro ajuste fino, focado em raciocínio. A perplexidade num corpus genérico mede o ajuste ao texto, não a tarefa. A comparação certa (tokens de raciocínio por tarefa, Terminal-Bench) pede o modo dedicado.

## 5. O que isso sugere (decisões do dono)
A proposta para caber modelos maiores, a partir destes números, está em [`PROPOSTA-MODELOS-MAIORES.md`](PROPOSTA-MODELOS-MAIORES.md).

1. **O modelo de agente padrão** (`qwen38-27b-agent-128k`) não cabe na convivência em nenhum degrau. Ou o agente padrão vira um modelo que cabe (o Gemma 4 12B QAT passou nos 5 passos de agente pelo app, com o OpenCode, o Claude e o Codex), ou o Qwen 3.8 fica só para o modo dedicado.
2. **O gpt-oss como modelo público:**
   - **a favor:** contratos, `json`, retenção a 16k e `reasoning_effort` funcionando;
   - **contra:**
     - decodifica a ~31 t/s (contra ~52);
     - ocupa ~9,5 GiB e está no limite da convivência a 32k, enquanto o Gemma público aguenta 128k;
     - chama ferramentas pior: `literal_tools` 2/4, contra 4/4 do Gemma.
   - Pelos números da noite, o Gemma continua melhor como público.
3. **O Coding-Monkey:** cabe e é rápido, mas perde a instrução a partir de ~48k, erra o problema sem raciocinar e chama ferramentas pior que o Gemma público (6/7 e 3/4, contra 7/7 e 4/4). Pelos números da noite, ele não ganha do modelo público como agente.
4. **Recursos medidos:** os Gemma 12B (Coding-Monkey, Uncensored, público) podem ter os degraus de 32k/64k marcados como medidos. A capacidade só vira `true` depois do contrato dela, pelo `MODEL_PROMOTION.md`; a de ferramentas ainda pede a ida e volta pelo `namespace.go` do edge, que não foi testada aqui.
5. **Swift, byteshape e Gemma 26B:** a qualificação de uso deles precisa do modo dedicado. Fica para uma noite com os programas fechados. Pela perplexidade, o byteshape não substitui o arquivo atual do Qwen 3.8.
