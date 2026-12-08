# Spike 01: motores via ACP sem GPU (27/11/2026)

## Objetivo
Provar que o app em Rust controla um harness de agente de verdade pelo ACP, com permissões, sem usar a GPU nem os modelos locais.

## Como foi feito
- **`crates/mock-llm`:** um servidor OpenAI-compatível falso com um roteiro fixo:
  - responde a requisições sem ferramentas (título, resumo);
  - nos cenários com ferramenta, pede a ferramenta `write` para criar `ola.txt`;
  - depois do resultado da ferramenta, responde o texto final.

  Ele grava cada requisição recebida.
- **`crates/engines`:**
  - executor ACP genérico (`run_single_prompt`, `probe_initialize`) sobre o crate oficial `agent-client-protocol` 5.6.1 (protocolo v1);
  - lançador isolado do OpenCode;
  - catálogo dos quatro motores.
- **Isolamento do OpenCode:**
  - configuração inteira em `OPENCODE_CONFIG_CONTENT`;
  - XDG_CONFIG_HOME, XDG_DATA_HOME e XDG_STATE_HOME numa pasta temporária;
  - sem `~/.claude`, sem skills externas, sem config de projeto, sem plugins, sem atualização automática e sem downloads de modelos ou LSP;
  - permissões: edição e shell pedem aprovação, acesso à web negado.
- **`apps/spike-acp`:** a CLI e os testes de ponta a ponta.

## Resultados

| Teste | Resultado |
|---|---|
| OpenCode, cenário de texto | Passou. 3 eventos, `EndTurn`, ~3,2 s |
| OpenCode, criar arquivo, permissão **aprovada** | Passou. 1 `tool_call` `write`, 1 pedido de permissão (opções `AllowOnce` / `AllowAlways` / `RejectOnce`), escolhido `allow_once`, arquivo criado com o conteúdo certo, ~2,5 s |
| OpenCode, criar arquivo, permissão **negada** | Passou. O pedido de permissão chegou, foi escolhido `reject_once`, o arquivo não foi criado e o turno terminou sem chamar o modelo de novo |
| Sondagem `initialize` dos 4 motores | Os 4 responderam em ACP v1 (detalhes abaixo) |
| `cargo test --workspace` | 12 testes passando (5 do mock, 4 do motor, 3 de ponta a ponta com o OpenCode real) |
| `cargo clippy --all-targets` / `cargo fmt --check` | Limpos |

**Peso do OpenCode por sessão** (medido pelo mock na primeira requisição com ferramentas):
- prompt de sistema: 9.592 caracteres;
- 9 ferramentas, cujos esquemas somam 19.544 caracteres;
- total aproximado: 7.300 tokens.

A estimativa de tokens é caracteres / 4, só para comparar motores entre si. Com um modelo local a ~230 t/s de prefill, isso dá uns 30 s no primeiro turno de cada sessão; os turnos seguintes usam o cache de prefixo.

**Capacidades declaradas no `initialize`:**

| Motor | Versão | Carregar sessão | MCP http/sse | Autenticação anunciada |
|---|---|---|---|---|
| OpenCode | 1.18.4 | sim | sim / sim | `opencode auth login` |
| Claude Agent (`@agentclientprotocol/claude-agent-acp`) | 0.113.0 | sim | sim / sim | nenhuma no initialize (usa variáveis de ambiente) |
| Codex (`@agentclientprotocol/codex-acp`) | 2.12.1 | sim | sim / não | chave de API (OpenAI) ou ChatGPT |
| Hermes Agent | 0.19.1 | sim | não / não (só stdio) | as credenciais do runtime opencode-go já configuradas nele, ou `hermes-acp --setup` |

## O que ainda não foi testado
- **Claude, Codex e Hermes com um prompt.** Cada um precisa de um mock no formato que usa:
  - Claude: API Anthropic `/v1/messages`;
  - Codex: provavelmente a Responses API;
  - Hermes: chat completions.
- **Qualquer modelo real e o edge local:** só com a sua autorização (D4).
- **A ponte MCP da memória pessoal e o árbitro de modos:** são as próximas fases da arquitetura.

## Como repetir
```powershell
cargo test --workspace
cargo run -p spike-acp -- --scenario write --policy allow
cargo run -p spike-acp -- --scenario write --policy reject
cargo run -p spike-acp -- --probe all
```
