# Local AI (app): arquitetura

Escrita como proposta em 27/11/2026 e implementada nas fases seguintes; as decisões (D1 em diante) registram o que foi decidido e quando. As partes do programa e como elas conversam entre si. A interface está em [`../design/ahri/README.md`](../design/ahri/README.md).

## 1. Requisitos (as suas palavras, organizadas)

| # | Requisito |
|---|---|
| R1 | Um programa nosso, escrito do zero em Rust, leve, que concentra tudo. |
| R2 | Uma base pessoal local com seus dados: quem você é, seus projetos, memórias. |
| R3 | Os agentes só leem a base pessoal com a sua autorização. |
| R4 | Modo chat, com modelos simples que você escolhe. |
| R5 | Modo agente, com modelos próprios para agente, usando o motor de outro harness. |
| R6 | Os três motores (OpenCode, Claude, Codex), trocáveis num painel de configurações. |
| R7 | Chat e agente funcionam em filas. Enquanto um modo está em uso, o outro fica indisponível. |
| R8 | O que já funciona continua como está: a skill `/opencode` e `/local` e o gateway do Claude. O app não substitui nada disso. |

## 2. O que conferi (27/11)

**Instalado aqui**
- **OpenCode 1.18.4** tem dois modos sem interface própria:
  - `opencode acp`: servidor do Agent Client Protocol (ACP);
  - `opencode serve`: API HTTP, marcada como experimental. Tem 190 operações, como sessões, `POST /api/session/{id}/prompt`, permissões, compactação e interrupção, mais um stream de eventos e autenticação por pareamento.
- **Codex:** só o app de desktop (pacote MSIX). Não há `codex` no PATH.
- **Claude Code:** só embutido no Claude Desktop. Não há `claude` no PATH.
- **Rust:** `cargo 1.99.1`. **Node:** 24.18.
- **Hermes Agent 0.19.1** (Nous Research, MIT) está em `%LOCALAPPDATA%\hermes\hermes-agent`, com um adaptador ACP. Atenção: o `python` do PATH aponta para o venv dele.

**Documentação oficial**
- **ACP:** JSON-RPC por stdio. O app hospedeiro roda o agente como subprocesso. Há SDK oficial em Rust (`agent-client-protocol`, implementa os lados cliente e agente).
  - OpenCode: suporte nativo.
  - Claude: pelo adaptador `claude-agent-acp` (Zed).
  - Codex: pelo adaptador `codex-acp` (organização ACP).
  - O Hermes também aparece na lista de agentes ACP.
- **Claude Agent SDK** (TypeScript/Python):
  - roda o binário do Claude Code;
  - para outras linguagens, o caminho documentado é o CLI como subprocesso: `claude -p --output-format stream-json`, com `--input-format stream-json`, `--resume`, `--mcp-config`, `--permission-mode`, `--permission-prompt-tool` (aprovações delegadas a uma ferramenta MCP) e `--bare` (recomendado para chamadas programáticas: não carrega `~/.claude`, hooks e skills);
  - termos: produtos de terceiros não podem oferecer login do claude.ai, só autenticação por chave ou gateway. Para uso pessoal apontando para o nosso edge (`ANTHROPIC_BASE_URL`), isso não muda nada, mas o app não deve depender do login do claude.ai.
- **Codex `app-server`:**
  - JSON-RPC por stdio ou WebSocket;
  - conceitos de thread, turn e item;
  - `thread/start`, `turn/start` e `turn/steer`;
  - pedidos de aprovação (`item/commandExecution/requestApproval`);
  - provedor customizado com `baseUrl`;
  - várias partes ainda são experimentais (`experimentalApi`).

## 3. Visão geral

