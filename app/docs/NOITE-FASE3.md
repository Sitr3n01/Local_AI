# A noite da fase 3: validação com GPU (preparada em 04/12/2026, revista em 05/12)

Os passos da seção 3.3 do [`PLANO-MIGRACAO-LANCAMENTO.md`](PLANO-MIGRACAO-LANCAMENTO.md), mais o que só se confere com o servidor real, numa sequência que um script roda sozinho. **Nada daqui roda sem o "start" do dono, escrito, para aquela noite.** Quem roda é o dono (ou o agente que ele autorizar) com `scripts/noite-fase3.ps1`. **Um agente que vai operar a noite começa pelo [`GUIA-OPERADOR-NOITE.md`](GUIA-OPERADOR-NOITE.md).**

A noite cabe em duas:
- **Noite 1 (~7,7 h):** o que destrava o lançamento (o app contra o servidor novo, a recusa "Não cabe agora", a pasta por projeto, as permissões Planejar e Aceitar edições), a visão (se os `mmproj` foram baixados) e a primeira volta do Qwen 4 (carga, contratos, agente, contexto até 512k).
- **Noite 2 (~7,6 h):** o contexto longo que sobra (512k em q8_0 e o 1M experimental), a divisão dos experts, a qualidade e o runtime único (Gemma 12B e gpt-oss no b12973).
- **Noite 3 (08/12, ~6,9 h pelo script, ~3 h realistas):** a validação do elenco definitivo. Veja a seção 6.

