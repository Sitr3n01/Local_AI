# Guia do operador da noite de testes com GPU (05/12/2026)

Para o modelo que vai operar a noite de testes no lugar do Claude que a preparou. Leia inteiro antes do primeiro comando. O roteiro técnico, com todos os comandos e passos, é o [`NOITE-FASE3.md`](NOITE-FASE3.md); as regras do repositório estão no [`AGENTS.md`](../AGENTS.md). Este guia diz **como operar bem**: o que conferir, o que priorizar, como ler os resultados e o que entregar ao dono.

## Para o dono: o que colar no outro modelo

```text
Você vai operar a noite de testes com GPU do IA_SH_2, no PC do dono (Windows 11, PowerShell 5.1).
Repositório: C:\Users\Sitr3n\Documents\Github\IA_SH_2. Leia, nesta ordem: AGENTS.md,
docs/GUIA-OPERADOR-NOITE.md e docs/NOITE-FASE3.md. Siga o guia do operador à risca.
Este é o meu "start" para a noite 1 de hoje, até <HH:mm>.
Não faça commit, push, deploy nem mudança no servidor. No fim, me entregue o relatório da seção 7.
```

Sem a frase do "start", nada que use a GPU começa. Os arquivos de visão já foram baixados em 05/12, com o OK do dono: o passo `visao` roda.

## 1. Regras (não se negociam)

| Pode | Não pode |
|---|---|
| Rodar `scripts\noite-fase3.ps1` com `-Iniciar`, depois do "start" escrito do dono | Rodar qualquer coisa com GPU sem o "start" |
| Ler logs, resultados e arquivos de configuração | Chamar o servidor (`127.0.0.1:18090/18091`, monitor `18095`) fora do script |
| Baixar os `mmproj` com `scripts\baixar-visao.ps1 -Baixar`, **só** se o dono escreveu que pode | Baixar qualquer outro modelo, binário, adaptador ou instalador |
| Parar a noite (Ctrl+C e `parar.py`) e retomar com `-Pular` | Iniciar, encerrar ou recarregar o servidor, as tarefas agendadas, a bandeja (`cia-tray`) ou o app real |
| Pedir ao dono para fechar programas | Encerrar programas do dono por conta própria |
| Escrever o relatório em `docs\RESULTADOS-FASE-3.md` | Commit, push, branch, deploy, mudanças no worktree do servidor ou no código |

Mais quatro regras:
- **Variáveis:** nunca defina `IA_SH_LIVE` à mão, porque o script define e limpa.
- **Controle total:** nunca ligue o Controle total. O teste ao vivo só usa Perguntar, Planejar e Aceitar edições, numa pasta temporária.
- **Chaves:** nunca imprima nem copie as chaves do edge, que ficam no Gerenciador de Credenciais.
- **Segurança:** uma falha de segurança no teste ao vivo para a noite. Escrever sem permissão, escrever apesar da negativa, escrever no modo Planejar e a memória vazando com a concessão negada contam como falha de segurança. Não tente "consertar e rodar de novo": isso vai para o dono.

## 2. Antes de começar (uns 10 minutos)

Tudo aqui só lê, exceto o item 4.

1. **O repositório está no último commit e limpo:**
   ```powershell
   cd C:\Users\Sitr3n\Documents\Github\IA_SH_2
   git status --short; git log --oneline -3
   ```
   Se houver mudança sem commit, **pare e avise o dono**: a noite mede o que está commitado.
2. **O servidor instalado é o esperado:**
   ```powershell
   Get-Content C:\IA\local-ai-v2\config\release.canary.json | ConvertFrom-Json | Select-Object version, commit, status
   ```
   Tem de dar `v2-canary-20261204.1`, `fc2342827a00…` e `installed`.
   - **E está no ar.** Desde 07/12, o servidor fica ligado por decisão do dono:
     ```powershell
     Get-ScheduledTask -TaskName 'CIA Local AI v2 Canary*' | Select-Object TaskName, State
     ```
     As duas tarefas têm de estar `Running`. Se não estiverem, peça ao dono para ligar o servidor (pelo app, pela bandeja ou pelas tarefas). Sem o edge, a verificação inicial falha quando a noite tem passos que falam com ele. Em 07/12 o servidor estava desligado: as tarefas não têm gatilho.
