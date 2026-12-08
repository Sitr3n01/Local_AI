# Inkling 2 Mini — testes E1–E4

Início: 25/11/2026, 23:50 (America/Sao_Paulo).
Fim dos testes: 26/11/2026, 01:13:50 (America/Sao_Paulo). Duração do grupo: 1h22min51s.
Estado: concluído. Quatro etapas sem erro de execução e sem contaminação detectada.

Os quatro experimentos acertaram as 12 perguntas de retenção. KV f16 evitou o crescimento do pool; restaurar um estado cheio também conteve esse crescimento com KV q8_0 nesta passagem. As duas configurações de 128k geraram mais de 20 t/s, mas levaram mais de 18 minutos para ler 112 mil tokens, acima da meta de dez minutos. Estes resultados não concluem a qualificação para substituir o Qwen3.6.

## Escopo

Somente os quatro experimentos do grupo `inkling` do plano de 25/11/2026.
Sem alteração do servidor de produção, dos parâmetros de produção ou dos modelos instalados.

Comando: `python -B noite.py --grupos inkling`, em `C:\IA\tmp\plano-servidor-20261125\noite`.

| Etapa | Janela / KV | Conteúdo alvo | Experts na CPU | Pergunta |
|---|---|---:|---|---|
| E1 | 64k / f16 | 46 mil tokens | 6 blocos | O KV f16 evita o crescimento do pool? |
| E2 | 64k / q8_0 | 46 mil tokens | 6 blocos | Controle quantizado para comparação com E1. |
| E3 | 128k / f16 | 112 mil tokens | 12 blocos, 0–5 e 18–23 | É viável ampliar a janela sem o crescimento? |
| E4 | 128k / q8_0, estado restaurado | 112 mil tokens | 12 blocos, 0–5 e 18–23 | Inicializar o pool com estado cheio evita o acúmulo? |

## Condições e critérios

- Runtime: Unsloth b12676-mix-c32dcc8, ROCm gfx120X.
- Modelo: `Inkling-2-Mini-UD-IQ3_XXS.gguf`, em `C:\IA\models\Inkling-2-Mini-GGUF\Mainline_Support`.
- Servidor isolado em `127.0.0.1:19398`; cache de prompt em RAM desativado.
- Três repetições rasas por etapa; uma rodada de retenção profunda por etapa nesta primeira passagem.
- O corpus sintético usa a redação neutra já existente no roteiro e 12 perguntas de retenção.
- Guardas do executor: RAM livre de 2 GiB; commit livre de 3 GiB; início com até 4.700 MiB de VRAM do desktop. RAM/commit abaixo da reserva por 20 segundos encerram a etapa.
- Plano: total até 24 GiB, VRAM até 12 GiB, compartilhada adicional abaixo de 400 MiB; para substituir o Qwen3.6, retenção 12/12, geração de pelo menos 20 t/s e primeiro token em até 10 minutos com pelo menos 100 mil tokens.
- Divergência existente: o detector automático usa 700 MiB de compartilhada adicional (calibração anterior). O resultado automático não substitui a comparação com os 400 MiB do plano.
- O resumo automático compara delta de commit + 4 GiB de cache projetado com 24 GiB. Esse cache não está ativo na medição; memória residente, memória privada, VRAM e commit serão discriminados na análise.

## Preparação

`python -B validar.py`: passou, código de saída 0. Nenhum modelo foi carregado nessa validação.

Antes do grupo: nenhum llama ativo; RAM livre de 19,00 GiB; commit livre de 45,14 GiB; disco C: livre de 41,87 GiB.

Identidade dos scripts, hash do executável, caminho/tamanho do modelo e estado inicial do repositório: `proveniencia-inkling-20261125.json`.

## Resultados

E1 concluído em 26/11 às 00:01; E2 às 00:06; E3 às 00:27; E4 às 01:13. Resultados brutos em `medidas.jsonl`, `noite.log`, `saida.log`, `server-E*.log` e `mem-E*.jsonl`.

| Etapa | Prompt medido | Retenção | Leitura / geração cheia | Tempo de processamento do prompt | VRAM do processo, pico | Compartilhada adicional, pico | Crescimento durante leitura |
|---|---:|---:|---:|---:|---:|---:|---:|
| E1 | 45.924 tokens | 12/12 | 119,3 / 10,1 t/s | 385 s | 9,56 GiB | 2.252 MiB | 0,00 GiB |
| E2 | 45.924 tokens | 12/12 | 205,4 / 33,7 t/s | 224 s | 12,92 GiB | 640 MiB | 2,79 GiB |
| E3 | 112.003 tokens | 12/12 | 100,9 / 23,8 t/s | 1.110 s | 11,18 GiB | 316 MiB | 0,04 GiB |
| E4, após restauração | 112.003 tokens | 12/12 | 99,7 / 25,2 t/s | 1.123 s | 9,63 GiB | 270 MiB | 0,02 GiB |

