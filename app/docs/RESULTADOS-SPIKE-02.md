# Spike 02: os quatro motores via ACP, sem GPU (27/11/2026)

## Objetivo
Repetir o spike 01 com Claude Agent, Codex e Hermes. Cada motor fala com o modelo num formato diferente, então o LLM falso precisou aprender três formatos com o mesmo roteiro:
- **OpenAI Chat Completions:** OpenCode e Hermes;
- **Anthropic Messages:** Claude Agent;
- **OpenAI Responses:** Codex.

## Resultado

| Motor | Texto | Escrita aprovada | Escrita negada | Modo de sessão usado |
|---|---|---|---|---|
| OpenCode 1.18.4 | passou | passou | passou | padrão (permissões pela config: edição e shell pedem aprovação) |
| Claude Agent 0.113.0 | passou | passou | passou | `default` (Manual), forçado |
| Codex 2.12.1 | passou | passou | passou (o turno termina `Cancelled`) | `read-only`, forçado |
| Hermes 0.19.1 | passou | **trava** (problema aberto) | passou | `default` |

`cargo test --workspace`: 27 testes passando e 1 ignorado de propósito (a escrita aprovada no Hermes). Os 11 testes de ponta a ponta levam cerca de 15 s em paralelo. `clippy` e `fmt` estão limpos.

## Achados que mudam o desenho

1. **Dois motores, por padrão, aprovam sozinhos.** O app precisa forçar o modo que pergunta.
   - **Claude Agent:** sem `permissions.defaultMode`, a sessão abre em `auto` ("o Claude decide as permissões") e escreveu o arquivo sem perguntar, mesmo quando a política era negar. Correção: `settings.json` isolado com `defaultMode: "default"` e `session/set_mode` para `default`.
   - **Codex:** a sessão abre em `agent` ("Auto review"). Quem aprova é o "Guardian", um revisor automático, e não o usuário; `approvals_reviewer = "user"` no `config.toml` não basta, porque o modo do adaptador vence. Correção: `session/set_mode` para `read-only`, em que toda escrita e todo acesso à rede vão para o usuário.
   - **A regra virou código:** `AcpCommand.session_mode` aplica o modo logo após o `session/new` e **falha** se o motor não oferecer aquele modo, em vez de seguir num modo mais permissivo.
2. **Codex no Windows:** não oferece `write` nem `apply_patch`, só `exec_command` (PowerShell), e pede aprovação quando o comando vem com `sandbox_permissions: "require_escalated"`. Recusar encerra o turno (`Cancelled`) à espera de nova orientação. Isso é correto, mas é diferente dos outros motores.
3. **Codex sem metadados do modelo:** ele avisa, no texto da resposta, que não conhece o `mock-agent` e usa valores genéricos. Com os modelos locais, é preciso passar o catálogo de modelos que o servidor já gera (`codex-model-catalog.json`).
4. **Hermes, problema aberto:** depois de aprovada a escrita, ele trava em "Creating new local environment". É `tools/environments/local.py`, que abre uma sessão de bash. Apontar `HERMES_GIT_BASH_PATH` para o bash do Git for Windows não resolveu. A recusa e o texto funcionam.
5. **Hermes e o isolamento:** com `HERMES_HOME` numa pasta temporária, ele ainda tentou usar uma credencial do Copilot de fora dela ("Copilot token exchange degraded"). Ele também carrega 48 plugins por padrão (vídeo, buscas na web, ...). Antes de usar o Hermes no app, isso precisa ser restringido.
6. **Hermes sonda o servidor:** são 33 chamadas antes da primeira mensagem (`/props`, `/api/tags`, `/version`, `/api/v1/models`, `/api/show`), para descobrir se é llama.cpp, Ollama ou LM Studio. Quando nenhuma responde, ele supõe contexto de 256k. Contra o nosso edge, isso pede `model.context_length` no `config.yaml` dele.

## Peso de cada motor por sessão

Medido na primeira requisição com ferramentas. Tokens ≈ caracteres / 4, só para comparar.

| Motor | Instruções (caracteres) | Ferramentas | Esquemas (caracteres) | ~Tokens | Primeiro turno a ~230 t/s* |
|---|---|---|---|---|---|
| OpenCode | 9.592 | 9 | 19.544 | ~7.300 | ~30 s |
| Codex | 24.183 (mensagens `developer`) | 9 | 19.353 | ~10.900 | ~45 s |
| Claude Agent | 6.985 | 14 | 35.195 | ~10.500 | ~45 s |
| Hermes | 7.105 | 25 | 39.541 | ~11.700 | ~50 s |

\* Prefill medido com o Qwen 3.8 HauhauCS na sessão do Eigent de 27/11. Só o primeiro turno de cada sessão paga isso; os seguintes usam o cache de prefixo.

## Hermes desativado (decisão de 27/11)
O Hermes fica desativado até alguém investigar o travamento.
- **Como:** `EngineKind::disabled_reason`. O lançamento isolado falha com o motivo, `--probe all` lista o Hermes como desativado e os testes dele são pulados.
- **Para reativar:** `IA_SH_ENABLE_HERMES=1`.
- **Hipóteses a verificar (nenhuma confirmada):**
  - sem o bash portátil (`%LOCALAPPDATA%\hermes\git`, que não existe aqui), ele cai no `bash.exe` de `WindowsApps`, o atalho do WSL;
  - o `_find_bash` rejeita o Git do sistema, mesmo com `HERMES_GIT_BASH_PATH`;
  - o bash de login herda a entrada padrão (o canal do ACP);
  - um `.bashrc` trava num shell sem terminal.

## Ferramentas de diagnóstico acrescentadas
- `spike-acp --dump-requests <arquivo.jsonl>`: grava o corpo de cada requisição que o motor mandou ao LLM falso.
- `IA_SH_ACP_TRACE=1`: mostra todo o tráfego ACP (stdin, stdout e stderr do motor).
- O relatório da CLI traz `modo_inicial`, `modo_aplicado`, `rotas` e `eventos_por_tipo`.

## Ainda não testado
- Qualquer modelo real ou o edge local: só com a sua autorização.
- A memória pessoal via MCP e o árbitro de modos: são as próximas fases.