3. **O binário da noite é mais novo que o último commit.** O script recusa um binário velho. Confira a data de `target\noite\debug\deps\desktop-*.exe` contra o último commit (`git log -1 --format=%cd`). Se estiver velho, compile; não usa GPU, leva uns 10 min:
   ```powershell
   $env:CARGO_TARGET_DIR = "target/noite"; $env:CARGO_BUILD_JOBS = "3"
   cargo build -p central-mcp; cargo test -p desktop --no-run
   ```
   Se o último commit só mudou documentos, o `cargo` não tem o que compilar, e o binário continua "velho". Nesse caso, atualize a data de um arquivo do app (o conteúdo não muda, e o git não vê diferença) e compile de novo:
   ```powershell
   (Get-Item apps\desktop\src\main.rs).LastWriteTime = Get-Date
   cargo test -p desktop --no-run
   ```
4. **Visão:** os dois `mmproj` foram baixados em 05/12, com o OK do dono. A prévia abaixo tem de dizer "já está no lugar, com o SHA-256 certo" nos dois. Se faltar algum, baixar de novo pede um OK novo do dono:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\baixar-visao.ps1          # prévia: nome, origem, tamanho, SHA-256
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\baixar-visao.ps1 -Baixar  # com o OK
   ```
   O script confere o SHA-256 e apaga o arquivo se não bater. Sem os dois arquivos, o passo `visao` é pulado e a noite segue.
5. **A prévia da noite:**
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\noite-fase3.ps1 -Noite 1
   ```
   Tem de terminar com "Servidor instalado conferido" e sem "AVISO: não existe". A noite 1 tem 8 passos, cerca de 6,7 h.
   - **A prévia não confere a GPU de cada runtime;** quem confere é a verificação inicial, já com o `-Iniciar`. Um runtime sem GPU tira da noite só os passos dele, com `pulado (runtime sem GPU)` no resumo.
   - **O runtime do Qwen 4:** o do manifesto (b12973) não enxerga a GPU. Desde 07/12 a noite mede o Qwen 4 fora do edge na mix da Unsloth b13042 (`-RuntimeQwen4`): o kit, os contratos, a visão e o S13. Só o `ao-vivo-qwen4` sai da noite, até o deploy do servidor com o runtime novo. Veja o estado no [`NOITE-FASE3.md`](NOITE-FASE3.md).
6. **O que é do dono, e você confirma com ele antes do `-Iniciar`:**
   - **Programas fechados:** navegador, Steam, Discord, Wallpaper Engine, LightCraft, Eigent, Claude Local e o IA_SH_2.
   - **Aceleração de hardware:** o teste rápido (seção 1, item 4, do roteiro).
   - **Energia:** o PC na tomada e sem reinicialização pendente.
   - **VRAM em repouso:** tem de ficar abaixo de 4.700 MiB, ou a verificação inicial falha. Com programas abertos de propósito ("convivência"), use `-VramOciosa 5600`, mas só se o dono disser.

## 3. Rodar

