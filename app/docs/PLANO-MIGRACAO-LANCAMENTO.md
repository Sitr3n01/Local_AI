# Plano: migrar o IA Local para o IA_SH_2 e preparar o lançamento (04/12/2026)

Pedido do dono (04/12): "uma grande migração de atualização do IA local com nosso novo programa antes de testarmos os modelos". Este plano junta o que falta, a ordem, os fluxos de uso e as funcionalidades da versão 1.0. **Nada aqui foi decidido:** as decisões do dono estão na seção 8.

**Leitura do pedido:**
- **"Frontend novo"** é o IA_SH_2, com a interface Ahri, a bandeja e o painel do servidor.
- **"Backend novo"** é o servidor (`local-ai-provider`) na versão com degraus de contexto, fila FIFO, amostragem por modo, o roster de 04/12 e o runtime que roda o Qwen 4.
- **"Lançamento"** é a versão 1.0 instalada de verdade nesta máquina, como a porta de entrada do dia a dia. Se a ideia for publicar para outras pessoas, a decisão 1 muda o escopo.

## 1. Onde estamos

### O app (IA_SH_2)
- **Versão e git:**
  - versão 0.1.0;
  - 15 commits locais, **sem remoto**;
  - 42 arquivos sem commit (o trabalho de 02 a 04/12).
- **Pronto, contra o `mock-llm` e na prévia:**
  - chat e agente nos três motores;
  - memória com concessão;
  - conversas e projetos;
  - perfis por modelo;
  - painel e página do servidor;
  - bandeja com as ações do servidor;
  - fechar para a bandeja;
  - instância única.
- **Provado contra o servidor real (Fase A, 03/12):** chat 3/3 e agente com o Gemma 12B nos três motores.
- **Nunca visto no app Tauri:** boa parte da interface só foi conferida na prévia do navegador (veja 3.2, item 8).
- **Sem instalador:** o `bundle` está desligado no `tauri.conf.json`. O `scripts/empacotar.ps1` monta uma pasta `dist\`.
- **Sem início com o Windows:** quem sobe com o Windows é o `cia-tray` (chave `Run` "CIA Local AI v2 Canary").
- **Depende de peças de fora:**
  - Node.js no PATH (os adaptadores do Claude e do Codex rodam com `node`);
  - o OpenCode;
  - a pasta `.tools` (~1 GB de `node_modules`);
  - o `central-mcp.exe` ao lado do executável;
  - as duas credenciais que o servidor grava no Gerenciador de Credenciais.

### O servidor (IA Local)
- **Instalado:** só o canary `dfa7668` (27/11). As tarefas Edge e Router estão rodando, sem degraus nem amostragem por modo.
- **O monitor (`:18095`)** não sobe sozinho. Na Fase A ele estava fora do ar.
- **Branches locais não integrados:**
  - `feat/edge-gate-fifo`;
  - `config/roster-20261128`;
  - `feat/context-tiers-*`;
  - `feat/qualify-fixed-shaping` (S9);
  - `feat/monitor-ux`;
  - o do Eigent;
  - `feat/adaptive-inference`;
  - `feat/inkling2-mini-profile`.

  O push e os PRs esperam o OK do dono (S3).
- **O deploy da Fase B quebrou com a remoção de 04/12:** o manifest do `e4d19f6` cita modelos apagados.
- **O canary instalado lista 4 modelos sem arquivo:** Qwen 3.8 agent e deep, Qwen 3.6 e HauhauCS.
- **O roster novo não está no manifest:** os Gemma 12B, o gpt-oss e o Qwen 4. Também falta o runtime b12973, o único que carrega o Qwen 4.
- **Admissão estimada:** o edge admite pelo que o manifest estima e não pelo que está livre. Com o desktop ocupando 4,8 a 5,5 GiB, isso vira transbordo (achado 6 da Fase 3).

## 2. Arquitetura alvo

```mermaid
flowchart LR
    U["Você"] --> APP["IA_SH_2<br/>janela + bandeja<br/>(entrada única)"]
    APP -->|chat, agente| E["cia-edge<br/>dados :18090"]
    APP -->|status, ações| C["cia-edge controle :18091<br/>pipe de administração<br/>tarefas agendadas"]
    APP -->|snapshot| M["cia-monitor :18095<br/>(fonte de dados)"]
    APP --> MEM["memória pessoal<br/>conversas"]
    MOT["OpenCode, Claude, Codex<br/>(motores do app)"] --> E
    FORA["/opencode, /local,<br/>Claude Desktop, Codex,<br/>Eigent (R8)"] --> E
    E --> S["llama-swap"] --> L["llama-server b12973<br/>ROCm"]