```
┌──────────────────────── App central (Rust, um processo) ────────────────────────┐
│  UI (a definir)                                                                 │
│   ├─ Chat ─────────────┐                ┌─ Agente ───────────────────────────┐  │
│   │ modelos "simples"  │                │ motor: OpenCode | Claude | Codex   │  │
│   └────────┬───────────┘                └───────────────┬────────────────────┘  │
│            ▼                                            ▼                       │
│  Árbitro de modos (lease + filas) ◄────── estado do edge (ocupado/externo)      │
│            │                                            │                       │
│  edge-client (OpenAI SSE)              engines: trait AgentEngine               │
│            │                             ├─ AcpEngine (padrão, 1 código p/ 3)   │
│            │                             └─ nativos de reserva                  │
│            │                                (opencode serve, claude stream-json,│
│            │                                 codex app-server)                  │
│  memória pessoal: SQLite + FTS5 ◄── concessões + auditoria                      │
│            ▲                                                                    │
└────────────┼────────────────────────────────────────────────────────────────────┘
             │ pipe nomeado (só o seu usuário)
   ponte MCP `central-mcp.exe` (stdio) ◄── iniciada por cada motor como servidor MCP
             │
   edge local :18090 (OpenAI /v1/chat/completions, Anthropic /v1/messages) → llama-swap → GPU
```

## 4. Componentes

### 4.1 Núcleo e árbitro de modos (R7)
- Existe um único **lease de modo**: `Livre | Chat(sessão) | Agente(sessão)`.
  - Um pedido do modo que segura o lease entra na fila dele (FIFO).
  - O outro modo fica indisponível na interface, com o motivo e o tempo estimado.
- O lease é liberado quando a fila do modo esvazia e a última resposta ou turno termina. Uma tarefa de agente segura o lease até o turno terminar, não só durante uma requisição.
- **O edge é o árbitro final.** Outros clientes (Claude Local, `/local`, Codex) chegam direto ao edge, sem passar pelo app. O árbitro lê `GET :18091/api/v1/status` e mostra "ocupado por cliente externo" em vez de mandar a requisição e receber 429.
- Isso conversa com o plano mestre (F2.2): gate FIFO e espera configurável por cliente.
- **Não confundir os dois "modos":** o modo do app (chat ou agente) é independente do modo de memória do servidor (convivência ou dedicado, F4 do plano mestre). As duas coisas se combinam.

### 4.2 Cliente do edge e modelos (R4, R5)
- O chat usa `POST /v1/chat/completions` com streaming SSE (crates `reqwest` + parser SSE). A credencial vem do mesmo mecanismo do `cia-credential`, guardada no Gerenciador de Credenciais do Windows.
- **Catálogo de modelos:** `/v1/models` mais o `model_statuses[].capabilities` do status.
  - **Chat:** qualquer perfil habilitado que você marcar como "simples".
  - **Agente:** só perfis com `function_calling`.
  - O painel deixa você ajustar as duas listas.
- **Janela de contexto:** hoje o `/v1/models` esconde o `context_length` (`internal/edge/config.go:86`). O item 2.2 do plano mestre expõe esse valor. O chat usa esse número para resumir as conversas antigas sozinho.

### 4.3 Motores de agente (R5, R6)
- Um `trait AgentEngine` com: `start_session(cwd, modelo, ponte_mcp)`, `prompt`, `cancel`, eventos (texto, raciocínio, chamada de ferramenta, diff, pedido de permissão, fim do turno, uso) e `resume`.
- **Implementação padrão: `AcpEngine`.** Um único cliente ACP em Rust para os três motores, cada um como subprocesso (dentro de um Job Object do Windows que mata a árvore ao fechar):
  - **OpenCode:** `opencode acp`, com o provedor do edge gerado pelo servidor (`OPENCODE_CONFIG=C:/IA/local-ai-v2/config/opencode.cia-local-canary.jsonc` + wrapper `cia-credential.exe run-opencode`). É o mesmo arranjo do `/local agent`.
  - **Claude:** `claude-agent-acp` (Node, da Zed), com `ANTHROPIC_BASE_URL` apontando para o edge e o catálogo Claude que o servidor já gera.
  - **Codex:** `codex-acp`, com um provedor customizado apontando para `http://127.0.0.1:18090/v1`. O servidor já gera `codex-model-catalog.json` e o perfil `cia-local-canary`.
