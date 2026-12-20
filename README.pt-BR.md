<p align="center">
  <img src="app/apps/desktop/icons/icon.png" width="112" alt="O ícone do app Local AI">
</p>

# Local AI

**[English](README.md)** · **Português (Brasil)**

**Uma pilha de IA local para Windows: um servidor de inferência só em loopback e um app desktop que reúnem modelos locais, agentes de código e uma memória pessoal com consentimento numa janela só, sem que código, prompts ou credenciais saiam da máquina.**

[![server-ci](https://github.com/Sitr3n01/Local_AI/actions/workflows/server-ci.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/server-ci.yml)
[![app-ci](https://github.com/Sitr3n01/Local_AI/actions/workflows/app-ci.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/app-ci.yml)
[![CodeQL](https://github.com/Sitr3n01/Local_AI/actions/workflows/codeql.yml/badge.svg)](https://github.com/Sitr3n01/Local_AI/actions/workflows/codeql.yml)
[![Versão do servidor](https://img.shields.io/github/v/release/Sitr3n01/Local_AI?include_prereleases&sort=semver&label=vers%C3%A3o%20do%20servidor)](https://github.com/Sitr3n01/Local_AI/releases)
[![Go](https://img.shields.io/badge/Go-1.26-00ADD8?logo=go&logoColor=white)](server/go.mod)
[![Rust](https://img.shields.io/badge/Rust-edition_2024-000000?logo=rust)](app/Cargo.toml)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](app/apps/desktop/tauri.conf.json)
[![Licença](https://img.shields.io/badge/licen%C3%A7a-Apache--2.0-blue)](LICENSE)
[![Plataforma](https://img.shields.io/badge/plataforma-Windows%2011%20%7C%20AMD%20ROCm-0078D6?logo=windows)](#hardware)

<p align="center">
  <img src="docs/images/hero.png" width="880" alt="O Local AI no modo agente, tema escuro: o agente pede permissão para rodar cargo test --workspace, com Negar, Permitir nesta sessão e Permitir uma vez no compositor, e o painel do servidor à direita mostra o modelo carregado, VRAM, RAM física, memória virtual, GPU, CPU, velocidade, temperatura, energia, memória compartilhada e disco, e um modelo recusado por falta de RAM física">
  <br>
  <sub>O modo agente, tema escuro: o agente pergunta antes de rodar um comando, e o painel do servidor mostra o que o modelo local está usando. Dados de demonstração.</sub>
</p>

## O problema

Harnesses de código como Codex, Claude Code e OpenCode mandam os prompts para um provedor na nuvem, e um prompt raramente é só uma pergunta. Ele leva código-fonte, árvores de arquivos, a estrutura das pastas e os esquemas das ferramentas.

Apontar esses harnesses para um modelo local parece trivial: basta expor um endpoint compatível com a OpenAI e trocar a base URL. Feito sem cuidado, esse proxy traz de volta, em silêncio, todos os riscos que devia eliminar:

- ele **repassa o token do cliente** para cima, porque proxies copiam os cabeçalhos por padrão;
- ele **cai para a nuvem** quando o modelo local dá erro, e a falha vira exfiltração sem ninguém perceber;
- ele **grava o corpo das requisições** em log para depuração, e prompts e credenciais vão parar em texto puro no disco;
- ele **escuta em `0.0.0.0`**, e qualquer aparelho da rede alcança a API de inferência.

O servidor deste repositório é a versão cuidadosa desse proxy. Cada uma dessas quatro falhas é um invariante testado e aplicado aqui, a terceira porque aconteceu de verdade no protótipo v1, e o [incidente está documentado abertamente](server/incident-reports/2026-07-20-panel-zstd-credential-exposure.md).

E rodar modelos localmente é a parte fácil. Difícil é conviver com eles todo dia: uma interface de chat aqui, três CLIs de agente ali, cada uma com a sua configuração e a sua ideia de permissão, todas disputando uma GPU. Entregue as suas notas a um agente e ele lê tudo, o tempo todo. O app é a frente para isso: uma janela, uma vaga na GPU, permissões que falham fechadas e uma memória que os agentes só leem com o seu consentimento.

## O que é

Duas partes num repositório só, feitas para funcionar juntas:

| Parte | O que faz | Onde |
|---|---|---|
| **Servidor** | Um plano de controle em Go na frente do `llama.cpp`: autenticação, validação, admissão por RAM, commit e VRAM, uma fila FIFO, adaptação de protocolo (OpenAI Chat, Responses e Anthropic Messages), supervisão e um monitor no navegador. Só um plano de inferência e admissão: sem histórico de conversa, sem guardar prompts, sem caminho para nuvem nenhuma. | [`server/`](server/) |
| **App** | Um app desktop em Rust (Tauri 2): o chat pelo Llama Chat, agentes de código (OpenCode, Claude Agent, Codex) pelo Agent Client Protocol, uma memória pessoal em SQLite que os agentes só leem com o seu consentimento, e a única bandeja, que carrega modelos e liga ou desliga o servidor. | [`app/`](app/) |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/architecture-dark.svg">
    <img src="docs/images/architecture-light.svg" alt="Arquitetura. Dentro do app Local AI, que dá ao chat e ao agente uma vaga só de GPU, em ordem de chegada: a bandeja e o painel do servidor, o Llama Chat, os agentes por ACP (OpenCode, Claude Agent, Codex) e a memória pessoal em SQLite com FTS5 e auditoria. O app e os outros clientes (Codex, OpenCode, Claude Local, um agente na nuvem com o cia-mcp-inference) só chegam ao servidor por 127.0.0.1: chat, agentes e clientes chamam o cia-edge na porta 18090, que passa o pedido ao llama-swap na 19292 e ao llama-server no ROCm. A bandeja carrega, troca e descarrega modelos pela porta de controle 18091 e pelo pipe de administração do cia-edge, e lê o cia-monitor na 18095; o cia-mcp e o cia-monitor usam a mesma porta de controle. Os agentes só chegam à memória pelo central-mcp, uma ponte só de leitura iniciada por MCP via stdio, que pergunta a você a cada leitura por um named pipe. Os modelos vêm do Unsloth por um portão de promoção, e o llama-server só carrega pesos GGUF qualificados. O cia-supervisor contém os serviços e os reinicia com espera crescente; as chaves ficam no Gerenciador de Credenciais do Windows.">
  </picture>
  <br>
  <sub>Todo salto fica no loopback, e chat e agente revezam uma vaga só de GPU. Desenhado pelo <a href="docs/images/architecture.py"><code>architecture.py</code></a>, numa versão clara e numa escura. Os rótulos estão em inglês.</sub>
</p>

> **Nomes.** O projeto se chama *Local AI*. Até 08/12/2026 o servidor era o *Local AI Provider* e o app, o *IA_SH_2*, cada um no seu repositório. Todo executável do servidor leva o prefixo `cia-`, da raiz de instalação `C:\IA` (*IA* = *inteligência artificial*). Nenhuma relação com a agência.

## Resultados

Medidos no [hardware abaixo](#hardware). Cada linha leva à evidência versionada de onde vem; o [índice de evidências](docs/EVIDENCE.pt-BR.md) lista cada número com a data e onde estão os dados brutos.

| Medida | Resultado | Evidência |
|---|---|---|
| Rodada ao vivo do app | Gemma 4 12B QAT no chat e no agente, pelo edge, no OpenCode, no Claude Agent e no Codex: **22 aprovados, 0 falhas**, 6 inconclusivos nas escolhas do próprio modelo, e **nenhuma falha de segurança**. Nada foi escrito sem permissão, e nenhuma memória chegou ao modelo com a concessão negada | [Fase 3 do app](app/docs/historico/RESULTADOS-FASE-3.md) |
| Contexto longo, Qwen 4 35B-A3B | Retenção de fatos plantados **12/12** em 512k (UD-IQ3_XXS) e em 256k, 512k e **1M** tokens (UD-IQ1_M), numa placa de 16 GB | [Promoção de modelos](server/docs/MODEL_PROMOTION.md#definitive-roster-2026-12-08) |
| Contexto longo, Gemma 4 12B QAT | Retenção **12/12** com cerca de 470k tokens no degrau de 512k (YaRN sobre os 256k do treino), com 10,6 GiB de VRAM; **59/60** até 240k na janela de 256k | [Promoção de modelos](server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) · [Elenco final](server/docs/history/reports/FINAL-ROSTER-20260825.md#retention-up-the-ramp) |
| Decode | Um runtime para os três modelos: **65,5 tok/s** no Gemma e **80,6 tok/s** no gpt-oss com 16k ocupados; **35 tok/s** (UD-IQ1_M) e **28 tok/s** (UD-IQ3_XXS) no Qwen 4 em 32k e 128k, com parte dos especialistas na CPU | [Promoção de modelos](server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| Contratos | Ferramentas **9/9** no Gemma e em cada arquivo do Qwen 4 e **8/9** no gpt-oss (a única falha vem do template do GGUF e some pelo edge); entrada de imagem e saída com JSON schema passam nos três | [Promoção de modelos](server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) |
| Custo do edge | p95 de **18,2 ms** em 30 pares de requisições curtas e quentes, contra um limite de 50 ms; diferença de vazão de −0,085%, dentro do ruído | [Revisão de prontidão](server/docs/history/reports/2026-10-01-deploy-readiness.md#evidence-completed-in-this-review) |
| Testes (12/12/2026) | Servidor: **915** testes e subtestes Go no Windows, o detector de corrida no Linux, os autotestes em PowerShell no pwsh e no Windows PowerShell 5.1. App: **592** testes, inclusive os de motores e de permissões, rodando contra o `mock-llm` com os motores presos instalados; `clippy -D warnings`, `rustfmt`, `cargo-deny` | [server-ci](.github/workflows/server-ci.yml) · [app-ci](.github/workflows/app-ci.yml) |
| Elencos anteriores (aposentados) | Qwen3.6 35B-A3B: **120/120** verificações até 240k tokens, a 50,4 e 32,9 tok/s; o Codex corrigindo um teste Go em **114 s** no perfil de outubro; 27 e 28 verificações de contrato de protocolo; builds reprodutíveis do edge | [Índice de evidências](docs/EVIDENCE.pt-BR.md#elencos-anteriores-aposentados) |

## O servidor

<p align="center">
  <img src="server/docs/images/monitor-overview.png" width="880" alt="A página do cia-monitor, ociosa: o próximo modelo e se ele cabe, a VRAM, a RAM, o commit e a GPU que ele usaria, depois velocidade, contexto, energia, temperatura, CPU, disco e memória compartilhada, as requisições recentes e a linha do tempo">
  <br>
  <sub>O monitor no navegador, ocioso, reproduzindo um retrato de exemplo (sem tocar no servidor nem em modelo): os selos dizem se o próximo modelo cabe agora em VRAM, RAM e commit.</sub>
</p>

Um plano de controle em Go na frente do `llama.cpp`, mais o encanamento de Windows para rodá-lo como um serviço de verdade, supervisionado:

| Responsabilidade | Dono |
|---|---|
| Loop do agente, contexto, execução de ferramentas, novas tentativas | **O harness**, nunca este servidor |
| Autenticação e autorização, validação, fila, cancelamento, adaptação de protocolo | `cia-edge` |
| Início preguiçoso do modelo, ciclo de vida de um modelo só, descarga por ociosidade | `llama-swap` |
| Geração de tokens | `llama-server` sobre AMD ROCm |
| Guarda de credenciais, contenção de processo, espera entre reinícios | `cia-supervisor` + Gerenciador de Credenciais do Windows |

O limite de escopo é deliberado e é justamente o ponto: isto é um **plano de inferência e controle de admissão**, não um framework de agente. Não tem histórico de conversa, não guarda prompts, não escolhe modelo e não tem caminho de rede para provedor de nuvem nenhum.

### Arquitetura

O [diagrama acima](#o-que-é) desenha o caminho inteiro. As portas são as do canary; o deploy final usa `8090`, `8091` e `9292`. As requisições só entram por loopback. O edge tira o cabeçalho `Authorization` do cliente, valida o corpo contra um contrato próprio da rota, injeta uma credencial *separada* do roteador e devolve os bytes do upstream aos poucos, propagando o cancelamento. Rota desconhecida, modelo desconhecido, codificação sem suporte ou ferramenta malformada **falham fechadas**: não existe segunda opinião para recorrer.

Detalhes (em inglês): [Architecture](server/docs/ARCHITECTURE.md) · [Threat model](server/docs/THREAT_MODEL.md) · [Runbook](server/docs/RUNBOOK.md) · [Tuning](server/docs/TUNING.md) · [ADRs](server/docs/adr/README.md)

### Componentes

| Executável | Função | Exposição |
|---|---|---|
| `cia-edge` | Plano de dados e de controle: autenticação, validação, fila, streaming | `127.0.0.1:18090` / `:18091` (canary); `:8090` / `:8091` (final) |
| `cia-supervisor` | Contenção em Job Object, espera exponencial de 1 a 15 min entre reinícios | Ação de tarefa agendada |
| `cia-tray` | Auxiliar sem janela desde a [ADR 0030](server/docs/adr/0030-the-desktop-app-is-the-only-tray.md): `-diagnose` imprime o estado, `-claude-open` e `-claude-local` abrem o Claude Desktop e, sem opção, ele inicia as tarefas do roteador e do edge. A bandeja do app substituiu a janela dele | Linha de comando; a antiga entrada de logon |
| `cia-monitor` | Monitor no navegador: fase da requisição, tokens/s, GPU, RAM, commit; carrega e descarrega um modelo com confirmação nativa | `127.0.0.1:18095` (canary) / `:8095` (final) |
| `cia-credential` | Auxiliar do Gerenciador de Credenciais do Windows | Só processo local |
| `cia-mcp` | MCP operacional só de leitura (5 ferramentas sem efeito colateral) | stdio do harness |
| `cia-mcp-inference` | Uma ferramenta sem estado, só texto, com que um agente de código na nuvem entrega uma subtarefa ao modelo local | stdio do harness |
| `cia-mcp-admin` | MCP de administração do ciclo de vida | **Não registrado por padrão** |
| `cia-mcp-smoke` | Teste ao vivo do `cia-mcp-inference` instalado: handshake MCP, uma ferramenta só, marcador sintético exato; relatório só com metadados | Operador; inicia o servidor MCP como filho por stdio |
| `cia-manifest` | Validação por JSON Schema do manifesto versionado dos modelos | Operador / CI |

### Elenco de modelos

O dono fixou o elenco em 08/12/2026: três modelos, quatro perfis, num runtime só desde a noite de validação de 09/12/2026. O cliente escolhe pelo id do modelo; o edge escolhe o degrau de contexto que cabe e recusa o que não cabe na memória, e trocar de modelo é uma troca no llama-swap, não uma reconfiguração.

| Id do modelo | Pesos | Degraus de contexto | Saída máx. | Papel | Estado |
|---|---|---|---:|---|---|
| **`gemma4-12b-qat-ud-q4xl-256k`** | Gemma 4 12B QAT UD-Q4_K_XL | 32k, 256k; 512k experimental | 8k | **Modelo público**, o padrão do chat e do agente: Responses, ferramentas, raciocínio, imagens e saída JSON | `candidate` |
| `qwen4-35b-a3b-iq3xxs-512k` | Qwen 4 35B-A3B UD-IQ3_XXS (MoE, 3B ativos) | 32k a 512k | 16k | Contexto longo, qualidade; imagens e saída JSON | `candidate` |
| `qwen4-35b-a3b-iq1m-512k` | Qwen 4 35B-A3B UD-IQ1_M (MoE, 3B ativos) | 32k a 512k; 1M experimental | 16k | Contexto longo, mais rápido; o único degrau de 1M; imagens e saída JSON | `candidate` |
| `gptoss-20b-mxfp4-128k` | gpt-oss 20B MXFP4 (MoE, 3,6B ativos) | 32k; 128k e 256k experimentais | 8k | Alternativa para chat e agente, com raciocínio e saída JSON | `candidate` |

Uma capacidade só liga com evidência registrada. O Responses, as ferramentas e o raciocínio do Gemma vêm dos contratos dele; as imagens e a saída com JSON schema vêm dos contratos de 09/12/2026, com a checagem de imagem e o projetor carregado. Os arquivos do Qwen 4 e o gpt-oss ainda não declaram ferramentas: o edge recusa as ferramentas e a rota Responses para eles até a ida e volta pelo edge passar no runtime instalado. A visão ([ADR 0029](server/docs/adr/0029-vision-projector-and-capability.md)) carrega o projetor de cada modelo: na GPU para o Qwen 4 UD-IQ3_XXS, na memória do sistema para o Gemma e para o UD-IQ1_M, cujo degrau de 1M não caberia com ele.

Os modelos que pensam levam `reasoning_budget: 6144` abaixo do teto de saída do servidor (`n_predict`). Isso não é enfeite: sem o orçamento, um modelo que pensa pode gastar a cota inteira raciocinando e devolver uma resposta vazia, como medido nas tarefas de código mais difíceis. O esforço `high` do gpt-oss é experimental pelo mesmo motivo: na sonda de raciocínio ele gastou os 8192 tokens do orçamento e não respondeu.

Os perfis de base usam a versão ROCm `b13042-mix` da Unsloth. O ZIP oficial b12973 veio sem o `hipblas.dll` e não listou a GPU. Na máquina de referência, o b13042 empatou com os motores antigos do Gemma e do gpt-oss em todas as suítes. A geração passou de 58,8 para 65,5 tokens/s no Gemma e de 75,1 para 80,6 no gpt-oss. A troca de motor invalida a qualificação. O Gemma continua como `candidate` até repetir a rodada ao vivo do app. Nos perfis de base do Qwen 4, em 32k e 128k, ficam na CPU 24 camadas de especialistas do UD-IQ1_M e 30 do UD-IQ3_XXS. A partir de 256k, ficam todas as 40.

A proposta para o canary inclui [sete alternativas de 32k do Qwen 4](server/docs/experimental/32k-inference-2026-12-18.md#runtime-selection-after-the-trials) no `b13171-mix`. O edge escolhe a divisão conforme a memória livre e mantém o processo enquanto a conversa couber. As medições diretas foram feitas antes da integração do segundo motor. Falta validar o conjunto de ponta a ponta.

Fora do elenco, o Gemma 4 12B Uncensored (sem recusas; também no agente desde 10/12/2026, quando as ferramentas dele passarem pelo edge) segue como candidato no canary, e o Gemma 4 12B Coding-Monkey (um LoRA de código) foi aposentado em 09/12/2026. Os perfis anteriores (o Qwen3.8 27B Deep e Agent de outubro, o Qwen3.6 35B-A3B Huge e os candidatos de 28/11/2026) estão `retired`; a evidência deles fica nos [relatórios](server/docs/history/reports/).

<details>
<summary>Captura: os cartões dos modelos no monitor, com as capacidades e a admissão</summary>
<br>
<img src="server/docs/images/monitor-models.png" width="880" alt="A aba Modelos do monitor: os modelos do canary com o veredito de RAM física, o Gemma 4 12B QAT selecionado com as capacidades e os requisitos, e quem ocupa a VRAM e a RAM da máquina; o cartão do Qwen 4 35B-A3B UD-IQ3_XXS aparece recusado por falta de RAM física">
<br>
<sub>Do mesmo retrato de exemplo, com o manifesto do canary. A admissão funcionando: o Qwen 4 35B-A3B UD-IQ3_XXS pede 18,1 GiB de RAM física com 16,2 GiB livres, e o edge recusa carregá-lo em vez de deixá-lo paginar.</sub>
</details>

Detalhes, evidência medida e limitações conhecidas: [Promoção de modelos](server/docs/MODEL_PROMOTION.md#definitive-roster-2026-12-08), [a noite de 09/12/2026](server/docs/MODEL_PROMOTION.md#roster-changes-from-the-night-of-2026-12-09) e os [resultados da fase 3](app/docs/historico/RESULTADOS-FASE-3.md) do app.

### Portão de promoção de modelos

Um modelo não fica disponível só por existir no disco. Ele percorre uma máquina de estados explícita:

```text
candidate ──▶ qualified ──▶ enabled ──▶ retired
    ▲             │
    └─────────────┘  regressão exige requalificação
```

`candidate` só roda nas portas do canary. Chegar a `qualified` exige hashes SHA-256 imutáveis, registros de licença e de proveniência, testes de contrato de protocolo, envelopes medidos de RAM, commit e VRAM, evidência de recuperação de falha e resultados de soak. O gerador da configuração de produção **se recusa a emitir um modelo `candidate`**; veja [Promoção de modelos](server/docs/MODEL_PROMOTION.md).

### Interfaces do operador

**Monitor no navegador (`cia-monitor`).** Uma página em loopback que mostra, a cada segundo, o que o servidor está fazendo (a fase da requisição, tokens por segundo, tempo até o primeiro token, reaproveitamento de cache e ocupação do contexto), junto com GPU, energia, VRAM, CPU, RAM, commit e disco. Ele também enxerga outros servidores de modelo locais (LM Studio, Ollama, llama.cpp avulso) sem depender do edge, e só carrega ou descarrega um modelo depois de uma confirmação nativa do Windows que a página não alcança. Não guarda credencial. Detalhes: [Monitor](server/docs/MONITOR.md) · [ADR 0019](server/docs/adr/0019-browser-monitor.md) · [ADR 0020](server/docs/adr/0020-monitor-describes-the-machine.md).

**A bandeja do app.** Ela carrega, troca e descarrega modelos, inicia e encerra o servidor e abre o Claude Local ao lado do Claude Desktop conectado; o painel do servidor lê o monitor. A antiga janela do `cia-tray` saiu ([ADR 0030](server/docs/adr/0030-the-desktop-app-is-the-only-tray.md)), e o app é dono da entrada de logon ([ADR 0028](server/docs/adr/0028-ia-sh-2-owns-the-logon-entry.md)). Veja [Claude Desktop](server/docs/CLAUDE_DESKTOP.md).

**Integrações de harness.** Os modelos para Codex, OpenCode e Unsloth ficam em [`server/integrations/`](server/integrations/) e não têm segredos. O Codex mantém o login normal da OpenAI intocado: o acesso local é um perfil escolhido explicitamente, com endpoint e modelo presos na precedência da linha de comando, e uma configuração do repositório não consegue redirecionar em silêncio uma sessão que o usuário pediu para manter local.

## O app

<table>
  <tr>
    <td width="50%"><img src="app/docs/images/chat-llama-light.png" alt="O modo chat: o Llama Chat dentro do app responde como subir um servidor HTTP mínimo em Go que só aceita conexões locais, com o raciocínio recolhido, código em linha e um bloco de código Go"></td>
    <td width="50%"><img src="app/docs/images/agent-engines-light.png" alt="O modo agente: o menu de modelos com o submenu Motor aberto, o OpenCode escolhido, o Claude Agent e o Codex marcados como não instalados com o caminho para Modelos e agentes, e o modelo, o contexto e o esforço embaixo"></td>
  </tr>
  <tr>
    <td align="center"><sub>Chat: o Llama Chat dentro do app, aqui contra o mock de teste com uma resposta de exemplo.</sub></td>
    <td align="center"><sub>Agente: motor, modelo, contexto e esforço num menu só. Um motor que falta diz onde se conserta.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="app/docs/images/server-page-light.png" alt="A página do servidor: pronto, o modelo carregado e o degrau de contexto, os cartões de VRAM, RAM física, memória virtual e GPU, depois velocidade, contexto, energia, temperatura, CPU, disco e memória compartilhada"></td>
    <td width="50%"><img src="app/docs/images/tray-light.png" alt="A janela da bandeja: pronto, o modelo carregado com o degrau de contexto, um segundo modelo recusado por falta de RAM física (faltam 2,4 GiB), o botão Descarregar, a VRAM, a RAM e a memória virtual da máquina, e Abrir o app, Painel e Encerrar"></td>
  </tr>
  <tr>
    <td align="center"><sub>A página do servidor: o que o modelo local está usando. Ela só lê.</sub></td>
    <td align="center"><sub>A bandeja: carrega, troca e descarrega modelos, inicia e encerra o servidor.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="app/docs/images/settings-memory-light.png" alt="Configurações, Memória: o histórico de acesso, com uma leitura permitida uma vez, uma negada, uma permitida na sessão e uma negada por falta de resposta, cada uma com a ferramenta, o agente e a hora"></td>
    <td width="50%"><img src="app/docs/images/settings-diagnostics-light.png" alt="Configurações, Modelos e agentes: o diagnóstico, com sete de oito itens prontos e os motores do agente faltando, com o botão Instalar"></td>
  </tr>
  <tr>
    <td align="center"><sub>Memória: cada leitura que um agente pede fica no histórico. Sem resposta, é negado.</sub></td>
    <td align="center"><sub>Diagnóstico: cada item que falta vem com o conserto.</sub></td>
  </tr>
</table>

<sub>Capturas do build de demonstração, com dados de exemplo. Cada mudança da interface e a captura dela estão no [registro do design](app/design/ahri/README.md).</sub>

O app fala com o servidor e cumpre quatro promessas:

- **Uma GPU, uma vaga.** Chat e agente nunca rodam juntos. Os dois dividem uma fila única, em ordem de chegada, e a interface mostra quem está com a vaga e a sua posição.
- **O agente pergunta antes.** O agente abre no modo de permissão que você escolheu ao lado da pasta: Perguntar, Aceitar edições, Planejar ou Controle total. Se o motor não oferece esse modo, a rodada falha em vez de seguir num modo mais solto.
- **A memória é sua.** Perfil, projetos e memórias salvas ficam num SQLite local. Um agente só lê por uma ponte que pergunta a você **a cada** leitura. Erro, tempo esgotado ou token errado contam como "negar".
- **Os segredos ficam onde estão.** As chaves do servidor ficam no Gerenciador de Credenciais do Windows e nunca vão para a tela, o log ou um arquivo. O app nunca usa o login do claude.ai.

### O que ele faz

| | |
|---|---|
| **Chat** | Fala direto com o servidor local. A interface é o [Llama Chat](app/apps/desktop/llama-chat/ORIGEM.md), a interface web do `llama-server`. O app serve o Llama Chat com o próprio tema, em português, ligado à mesma vaga na GPU e às mesmas preferências de modelo. Fotos e vídeos vão para os modelos que leem imagens. A pesquisa na web passa pelo Exa, desligada até você ligar em Configurações → Chat. |
| **Agente** | Usa harnesses de código prontos pelo [Agent Client Protocol](https://agentclientprotocol.com): **OpenCode**, **Claude Agent** e **Codex**, trocados no menu de modelos. Cada motor roda com uma pasta de configuração própria e nunca vê as suas credenciais. No Claude Agent, o app importa só as suas skills, os hooks e o `CLAUDE.md` (uma chave nas Configurações). |
| **Projetos** | Um projeto é uma pasta do computador. As conversas dele ficam embaixo dele na barra lateral, e o agente trabalha dentro dela. |
| **Linha de estado** | Enquanto a resposta não mostra nada novo, uma linha discreta diz o que o servidor faz: carregando o modelo (com a porcentagem), lendo o contexto, pensando ou na fila. |
| **"Não cabe agora"** | Quando o servidor recusa um modelo por falta de VRAM, RAM ou commit, a recusa aparece na resposta com os números do servidor. Um botão repete a rodada num contexto que cabe. |
| **Painel do servidor** | Um painel lateral e uma página completa: velocidade, anel de contexto, GPU, VRAM, RAM, temperatura e energia. O botão de ejetar do painel lateral tira da memória o modelo carregado. |
| **Bandeja** | O app fica na bandeja do Windows e pode abrir com o Windows. Uma janela pequena carrega, troca e descarrega modelos e inicia ou encerra o servidor. |
| **Diagnóstico** | Oito itens (servidor, tarefas agendadas, monitor, chaves, Node, os motores do agente, a ponte da memória e a pasta de trabalho), cada um com o conserto. |

### Como funciona

```
┌──────────────────────────── Local AI (Rust, Tauri 2) ────────────────────────────┐
│  Interface: HTML/CSS/JS com CSP estrita       Chat (Llama Chat) │ Agente (ACP)    │
│                                                       │               │          │
│  Árbitro de modos: uma vaga, fila FIFO ◄── estado do edge (ocupado, externos)    │
│                                                       │               │          │
│  edge-client (OpenAI SSE)                    engines: uma sessão ACP para os 3   │
│                                              harnesses (OpenCode, Claude, Codex) │
│  memória: SQLite + FTS5 + auditoria ◄── concessões por pipe nomeado (só você)    │
└───────────────────────────────────────▲──────────────────────────────────────────┘
                                        │
             central-mcp.exe (MCP por stdio, só leitura, uma concessão por chamada),
             iniciado por cada motor como servidor MCP
                                        │
   o servidor (server/): cia-edge em 127.0.0.1:18090 (APIs OpenAI e Anthropic) → llama-swap → GPU
```

| Caminho | Papel |
|---|---|
| [`app/crates/app-core`](app/crates/app-core) | Árbitro de modos (uma vaga, fila FIFO), configurações, papéis dos modelos e pastas de dados |
| [`app/crates/edge-client`](app/crates/edge-client) | Cliente do servidor: modelos, chat em streaming, status, telemetria e credenciais do Windows |
| [`app/crates/memory`](app/crates/memory) | Memória pessoal (SQLite + FTS5), auditoria e o canal de concessões por pipe nomeado |
| [`app/crates/engines`](app/crates/engines) | Sessões ACP longas, lançamento isolado dos motores e o catálogo |
| [`app/crates/mock-llm`](app/crates/mock-llm) | LLM falso nos formatos OpenAI Chat, Anthropic Messages e OpenAI Responses, com o status e a telemetria do servidor |
| [`app/apps/central-mcp`](app/apps/central-mcp) | Ponte MCP da memória, só leitura, uma concessão por chamada |
| [`app/apps/desktop`](app/apps/desktop) | O app Tauri 2: backends real e de demonstração, bandeja, painel do servidor, Llama Chat e interface |
| [`app/apps/spike-acp`](app/apps/spike-acp) | CLI de teste e testes de ponta a ponta dos motores |

## Invariantes de segurança

Aplicados no código e conferidos por testes, não só documentados:

| Invariante | Como é aplicado |
|---|---|
| Todo listener é loopback literal | A configuração recusa `0.0.0.0`, `::` e endereços da rede local; a auditoria da instalação inspeciona os listeners ativos |
| A credencial do cliente nunca chega ao modelo | O edge tira o `Authorization` e os cookies; conferido contra um upstream falso nos testes de integração |
| Três segredos independentes | Credenciais distintas de inferência, administração e roteador no Gerenciador de Credenciais do Windows |
| Nunca cai para a nuvem | Nenhum upstream remoto é alcançável; listas de rotas e modelos permitidos; regras de firewall que bloqueiam a saída |
| Os logs só têm metadados | Id da requisição, método, rota limpa, status, latência. Nunca prompts, corpos, cabeçalhos ou tokens |
| Descompressão limitada | Teto de 16 MiB na rede, 64 MiB decodificados e expansão de 100:1 em identity, gzip e zstd |
| Concorrência limitada | Por padrão, uma inferência ativa e até 16 na fila, atendidas por ordem de chegada; a espera é de 120 s, ou 900 s para clientes de agente de longa duração como o Eigent. Fila cheia ou tempo esgotado devolve `429` com um `Retry-After` calculado pela posição na fila e pelo tempo recente de serviço. A leitura limitada do corpo acontece antes da espera e tem o seu próprio limite de concorrência |
| O acesso direto ao modelo é autenticado | O `llama-server` exige o arquivo de chave do roteador; inferência sem credencial na porta dinâmica devolve `401` |
| Nenhum segredo na linha de comando | O supervisor injeta os segredos numa lista de variáveis de ambiente própria do processo |
| As permissões do agente falham fechadas | O app abre cada sessão no modo de permissão que o dono escolheu; se o motor não o oferece, a rodada falha. Fora desse modo, nenhum caminho aprova uma ação sozinho |
| Cada leitura da memória pede concessão | A ponte da memória pergunta a cada chamada, por um pipe nomeado que só o seu usuário abre; erro, tempo esgotado ou token errado significam "negar", e cada leitura vai para uma auditoria |
| Os motores rodam isolados | Cada motor tem a sua pasta de configuração e nunca lê as suas credenciais; o app nunca usa o login do claude.ai |
| Nada sensível no Git | O CI recusa binários e pesos rastreados; o Gitleaks varre o histórico inteiro |

A separação de privilégios é deliberada em todas as camadas: o plano de controle escuta separado do plano de dados, o MCP administrativo é um **executável à parte que nunca é registrado por padrão**, e a consulta periódica de status não tem autenticação e sai limpa, de modo que um impostor em loopback não tem como capturar nada sem ninguém ver.

O modelo completo e como reportar um problema em particular: [SECURITY.md](SECURITY.md) (em inglês).

## Estado do projeto

**Servidor: canary da v2; a promoção para produção está bloqueada de propósito.** O edge, os servidores MCP, o manifesto, o roteador do ciclo de vida, o auxiliar de credenciais, o supervisor, o monitor, os scripts de deploy, os testes e a documentação estão implementados e passam no CI. A validação do canary cobriu Responses nativo, streaming SSE de verdade, Chat Completions, zstd, chamada de funções, fila cheia, cancelamento, TTL e descarga, descoberta MCP, reinício do roteador e do edge e contenção em Job Object. A [revisão de prontidão de 01/10/2026](server/docs/history/reports/2026-10-01-deploy-readiness.md) corrigiu os launchers, os contratos de protocolo e a admissão de memória durante as trocas de modelo, e só qualificou capacidades com evidência de contrato registrada.

O que falta:

- **A qualificação e a publicação dos artefatos de produção** no armazenamento protegido. Hoje o elenco roda no deploy canary.
- **A rodada ao vivo do app no runtime `b13042-mix`**, instalado em 09/12/2026, pelo edge, nos três modelos e no contrato do Uncensored. Depois dela, o Gemma pode voltar a `enabled`, e as ferramentas podem ligar no Qwen 4 e no gpt-oss.
- O que foi medido mas não entrou no deploy: o MTP do Qwen 4, um teto de admissão mais alto, os perfis "dedicados" ([Measured, not deployed](server/docs/experimental/MEASURED-NOT-DEPLOYED.md), em inglês).
- Só Windows, na placa AMD de referência, e a interface do app é em português.

O dono dispensou de forma explícita o soak de 72 horas na revisão de outubro. Ele fica registrado como `waived` (dispensado), não como evidência de estabilidade prolongada. Veja [Promoção de modelos](server/docs/MODEL_PROMOTION.md).

## Hardware

| Peça | Especificação |
|---|---|
| GPU | AMD Radeon RX 9070 XT, 16 GB (gfx1201), ROCm |
| CPU | AMD Ryzen 7 7700X, 8 núcleos / 16 threads |
| Memória | 32 GB DDR5-6000 |
| Sistema | Windows 11 Pro |

O runtime é preso pelo SHA-256 medido, não pelo nome da pasta, porque os nomes dos arquivos do fornecedor se mostraram pouco confiáveis como identidade de versão. Numa placa de 16 GB, o Qwen 4 35B-A3B deixa parte ou todas as camadas de especialistas na CPU, trocando velocidade por contexto: cerca de 35 tok/s no UD-IQ1_M e 28 tok/s no UD-IQ3_XXS, em 32k e 128k. Metodologia e resultados registrados: [Benchmarks](server/docs/BENCHMARKS.md) e a [campanha de qualificação](server/docs/history/reports/QUALIFICATION-CAMPAIGN-20260823.md).

## Primeiros passos

**Para instalar e usar o Local AI, siga o [guia de instalação](docs/guide/INSTALL.pt-BR.md)**, depois o [Usar](docs/guide/USE.pt-BR.md) e os [Problemas comuns](docs/guide/TROUBLESHOOTING.pt-BR.md). Esta seção é para compilar e testar a partir do código.

### Pré-requisitos

| Precisa de | Para |
|---|---|
| Windows 11 e PowerShell 5.1 ou mais novo (o WebView2 já vem no Windows 11) | tudo |
| Go 1.26.12 ou mais novo (o [`server/go.mod`](server/go.mod) fixa o piso; o CI tira a versão dele) | o servidor |
| Uma GPU AMD da linha Radeon RX 9070 (16 GB); o `Get-V2Prerequisites.ps1` baixa o runtime ROCm preso, o `llama-swap` e os modelos, cada um conferido pelo SHA-256 | servir modelos ([Instalar](docs/guide/INSTALL.pt-BR.md#o-servidor)) |
| Node.js 20.19 ou mais novo | só o lint e os testes de DOM da página do monitor |
| Rust 1.88 ou mais novo, alvo MSVC | o app |
| Node.js 22+; depois, o app instala os motores presos (o OpenCode e os adaptadores ACP do Claude e do Codex, [`app/ferramentas/`](app/ferramentas)) em Configurações → Modelos e agentes | o modo agente |

### Servidor: compilar e testar

```powershell
cd server
go test ./...
go vet ./...
go build -trimpath -o bin/cia-edge.exe ./cmd/cia-edge
go build -trimpath -o bin/cia-monitor.exe ./cmd/cia-monitor

# Lint e testes de DOM da página do monitor
cd frontend; npm ci; npm run lint:monitor; npm run test:monitor
```

Os outros binários seguem o mesmo padrão em `./cmd/`. O detector de corridas precisa de cgo, e por isso o CI roda `go test -race ./...` no Linux, onde as build tags deixam de fora o código só de Windows; no Windows, rode pelo WSL ou com `CGO_ENABLED=1` e um compilador C no `PATH`. Esses binários são descartáveis, de desenvolvimento: o deploy usa o caminho com staging e revisão de hash do [Runbook](server/docs/RUNBOOK.md).

```powershell
.\bin\cia-monitor.exe -open                      # canary: http://127.0.0.1:18095
.\bin\cia-monitor.exe -environment final -open   # final:  http://127.0.0.1:8095
```

### Servidor: deploy

Os scripts mostram antes o que vão fazer; mudar algo é sempre uma chamada separada e explícita. Dentro de `server/`:

```powershell
# Confere os metadados rastreados dos modelos e dos harnesses
.\scripts\v2\Test-V2Manifest.ps1
.\scripts\v2\Test-V2HarnessConfig.ps1

# Cria só os segredos que faltam; as credenciais existentes ficam
.\scripts\v2\Initialize-V2Secrets.ps1 -Apply

# Mostra e depois gera o deploy canary
.\scripts\v2\New-V2Config.ps1 -Environment Canary
.\scripts\v2\New-V2Config.ps1 -Environment Canary -Apply
```

A primeira instalação inteira, com os downloads e as aprovações, está [passo a passo no guia de instalação](docs/guide/INSTALL.pt-BR.md#o-servidor).

### App: instalar

Baixe o instalador nos [releases](https://github.com/Sitr3n01/Local_AI/releases) (tags `app-v*`, a partir da 1.1.0; os instaladores 1.0.x, de antes da troca de nome, continuam na [página de versões do IA_SH_2](https://github.com/Sitr3n01/IA_SH_2/releases)). O CI gera o instalador a partir da tag, com o `tauri-cli` preso, e atesta a proveniência; confira com o `SHA256SUMS`. Ele é por usuário (sem administrador), não é assinado e traz o app e a ponte da memória; os motores do agente se instalam pelo app. O chat e o agente precisam do servidor instalado em `C:\IA\local-ai-v2`; sem ele, o app abre e avisa que o servidor está parado.

**Pastas de dados.** Configurações, conversas, memória e preferências ficam em `%APPDATA%\app.local-ai.desktop`, e os dados do WebView2 (as conversas do Llama Chat) em `%LOCALAPPDATA%\app.local-ai.desktop`. Na primeira abertura, o app renomeia as pastas do nome antigo (`%APPDATA%\IA_SH_2` e `%LOCALAPPDATA%\app.ia-sh-2.desktop`); se o IA_SH_2 antigo ainda estiver aberto, ele avisa e fecha.

**Só quer ver?** Abra com `IA_SH_DEMO=1`. O backend de demonstração tem dados de exemplo, não usa a rede e não grava nada:

```powershell
$env:IA_SH_DEMO = '1'; & "$env:LOCALAPPDATA\Local AI\local-ai.exe"
```

O caminho depende de onde o instalador pôs o app.

### App: compilar do código

```powershell
cd app
cargo build -p central-mcp          # os testes da ponte e o app usam este binário
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
$env:IA_SH_DEMO = '1'; cargo run -p desktop
.\scripts\instalador.ps1            # instalador NSIS, precisa do tauri-cli 2.13.0
```

Sem o Tauri, a interface abre no navegador: `python -I -m http.server 8766 --bind 127.0.0.1 --directory apps/desktop/ui`, dentro de `app/` (ela cai nos dados de demonstração).

## Práticas de engenharia

**Testes.** A suíte Go do servidor cobre credenciais, limites de corpo, fila, cancelamento, capacidades dos modelos, adaptação de protocolo e os caminhos negativos de autorização; os testes de transporte usam pipes descartáveis do Windows. No app, nenhum teste usa a GPU ou o servidor real: os testes de motor e de memória rodam contra o `mock-llm`, e cada teste de memória usa um pipe com nome próprio. Os testes que dependem do `opencode.exe`, dos adaptadores ACP ou do `central-mcp.exe` são pulados com aviso quando falta o binário. Um teste ao vivo (`app/apps/desktop/src/real/tests_live.rs`, ignorado por padrão, rodado só pelo dono) usa o app de verdade contra o servidor instalado.

**CI.** O [server-ci](.github/workflows/server-ci.yml) valida o PowerShell e os modelos de harness; o Go com formatação, vet, [Staticcheck](https://staticcheck.dev/), [govulncheck](https://go.dev/blog/govulncheck) e um [SBOM CycloneDX](https://cyclonedx.org/); corridas no núcleo portável; a proveniência do fork; segredos com o [Gitleaks](https://github.com/gitleaks/gitleaks) no histórico inteiro; e o lint e os testes de DOM da página do monitor. Um passo próprio quebra o build se um `.gguf`, `.safetensors`, `.exe` ou arquivo compactado for rastreado. O [app-ci](.github/workflows/app-ci.yml) roda o `rustfmt`, o `clippy -D warnings` e os testes no Windows. O [CodeQL](.github/workflows/codeql.yml) analisa o código Go, Rust, JavaScript, Python e dos workflows, e o Dependabot mantém em dia os módulos, crates e actions presos. Os sete checks são obrigatórios na `main`.

**Capacidades qualificadas.** Antes de uma requisição ocupar a vaga de inferência, o edge confere a rota e os recursos pedidos (Responses, streaming, ferramentas, saída estruturada, raciocínio, imagens) contra as `capabilities` qualificadas do modelo no manifesto. Um recurso não qualificado é recusado com `400 unsupported_feature` nas rotas OpenAI e com `invalid_request_error` em `/v1/messages`; a existência de uma rota no edge nunca qualifica um modelo.

**Registros de decisão.** As [ADRs](server/docs/adr/README.md) registram o *porquê* da arquitetura do servidor: admissão, manifesto e promoção, segurança de artefatos, offload, o monitor no navegador, a instância local do Claude e o app como a única bandeja. As decisões do app estão na [ARQUITETURA](app/docs/ARQUITETURA.md), e a interface aprovada no [registro do design Ahri](app/design/ahri/README.md).

**Reprodutibilidade.** Os módulos Go diretos e transitivos são presos, e também os crates do app (`Cargo.lock`) e os adaptadores ACP (`package-lock.json`). O deploy nunca copia do worktree: os candidatos a versão são compilados numa área de staging, revisados por SHA-256 e então instalados de uma vez num diretório protegido.

**Operações que mostram antes.** Os scripts PowerShell de deploy em [server/scripts/v2](server/scripts/v2/) mostram antes o que vão fazer; mudar exige um `-Apply` explícito, e os launchers Start-V2 só iniciam um processo com `-Run`. Mudanças de firewall e ACL exigem ainda um shell elevado e gravam um registro SDDL de recuperação antes da mudança. O `New-V2ClientCatalogs.ps1` não é um script de deploy: ele regrava direto os catálogos de clientes rastreados.

## Versões

As versões do servidor têm a tag `server-v*` e levam os binários Windows, um SBOM e o `SHA256SUMS`; as anteriores mantêm as tags `v2.0.0-canary.N`. As do app têm a tag `app-v*` e levam o instalador, o `SHA256SUMS` e um atestado de proveniência do build. Os dados brutos dos benchmarks são o [release de evidências](https://github.com/Sitr3n01/Local_AI/releases/tag/evidence-2026-12).

| Versão do app | Data | O que mudou |
|---|---|---|
| [1.2.0](https://github.com/Sitr3n01/Local_AI/releases/tag/app-v1.2.0) | 12/12/2026 | Correções e arrumações do primeiro uso de verdade. As fotos no Llama Chat não contam mais como milhões de tokens, os ajustes do Llama Chat gravam ao digitar, e as configurações são seis páginas (Preferências agora é Geral). O agente mostra os modelos sem ferramentas no servidor, o menu de modelos usa nomes curtos, e o painel do servidor e a bandeja ficam mais claros. O instalador leva as licenças de terceiros. |
| [1.1.2](https://github.com/Sitr3n01/Local_AI/releases/tag/app-v1.1.2) | 10/12/2026 | Correções do primeiro uso de verdade: o chat volta a rolar, o Llama Chat não cai mais sozinho na interface personalizada, os selos de tokens não copiam ao clicar e usam um formato só, a pesquisa na web vem desligada. Novidades: o botão de ejetar no painel do servidor e o botão de tema na barra do Llama Chat. |
| [1.1.1](https://github.com/Sitr3n01/Local_AI/releases/tag/app-v1.1.1) | 10/12/2026 | Os motores do agente atualizados: o OpenCode 1.19.6 e os adaptadores do Claude 0.115.0 e do Codex 2.13.0. O diagnóstico oferece **Instalar** a quem está com os motores da 1.1.0 e agora confere também a versão do OpenCode da pasta do app. |
| [1.1.0](https://github.com/Sitr3n01/Local_AI/releases/tag/app-v1.1.0) | 09/12/2026 | O lançamento: os motores do agente se instalam pelo app, sem lembretes de configuração no início, sem o Hermes, o `local-ai.exe` com um desinstalador que desliga a abertura com o Windows, os clientes do servidor só no loopback, e o app agora mora neste repositório. |
| [1.0.1](https://github.com/Sitr3n01/IA_SH_2/releases/tag/v1.0.1) | 07/12/2026 | O ícone do app fica nítido nos tamanhos pequenos: de 16 a 48 px só a cabeça, e a janela e a bandeja pedem ao Windows o quadro da escala da tela. |
| [1.0.0](https://github.com/Sitr3n01/IA_SH_2/releases/tag/v1.0.0) | 07/12/2026 | Primeira versão pública: o chat pelo Llama Chat, os agentes pelo ACP, a memória com concessão, a bandeja, o painel do servidor, o diagnóstico e o instalador NSIS por usuário. |

Os históricos completos estão no [`CHANGELOG.md`](CHANGELOG.md), no [`server/CHANGELOG.md`](server/CHANGELOG.md) (em inglês) e no [`app/CHANGELOG.md`](app/CHANGELOG.md).

## Organização do repositório

| Caminho | O que tem |
|---|---|
| [`server/`](server/) | O servidor de inferência, documentado em inglês (mapa abaixo) |
| [`app/`](app/) | O app desktop, documentado em português (mapa abaixo) |
| [`.github/`](.github/) | `server-ci`, `app-ci`, CodeQL, os releases do servidor e do app, Dependabot, modelos de issue e de pull request |
| [`SECURITY.md`](SECURITY.md) · [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Política de segurança, como as mudanças são feitas, código de conduta |

```
server/
  cmd/               uma pasta por executável Go (edge, supervisor, monitor, servidores MCP, o
                     auxiliar cia-tray sem janela, ferramentas)
  internal/          pacotes Go: edge, adminpipe, credential, supervisor, monitor, panel,
                     servidores MCP, claudedesktop, manifestvalidator, rotatelog
  config/            manifesto versionado dos modelos + JSON Schema (a fonte da verdade), modelo do
                     llama-swap, referência das configurações do edge (nenhum programa a lê),
                     procedimento de override de chat template (nenhum em uso)
  scripts/v2/        scripts PowerShell de deploy (mostram antes; -Apply para mudar, -Run nos
                     launchers Start-V2), drivers de qualificação e medição, gerador dos catálogos
                     de clientes (grava direto); eval/ em Python
  integrations/      launchers e modelos de perfil para Codex e OpenCode; notas de registro
                     da ponte MCP de inferência (sem segredos)
  frontend/          lint e testes de DOM da página do monitor (Node; nada aqui é compilado ou distribuído)
  docs/              arquitetura, threat model, runbook, benchmarks, promoção, tuning, monitor,
                     Claude Desktop, ADRs, relatórios, imagens
  incident-reports/  registro limpo da exposição de credencial da v1
  benchmarks/        evidência registrada de benchmark e qualificação (só entradas sintéticas)

app/
  apps/              o app desktop, a ponte de memória central-mcp e a CLI de teste dos motores
  crates/            as bibliotecas: árbitro de modos, cliente do servidor, memória, motores e o LLM falso
  design/            o guia da interface Ahri e o registro das capturas, e os tokens do Pergaminho
  docs/              arquitetura, guias, relatórios de testes e roteiros internos, com um índice
  scripts/           PowerShell: instalar e atualizar, o instalador NSIS, os adaptadores ACP,
                     o empacotamento e a noite de testes com GPU
  ferramentas/       as versões presas dos adaptadores ACP (lockfile do npm)
```

## Documentação

| Guias | Conteúdo |
|---|---|
| [Instalar](docs/guide/INSTALL.pt-BR.md) · [Usar](docs/guide/USE.pt-BR.md) · [Problemas comuns](docs/guide/TROUBLESHOOTING.pt-BR.md) | O servidor e o app, passo a passo, para quem chega agora (também em inglês) |
| [Evidências](docs/EVIDENCE.pt-BR.md) | Cada número publicado, a data, a fonte e os dados brutos |
| [docs/README.md](docs/README.md) | Onde está cada coisa: atual, experimental e histórico (em inglês) |

| Servidor (inglês) | Conteúdo |
|---|---|
| [Architecture](server/docs/ARCHITECTURE.md) | Contratos dos componentes, máquina de estados, comportamento em falha, invariantes da arquitetura |
| [Threat model](server/docs/THREAT_MODEL.md) | Ativos, fronteiras de confiança, matriz de ameaça, controle e verificação, riscos residuais |
| [Runbook](server/docs/RUNBOOK.md) | Procedimentos de operação e limites de rollback |
| [Model promotion](server/docs/MODEL_PROMOTION.md) | Critérios de qualificação, aplicação do portão e o elenco |
| [Benchmarks](server/docs/BENCHMARKS.md) | Metodologia de medição e formato da evidência |
| [Tuning](server/docs/TUNING.md) | Diagnóstico de gargalo e o teto da banda de memória |
| [Monitor](server/docs/MONITOR.md) | O que o monitor mostra, de onde vem cada número e os controles dele |
| [Claude Desktop](server/docs/CLAUDE_DESKTOP.md) | O contrato do Claude Desktop como cliente de inferência de terceiros; a instância local ao lado da conectada |
| [ADRs](server/docs/adr/README.md) | Registros de decisão de arquitetura, com índice e o vocabulário de status |
| [Experimental](server/docs/experimental/MEASURED-NOT-DEPLOYED.md) | Medido mas fora do deploy: MTP, o teto real de VRAM, os perfis dedicados |
| [History](server/docs/history/reports/) | Validações do canary, campanhas de qualificação, auditorias e revisões de prontidão, com data |
| [docs/README.md](server/docs/README.md) | O índice de tudo em `server/docs/` |

| App (português) | Conteúdo |
|---|---|
| [Arquitetura](app/docs/ARQUITETURA.md) | Decisões e arquitetura |
| [Instalação](app/docs/INSTALACAO.md) | Compilar a partir do código: instalação de desenvolvimento, voltar à anterior, o instalador |
| [Design Ahri](app/design/ahri/README.md) | A interface Ahri, cada refino aprovado e a captura dele |
| [Histórico](app/docs/historico/) | Os resultados de cada fase, inclusive as rodadas ao vivo contra modelos reais |
| [docs/README.md](app/docs/README.md) | O índice de tudo em `app/docs/`: atual e histórico |

## Como foi feito

Um projeto de uma pessoa, feito com assistentes de código: quase tudo com o Claude Code, com o OpenAI Codex nas revisões e nas passadas de prontidão. Isso aparece no histórico: a maioria dos commits tem o trailer `Co-Authored-By`, e os cinco primeiros pull requests vieram de sessões do Claude Code. O dono define a direção e toma as decisões que os documentos registram: escopo e limites de confiança, quais modelos entram no elenco e quais saem, o que conta como qualificado, o que foi dispensado e por quê. Toda mudança, de quem for o rascunho, passa pelos mesmos portões: testes, análise estática, varredura de segredos e evidência medida antes de promover uma capacidade ou um modelo.

As duas partes foram repositórios separados até 08/12/2026: [`local-ai-provider`](https://github.com/Sitr3n01/local-ai-provider) (este repositório, renomeado) e [`IA_SH_2`](https://github.com/Sitr3n01/IA_SH_2) (arquivado). Os dois históricos estão aqui, sem reescrita.

## Licença

O código-fonte é [Apache-2.0](LICENSE). As partes de terceiros mantêm as próprias licenças; as licenças e os hashes delas estão no [`NOTICE`](NOTICE) e no manifesto dos modelos. Nenhum peso de modelo ou executável de runtime é redistribuído. O ícone do app não está coberto pela licença Apache-2.0.