```

- **O IA_SH_2 vira a entrada única:**
  - sobe com o Windows, minimizado na bandeja;
  - inicia o servidor;
  - carrega e troca modelos;
  - mostra o estado.

  O `cia-tray` sai da inicialização e fica só como auxiliar (o "Claude Local" do Claude Desktop), até essa função ser portada. Isso aposenta a ADR 0021 do servidor ("a bandeja é dona da inicialização") com uma ADR nova.
- **O `cia-monitor` vira fonte de dados:** o app lê o `/api/snapshot`. A página dele no navegador continua opcional. O monitor precisa subir junto com o servidor.
- **O que já funciona continua (R8):** `/opencode`, `/local` (`cia-local-inference`), o gateway do Claude, o perfil do Codex e o Eigent continuam falando com o edge como hoje.
- **Um runtime só, se a fase 3 confirmar:** o b12973 para todos os modelos. Hoje são três runtimes (b8407, a build da Unsloth 10225 e o b10549).

## 3. O que falta

As marcas dizem o tamanho: **[P]** pequeno, **[M]** médio, **[G]** grande. "GPU" pede o "start" do dono.

### 3.1 Servidor (backend novo)
| # | Item | Tamanho | Bloqueia o 1.0? |
|---|---|---|---|
| 1 | **Integrar os branches (S3)** e fazer o push: monitor-ux, Eigent, fila FIFO, roster, degraus, S9 | M | sim |
| 2 | **Roster de 04/12 no manifest:** os 9 ids removidos em `retired`; o runtime b12973 (`HIP_VISIBLE_DEVICES=1`); o Qwen 4 IQ3_XXS e IQ1_M com as capacidades desligadas; os recursos medidos da G1 nos Gemma 12B | M | sim |
| 3 | **Esforço do Qwen 4 no topo da requisição:** um `effort.via` novo no schema e o edge moldando assim. Sem isso, o llama.cpp responde 500 | P | sim, para o Qwen 4 |
| 4 | **Carga sob demanda:** `--lazy-mode on` e `--load-mode` no schema e no gerador (parte do S6). A tabela de n-gramas fica no SSD | P | sim, para o Qwen 4 |
| 5 | **Recusar em vez de transbordar (S12, parte 1):** admitir pela VRAM livre medida e devolver um motivo legível ("faltam 1,2 GiB; feche o navegador") | M | **sim**: é a maior causa de travadas |
| 6 | **Correções do edge (S4):** prontidão pelo modelo em serviço (P5), orçamento de VRAM sem modelo (P6), desligamento que não é crash (P15) | P | não |
| 7 | **Monitor e status (S5, S10):** quem ocupa a vaga, a fila, o degrau carregado e a recarga, que o app já sabe ler | P | não |
| 8 | **O monitor sobe com o servidor.** Em 04/12 passou à fase 2: o app sobe o `cia-monitor` sem janela, num job que fecha com ele | P | sim (o app depende dele para RAM e "cabe / não cabe") |
| 9 | **Catálogos dos clientes regenerados** (Codex, OpenCode, Claude Desktop) e o roster do Eigent sem o HauhauCS | P | sim |
| 10 | **Script de deploy novo** (prévia), que o dono aplica | P | sim |
| 11 | **Limpeza (L1):** runtimes antigos e zips, `state\staging` velho, `C:\IA\.git` (21 GiB de blobs) | M | não |

### 3.2 App (frontend novo)
| # | Item | Tamanho | Bloqueia o 1.0? |
|---|---|---|---|
| 1 | **Commit de tudo e um remoto** (privado) ou bundle de backup | P | sim |
| 2 | **Textos e demo ao roster novo:** a aba Modelos e agentes ainda cita "Qwen 3.8", "Inkling 2 Mini" e "Modelos pesados (27B)"; o `demo.rs` usa o Inkling | P | sim |
| 3 | **Diagnóstico e primeira abertura:** servidor instalado? tarefas? credenciais? Node? OpenCode? adaptadores? ponte? pasta de trabalho? Cada item com o conserto (comando ou botão). Hoje só existem avisos soltos | M | **sim** |
| 4 | **Leitura longa visível:** progresso da leitura do prompt (tokens lidos de N, tempo estimado) e cancelamento, no chat e no agente. Com 512k a 1M, a leitura leva de 15 min a 1 h, e hoje só aparecem os três pontos | M | **sim**, para o contexto longo |
| 5 | **"Não cabe agora" (A25):** mostrar a recusa do item 3.1-5 com o motivo e o que fechar, e o modo (convivência ou dedicado) | P | sim |
| 6 | **Achados da Fase 3 (A24):** o erro do Codex aparece como resposta; falta o catálogo de modelos do Codex na casa isolada; os 400 de 0 ms na rota Anthropic | M | sim (o 1 e o 2) |
| 7 | **Início com o Windows:** o app sobe minimizado na bandeja e, se o dono quiser, inicia o servidor. O `cia-tray` sai do `Run` | P | sim |
| 7b | **O monitor junto (veio da fase 1):** com o servidor no ar, o app sobe `cia-monitor.exe --environment canary`, sem `--open` e sem janela, num job que fecha com o app, se ninguém já serve a porta. Igual ao `OpenPanel` do `cia-tray` | P | sim |
| 7c | **"Não cabe agora" com o texto do edge:** a recusa `insufficient_vram_now` chega com os números e o que fechar, na carga pela bandeja e no chat. O app mostra o texto como veio, e o status traz `free_vram_gib`, `adapter_vram_gib` e o degrau que cabe | P | sim |
| 8 | **Conferência no app real:** o diálogo de pasta (A3), memória (A6/A20), conversas (A7), painel (A18), movimento (A19), barra de título (A20/A21), bandeja e uma ação de verdade (A22), projetos (A23), fechar para a bandeja e instância única | M | **sim** |
| 9 | **Instalador:** NSIS por usuário (sem administrador) com o `tauri-cli`, o `central-mcp` como `externalBin` e o `modelos.toml` como recurso. O `.tools` fica fora (decisão 5) | M | sim |
| 10 | **Versão 1.0.0 e atualização:** um `atualizar.ps1` que compila, instala e guarda a anterior para voltar, e um `CHANGELOG` | P | sim |
| 11 | **Adaptadores com versão presa:** `package-lock` no `.tools` e a versão conferida no diagnóstico. Uma atualização do `claude-agent-acp` ou do `codex-acp` pode quebrar os motores | P | sim |
| 12 | **Qwen 4 no app:** confirmar que os níveis de esforço (off, low, high, xhigh) e o "raciocínio desligado" vêm do bloco `cia` e aparecem certos, e que degraus de 512k e 1M não quebram o anel nem a poda do histórico | P | sim, para o Qwen 4 |

**Andamento da fase 2 (04/12, sem commit; o card A26 do backlog tem os detalhes):**
- **Feitos:** o 2, o 1 do 6 (o erro do Codex vira erro e não é gravado), o 7b e o 11 (o script de instalação existe, mas não rodou, porque baixa do npm).
- **Em parte, o 4:** a linha de estado na resposta mostra "Carregando o modelo · N%", "Lendo o contexto", "Pensando" e "Na fila", com o tempo e a dica de Esc depois de 30 s. Faltam os tokens lidos de N, que pedem o card S13 do servidor.
- **Novo, decisão do dono:** a pasta de trabalho por projeto, no cartão da página do projeto.
- **Feitos depois (04/12, decisões 2, 6 e 7):**
  - o 3 (diagnóstico), o 5 e o 7c ("Não cabe agora") e o 7 (início com o Windows e o servidor junto);
  - também, a pedido do dono, os projetos na barra lateral e nas configurações, e o botão da pasta no modo agente.
- **Feitos com subagentes (04/12, commits locais):** o 9 e o 10 (o `atualizar.ps1` funciona já; o NSIS espera o OK do download), o 12 contra o mock e a recusa no modo agente. A noite da fase 3 ficou pronta em `docs/NOITE-FASE3.md`.
- **Faltam:**
  - conferir o 3, o 5 e o 7 no Windows real, uma ação do dono;
  - o 2 do 6 (o catálogo do Codex), que vai para a fase 3;
  - o 8;
  - o NSIS do 9, quando vier o OK para baixar o `tauri-cli` e o NSIS;
  - o 12 com o Qwen 4 real, na fase 3.

### 3.3 Validação com GPU (depois das fases 1 e 2, com o "start")
1. **Fase B do roteiro:** o teste ao vivo do app contra o servidor novo (degraus, subida, amostragem, esforço).
2. **Kit do Qwen 4** (`C:\IA\tmp\qwen4-contexto`): fumaça, contexto longo (256k, 512k, 1M), divisão a 128k e suítes.
3. **Contratos do Qwen 4** (`Test-V2ProfileContracts.ps1`) e a ida e volta de ferramentas pelo edge. Só então as capacidades viram `true`.
4. **Agente com o Qwen 4** nos três motores, pelo teste ao vivo (`IA_SH_LIVE_AGENT_MODEL`).
5. **Gemma 12B e gpt-oss no b12973**, para unificar o runtime (contratos e velocidade, comparados com a G1).
6. **A VRAM do desktop:** o teste rápido da aceleração de hardware (proposta de modelos maiores, alavanca B).

## 4. Fluxos de uso (o que existe e o que falta)

**1. Instalar e abrir pela primeira vez**
- Instalador → o app abre → diagnóstico (servidor, credenciais, motores, ponte) → escolher a pasta de trabalho → pronto.
- **Existe:** o aviso "O servidor local não está rodando", o diálogo de pasta e o aviso de memória indisponível.
- **Falta:** o instalador (3.2-9) e o diagnóstico com conserto (3.2-3).

**2. Ligar o PC**
- O app sobe na bandeja. O servidor sobe junto (opção) ou pelo botão "Iniciar o servidor" da bandeja. O ícone mostra o estado.
- **Existe:** a bandeja com iniciar e encerrar.
- **Falta:**
  - o início com o Windows (3.2-7);
  - a opção de iniciar o servidor sozinho;
  - o monitor subindo junto (3.1-8).

**3. Chat**
- Escolher o modelo (ou o padrão) → escrever → fila ou carga → resposta, com velocidade e o anel de contexto.
- **Existe:** tudo, provado na Fase A.
- **Falta:**
  - a fila e a espera no próprio compositor (o edge já informa; hoje vão para a linha de avisos);
  - na leitura longa, os tokens lidos de N (3.2-4). A linha de estado já mostra a fase e o tempo.

**4. Agente**
- Escolher o motor e o modelo → pasta → pedido → permissões → concessão de memória → resultado. A sessão fecha depois de 15 min parada.
- **Existe:** tudo, provado com o Gemma 12B.
- **Falta:**
  - o catálogo do Codex (3.2-6). O erro do Codex já aparece como erro;
  - ver as ferramentas e permissões ao reabrir uma conversa antiga (depois do 1.0).

**5. Contexto longo (novo, com o Qwen 4)**
- O degrau automático sobe quando a conversa cresce. A leitura de centenas de milhares de tokens mostra o progresso e pode ser cancelada. Se o 1M não couber na convivência, o app diz o que fechar.
- **Existe:** os degraus, o anel e a subida (contra o falso).
- **Falta:** 3.1-3, 3.1-4, 3.1-5, 3.2-4, 3.2-5 e as medidas da fase 3.

**6. Servidor e modelos**
- Pela bandeja: carregar, trocar e descarregar, com o "cabe / não cabe" e o tempo. Pela janela: o painel só de leitura e a página completa.
- **Existe:** a interface e o backend, contra pipe falso.
- **Falta:** uma ação de verdade no Windows 11 (3.2-8) e o roster novo no servidor (3.1-2).

**7. Memória e projetos**
- Cadastrar quem você é, projetos e memórias; conversas dentro do projeto; o agente só lê com a sua concessão.
- **Existe:** tudo, contra o falso e na prévia.
- **Falta:** a conferência no app real (3.2-8).

**8. Quando algo dá errado**

| Situação | Hoje | Alvo |
|---|---|---|
| Servidor desligado | aviso + "Iniciar" na bandeja | idem, com o botão também na janela |
| Ocupado | aviso com quem ocupa e a fila | a fila e a espera no compositor |
| Não cabe | transborda e trava | recusa com o motivo e o que fechar |
| Credencial ausente | aviso | diagnóstico com o conserto |
| Motor não instalado | "motor não instalado" | diagnóstico com o comando |
| Contexto estourado | poda e repete uma vez | idem |
| Motor parado | proteção de 90 s | idem |

**9. Atualizar**
- **App:** `atualizar.ps1` (3.2-10).
- **Servidor:** script de deploy com prévia, que o dono aplica.

## 5. Funcionalidades

**Na versão 1.0:** tudo o que existe hoje, mais os itens "sim" das tabelas 3.1 e 3.2. Na interface entram três superfícies novas:
- o diagnóstico;
- o progresso da leitura longa;
- o "não cabe agora".

Pela regra do design (Ahri definida, só refino), elas entram nas superfícies que já existem: o diagnóstico em Configurações → Modelos e agentes, e os outros dois na linha de avisos e no estado do compositor. **O dono aprova onde cada uma fica.** O progresso da leitura já tem lugar (decisão de 04/12): a linha de estado na resposta.

**Depois do 1.0** (cada um vira card quando o dono pedir; nada de "Em breve" na interface):
- **Anexos e imagens:** entrou no 1.0 a pedido do dono (05/12). O app já manda fotos e quadros de vídeo no chat (card A27). Falta o servidor: o `mmproj` de cada modelo (o do Qwen 4 tem uns 0,9 GB) e a capacidade `vision` (card S15).
- **Conversas:** busca, fixar e exportar.
- **Agente:** "permitir nesta sessão", que faz o motor parar de perguntar; e ferramentas e permissões ao reabrir uma conversa.
- **Aviso do Windows** quando uma tarefa longa termina (útil com leituras de 1M).
- **Portar o "Claude Local"** do `cia-tray` para o app.
- **Eigent:** o patch de janela de contexto (S7), se ele continuar no fluxo.
- **Hermes:** adiado pelo dono.

## 6. Ordem da migração

**Fase 0: guardar o que existe** (sem GPU)

> **Andamento (04/12):**
> - **Itens 1 e 2 feitos:** cinco commits no `main` do app (`0a660f5`, `c55a9a5`, `d9700c3`, `ced1838` e o da documentação) e um bundle de backup em `C:\IA\backup\git\`.
> - **Verificação antes dos commits:** `fmt` limpo, `clippy` sem avisos e 418 testes no workspace, com 2 ignorados (o ao vivo e o do Hermes). Os commits intermediários não foram compilados um a um.
> - **Item 3:** o mapeamento mostrou que basta um PR no servidor (card S3 do backlog de lá). Ele espera o OK de push.

1. Commit do app em blocos temáticos:
   - conversas nos projetos (A23);
   - bandeja e instância única (A22);
   - sessões ociosas (A10);
   - correções da Fase 3;
   - roster de 04/12.
2. Remoto privado do app, ou um bundle de backup.
3. Servidor: integrar os branches (S3) e fazer o push, na ordem do backlog.

**Fase 1: backend novo** (sem GPU)

> **Andamento (04/12): feita, falta só aplicar.** Commit local `fc23428` no branch `feat/roster-qwen4-20261204` do servidor (worktree `.claude/worktrees/roster-qwen4`), sem push.
> - **Roster (3.1-2):**
>   - os 7 modelos apagados viraram `retired`;
>   - entrou o runtime `amd-rocm-b12973`;
>   - entrou o Qwen 4 IQ3_XXS e IQ1_M, com degraus de 32k a 512k e 1M experimental, KV q4_0, capacidades desligadas e recursos estimados;
>   - os degraus dos Gemma 12B que couberam na G1 ficaram com os números medidos.
> - **Esforço no topo (3.1-3) e carga sob demanda (3.1-4):** `effort.via: top_level`, `load_mode`, `lazy_mode` e `native_context_tokens`.
> - **Recusar em vez de transbordar (3.1-5):**
>   - o runtime declara o teto medido, `usable_vram_mib` = 12.990 MiB (o adaptador transborda perto de 12,7 GiB, não nos 13,0 que a proposta estimou);
>   - o edge só carrega se o degrau couber na VRAM livre medida na hora (com 0,5 GiB de folga) e, se não couber, recusa com os números e o que fechar;
>   - o status e a bandeja caem para o maior degrau que cabe;
>   - um modelo que já roda nunca é recusado;
>   - para desligar sem deploy: `CIA_EDGE_VRAM_ADMISSION=off`.
> - **Catálogos (3.1-9):** Codex e OpenCode regenerados; o perfil do Codex passa a usar o Gemma 4 12B QAT como agente.
> - **O monitor (3.1-8) foi para a fase 2:** o app sobe o `cia-monitor` sem janela, num job que fecha com ele, como a bandeja do servidor faz com `--open`. Assim o servidor não muda até a decisão 2.
> - **Verificação:**
>   - `go vet` e `go test ./...` passam;
>   - as 9 suítes de PowerShell da CI passam (manifest com 99 testes semânticos, geração com 37 testes de degrau, moldagem com 270 checagens);
>   - os 5 autotestes Python passam;
>   - 13 testes Go novos: 6 do esforço no topo, 7 da admissão pela VRAM.
> - **Deploy:** `C:\IA\Deploy-Canary-20261204.ps1` (versão `v2-canary-20261204.1`), com binários compilados do `fc23428`. Os binários anteriores ficaram em `C:\IA\tmp\staging-e4d19f6`. **Quem aplica é o dono**, num PowerShell elevado, com `-Apply`. Ele substitui o de 03/12.

1. Branch do roster de 04/12 sobre o topo integrado: os itens 3.1-2 a 3.1-5, 3.1-8 e 3.1-9.
2. `go test`, os scripts da CI e os binários.
3. Script de deploy canary, com prévia. **O dono aplica.**

**Fase 2: frontend pronto para instalar** (sem GPU, pode correr junto da fase 1)
1. Os itens 3.2-2 a 3.2-7 e 3.2-11, contra o `mock-llm`.
2. O instalador e a versão 1.0.0-rc (3.2-9, 3.2-10).
3. A conferência no app real (3.2-8), feita pelo dono ou por mim com o acesso de tela que ele liberar.

**Fase 3: validação com GPU** (com o "start", uma ou duas noites): a seção 3.3.

**Fase 4: lançamento**
1. Manifest com os recursos medidos e as capacidades que passaram. Os degraus finais do Qwen 4: 512k normal e 1M experimental, se couberem.
2. O agente padrão escolhido pelos números: Qwen 4 ou Gemma 4 12B QAT.
3. Deploy do servidor (canary e, se o dono quiser, Final) e o app 1.0.0 pelo instalador. O `cia-tray` sai da inicialização.
4. A limpeza (L1), um item por vez, com o OK do dono.
5. Documentação: um guia curto de uso e de problemas, o RUNBOOK do servidor, o `AGENTS.md` e a passagem.

## 7. Riscos
- **Qwen 4 no ROCm:** o suporte entrou ontem (b12969), e as atenções esparsa e linear podem estar lentas ou com defeito no HIP. **Plano B:** o build Vulkan (download com OK) ou o Gemma como padrão.
- **Leitura lenta com os experts na CPU:** 1M pode não ser usável de forma interativa. A interface precisa mostrar o progresso e deixar cancelar (3.2-4).
- **VRAM do desktop:** de 4,8 a 5,5 GiB é a maior restrição da convivência. As alavancas estão na proposta de modelos maiores.
- **Contrato entre o app e o servidor:** o app depende do snapshot do monitor, do pipe de administração, dos nomes das tarefas e das flags do `cia-tray`. Mudanças só podem acrescentar.
- **Até o deploy da fase 1,** o canary instalado oferece 4 modelos sem arquivo. Não escolha nenhum deles.
- **Disco C::** 110 GB livres. Um release Final copia os artefatos (~73 GB com o roster novo).

## 8. Decisões do dono
1. ~~"Lançamento" é o 1.0 para uso diário nesta máquina, ou publicar para outras pessoas?~~ **Decidido em 04/12: é para o PC do dono.** Fica fora do escopo: licença, instalador assinado e o servidor instalável sem o `C:\IA`. A fase 0 começou no mesmo dia. **Mudou em 07/12:** o dono pediu para publicar no GitHub, para mostrar em candidaturas a vagas. O app saiu como 1.0.0 em `Sitr3n01/IA_SH_2` (público), com a licença Apache-2.0 e o instalador NSIS sem assinatura. O servidor instalável sem o `C:\IA` continua fora do escopo.
2. ~~**O IA_SH_2 vira a entrada única** e o `cia-tray` sai da inicialização?~~ **Decidido em 04/12: sim.** A opção "Abrir o IA_SH_2 com o Windows" desabilita a bandeja antiga (falta a ADR no servidor).
3. **Canary ou Final no lançamento?** **Proposta:** canary até a fase 3 passar, e Final depois, se houver disco.
4. **Instalador:** NSIS por usuário com o `tauri-cli` (download), ou só a pasta do `empacotar.ps1`? **Proposta:** NSIS.
5. **Adaptadores (`.tools`, ~1 GB) e o Node:** dentro do instalador, ou fora, com o diagnóstico mostrando o comando? **Proposta:** fora, com a versão presa.
6. ~~**O servidor sobe junto com o app?**~~ **Decidido em 04/12:** opção ligada por padrão.
7. ~~**Onde ficam o diagnóstico e o "não cabe"** (seção 5)?~~ **Decidido em 04/12, depois de uma prévia:** o diagnóstico no topo de Configurações → Modelos e agentes, com uma linha no início quando algo falta. O "não cabe" fica na própria resposta, com o texto do edge e "Tentar com" o degrau que cabe. O progresso da leitura é a linha de estado na resposta.
8. ~~**Remoto do app:** GitHub privado ou só bundle local?~~ **Decidido em 07/12:** GitHub público, `Sitr3n01/IA_SH_2`, só com o `main` e as tags (o branch `codex/ahri-ui-preview-20261128` fica local).
9. **O Eigent continua no fluxo?** Se sim, troca o modelo dele e decide o patch S7.
10. ~~O push e os PRs do servidor (S3)~~ **Decidido em 04/12: tudo local antes.** A fase 1 parte do `e4d19f6` num branch local, com commits locais e sem push. O PR público fica para depois, quando o dono quiser.