- **Reservas nativas,** atrás do mesmo trait, se um adaptador ACP ficar atrás em algo importante:
  - Claude: o CLI `claude -p --input-format/--output-format stream-json --bare`;
  - Codex: `codex app-server`;
  - OpenCode: `opencode serve`.
- **Painel:** escolha do motor, do modelo por motor, do modo de permissão padrão e da pasta de trabalho.
- **Peso do harness com modelo local:** cada motor manda um prompt de sistema e um conjunto de ferramentas de tamanhos diferentes. O do Claude Code é grande. Com o Qwen local a ~230 t/s de prefill, o primeiro turno de cada sessão pode levar minutos. Depois disso o cache de prefixo ajuda. Esse custo precisa ser medido por motor antes de escolher o padrão.

### 4.4 Memória pessoal (R2, R3)
- **Banco:** um arquivo SQLite local (`rusqlite`, FTS5 para busca, migrações versionadas), em `%LOCALAPPDATA%\<app>\memoria.db`.
  - Tabelas: `perfil` (fatos sobre você), `projetos`, `memorias` (notas com escopo e origem), `conversas` (histórico do chat), `concessoes` e `auditoria`.
  - Embeddings para busca semântica ficam para depois.
- **Acesso dos agentes:** pela ponte MCP `central-mcp.exe` (SDK oficial em Rust, `rmcp`). Todo motor fala MCP, então é uma integração só para os três, e ela também serve às suas skills atuais se você quiser.
  - Ferramentas por escopo: `perfil.ler`, `projetos.listar` e `projetos.ler`, `memoria.buscar`, e depois `memoria.propor` (o agente sugere e você aprova a gravação).
- **Autorização (R3):** a ponte não abre o banco. Ela pede cada leitura ao núcleo por pipe nomeado, com ACL só do seu usuário. O núcleo mostra o pedido preso à caixa de texto: "o agente *X* (motor *Y*, modelo *Z*, destino local/nuvem) quer ler *perfil*". O evento leva `timeoutSecs`, o prazo do corretor (120 s); sem resposta nele, a leitura é negada. As respostas possíveis são "permitir nesta sessão" (o corretor guarda a permissão só para a sessão do agente) ou negar. Não há permissão prévia: cada sessão começa sem nada liberado.
- Tudo vai para a tabela `auditoria`. Leituras com o modelo indo para a nuvem (por exemplo, o Codex com um modelo da OpenAI) mostram um aviso separado.
- **Modo chat:** o "Sobre você" (o perfil) entra no começo de cada conversa, sem pedir, no Llama Chat e na interface personalizada (`real/personalization.rs`, até 4.000 caracteres). Vale a configuração `personalize_chat` (ligada por padrão; Personalização → Usar no chat). Memórias e projetos não vão ao chat, e o agente não recebe nada sem a permissão de cada leitura.

### 4.5 Segurança
- O app aprova ações de arquivo e shell dos agentes, então ele passa a ser uma superfície de ataque. Valem as mesmas lições do ADR 0018 (o console WebView que foi removido):
  - aprovações perigosas confirmadas fora do conteúdo renderizado;
  - nenhum segredo na interface;
  - pipe com ACL;
  - subprocessos sem herdar mais ambiente do que precisam.
- **A escolha do toolkit de UI pesa aqui.** WebView (Tauri) facilita renderizar markdown e diffs, mas traz o risco de XSS. Um toolkit nativo (Slint, iced, egui) é mais leve e não tem DOM. A decisão fica para quando vierem as regras de design, mas o núcleo é escrito sem depender da UI.

## 5. Organização do código
- Um workspace Cargo num repositório novo. Crates:
  - `core` (lease, filas, sessões, painel)
  - `edge-client`
  - `engines` (trait, ACP, nativos)
  - `memory` (SQLite, concessões, auditoria)
  - `mcp-bridge` (binário `central-mcp`)
  - `ui` (depois)
  - `app` (binário)