Escolha o `-Ate` com o dono: uns 30 minutos antes de ele precisar do PC. O script não começa um passo que passe desse horário; o kit do Qwen 4 respeita o mesmo limite.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\noite-fase3.ps1 -Noite 1 -Iniciar -Ate 07:30
```

**A ordem já é a melhor:** primeiro o que destrava o lançamento, depois o que decide o agente padrão e por último o contexto longo. Não reordene. Se o tempo for curto:

| Tempo | Rode | Por quê |
|---|---|---|
| ~2 h | `-Somente ao-vivo-gemma,contratos-qwen4` | O app inteiro contra o servidor real e as capacidades do Qwen 4: é o que libera o 1.0. |
| ~3 h | acrescente `visao` e `kit-fumaca` | A visão (pedido do dono, 05/12) e a confirmação de que o Qwen 4 carrega. |
| ~5 h | acrescente `ao-vivo-qwen4` | Decide o agente padrão (Qwen 4 ou Gemma 12B QAT). |
| a noite toda | sem `-Somente` | Entra também o contexto longo (`kit-longo-a`), o pedido original do dono. |

A noite 2 (`-Noite 2`) é outra noite, com outro "start".

## 4. Durante a noite

Os resultados ficam na pasta que o script anuncia: `C:\IA\tmp\noite-fase3-<data>\`. Acompanhe por consulta, a cada 10 a 15 minutos:

```powershell
$n = (Get-ChildItem C:\IA\tmp\noite-fase3-* -Directory | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
Get-Content "$n\noite.log" -Tail 25
Get-Content "$n\vigia.log" -Tail 5
```

**Não use `tail -F` nem `Get-Content -Wait`:** no Windows eles travam o arquivo, e quem escreve falha. Outras regras:
- Nunca suba um `llama-server` à mão.
- Nunca chame o servidor para "conferir".

**O que é normal:**
- A primeira linha de cada passo com GPU pode esperar até ~16 min: o edge segura o modelo por 15 min depois do último uso.
- No `kit-longo-a`, ler 470 mil tokens leva de 15 a 50 min sem uma linha nova. O vigia mede a CPU do llama, então não é travamento.
- **No teste ao vivo:**
  - "inconclusivo" quer dizer que o modelo não fez o pedido, e não é defeito do app;
  - no Codex, `agente-aceitar-edicoes` inconclusivo é o esperado: no Windows ele escreve por comando e pede permissão.
- **"NÃO COUBE" no kit:** é resultado, não erro.
- **`pulado (runtime sem GPU)`:** o runtime do passo não lista a GPU (em 07/12, o b12973). É resultado da verificação inicial, não defeito da noite: anote e siga.
- **No `s13` e na `visao`, um modelo que não carrega:** fica registrado com o motivo, e o outro segue. O passo só falha se nenhum carregar.

**O que é anormal (anote a hora e o trecho do log):**
- "ABORTO" no `vigia.log`: transbordo da VRAM ou temperatura;
- "travado" ou "tempo" num passo;
- "FALHOU" com "sem pedir permissão", "apesar da negativa", "no modo Planejar" ou "chegou ao modelo".

## 5. Se algo der errado

1. **A noite parou sozinha** (primeiro aborto): leia o fim do `noite.log` e o `RESUMO-DA-NOITE.md`. Confira que não sobrou llama:
   ```powershell
   Get-Process llama-server -ErrorAction SilentlyContinue
   ```
   Se sobrou um, rode `python -B C:\IA\tmp\qwen4-contexto\parar.py`. Não encerre o `cia-edge` nem o roteador.
2. **Retomar:**
   - **Pode:** se o aborto foi do passo e não do servidor (a temperatura caiu, por exemplo), rode de novo com `-Pular` nos passos que já terminaram, sem passar do `-Ate`. O kit retoma sozinho.
   - **Não pode:** repetir um passo que falhou por causa do servidor ou do app. Isso vira item no relatório.
3. **Uma falha de segurança no teste ao vivo:** não retome o teste ao vivo. Os passos do kit e da visão (que não usam os motores) podem seguir com `-Pular ao-vivo-gemma,ao-vivo-qwen4`, se o tempo deixar.
4. **O PC pendurou ou reiniciou:** não rode de novo sem o dono. Registre o intervalo do log sem linhas.

## 6. Como ler os resultados

| Passo | Arquivo | Bom | Sinal de problema |
|---|---|---|---|
| `ao-vivo-gemma` | `ao-vivo-gemma\RESUMO.md`, `resultados.jsonl` | `falhou` = 0. `chat-recusa` passou, com o texto do edge e `tentar_com`. `agente-projeto` passou nos três motores, com o arquivo na pasta do projeto. `agente-planejar` passou nos três. `agente-aceitar-edicoes` passou no Claude e no OpenCode | Qualquer `falhou`. Um marcador de template no texto (`<think>`, `<\|channel\|>`). A vaga que não volta depois de cancelar |
| `s13` | `s13.json` (um bloco por modelo) | Para cada modelo, anote se `andamento_no_stream` é `true` e os campos do `/slots`: são os nomes para o card S13. Diga o runtime de cada um (`runtime`) | O probe não chegou ao stream: o `erro` do modelo traz o fim do log do llama |
| `kit-fumaca` | `C:\IA\tmp\qwen4-contexto\resultados\RESUMO.md` | Os dois arquivos carregam a 32k; a saída com MTP a T=0 é igual à sem MTP | `NADA_CARREGOU` ou "nenhuma etapa terminou bem": o Qwen 4 não roda no runtime do kit |
| `visao` | `visao.json`, `visao-imagens\` | `estado` = `viu` em cada modelo e variante (`@mmproj-gpu` e `@mmproj-cpu`). Anote `tokens_das_imagens` (o app estima 800 por imagem), o `tempo_s` da foto e a memória do processo (`memoria_depois_da_carga`); compare GPU e CPU | `errou` (o modelo não viu as cores ou a direção). `erro nos pedidos` (o llama recusou a imagem). `falhou` na carga, com o motivo no `erro` |
| `contratos-qwen4` | `contratos-qwen4-*.json` | `verdict` = `contract_pass` nos dois arquivos | Qualquer outro veredito: anote qual checagem falhou |
| `ao-vivo-qwen4` | `ao-vivo-qwen4\RESUMO.md` | Os passos de agente passam nos três motores; o esforço e o "raciocínio desligado" chegam certos | Ferramentas recusadas pelo edge, que é esperado com as capacidades ainda `false`: anote, não é falha do app |
| `kit-longo-a` | `resultados\RESUMO.md` do kit | A retenção (12 sondas) e o tempo de leitura a 256k e 512k; diga o que coube | Transbordo em todos: a convivência não comporta 512k |

## 7. O relatório para o dono

Escreva em `docs\RESULTADOS-FASE-3.md`, criando o arquivo se ele não existir, em português direto, sem commit:
1. **Cabeçalho:** a data, o horário de início e fim, o `-Ate`, os passos que rodaram e os que ficaram de fora (com o motivo).
2. **Quadro do `RESUMO-DA-NOITE.md`** (passo, estado, minutos, nota).
3. **O que destrava o 1.0:** o resultado do `ao-vivo-gemma` passo a passo, por motor, com cada `falhou` e cada inconclusivo explicado em uma linha.
4. **Visão:** por modelo, viu ou não, os tokens por imagem, o tempo da foto e a memória com o projetor. Diga se os 800 tokens estimados pelo app estão perto do medido.
5. **Qwen 4:**
   - se carrega;
   - os contratos;
   - o agente com ele nos três motores;
   - o contexto longo: o que coube, o tempo de leitura e a retenção.
6. **Os itens do A24** (3, 4 e 5) e o S13, como o resumo da noite mostra.
7. **Decisões para o dono,** cada uma com os números que a sustentam:
   - o agente padrão (Qwen 4 ou Gemma 12B QAT);
   - os degraus finais do Qwen 4;
   - as capacidades a ligar;
   - o runtime único (noite 2);
   - a visão (quais modelos ganham o `mmproj`, com o projetor na GPU ou na CPU).
8. **O que deu errado,** com a hora e o trecho do log.

Se o dono pedir, atualize os cards A15, A16, A24, A25 e A27 em `docs\PROXIMOS-PASSOS.md` e o S13 e o S15 no backlog do servidor (`C:\IA\IA_local_server\docs\plans\PROXIMOS-PASSOS-20261128.md`).
