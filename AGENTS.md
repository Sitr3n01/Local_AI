# Guia para agentes: Local_AI

Leia este arquivo antes de mexer no repositório. Ele vale para as duas partes; cada uma tem o seu guia com os detalhes:

- [`server/AGENTS.md`](server/AGENTS.md): o servidor de inferência (Go, PowerShell), o manifesto dos modelos e o deploy;
- [`app/AGENTS.md`](app/AGENTS.md): o app desktop (Rust, Tauri 2), o design Ahri e a interface.

## O que é
Local_AI junta, desde 08/12/2026, dois projetos que eram repositórios separados (o plano está em [`app/docs/PLANO-FUSAO-LOCAL-AI.md`](app/docs/PLANO-FUSAO-LOCAL-AI.md)):

- **`server/`**, antes `Sitr3n01/local-ai-provider`: o plano de controle em Go na frente do `llama.cpp` (`cia-edge`, `cia-supervisor`, `cia-monitor`, os MCP, o `cia-tray` sem janela) e os scripts de deploy. A instalação ativa fica em `C:\IA\local-ai-v2`. A API responde em `http://127.0.0.1:18090` e o status em `http://127.0.0.1:18091/api/v1/status`.
- **`app/`**, antes `Sitr3n01/IA_SH_2`: o app desktop Local AI (chat pelo Llama Chat, agentes por ACP, memória pessoal com concessão, a bandeja). Ele fala com o servidor só por HTTP em loopback e pelo pipe de administração.

**O repositório é público** (`github.com/Sitr3n01/Local_AI`, Apache-2.0). Nada de chave, token, dado pessoal ou captura com dados reais num commit. O push segue a regra 2.

Os backlogs: [`app/docs/PROXIMOS-PASSOS.md`](app/docs/PROXIMOS-PASSOS.md) (cards A*) e [`server/docs/plans/PROXIMOS-PASSOS-20261128.md`](server/docs/plans/PROXIMOS-PASSOS-20261128.md) (cards S*).

## Regras que não se negociam
1. **GPU e servidor real só com o OK explícito do dono.** Não chame `127.0.0.1:18090/18091` nem o monitor em `18095`, não carregue modelos e não inicie `llama-server`. Os testes do app usam o `app/crates/mock-llm`; os do servidor, upstreams falsos. O dono revisa cada modelo antes de qualquer teste com GPU.
   - A bandeja do app e o `cia-tray` carregam modelos e iniciam ou encerram o servidor: são ações do dono, nunca de um agente. Nos testes do app, `Deps.server_control` é sempre o falso (`RecordingControl`); não rode o `InstalledControl`, o pipe `cia-local-ai-admin-*`, as tarefas agendadas nem o `cia-tray.exe`.
   - Com "Iniciar o servidor junto" ligado (o padrão), o app real sobe o servidor ao abrir. Um agente não abre o app real: use `IA_SH_DEMO=1` ou a prévia da interface no navegador.
   - O teste ao vivo (`app/apps/desktop/src/real/tests_live.rs`) é `#[ignore]` e só começa com `IA_SH_LIVE=1`. Nunca defina essa variável: quem roda é o dono.
   - Deploy é ação do dono: os scripts de `server/scripts/v2` mostram uma prévia e só mudam algo com `-Apply`, e o `Complete-V2Deployment.ps1 -Apply` roda elevado, pelo dono. Não mexa em `C:\IA\local-ai-v2` fora deles.