- Testes:
  - um falso servidor ACP e um falso edge (o padrão do `falso_servidor.py` da noite3);
  - migrações do banco;
  - o árbitro de modos com propriedades (nunca dois modos ao mesmo tempo, FIFO).

## 6. Fases propostas
1. **Spikes sem UI** (CLI de teste no workspace):
   - (a) cliente ACP em Rust dirigindo `opencode acp` contra o edge: prompt, eventos, permissão, cancelamento;
   - (b) o mesmo com `claude-agent-acp` e `codex-acp`. Precisam de download: pacotes npm e o binário do `codex-acp`. Isso pede o seu OK;
   - (c) medir, por motor, os tokens do prompt de sistema e das ferramentas e o tempo do primeiro turno com o modelo local. Usa a GPU, então só quando você autorizar.
2. **Núcleo + memória + ponte MCP + modo chat** (UI mínima provisória ou só CLI).
3. **Modo agente com o OpenCode** (motor padrão provável), com o lease de modos.
4. **Claude e Codex no painel,** e as reservas nativas onde fizer falta.
5. **UI definitiva,** conforme as regras de design que você vai trazer.

## 7. Riscos e pontos críticos
1. **Adaptadores ACP de terceiros** para Claude e Codex: podem ficar atrás das versões dos CLIs. Mitigação: as reservas nativas no mesmo trait.
2. **Qualidade de agente do modelo local:** os harnesses são afinados para os modelos dos próprios fabricantes. Com o Qwen local, o motor que se sair melhor precisa ser escolhido por medição, não por fama.
3. **Clientes externos furando a fila:** o árbitro do app só controla o app. Mitigação: ler o status do edge, mais as melhorias de gate do plano mestre.
4. **Termos do Claude:** usar chave ou gateway, nunca login do claude.ai, dentro do app.
5. **Escopo:** a versão 1 tem chat, um motor e a memória só de leitura com concessões. O resto entra por fases.
6. **Eigent:** se ele sair do seu fluxo, o patch de contexto proposto para ele perde valor (veja o card "Patch de janela de contexto no Eigent").

## 8. Decisões
- **D1, decidida em 27/11:** repositório próprio, `IA_SH_2`. Desde 08/12 o app é a pasta `app/` do repositório Local_AI, ao lado do servidor (`server/`).
- **D2, decidida em 28/11:** o Claude carrega as suas skills e hooks. Eles são importados para uma pasta de configuração do próprio app; o login do claude.ai nunca é usado. O CLAUDE.md fica de fora por padrão. Veja `docs/historico/RESULTADOS-FASE-2.md`.
- **D6, decidida em 28/11:** a casca da interface é o Tauri 2, que reaproveita o protótipo HTML do Pergaminho.
- **D7, decidida em 28/11:** a interface definitiva é a Ahri (guia em `design/ahri/README.md`, implementação em `apps/desktop/ui/`), sobre os tokens do Pergaminho. A fase 5 ("UI definitiva") passa a ser só de refinos.
- **D3, decidida em 27/11:** OK para baixar os adaptadores. Estão instalados em `.tools/` (fora do git), nas versões presas em `ferramentas/package.json`:
  - `@agentclientprotocol/claude-agent-acp`, que é o novo nome do `@zed-industries/claude-agent-acp` e traz o `claude.exe` do Agent SDK;
  - `@agentclientprotocol/codex-acp`, que traz o Codex.
- **D4, decidida em 27/11:** testes com GPU só quando você autorizar, porque você vai revisar os modelos antes. Enquanto isso, tudo roda contra o LLM falso (`crates/mock-llm`).
- **D5, decidida em 27/11:** o Hermes Agent entra como quarto motor, pelo `hermes-acp` do venv dele. **Revogada em 09/12/2026:** o Hermes saiu do app; ele travava no Windows depois de uma escrita aprovada e nunca ficou ativo.
- **Primeiro motor:** OpenCode.