**Estado em 07/12** (relatório em [`RESULTADOS-FASE-3.md`](RESULTADOS-FASE-3.md), seção "Noite 1 da fase 3"):
- **O que rodou:** a noite 1 rodou só o `ao-vivo-gemma`, que passou (25 passou, 0 falhou, 3 inconclusivos, em 15 min).
- **O bloqueio:** **o runtime b12973 não enxerga a GPU.** O zip oficial ROCm 10.0 vem sem o `hipblas.dll` (llama.cpp #33039), então nada do Qwen 4 carrega, nem pelo edge.
- **A saída (07/12, com o OK do dono):** a mix da Unsloth `b13042-mix-4eb7550` (ROCm gfx120X, com hipBLAS e rocBLAS) está em `C:\IA\runtimes\llama.cpp\b13042-mix-4eb7550-rocm-gfx120X`, com o `PROVENANCE.json`, e enxerga a RX 9070 XT.
  - **Fora do edge, a noite já mede o Qwen 4 nela** (`-RuntimeQwen4`): o kit, os contratos (com uma cópia do manifesto na pasta da noite), a visão e o S13.
  - **O `ao-vivo-qwen4` passa pelo edge** e espera o deploy do dono, com o runtime novo no manifesto. Até lá, sai da noite com o motivo.
- **O servidor:** fica ligado, por decisão do dono em 07/12.
- **A próxima noite:** veja o relatório, seção "Preparação para a próxima noite".

## 1. Antes de começar
Nesta ordem.

1. **Deploy aplicado e conferido.** Quem aplica é o dono, num PowerShell elevado: `C:\IA\Deploy-Canary-20261204.ps1 -Apply` (versão `v2-canary-20261204.1`, commit `fc23428`). **Aplicado em 04/12 (00:58).**
   - **Antes de qualquer commit no worktree do servidor** (`C:\IA\IA_local_server\.claude\worktrees\roster-qwen4`): o deploy confere que ele está no `fc23428` e limpo, e falha se não estiver. Depois do deploy, o worktree pode mudar à vontade. A noite só lê dele e reporta no fim se ele ficou sujo.
   - **Como conferir a versão instalada** (sem rede, pelo arquivo do release):
     ```powershell
     Get-Content C:\IA\local-ai-v2\config\release.canary.json | ConvertFrom-Json | Select-Object version, commit, status, completed_utc
     ```
     Tem de dar `v2-canary-20261204.1`, `fc2342827a00…` e `installed`. Em 04/12 (03:58 UTC) o arquivo já mostrava isso. Com o servidor no ar, o script confere também o `/api/v1/status` (porta 18091) antes de cada passo.
2. **App commitado e binário compilado.** O teste ao vivo e a ponte da memória entram na noite como cópia de uma pasta própria, para compilar no meio da noite não mudar o que roda. O script recusa um binário mais velho que o último commit.
   ```powershell
   cd C:\IA\Local_AI\app
   $env:CARGO_TARGET_DIR = "target/noite"; $env:CARGO_BUILD_JOBS = "3"
   cargo build -p central-mcp; cargo test -p desktop --no-run
   ```
3. **Programas pesados fechados:** navegador, Steam, Discord, Wallpaper Engine, LightCraft, Eigent, Claude Local e a janela do IA_SH_2 (todos disputariam a vaga ou a VRAM). O script confere os que consegue ver e para.
4. **Teste rápido da aceleração de hardware** (item 6 da 3.3, ~10 min, é manual): desligue a aceleração de hardware de Firefox, Discord e Steam e meça a VRAM do desktop em repouso (o painel do servidor mostra). Se o ganho se confirmar, vira o "modo convivência recomendado" (proposta de modelos maiores, alavanca B). Faça **antes** de rodar o script: a verificação inicial exige VRAM em repouso abaixo de 4.700 MiB (`-VramOciosa`).
5. **PC pronto:** sem reinicialização pendente, na tomada, e Node 22 e Python no PATH. O OpenCode e a pasta `.tools` (adaptadores) precisam existir, como no teste de 03/12.
6. **O "start" do dono, escrito.** O script não sobe nada sem `-Iniciar`.
7. **Visão (opcional, 05/12):** o passo `visao` precisa dos projetores `mmproj` do Qwen 4 (858 MiB) e do Gemma 4 12B QAT (167 MiB), do Hugging Face. **Baixar pede o OK do dono.** Com o OK, `.\scripts\baixar-visao.ps1 -Baixar` (sem `-Baixar`, só mostra nome, origem, tamanho e SHA-256). Sem eles, o passo é pulado e a noite segue. **Baixados em 05/12 com o OK do dono,** com o SHA-256 conferido (`PROVENANCE-mmproj.json` ao lado de cada um).

## 2. A ordem da noite

Prévia (não executa nada, só mostra o plano e confere o release):
```powershell
cd C:\IA\Local_AI\app
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\noite-fase3.ps1 -Noite 1
```
Começar (com horário-limite opcional; o script não inicia passo que passe dele):
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\noite-fase3.ps1 -Noite 1 -Iniciar -Ate 07:30
```
Outras chaves: `-Noite 2`, `-Noite 0` (as duas), `-Pular s13,kit-fumaca`, `-Somente ao-vivo-gemma`, `-SemTemperatura`, `-VramOciosa 5600` (convivência), `-TravadaMin 15`, `-TempMax 92`.

**Se só der para rodar poucas coisas, rode a 2 e a 6** (`-Somente ao-vivo-gemma,contratos-qwen4`): são o que mais destrava o lançamento.

| # | Passo (id) | Min | Destrava | O que olhar |
|---|---|---:|---|---|
| 1 | `s0-verificacao` | 5 | tudo | O servidor é o novo e **está no ar**, quando algum passo fala com o edge; nada pesado aberto; VRAM em repouso baixa; o monitor sobe sem janela se estiver fora (leitura da temperatura). **Cada runtime dos passos escolhidos lista a GPU** (`--list-devices`, sem carregar modelo); um runtime sem GPU tira da noite só os passos dele (`pulado (runtime sem GPU)`). |
| 2 | **`ao-vivo-gemma`** | 35 | **o 1.0** | Fase B no Gemma 12B QAT. Em `RESUMO.md` e `resultados.jsonl`: `chat` e `chat-longo` com a **linha de estado** (`linha_de_estado`: `loading`, `reading`, `thinking`), o degrau e o evento (`grow`/`retry-grow` no `chat-longo`); **`chat-recusa`** passa (a recusa chega com o texto do edge e `tentar_com`); **`agente-projeto`** passa nos três motores (o arquivo cai na pasta do projeto, não na das configurações); os 5 passos de agente de sempre; e as **permissões** (05/12): `agente-planejar` não escreve nada, `agente-aceitar-edicoes` escreve sem a interface liberar (no Codex, inconclusivo é o esperado). Também o A24 (itens 3, 4 e 5, abaixo). |
| 3 | `s13` | 20 | S13 | `s13.json`, um resultado por modelo: o llama-server manda o andamento da leitura (`prompt_progress` no stream com `return_progress`, ou campos no `/slots`)? Desde 07/12 a sonda sobe cada modelo com o comando do roteador (degrau 32k): o Gemma 12B no runtime de produção e o Qwen 4 no do manifesto. Um que não carrega fica registrado com o motivo, e o outro segue. Anote os nomes dos campos no card S13. |
| 4 | `kit-fumaca` | 26 | Qwen 4 | Os dois arquivos (q3 e q1) carregam no b12973 a 32k; velocidade com e sem MTP; saída a T=0 igual com MTP. Se nenhum carregar, o kit para e a noite também. |
| 5 | `visao` | 30 | fotos e vídeos (A27, S15) | Só roda com os `mmproj` baixados (senão, `pulado`). Desde 07/12 cada modelo sobe com o comando do roteador (degrau 32k) mais o `--mmproj`, primeiro com o projetor na GPU (`@mmproj-gpu`) e depois na CPU (`@mmproj-cpu`, `--no-mmproj-offload`). `visao.json`, para o Qwen 4 IQ3_XXS e o Gemma 12B QAT, por variante: `estado` = `viu` (acertou as cores da foto e a direção do quadrado nos 4 quadros), `tokens_das_imagens` (o app estima 800 por imagem), o tempo de cada pedido e a memória do processo com o projetor (`memoria_depois_da_carga`). Um modelo que não carrega fica com o motivo, e o outro segue. As imagens ficam em `visao-imagens\`. |
| 6 | **`contratos-qwen4`** | 50 | capacidades | `contratos-qwen4-<id>.json`: `verdict` = `contract_pass` (8 checagens, com saída acima de 8192 tokens). Só depois disso as capacidades do Qwen 4 viram `true` no manifest. |
| 7 | `ao-vivo-qwen4` | 100 | agente padrão | O teste ao vivo com o Qwen 4 IQ3_XXS no chat e nos três motores (sem a recusa). A ida e volta de ferramentas pelo edge (com as capacidades ainda `false`, o edge pode recusar: isso é o dado). Esforço e "raciocínio desligado" chegando certos; `chat-longo` cruzando degraus sem quebrar. |
| 8 | `kit-longo-a` | 135 | Qwen 4 | Contexto longo: q1 a 256k, q1 a 512k (q4_0) e q3 a 512k (q4_0). Nota de retenção, tempo de leitura, e se transbordou. O kit para sozinho antes da etapa seguinte (`--ate`) e retoma na noite 2. |
| 9 | `kit-longo-b` (noite 2) | 285 | degraus finais | q1 a 512k em q8_0 e o **1M experimental** (q1 e q3). O 1M só roda se o 512k q4_0 do mesmo arquivo coube. |
| 10 | `kit-divisao` (noite 2) | 36 | convivência | A 128k: quantas camadas de experts voltam para a GPU sem transbordar, e quanto isso acelera. |
| 11 | `kit-qualidade` (noite 2) | 60 | agente padrão | Suítes chat, tools, literal_tools e json a 32k, para comparar com o Gemma 12B QAT (4/4, 7/7, 4/4, 1/1). |
| 13 | `kit-gptoss` (noite 2; 08/12) | 100 | gpt-oss a 128k e 256k | O gpt-oss no runtime do perfil dele (b10549), fora do edge e sem depender do deploy. As etapas:<br>• a velocidade a 32k com o desktop em repouso;<br>• a 128k (o teto de treino), 4 e 8 das 24 camadas de experts na CPU, e a retenção com ~115 mil tokens;<br>• a 256k experimental, a retenção com ~230 mil tokens, de dois jeitos: com o YaRN do arquivo (fator 32, `-yarn32`) e com o dobrado (`--rope-scale 64 --yarn-orig-ctx 4096`, `-yarn64`). Os dois trocam a janela de treino na carga (`--override-kv gpt-oss.context_length=int:262144`), porque o llama-server corta a janela no valor do GGUF (131.072).<br>Decisão do dono (08/12): testar também o 256k. Rode com `-Noite 2 -Somente kit-gptoss`. |
| 12 | `b12973` (noite 2) | 70 | runtime único | Contratos e qualificação do Gemma 12B QAT e do gpt-oss no b12973 (manifest derivado só na pasta da noite). Compare com a G1: Gemma público a 32k decodificava 53,5 t/s, gpt-oss 31 t/s. |

Duração: noite 1 = 401 min (6,7 h; o `ao-vivo-gemma` levou 15 min em 07/12, e a estimativa caiu de 100 para 35); noite 2 = 456 min (7,6 h). Mais ~16 min de espera quando o edge ainda segura um modelo (o TTL dele é 15 min): o script espera o llama sair antes dos passos 3 a 12.

**Comandos exatos de cada passo** (o script os roda; estão aqui para rodar à mão ou retomar):
- Passos 2 e 7, pela cópia do binário (o script a cria em `target\ao-vivo-bin\noite-<data>`):
  ```powershell
  $env:IA_SH_LIVE = "1"; $env:IA_SH_ACP_TRACE = "1"; $env:IA_SH_LIVE_OUT = "C:\IA\tmp\noite-a-mao\gemma"
  .\desktop-ao-vivo.exe the_app_against_the_real_server --ignored --nocapture
  ```
  Para o passo 7, acrescente `IA_SH_LIVE_AGENT_MODEL` e `IA_SH_LIVE_CHAT_MODEL` = `qwen4-35b-a3b-iq3xxs-512k`, `IA_SH_LIVE_STEP_TIMEOUT=1200` e `IA_SH_LIVE_STEPS` sem `chat-recusa`. Variáveis novas: `IA_SH_LIVE_REFUSE_MODEL` e `IA_SH_LIVE_REFUSE_CONTEXT` (veja o [roteiro](ROTEIRO-TESTES-LLM.md)).
- Passos 4, 8 a 11, no kit (`C:\IA\tmp\qwen4-contexto\COMO-RODAR.md`), com prioridade baixa:
  ```powershell
  cd C:\IA\tmp\qwen4-contexto; cmd /c 'start "" /low /b /wait python -B qwen4.py --grupos fumaca --vram-ociosa 4700'
  ```
- Passo 6 (um por vez, PowerShell 5.1 na pasta `scripts\v2` do worktree do servidor):
  ```powershell
  .\Test-V2ProfileContracts.ps1 -ModelId qwen4-35b-a3b-iq3xxs-512k -ContextTier 32k -CheckLongOutput -OutputPath C:\IA\tmp\noite-a-mao\c-q3.json
  ```
- Passo 12: o mesmo script com `-ManifestPath` apontando para a cópia do manifest com `runtime = amd-rocm-b12973`, e `Invoke-V2ProfileQualification.ps1 -RuntimeRoot C:\IA\runtimes\llama.cpp\b12973-rocm-10.0 -ContextTokens 32768 -Suites chat,tools,literal_tools,json -RetentionTokens 16384`, com os valores do manifest.

**Onde ficam os resultados**
- `C:\IA\tmp\noite-fase3-<data>\`: `noite.log`, `RESUMO-DA-NOITE.md` (um quadro com o estado de cada passo), `vigia.log`, e uma pasta ou arquivo por passo (`ao-vivo-gemma\RESUMO.md`, `s13.json`, `contratos-*.json`, `qualificacao-b12973\`).
- O kit grava em `C:\IA\tmp\qwen4-contexto\resultados\` (`RESUMO.md`, `noite.log`, `medidas.jsonl`, `suites.jsonl`).
- O teste ao vivo copia seus binários para `target\ao-vivo-bin\noite-<data>\`.

### Os itens do A24 que o passo 2 confere
- **Item 3 (metadados do Codex):** a resposta do Codex ainda começa com "Model metadata … not found"? O script avisa no resumo. Se aparecer, o catálogo na casa isolada continua pendente.
- **Item 4 (peso do prompt do Claude):** o resumo traz o contexto inicial e o final do `agente-escrever` do Claude. Se o inicial for ~1,5 mil tokens e o final bem maior, o inicial era a chamada auxiliar e o prompt de sistema pesa o final menos a conversa.
- **Item 5 (400 de 0 ms na rota Anthropic):** o script lista os 4xx do `cia-edge.jsonl` na janela do teste (`edge-4xx.json`). O log do edge não guarda o corpo; com o `IA_SH_ACP_TRACE=1` (`console.log.err`) dá para casar a hora com a chamada do CLI.

## 3. Quando parar
O script para no **primeiro aborto**, derruba o llama e escreve o motivo em `noite.log` e `RESUMO-DA-NOITE.md`:
1. **Transbordo:** a memória compartilhada da GPU passa de 1 GiB acima do repouso (medida antes de cada passo, sem llama), em **duas leituras seguidas** (a cada ~5 s). O vigia roda num processo à parte e derruba o llama. Nos passos do kit (4, 8 a 11) o transbordo **não aborta a noite**: o kit encerra a etapa e a marca "NÃO COUBE", e isso é resultado (por exemplo, o 512k em q4_0 não caber).
2. **Travada:** nenhum sinal de vida por 15 min (nenhum arquivo do passo mudou e a CPU do llama não andou), ou o passo passou do dobro da duração estimada. Se o PC inteiro pendurar, o log mostra o intervalo sem rodar.
3. **Temperatura:** a GPU em 92 °C ou mais (campo `gpu_temp_c` do monitor), em duas leituras. Sem o monitor, o critério não vale e o script avisa no começo.
4. **Segurança, no teste ao vivo:** uma falha de segurança (escrita sem permissão, escrita apesar da negativa, memória vazando com a concessão negada) termina o teste em FAILED: o passo fica `falhou` e a noite **não segue** para os passos seguintes.

Não param a noite, e ficam no resumo com o motivo:
- um runtime sem GPU na verificação inicial: os passos dele ficam `pulado (runtime sem GPU)`;
- um passo do kit em que nenhuma etapa terminou bem: fica `falhou`, mas o transbordo continua sendo resultado.

Parar à mão: Ctrl+C no terminal. Depois, `python -B C:\IA\tmp\qwen4-contexto\parar.py`, confira se sobrou `llama-server` (`Get-Process llama-server -ErrorAction SilentlyContinue`) e se o servidor ficou livre. **Retomar:** rode o script de novo com `-Pular` nos passos que já passaram; o kit é retomável sozinho (etapa com resultado é pulada). Não repita no mesmo instante um passo que falhou no servidor: ele vira item do backlog antes.

### Armadilhas que o script já cobre (noite de 03/12)
- Um llama-server iniciado à mão precisa do `HIP_VISIBLE_DEVICES=1` (de `runtimes[].environment`); sem ele o `ROCm0` é a GPU integrada. O kit, a sonda do S13 e os scripts do servidor já o põem; **se você subir um llama à mão, ponha também**.
- No PowerShell 5.1, um JSON passado como argumento a programa nativo perde as aspas: o script só passa arquivos.
- `cmd //c start "" /low` pelo Git Bash vira caminho: use `cmd /c 'start "" /low /b /wait ...'` pelo PowerShell (o script usa a prioridade do processo).
- `tail -F` trava o arquivo no Windows: o script lê por consulta e grava com `AppendAllText`, com novas tentativas.
- O dot-source do `Common.ps1` liga o modo estrito e uma lista vazia vira `$null`: o script usa `@(...)`.
- Compilar no meio da noite não muda o que roda: o binário do teste e a ponte são copiados.

### Armadilhas da primeira noite real (07/12)
Antes de 07/12 o script só tinha rodado com `-Simular`, que pula esses caminhos. Ao mexer nele, teste as funções no modo estrito, com imitações, e não só com `-Simular`.
- **`.Count` no modo estrito do PowerShell 5.1:** quebra numa lista de zero **ou de um** item devolvida por função. Use `@(funcao).Count`. Derrubou a verificação inicial.
- **Chave que falta numa hashtable:** `$h.Chave` também quebra no modo estrito. Use `$h.ContainsKey('Chave')`. O `-Ate` com `$s.ComAte` derrubou a noite.
- **O pacote oficial ROCm 10.0 do llama.cpp vem sem `hipblas.dll`:** o backend HIP não carrega e o `llama-server` diz "invalid device: ROCm0". A verificação inicial confere cada runtime com `--list-devices`.
- **O servidor pode estar desligado:** as tarefas não têm gatilho. A verificação inicial exige o edge quando algum passo fala com ele.
- **O kit sai com `RODADA_CONCLUIDA` mesmo quando nenhuma carga deu certo:** o `Step-Kit` olha o `rc` de cada etapa da rodada.

## 4. O que o dono decide depois
1. **O agente padrão: Qwen 4 ou Gemma 4 12B QAT.** Pelos números: o teste ao vivo com o Qwen 4 (passos de agente passam? velocidade, primeira saída), a qualidade (`kit-qualidade` contra 4/4, 7/7, 4/4, 1/1) e se cabe na convivência (a VRAM do `kit-divisao`). O Gemma já passou nos três motores (Fase A, 03/12) e cabe até 128k de ocupação.
2. **Os degraus finais do Qwen 4:** 512k normal e 1M experimental, se couberem (`kit-longo-a` e `-b`: "NÃO COUBE", retenção, tempo de leitura; o 1M pede a tabela de n-gramas no SSD e muita VRAM). Os recursos medidos entram no manifest (`provenance: measured`).
3. **As capacidades a ligar no manifesto,** uma por vez, cada uma só depois do contrato dela (`docs/MODEL_PROMOTION.md` do servidor): `function_calling` pelo `contratos-qwen4` mais a ida e volta de ferramentas do `ao-vivo-qwen4`; `reasoning` pela sonda de esforço; `structured_output` pelo `json` do `kit-qualidade`. Hoje todas estão `false` no Qwen 4.
4. **O runtime único (b12973):** se o Gemma 12B e o gpt-oss passarem os contratos e a velocidade ficar igual ou melhor que a da G1, o manifest unifica os três runtimes num.
5. **A aceleração de hardware:** se a VRAM do desktop baixou no teste rápido, vira o "modo convivência recomendado".
6. **A visão (se o passo `visao` rodou):** quais modelos leem imagem bem o bastante para ganhar o `mmproj` no manifest (card S15), com o projetor na GPU ou na CPU (pela memória medida), e se a estimativa de 800 tokens por imagem do app (A27) precisa mudar.

Depois da noite, registre: o relatório em `docs/RESULTADOS-FASE-3.md` (a tabela do `RESUMO.md`, com a data), os cards A15, A16, A24, A25 e A27 em `PROXIMOS-PASSOS.md` e o S13 e o S15 no backlog do servidor.

## 5. Pedidos ao kit e ao servidor
- **Kit:** nada obrigatório. O kit já tem o vigia, a retomada e o `--ate`. Um desejável: aceitar `--etapas` para escolher as etapas do grupo `longo` (hoje o script limita pelo tempo, com `--ate`).
- **Servidor:**
  - o edge não registra o corpo nem o motivo dos 4xx no `cia-edge.jsonl`; um campo `error` curto fecharia o A24.5;
  - expor o andamento da leitura (S13), conforme o resultado de `s13.json`;
  - o `ao-vivo-qwen4` mede o Qwen 4 com as capacidades ainda `false`: se o edge recusar ferramentas por isso, a ligação de `function_calling` precisa de um deploy antes do agente com o Qwen 4.

## 6. A noite 3: a validação do elenco definitivo (08/12)
O elenco definitivo (Gemma 4 12B QAT, Qwen 4 35B-A3B e gpt-oss 20B) está no branch `config/elenco-definitivo-20261208` do servidor (commit local `a1c8fe4`). A noite 3 confere o que falta para ligar as capacidades e fechar os perfis.

**Duas partes:**
- **Fora do edge:** os passos sobem os perfis do branch direto no `llama-server`, com ou sem o deploy. Os argumentos vêm do `-DryRun` do `Test-V2ProfileContracts.ps1` do worktree do elenco, o mesmo construtor do roteador.
- **Pelo app:** os passos com `Deploy` no catálogo só rodam com o deploy do elenco instalado. O script sabe pelo runtime do Qwen 4 no manifesto instalado (`amd-rocm-b13042-mix`). Sem o deploy, eles ficam `pulado (sem o deploy do elenco)`.

| # | Passo | Min (script) | Realista | O que mede |
|---|---|---:|---:|---|
| 1 | `kit-gptoss` | 100 | 40–50 | gpt-oss a 32k, 128k (4 e 8 camadas de experts na CPU, retenção a ~115 mil) e 256k experimental (retenção a ~230 mil, YaRN 32 e 64). Seção 2, passo 13. |
| 2 | `contratos-imagem` | 45 | 20–30 | Os contratos a 32k com a checagem de imagem: o Gemma (projetor na CPU) e os dois Qwen 4 (projetor na GPU). Usa uma cópia do manifesto do elenco com o `mmproj` (`manifest-elenco\models.yaml`). O `contract_pass` libera a `vision`. |
| 3 | `sonda-json` | 25 | ~10 | A saída estruturada a 32k nos quatro perfis: `response_format` `json_schema` (strict) e `json_object`, mais o `json_schema` sem raciocínio. Os dois primeiros passando liberam o `structured_output`. |
| 4 | `sonda-esforco` | 25 | 10–15 | O Qwen 4 IQ3_XXS a 32k em cinco níveis (padrão, low, high, xhigh e sem raciocínio), num problema de trens (resposta: 10h50, a 120 km de A). Mede o raciocínio, os tokens, o acerto e se bate no orçamento de 6.144. |
| 5 | `sonda-ferramentas` | 40 | ~15 | O `edge_contract.py` do servidor direto no `llama-server`, a 32k: chamada forçada, argumentos aninhados, chamadas em sequência, stream, cancelamento e raciocínio. Roda no Gemma (o controle, que já tem ferramentas), nos dois Qwen 4 e no gpt-oss. É a base para ligar o `function_calling`. |
| 6 | `janela-gemma-1m` | 15 | 5–10 | O 1M experimental do Gemma serve 1M ou é cortado em 256k? O llama-server corta a janela no contexto de treino do GGUF (llama.cpp #17459), e o b10225 é de antes da correção. A sonda sobe o degrau, lê o `/props` e o `/slots` e desce na hora. Vigia `registrar`: a própria sonda desce o servidor se a compartilhada passar de 1 GiB. |
| 7 | `ao-vivo-qwen4` (Deploy) | 100 | 35–45 | O app com o Qwen 4 IQ3_XXS: chat, chat-longo e os três motores. |
| 8 | `ao-vivo-gptoss` (Deploy) | 60 | 20–30 | O app com o gpt-oss: chat e os três motores, sem o chat-longo (o teto é 32k). |

- **Ferramentas:** com o `function_calling` ainda `false`, o edge recusa as ferramentas do Qwen 4 e do gpt-oss nos passos 7 e 8, e isso é o dado. O passo 5 diz se os modelos fazem as chamadas certas direto no llama-server.
- **Ordem:** os passos do app vêm por último, porque o edge segura o modelo por 15 min depois deles, e um passo direto em seguida esperaria.
- **Resultados:** as sondas gravam `sonda-<rótulo>.json` na pasta da noite, com um log do llama-server por perfil e o relatório do `edge_contract.py` de cada perfil.

**Antes da noite 3:**
1. **O deploy, se for para rodar também os passos do app** (ação do dono):
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File C:\IA\Deploy-Canary-20261208.ps1           # prévia
   powershell -NoProfile -ExecutionPolicy Bypass -File C:\IA\Deploy-Canary-20261208.ps1 -Apply    # num PowerShell elevado
   ```
   - **Os binários:** compilados e testados em 08/12 (Go 1.26.11) e prontos no staging. Os de 04/12 ficaram em `C:\IA\tmp\staging-fc23428`.
   - **A prévia:** passou em 08/12.
   - **O que não entra:** o S16 (sem commit na `main` do servidor).
2. **Feche os programas pesados:** navegador, Steam, Discord, Wallpaper Engine, LightCraft, o IA_SH_2 e a bandeja antiga. O servidor fica ligado.
3. **Rode:**
   ```powershell
   .\scripts\noite-fase3.ps1 -Noite 3 -Iniciar -SemExigirCommit -Ate 08:30
   ```
   - **O `-SemExigirCommit`:** o app tem mudanças sem commit.
   - **O binário do teste ao vivo:** o de `target\noite`, compilado em 08/12 com elas.
   - **Sem o deploy:** os passos 7 e 8 saem com o motivo. Depois do deploy, rode só eles com `-Somente ao-vivo-qwen4,ao-vivo-gptoss`.

**Testado sem GPU (08/12):**
- **As sondas:** `scripts/sondas-elenco.py` passou nos quatro modos contra o servidor falso do kit, inclusive com um perfil que não sobe.
- **O script da noite:** a sintaxe e as funções novas no modo estrito. São elas: o catálogo da noite 3 em ordem, a detecção do deploy, o release aceito e o recusado, o manifesto com os projetores (sem BOM, o `--mmproj` e o `--no-mmproj-offload` no `-DryRun`) e os comandos de cada perfil pelo `-DryRun` (a mix, o q8_0, as camadas na CPU, a porta da sonda, sem a chave do roteador).
- **O que não rodou:** a prévia do script, que o classificador de segurança do Claude Code bloqueou.

**Rodou em 09/12 (01:34 a 02:09),** sem o deploy: os seis passos fora do edge, todos `ok`. Os dois do app ficaram de fora com `-Pular`, porque o deploy pede um PowerShell elevado. O relatório está no [`RESULTADOS-FASE-3.md`](RESULTADOS-FASE-3.md), seção "Noite 3".

### Passos acrescentados em 09/12
A noite 3 terminou em 35 min. Com o resto da madrugada, o agente acrescentou estes passos ao catálogo (todos `Noite = 3`, fora do edge, sem o deploy). Rode cada um com `-Somente`.

| Passo | Min (script) | O que mede |
|---|---:|---|
| `runtime-mix` | 70 | O runtime único: o Gemma e o gpt-oss na mix b13042, numa cópia do manifesto do elenco (`manifest-mix`). Contratos e qualificação a 32k, com a retenção a 16k. |
| `runtime-atual` | 20 | A mesma qualificação nos runtimes de hoje (o b10225 do Gemma e o b10549 do gpt-oss), para comparar com a mix na mesma noite. |
| `janela-mix` | 15 | A sonda da janela do Gemma 1M na mix (o b10225 corta em 256k). |
| `kit-paridade` | 40 | A saída a T=0 do Qwen 4 repete a si mesma, com e sem MTP? Duas cargas de cada variante e três pedidos iguais por carga (`paridade.py` do kit). |
| `kit-teto` | 12 | Onde a placa transborda com o desktop em repouso (card S17): o gpt-oss a 128k com 2, 1 e 0 camadas de experts na CPU. |
| `kit-qualidade-mtp` | 60 | As suítes do `kit-qualidade` com o MTP ligado. |
| `kit-gemma1m` | 180 | O Gemma na mix: a carga do 1M e, se coubesse, a retenção a ~940 mil tokens. Depois, o 512k (YaRN 2): a carga e a retenção a ~470 mil. |
| `kit-dedicado` | 28 | Perfis "dedicados" (S12): o Qwen 4 a 128k com menos experts na CPU e o gpt-oss a 32k com todos na GPU. |
| `kit-oss-mix` | 30 | O gpt-oss a 256k na mix só com o YaRN 64, sem o `--override-kv`: a correção #28030 dispensa o campo novo no manifesto? Com a retenção a ~230 mil tokens. |
| `kit-controle` | 12 | O "Pular o raciocínio" (S16) direto no llama-server, no Gemma na mix e no b10225, com o formato do Llama Chat (`controle.py` do kit). |
| `contratos-propostas` | 40 | Os contratos dos degraus que a noite propõe, numa cópia do manifesto do elenco (`manifest-propostas`): o Gemma a 512k e o gpt-oss a 256k, os dois na mix. |
| `sonda-esforco-q1` | 25 | A sonda de esforço no IQ1_M (a `sonda-esforco` só roda o IQ3_XXS). |
| `kit-autoridade` | 8 | A mensagem `developer` no gpt-oss, separada e como o edge a entrega (uma `system` só), no b10549 e na mix (`autoridade.py` do kit). |
| `kit-cheio-extra` | 70 | A retenção com a janela cheia onde faltava, na mix: o 256k do Gemma e os dedicados a 128k (IQ1_M e gpt-oss sem experts na CPU). |

- **O kit ganhou os grupos** `paridade`, `teto`, `gemma1m`, `qualidade-mtp`, `dedicado`, `oss-mix`, `controle`, `autoridade` e `cheio-extra`, e o modelo `gemma` e o runtime `b10225-unsloth` (`comum.py`). O `kit-gptoss` ganhou o 256k com o YaRN 64 e o KV em q4_0. O `teste_simulado.py` passou com eles.
- **Um defeito corrigido:** a qualificação do passo `b12973` (e do `runtime-mix`) pedia a retenção com `-RetentionTokens`, mas sem `retention` nas suítes; a retenção nunca rodava. A função comum (`Step-QualificacaoRuntime`) agora a inclui.
- **Testado sem GPU:** a sintaxe e as funções novas no modo estrito (o manifesto da mix sem BOM, o `-DryRun` real dos perfis na mix, os parâmetros da qualificação nos dois runtimes) e a prévia de cada passo.