2. **Git:** commit, push, criação de branch e merge só quando o dono pedir. Nunca reescreva histórico. As versões têm tags com prefixo: `server-v*` (o `release.yml` monta o release do servidor) e `app-v*`. Uma tag `v*` sem prefixo não serve mais.
3. **Downloads:** pacotes de build do crates.io são permitidos. Modelos, binários, runtimes, adaptadores novos e instaladores pedem OK (diga o nome, a origem e o tamanho).
4. **Segredos:** as chaves ficam no Gerenciador de Credenciais do Windows (`CIA Local AI/inference`, `CIA Local AI/claude-gateway` e as do servidor). Nunca imprima, registre em log ou grave uma chave em arquivo. Nos testes, use valores falsos (`IA_SH_EDGE_KEY` no app). Nunca use o login do claude.ai dentro do app.
5. **O `~/.claude` real do dono:** nunca rode nada contra ele, porque os hooks dele executariam. Nos testes, use uma pasta falsa.
6. **Permissões falham fechadas:** fora do modo que o dono escolheu, nenhum caminho aprova uma ação sozinho; os testes e os agentes nunca ligam o Controle total contra o computador real. Em concessões de memória, erro, tempo esgotado ou token errado significam negar.
7. **O design do app está definido** (a interface Ahri): só refinar, sem redesenhar. As decisões do dono estão em [`app/AGENTS.md`](app/AGENTS.md), regra 7.

## Mapa
| Caminho | Papel |
|---|---|
| `server/cmd/` | Um diretório por executável Go: `cia-edge`, `cia-supervisor`, `cia-monitor`, `cia-mcp`, `cia-mcp-inference`, `cia-mcp-admin`, `cia-credential`, `cia-manifest`, `cia-fork-gate`, `cia-tray` (o ajudante sem janela: `-diagnose`, `-claude-open`, `-claude-local`; ADR 0030) |
| `server/internal/` | Os pacotes Go: `edge`, `adminpipe`, `credential`, `supervisor`, `monitor`, `panel`, os MCP, `claudedesktop`, `forkgate`, `manifestvalidator`, `rotatelog` |
| `server/config/` | O manifesto dos modelos (`models.yaml`, JSON) e o schema: a fonte da verdade |
| `server/scripts/v2/` | Deploy (prévia primeiro), qualificação, medição e as suítes de teste PowerShell; `eval/` em Python |
| `server/docs/` | Arquitetura, ameaças, runbook, ADRs, relatórios (em inglês) |
| `app/crates/` | `app-core` (árbitro, configurações, pastas de dados), `edge-client`, `memory`, `engines`, `mock-llm` |
| `app/apps/` | `desktop` (o app Tauri), `central-mcp` (a ponte da memória), `spike-acp` (CLI e testes dos motores) |
| `app/docs/`, `app/design/` | Documentação do app (em português) e o guia do design Ahri |
| `.github/` | `server-ci.yml`, `app-ci.yml`, `codeql.yml`, `release.yml` (só `server-v*`), Dependabot |

## Como compilar e testar
```powershell
# Servidor (o go não está no PATH; o 1.26.11 está no cache de módulos)
cd server
go test ./...
go vet ./...
.\scripts\v2\Test-V2ConfigGeneration.ps1   # e as outras suítes que o server-ci roda

# App
cd app
cargo build -p central-mcp
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```
- Os dois CIs rodam em todo PR, sem filtro de caminho: uma checagem obrigatória pulada por filtro ficaria "esperando" para sempre.
- Não compartilhe o `CARGO_TARGET_DIR` entre duas cópias do repositório: o Cargo confunde os crates do workspace e reaproveita um build velho.
- Use `-- .` em `git status --porcelain` quando a checagem for só de uma parte: o repositório inteiro inclui a outra.

## Trabalho em paralelo
- Cada agente fica com uma lista fechada de arquivos. Um mesmo agente raramente precisa mexer nas duas partes; quando precisar (um contrato entre o app e o edge), diga isso no card.
- No app, use uma pasta de build própria e limite os jobs (`CARGO_TARGET_DIR=target/<seu-nome> CARGO_BUILD_JOBS=3`): o PC tem 16 threads e 32 GiB de RAM e pode estar rodando um modelo.

## Convenções
- **Servidor:** identificadores, comentários, documentação e commits em inglês.
- **App:** identificadores em inglês; comentários de documentação, mensagens ao usuário, erros e documentos em português do Brasil, curtos e diretos.
- **Raiz:** o README em inglês e em português; este guia em português.
- Ao terminar uma tarefa, atualize o card no backlog da parte e o `CHANGELOG.md` dela (`server/CHANGELOG.md` ou `app/CHANGELOG.md`).
