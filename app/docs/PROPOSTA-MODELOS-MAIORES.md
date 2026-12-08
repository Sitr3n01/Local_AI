# Proposta: caber modelos maiores sem travar o PC (03/12/2026)

Base: a noite de testes de 03/12 ([`RESULTADOS-FASE-3.md`](RESULTADOS-FASE-3.md) e [`RESULTADOS-G1-20261203.md`](RESULTADOS-G1-20261203.md)) e uma leitura da máquina feita na mesma manhã. Nada aqui foi decidido: são propostas para o dono.

> **Atualização de 04/12:** o dono trocou o roster.
> - Saíram os Qwen 3.6 e 3.8, o Inkling e o Gemma 26B A4B. Os modelos citados abaixo como "não cabe" não existem mais nesta máquina.
> - Entrou o Qwen 4 35B-A3B (UD-IQ3_XXS e UD-IQ1_M), um MoE com 3B ativos. Ele tem uma tabela de n-gramas de 11,5 GB que fica no SSD, e um KV pequeno: só 10 das 40 camadas guardam atenção.
> - A alavanca A (experts na CPU por `--n-cpu-moe`) é o caminho dele em qualquer modo. O kit `C:\IA\tmp\qwen4-contexto` mede a divisão, o contexto de 256k a 1M e a qualidade.
> - O estado está em [`PROXIMOS-PASSOS.md`](PROXIMOS-PASSOS.md), seção "Estado em 04/12".

## 1. O problema, em números
- **O teto da placa:** a RX 9070 XT tem 15,9 GiB. Na noite, o uso dedicado total nunca passou de **~13,0 GiB**: o Windows não dá o resto. O que um modelo pede além disso vai para a memória compartilhada (RAM pelo barramento), e isso é o transbordo que deixa o PC travando e derruba a velocidade.
- **O desktop vem antes do modelo:**

  | Momento | VRAM do desktop | Sobra para o llama |
  |---|---:|---:|
  | Noite (Steam, Edge, Wallpaper Engine, LightCraft) | 3,5 GiB | ~9,3–9,5 GiB |
  | Manhã | **4,8 GiB** | ~8,2 GiB |

  O que ocupa de manhã:
  - o compositor do Windows (dwm), com o ultrawide de 3440×1440 a 250 Hz: 2,2 GiB;
  - Firefox 0,8, Steam 0,6, Claude 0,5, Discord 0,2 e Explorer 0,2 GiB.
- **O que cabe hoje, medido:**
  - os Gemma 12B (7,2 a 8,9 GiB; o público aguenta até 128k de contexto ocupado);
  - o gpt-oss a 32k, no limite (9,5 GiB).
- **O que não cabe:**
  - os três Qwen 3.8 de 27B, em nenhum degrau, nem a 32k;
  - o Gemma 26B A4B a 64k;
  - o gpt-oss a 128k;
  - o Qwen 3.6 35B-A3B (12,5 GiB medidos a 256k).
- **A RAM também aperta:** são 31 GiB, com ~15 GiB disponíveis com os seus programas abertos. Os MoE grandes estão estimados em 13 a 17 GiB de pico de RAM com o carregamento atual, que mapeia o arquivo inteiro (mmap). O diagnóstico de 27/11 já apontava o mmap como causa das travadas.

**Transbordar não é dividir.** O transbordo é o driver empurrando para a RAM, sem controle, o que não coube. Dividir é escolher quais partes do modelo rodam na CPU, a partir da RAM. A primeira opção é a pior. A segunda é a ferramenta desta proposta.

## 2. As alavancas, da mais barata à mais cara

### A. Dividir de propósito para a RAM, por modo (software)
- **Modelos MoE** (Qwen 3.6 35B-A3B, Gemma 26B A4B, gpt-oss 20B): os experts vão para a CPU (`--n-cpu-moe`). O schema já tem o campo `moe_offload` por degrau. Cada token usa só alguns experts, por isso a velocidade costuma cair pouco. **Falta medir quanto.**
- **Modelos densos** (Qwen 3.8 27B): cada token lê o FFN inteiro, e a RAM é bem mais lenta que a VRAM, então a queda deve ser grande. Na medida de perplexidade, com 44 dos 64 FFN na CPU, os três Qwen 3.8 couberam em 6,4 a 7,3 GiB. **A velocidade de geração não foi medida.**
- **Carregar sem mmap** (`load_mode: none`, previsto no S6): a RAM guarda só o que roda na CPU, e não o arquivo inteiro. Isso ataca o eixo da RAM.
- **Perfis por modo:** cada degrau ganha duas divisões:
  - a de hoje ("dedicado");
  - uma com mais partes na RAM ("convivência").

  O edge escolhe a divisão pela VRAM livre medida na hora (S4 e S6) e **nunca carrega para transbordar**. Se nada couber, ele recusa e diz o que fechar.