E1: leitura/geração rasa de 394,6/29,7 t/s (medianas de três repetições). Segundo turno processou 17 tokens e reaproveitou 47.271; resposta correta `SaveMigratorV1.cs`. RAM livre mínima de 11,20 GiB. Delta de commit de 14,06 GiB; projeção do resumo com cache de 4 GiB: 18,06 GiB. Nenhuma contaminação por outro llama detectada.

Interpretação parcial: f16 evitou a série de crescimento nesta rodada e preservou retenção; não atingiu 20 t/s de geração profunda e excedeu tanto 400 quanto 700 MiB de compartilhada adicional. Compartilhada elevada desde o início não demonstra, sozinha, vazamento progressivo ou paginação por falta de VRAM. O contador dedicado do adaptador atingiu 12,13 GiB, incluindo o desktop; o processo atingiu 9,56 GiB.

O campo chamado `primeiro_token_s` no executor deriva de `timings.prompt_ms`: é o tempo de processamento do prompt, não uma medição independente de latência de streaming.

E2: leitura/geração rasa de 535,3/45,7 t/s. Segundo turno processou 17 tokens e reaproveitou 46.685; resposta correta `SaveMigratorV1.cs`. RAM livre mínima de 15,91 GiB. Delta de commit de 14,10 GiB; projeção com cache de 4 GiB: 18,10 GiB. Nenhuma contaminação detectada. Detector encontrou 22 degraus, razão mediana de 1,0606 e padrão do pool ativo. Excede 12 GiB no processo e os 400 MiB de compartilhada adicional do plano; fica abaixo dos 700 MiB usados pelo detector automático.

Comparação E1/E2: ambos acertaram as 12 perguntas. q8_0 foi 1,72× mais rápido na leitura e 3,34× na geração profunda nesta passagem, mas acumulou memória. f16 zerou o crescimento medido, com custo de velocidade e compartilhada inicial maior. A diferença é uma observação dessas configurações; não estabelece sozinha a causa da diferença de velocidade.

E3: leitura/geração rasa de 431,7/29,4 t/s. Segundo turno processou 17 tokens e reaproveitou 112.911, com resposta correta `SaveMigratorV1.cs` e 22,8 t/s. RAM livre mínima de 8,25 GiB. Memória residente máxima do processo de 11,563 GiB; memória privada de 11,725 GiB; delta de commit do sistema de 13,56 GiB. Nenhuma contaminação detectada. Passou retenção, geração >= 20 t/s, crescimento <= 1 GiB, VRAM do processo <= 12 GiB, compartilhada adicional < 400 MiB e reserva de RAM >= 2 GiB. Não passou a meta de 600 s de processamento do prompt: foram 1.110 s (18min30s).

Limite da conta de memória: a projeção automática para E3 é delta de commit + 4 GiB = 17,56 GiB. Já a soma conservadora dos picos de VRAM do processo + memória residente + 4 GiB seria 26,75 GiB. Essas métricas têm escopos diferentes e os picos não necessariamente coincidem; não são uma medição independente do orçamento total. O cache de 4 GiB estava desativado. Portanto esta rodada não certifica o teto total de 24 GiB com esse cache ativo.

### E4 — preparação e medição após restauração

A preparação processou 111.610 tokens em 1.533,199 s (25min33s; 72,8 t/s), antes de salvar e reiniciar. O arquivo de estado tinha 2.223.624.772 bytes (aproximadamente 2,07 GiB), incluindo dois checkpoints. Após restaurar, a continuação exata processou 64 tokens em 3,107 s; a checagem do roteiro exigia pelo menos 90% de reaproveitamento e passou. Só depois o slot foi apagado e a medição foi refeita desde um prompt vazio.

Na fonte, o pico de VRAM do processo foi 13.210,9 MiB (12,90 GiB); o adaptador atingiu 15.534,6 MiB dedicados e 4.484,9 MiB compartilhados. A RAM livre mínima foi 5,42 GiB. A série de degraus apresentou razão mediana de 1,0564, terminando em 444 MiB. A janela de crescimento dessa fase inclui carga e preparação, e não deve ser comparada diretamente com o crescimento pós-raso de E1–E3.

Métricas da fonte e tamanho do arquivo antes da limpeza automática: `E4-PREPARACAO.json`. Criar o estado cheio tem custo próprio e não desaparece de uma avaliação operacional do método. O salvamento levou 1,654 s e a restauração 1,258 s. Foram restaurados 111.610 tokens; a continuação processou 64 e reaproveitou os 111.610.

Após apagar o slot e medir novamente desde um prompt vazio, E4 acertou 12/12 com 112.003 tokens. Leitura/geração rasa de 413,1/27,7 t/s; profunda de 99,7/25,2 t/s. Processamento do prompt de 1.123 s (18min43s). Segundo turno processou 17 tokens, reaproveitou 112.950 e respondeu corretamente `SaveMigratorV1.cs`, com 21,6 t/s. A geração principal terminou normalmente, com 948 tokens.

Na fase após restauração: VRAM do processo de 9,63 GiB; compartilhada adicional de 270 MiB; RAM livre mínima de 9,11 GiB; memória residente do processo de 11,269 GiB e privada de 7,470 GiB; delta de commit de 11,37 GiB; crescimento pós-raso de 0,02 GiB, sem degraus do pool. As métricas automáticas dessa fase não incluem os picos da fonte descritos acima.

E4 usou aproximadamente 1,55 GiB menos VRAM no processo que E3. A leitura profunda foi praticamente igual (99,7 contra 100,9 t/s); a geração principal foi de 25,2 contra 23,8 t/s. Isso compara uma passagem por configuração e não estabelece uma diferença estatística de desempenho.

## Veredito frente ao plano

| Etapa | Achado | Limitação para aceite |
|---|---|---|
| E1 | Retenção correta e crescimento zerado em 64k/f16 | Geração profunda de 10,1 t/s; compartilhada adicional acima de 400 e 700 MiB. |
| E2 | Retenção correta e geração de 33,7 t/s em 64k/q8_0 | Crescimento de 2,79 GiB, VRAM do processo acima de 12 GiB e compartilhada adicional acima de 400 MiB. |
| E3 | 128k/f16 estável, retenção correta e geração acima de 20 t/s | Processamento do prompt de 18min30s; orçamento total com cache de 4 GiB não certificado. |
| E4 | Restaurar estado cheio conteve o crescimento de q8_0 em 128k | Processamento do prompt de 18min43s, mais preparação de 25min33s; orçamento total com cache de 4 GiB não certificado. |

O resultado apoia a hipótese de acúmulo no pool: o controle quantizado cresceu em degraus; f16 e a inicialização com um estado cheio evitaram a série nesta rodada. Não houve alteração de código para obter esses resultados.

O `RESUMO.md` automático usa uma regra parcial: não verifica os tetos de 12 GiB de VRAM e 600 s de processamento, nem a geração mínima de 20 t/s. Por isso seu `ok` para E3/E4 não significa aceite integral do plano. Da mesma forma, `vazou VRAM` em E1 é o rótulo para compartilhada acima de 700 MiB, não prova de crescimento progressivo: o crescimento medido em E1 foi zero.

Para E4, delta de commit + cache projetado de 4 GiB resulta em 15,37 GiB, enquanto a soma conservadora dos picos de VRAM do processo + residente + 4 GiB resulta em 24,90 GiB. A diferença de escopo, o cache desativado e os custos da preparação impedem certificar o total de 24 GiB com essas contas. O teto precisa de medição com a configuração completa pretendida.

## Integridade e encerramento

- `validar.py` passou antes da inferência.
- Os quatro casos foram concluídos, sem `error` e com `contaminada: false`; não houve acionamento registrado de guarda de memória.
- Nenhuma alteração de hash nos scripts do executor, nas funções de avaliação, na telemetria ou no executável do runtime entre o início e o fim.
- Após o grupo: nenhum llama ativo; porta 19398 fechada; `noite.pid` removido; nenhum diretório `estado-*` restante. O arquivo temporário de aproximadamente 2,07 GiB foi removido pelo próprio roteiro.
- Antes de adicionar este relatório à documentação do repositório, `git status` permaneceu exatamente como no início: ajuste preexistente em `config/models.schema.json` e campanha preexistente não rastreada em `benchmarks/campaign-inkling2-mini-20261123/`.
- Modelo: 11.663.310.784 bytes; SHA-256 medido após os testes: `fd9ccedae17c1bb89744612fbb46730b5275f2a342133d0419776bd1ae311657`. Data de modificação do arquivo: 23/11/2026, anterior à rodada. O hash do modelo não foi recalculado durante a inferência para não interferir na medição.

Evidências locais em `C:\IA\tmp\plano-servidor-20261125\noite\resultados`: `proveniencia-inkling-20261125.json`, `verificacao-final-inkling-20261126.json`, `E4-PREPARACAO.json`, `medidas.jsonl`, `RESUMO.md`, logs de servidor e amostras `mem-E*.jsonl`. A verificação final contém os critérios numéricos por caso; os critérios de 20 t/s e 600 s para a substituição em contexto alto só são diretamente aplicáveis aos casos de pelo menos 100 mil tokens.

## Limites da conclusão

Estes experimentos não incluem a suíte de qualidade de 34 casos, teste de ferramentas ou validação de 256k. Não demonstram qualificação para promover o runtime ou substituir o Qwen3.6. Uma passagem profunda por configuração não comprova repetibilidade; o plano prevê pelo menos três repetições no que decidir uma promoção. Cache de prompt de 4 GiB ativo e orçamento total de 24 GiB permanecem sem validação nesta configuração completa. Não foram implementados correção do pool, ajustes do edge, mudanças de manifesto ou deploy.