### B. Tirar o desktop da VRAM (configuração, reversível)
1. **Desligar a aceleração de hardware** nos apps que ficam abertos: Firefox, Steam, Discord e o Claude Desktop.
   - **Ganho estimado:** ~2 GiB, pelos números desta manhã.
   - **Custo:** esses apps passam a desenhar na CPU, e rolagem e vídeo ficam mais pesados.
   - **Reversão:** um interruptor em cada app.
2. **Ligar o monitor na saída da placa-mãe** (a GPU integrada do Ryzen, que está ativa e sem monitor) e deixar os apps leves nela (Configurações → Sistema → Tela → Gráficos).
   - **Ganho estimado:** ~4,8 GiB a mais, e o llama chegaria a ~12,5–13 GiB. Com isso caberiam inteiros, sem dividir:
     - os Qwen 3.8 a 32k e 64k, e provavelmente a 128k;
     - o gpt-oss a 128k;
     - o Gemma 26B a 128k;
     - o Qwen 3.6 a 128k.

     O 1M experimental dos Gemma 12B, estimado em 13,05 a 13,67 GiB, chegaria perto.
   - **Custos:**
     - a saída da placa-mãe pode não entregar 3440×1440 a 250 Hz (confira o conector no manual);
     - os jogos passam a renderizar na 9070 XT e a exibir pela integrada (renderização híbrida do Windows), com algum custo.
   - **Reversão:** voltar o cabo.

### C. Escolher modelos que combinam com esta máquina
- **MoE com poucos parâmetros ativos** (A3B, A4B) perde pouco quando parte vai para a RAM. **Densos de 27B ou mais** não. Para "um modelo maior que o Gemma 12B", o caminho natural é o **Qwen 3.6 35B-A3B**, que já está no roster com ferramentas ligadas, ou o Gemma 26B A4B.
- **Quantização menor:** o byteshape IQ3_S é 2,1 GB menor que o arquivo atual do Qwen 3.8, mas 3,7% pior em perplexidade, uma diferença significativa. Só vale se as alavancas A e B não bastarem.

## 3. O que proponho, em ordem
1. **Já feito:** a documentação. Também dá para preparar sem GPU o executor da varredura: o desta noite, generalizado para divisão × `load_mode` × degrau, com o vigia de transbordo, VRAM, RAM, commit, t/s e retenção a 16k.
2. **Teste rápido com você, ~10 min, sem risco:** desligar a aceleração de hardware de Firefox, Discord e Steam e medir de novo a VRAM do desktop em repouso. Se o ganho se confirmar, vira o "modo convivência recomendado".
3. **Uma noite de varredura, com o seu OK (a N1 do plano mestre, enxuta):**
   - **Modelos:**
     - Qwen 3.6 35B-A3B a 128k;
     - Gemma 26B A4B a 64k e 128k;
     - gpt-oss a 128k;
     - Qwen 3.8 27B a 32k.
   - **O que procurar:** a menor divisão para a RAM que caiba na convivência com 0,5 GiB de margem, com e sem mmap.
   - **Critério de aceite sugerido:**
     - ≥ 15 t/s de decodificação;
     - memória compartilhada < 1 GiB;
     - RAM disponível > 4 GiB durante o uso;
     - retenção a 16k com nota ≥ 0,9;
     - nas suítes de ferramentas, no mínimo o que o Gemma 12B faz hoje (7/7 e 4/4).
4. **Com os números:**
   - **Manifest:** gravar as divisões de convivência (`moe_offload` ou `tensor_overrides` por degrau, com `provenance: measured`) e os recursos medidos desta noite.
   - **Edge:** escolher a divisão pela VRAM livre medida e recusar, com uma mensagem clara, em vez de transbordar (S4 e S6).
   - **App:** mostrar o modo e o motivo. O painel do servidor já mostra o veredito "cabe / não cabe" do monitor.
5. **Decisão de hardware, sua:** experimentar o monitor na placa-mãe por um dia (alavanca B.2). É a única que deixa caber os 27B densos inteiros, sem perder velocidade.
6. **Enquanto isso, o agente padrão:** o **Gemma 4 12B QAT**. Ele cabe até 128k, acertou 7/7 e 4/4 nas ferramentas e passou nos 5 passos de agente nos três motores, com as correções.
