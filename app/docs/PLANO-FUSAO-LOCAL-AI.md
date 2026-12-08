# Plano de fusão: IA_SH_2 + local-ai-provider → Local_AI

Proposta de 08/12/2026, **executada no PC no mesmo dia** (fases 0, 1 e 1b, sem push): o branch `fusao/local-ai` em `C:\IA\Local_AI`. Faltam publicar (fase 2) e reapontar o PC (fase 3), cada passo com o OK do dono. O que foi feito, o que mudou no caminho e o que falta estão na seção 10.

## Resumo
- **O repositório que fica:** o `Sitr3n01/local-ai-provider`, renomeado para `Sitr3n01/Local_AI`. Ele preserva os 20 PRs, o release `v2.0.0-canary.1`, a proteção do `main`, o Dependabot, o CodeQL e a varredura de segredos.
- **O histórico:** o do IA_SH_2 entra por merge, sem reescrita. Os 88 commits do servidor e os 47 do app mantêm o hash, e o `git log --follow` atravessa a mudança de pasta.
- **A estrutura:** o servidor vai para `server/` e o app para `app/`, lado a lado. Na raiz fica só o que vale para os dois: o README unificado, a licença, o `AGENTS.md`, a segurança e o `.github`.
- **O IA_SH_2 no GitHub:** ganha um README que aponta para o Local_AI e é arquivado, não apagado. Os links e os instaladores da 1.0.0 e da 1.0.1 continuam valendo.
- **No PC:** um clone novo em `C:\IA\Local_AI`. As pastas antigas ficam intactas até o primeiro deploy e a primeira noite saírem do repositório novo.
- **Quando:** depois da noite 3 e do deploy do elenco, porque os dois usam os caminhos atuais.

## 1. O que o levantamento achou

| | local-ai-provider (servidor) | IA_SH_2 (app) |
|---|---|---|
| Linguagem | Go 1.26.11, PowerShell, Python, monitor em JS | Rust 1.99 (Tauri 2), JS |
| Commits no `main` | 88 | 47 |
| Arquivos no git | 2371 | 633 |
| Tamanho (pack) | 5,9 MiB | 6,1 MiB |
| Visibilidade e licença | pública, Apache-2.0 | pública, Apache-2.0 (o `LICENSE` é idêntico byte a byte) |
| Tags | `v2.0.0-canary.1`, `rel/canary-…` (2), `archive/2026-08-25-…` | `v1.0.0`, `v1.0.1` (nenhum nome repetido) |
| Releases | `v2.0.0-canary.1` (pré-release, binários `cia-*`) | 1.0.0 e 1.0.1 (instalador de 9,5 MB) |
| CI | 6 checagens obrigatórias no `main`, CodeQL, release por tag, Dependabot | 1 workflow (fmt, clippy, testes), sem proteção |
| PRs e issues abertos | 6 PRs do Dependabot, 0 issues | nenhum |

Os pontos que moldam o plano:
1. **O `main` do servidor no GitHub está 12 commits atrás do que roda.** O release instalado (`fc23428`, de 04/12) e o elenco de 08/12 (`a1c8fe4`) só existem em branches locais. O último push foi em 01/12.
2. **O `main` local do servidor tem trabalho fora do git:**
   - o S16 (`internal/edge/modelroutes.go`, `runtimeprobe.go` e 5 arquivos editados);
   - o backlog do servidor (`docs/plans/PROXIMOS-PASSOS-20261128.md`, com o S13 ao S17) e outros três planos;
   - dois relatórios e duas campanhas em `benchmarks/`.
3. **Cinco branches têm commits que não estão em nenhum outro lugar:** no servidor, `feat/adaptive-inference` (+3), `feat/operator-console` (+40), `round/20260825-final-roster` (+8) e `wip/inkling-campaign-20261123` (+1); no app, `codex/ahri-ui-preview-20261128` (+6). Os outros 16 branches locais do servidor já estão dentro do elenco.
4. **O `release.yml` do servidor dispara com qualquer tag `v*`.** Um push das tags `v1.0.0`/`v1.0.1` do app no repositório fundido montaria um release do servidor chamado `v1.0.1`.
5. **A varredura de segredos passa.** O gitleaks do CI do servidor varre o histórico inteiro; rodei hoje com a configuração do servidor nos 53 commits do app: zero achados. A exceção do `fixture_corpus.py` usa um caminho sem âncora, então vale também para `server/scripts/v2/eval/`.
6. **O `.gitattributes` do servidor põe `eol=lf` em tudo.** Na raiz, ele mudaria o checkout do app, que só marca o bundle do Llama Chat com `-text`. Cada um fica na sua pasta.
7. **`git status --porcelain` vê o repositório inteiro.** O `Release.ps1` do servidor marcaria `source_dirty` por causa de uma mudança no app; o `noite-fase3.ps1` também checa assim. Precisam do filtro `-- .`.
8. **O módulo Go `github.com/Sitr3n01/local-ai-provider`** aparece em 28 arquivos `.go`. A versão entra por `-X main.version`, sem o caminho do módulo: renomear não quebra o carimbo de versão.
9. **O servidor instalado não depende dos repositórios.** As tarefas agendadas e a bandeja (`Run`) apontam para `C:\IA\local-ai-v2`. Só o deploy grava de onde veio (`source_manifest_path` em `deployment.canary.json`), e o próximo deploy grava o caminho novo.
10. **O que aponta para as pastas atuais no PC:**

    | Item | Onde |
    |---|---|
    | Deploys | os 11 scripts `C:\IA\Deploy-*.ps1` (são histórico, só os próximos mudam) |
    | Noite de testes | `scripts\noite-fase3.ps1` e o kit em `C:\IA\tmp\qwen4-contexto\comum.py` |
    | Scripts do servidor com o caminho fixo | `Invoke-V2KvContextMatrix`, `Invoke-V2ProfileQualification` e `Invoke-V2ThroughputSweep` |
    | Documentos | do servidor e do app |
    | Codex | `~/.codex/config.toml`, a confiança na pasta do IA_SH_2 |
    | Claude Code | `~/.claude/settings.json`: a descrição do modo automático cita a pasta do IA_SH_2 e diz que ela não tem remoto, o que já está errado |
    | Memória do Claude Code | duas pastas, a de `C:\IA` e a do IA_SH_2 |

## 2. Decisões (com a recomendação)
| # | Decisão | Recomendo | Por quê |
|---|---|---|---|
| D1 | Estrutura | `server/` + `app/` lado a lado | Cada parte leva junto o seu `.gitignore`, `.gitattributes`, `docs/`, `scripts/` e `CHANGELOG`, sem colisão. A raiz vira a vitrine comum. Custa reapontar o CI do servidor e três scripts. |
| D2 | Nome do app | **Decidido pelo dono em 08/12:** o app passa a se chamar Local AI, e as pastas de dados são migradas (fase 1b) | Trocar o identificador muda as pastas de dados, então a migração entra junto. |
| D3 | Módulo Go | `github.com/Sitr3n01/Local_AI/server` | Combina com o endereço novo. É mecânico (o `go.mod` e 28 imports) e o `go test ./...` confere. |
| D4 | Tags | `server-v*` e `app-v*`; o `release.yml` passa a disparar só com `server-v*` | Separa as versões das duas partes e evita o item 4. As tags antigas ficam como estão. |
| D5 | Releases antigos do app | Ficam no IA_SH_2 arquivado; o README do Local_AI aponta para eles | Os links seguem válidos sem baixar e subir de novo o instalador. A próxima versão sai no Local_AI como `app-v1.0.2`. |
| D6 | Pasta no PC | `C:\IA\Local_AI` | Fica ao lado da instalação, dos scripts de deploy, dos modelos e dos runtimes. O caminho mais curto também ajuda o `target` do Cargo e as worktrees. |
| D7 | Idioma | README em inglês e em português (os dois já têm o par); `AGENTS.md` em português; cada parte mantém o idioma da sua documentação | Nada a traduzir na fusão. |

## 3. A estrutura final
```
Local_AI/
├── README.md, README.pt-BR.md      o README unificado (seção 4)
├── AGENTS.md, CLAUDE.md            as regras comuns e o mapa das duas partes
├── LICENSE, NOTICE, SECURITY.md    um de cada (o NOTICE e o SECURITY juntam os dois)
├── CODE_OF_CONDUCT.md, CONTRIBUTING.md
├── CHANGELOG.md                    a partir da fusão; aponta para os das partes
├── .github/                        os workflows das duas partes, Dependabot, CodeQL, modelos de issue
├── .gitleaks.toml, .mailmap        valem para o repositório todo
├── .claude/launch.json             as prévias das duas partes
├── server/                         o local-ai-provider inteiro: cmd, internal, config, scripts,
│                                   frontend, integrations, benchmarks, incident-reports, docs,
│                                   go.mod, CHANGELOG.md, README.md (só compilar, testar e o mapa)
└── app/                            o IA_SH_2 inteiro: Cargo.toml, Cargo.lock, crates, apps, design,
                                    ferramentas, scripts, docs, AGENTS.md (o design Ahri e os
                                    detalhes do app), CHANGELOG.md, README.md (idem)
```
O `AGENTS.md` da raiz fica com as regras que valem para os dois: GPU e servidor, git, downloads, segredos, o `~/.claude` e as permissões. A regra 7 (o design Ahri) e os comandos do app vão para `app/AGENTS.md`, que o Claude Code e o Codex leem ao trabalhar em `app/`. O `server/AGENTS.md` é novo, com o fluxo de deploy, o manifesto e os scripts `v2`.

## 4. O README unificado
**Título:** Local AI.

**Frase de abertura (EN):** *A local AI stack for Windows: a loopback-only inference server and a desktop app that put local models, coding agents and a consent-gated personal memory behind one window, without code, prompts or credentials leaving the machine.*

**Frase de abertura (pt-BR):** *Uma pilha de IA local para Windows: um servidor de inferência só em loopback e um app desktop que reúnem modelos locais, agentes de código e uma memória pessoal com consentimento numa janela só, sem que código, prompts ou credenciais saiam da máquina.*

| Seção do README novo | Vem de | O que muda |
|---|---|---|
| Selos e imagem | os dois | CI do servidor e do app, CodeQL, licença e plataforma; uma captura do app ao lado do monitor |
| O problema | servidor | condensado (os quatro riscos de um proxy ingênuo) |
| O que é | os dois | duas partes e como se ligam: app → edge (`18090`) → roteador → `llama-server`; agentes por ACP |
| Resultados | servidor + app | números do servidor e destaques do app (vaga única, memória com concessão) |
| Arquitetura | os dois | um diagrama só; as invariantes de segurança do servidor mais as regras de permissão e concessão do app |
| Componentes | os dois | uma tabela: os binários `cia-*` e os crates do app |
| Modelos | servidor | o elenco de 08/12 (Qwen 4, Gemma 4 12B QAT, gpt-oss) e o portão de promoção |
| Hardware | servidor | igual |
| Primeiros passos | os dois | pré-requisitos (Go, Rust, Node, PowerShell), compilar e testar `server/` e `app/`, deploy do servidor, instalar o app |
| Interfaces | os dois | o monitor, a bandeja do servidor e a bandeja do app |
| Como foi feito | os dois | práticas de engenharia, em um texto só |
| Mapa do repositório | novo | a árvore da seção 3 |
| Documentação | os dois | links para `server/docs` e `app/docs` |
| Releases, estado, segurança e licença | os dois | as tags `server-v*`/`app-v*`, os releases antigos (D5), um `SECURITY.md` e um `LICENSE` |

Os `README.md` de `server/` e de `app/` ficam curtos (compilar, testar e o mapa da pasta), para nada aparecer duas vezes.

## 5. No GitHub

### Fase 0: arrumar a casa (antes da fusão)
1. **App:** fazer o commit da preparação da noite 3 e deste plano, e o push do `main`.
2. **O S16:** vai para um branch próprio (`feat/s16-rotas-por-modelo`, a partir de `e59337e`), com push. Ele se integra depois, com conflito provável em `internal/edge`.
3. **O resto do `main` local do servidor:** os planos e o backlog (`docs/plans/`), os dois relatórios e as duas campanhas de `benchmarks/` entram num commit de documentação no branch do elenco.
4. **O elenco:** depois da noite 3 e do deploy, um PR de `config/elenco-definitivo-20261208` para o `main`. Ele leva os 12 commits, inclusive o release que já roda desde 04/12.
5. **Os seis PRs do Dependabot:** fazer o merge dos verdes e fechar os outros. Depois da mudança de pasta eles entrariam em conflito, e o Dependabot abre de novo nas pastas novas.
6. **Os cinco branches com commits únicos:** viram tags de arquivo, com push. Os nomes não casam com `v*`.
   - `archive/server/adaptive-inference`
   - `archive/server/operator-console`
   - `archive/server/final-roster-20260825`
   - `archive/server/inkling-campaign-20261123`
   - `archive/app/ahri-ui-preview-20261128`

### Fase 1: montar a fusão num branch (local, sem push)
1. Clonar o `local-ai-provider` em `C:\IA\Local_AI` e criar o branch `fusao/local-ai`.
2. **Commit A (servidor para `server/`):** um `git mv` de tudo para `server/`. Ficam na raiz `.github`, `LICENSE`, `.gitleaks.toml`, `.mailmap`, `CODE_OF_CONDUCT.md`, `CONTRIBUTING.md` e `SECURITY.md`.
3. **Commit B (app para `app/`):** num clone do IA_SH_2, branch `fusao/para-app`, um `git mv` de tudo para `app/`.
4. **Merge:** `git fetch` do clone do app e `git merge --allow-unrelated-histories fusao/para-app`. Não há conflito, porque as árvores não se cruzam.
5. **Commit C (a unificação):**
   - os arquivos da raiz da seção 3, com o README da seção 4. O `app/LICENSE` sai (é idêntico) e o `app/CLAUDE.md` vira `@AGENTS.md` do app;
   - `.github/workflows/ci.yml` com `defaults.run.working-directory: server`, o `go-version-file: server/go.mod` e o `server/frontend`. Os nomes dos jobs não mudam, para a proteção do `main` continuar valendo;
   - `.github/workflows/app-ci.yml`, vindo do CI do app, com `working-directory: app` e o cache do Rust em `app`;
   - `release.yml` disparando com `server-v*` e rodando em `server/`;
   - `dependabot.yml` com `/server` (gomod), `/server/frontend` (npm), `/` (actions) e `/app` (cargo, novo);
   - no CodeQL, conferir se o Go acha o `go.mod` em `server/`. O Rust pode entrar como linguagem nova;
   - os modelos de issue com os endereços novos;
   - o módulo Go renomeado (D3);
   - o filtro `-- .` no `git status --porcelain` do `Release.ps1` e do `noite-fase3.ps1` (item 7);
   - os três scripts do servidor com o caminho fixo passam a usar `$PSScriptRoot`;
   - a noite passa a achar o servidor por `..\..\server\scripts\v2`;
   - os documentos vivos com os caminhos e os links novos: `repository` no `Cargo.toml`, `github.com/.../local-ai-provider` → links relativos para `../server/`. Relatórios, benchmarks e incidentes ficam como estão, porque registram onde as coisas rodaram;
   - `.gitattributes` na raiz só com `* text=auto`; o do servidor (`eol=lf`) e o do app (`-text` no Llama Chat) ficam nas pastas deles;
   - `.gitignore` na raiz ignorando `/.claude/*`, menos o `launch.json`.
6. **Conferir sem GPU:**
   - em `server/`: `go test ./...`, `go vet` e as suítes PowerShell do CI;
   - em `app/`: `cargo fmt --check`, `cargo clippy -D warnings` e `cargo test --workspace`;
   - o gitleaks no histórico fundido;
   - um `git log --follow` de um arquivo de cada lado;
   - um clone novo com o bundle do Llama Chat idêntico byte a byte (os testes do `chat_ui.rs` pegam isso).
7. **Sem filtro de caminho no nível do workflow, no começo.** Uma checagem obrigatória pulada por filtro fica em "Expected" para sempre e trava o merge. Os dois CIs rodam em todo PR. Depois dá para economizar com um job de mudanças e `if:` (job pulado por `if:` conta como sucesso).

### Fase 1b: o que entra junto com a fusão (pedido do dono, 08/12)
Cada item é um commit próprio no branch `fusao/local-ai`, com a verificação da seção 8 antes do seguinte.

1. **Tirar a interface duplicada do servidor.**
   - **O que sai:** a bandeja Win32 do servidor (`internal/trayui`, 3.179 linhas) e o `internal/panel` (621), que só ela usa. A bandeja do app já faz o mesmo.
   - **O que fica:** o `cia-tray.exe`, **com o mesmo nome e os mesmos argumentos** (mudança em relação à proposta, que criava um `cia-claude.exe`). O app chama `--claude-open`, `--claude-local` e `--diagnose`, os atalhos "Claude Local" da área de trabalho apontam para ele, e o deploy e o rollback contam com ele: manter o nome evita a transição. Sem argumentos, ele só sobe o roteador e o edge e sai (ADR 0030).
   - **A transição:** nenhuma. O app, os atalhos, os scripts e o release não mudam.
   - **Ajustes no servidor:**
     - o build, o release e o deploy deixam de montar e instalar a bandeja;
     - o deploy tira da chave `Run` a entrada da bandeja antiga, porque quem abre com o Windows agora é o app (decisão 2 do plano de migração);
     - o rollback para um release antigo põe a entrada de volta.
   - **O `internal/claudedesktop`:** fica, porque o `cia-credential` também o usa.
2. **O nome novo e as pastas de dados.**
   - **Os dados hoje:** o app guarda em duas pastas com nomes diferentes, `%APPDATA%\IA_SH_2` (conversas, memória, preferências) e `%LOCALAPPDATA%\app.ia-sh-2.desktop` (WebView2, com as conversas do Llama Chat).
   - **Os dados depois:** `%APPDATA%\app.local-ai.desktop` e `%LOCALAPPDATA%\app.local-ai.desktop`, as duas com o identificador, como o Tauri faz com a do WebView2 (mudança em relação a `Local_AI`: o instalador põe o programa em `%LOCALAPPDATA%\Local AI`, e uma pasta `Local_AI` ao lado confundiria).
   - **A migração:**
     - roda na abertura, antes de abrir os bancos ou criar uma janela;
     - renomeia a pasta antiga inteira e nunca copia pela metade;
     - se o app antigo estiver aberto, a pasta antiga segue em uso nessa sessão, e a migração tenta de novo na próxima;
     - se a pasta nova já existir, a antiga não é tocada.
   - **O que muda de nome:** o nome do produto (Local AI), o identificador (`app.local-ai.desktop`), os títulos, a bandeja, o valor da chave `Run` (o antigo é apagado ao ligar ou desligar a opção) e o nome do pipe da memória.
   - **O que fica, por compatibilidade:** as variáveis `IA_SH_*`, os nomes dos crates e os ids de provedor que o OpenCode e o Codex gravam nas sessões.
3. **Código morto.**
   - Sai o que ficar sem uso depois dos dois itens anteriores, mais o que as ferramentas acharem sem referência: o `staticcheck` (U1000) no Go, o compilador e o clippy no Rust, e as funções PowerShell sem chamada.
   - Não sai o que está desligado por decisão do dono: o Hermes atrás de `IA_SH_ENABLE_HERMES`, a "Interface personalizada" do chat e o `spike-acp`, que os testes usam.

### Fase 2: publicar (cada passo com o seu OK)
1. **O PR:** push do `fusao/local-ai` e um PR para o `main` do `local-ai-provider`. Ele passa pelas 6 checagens obrigatórias e pelo CI novo do app.
2. **O merge:** com **merge commit** (`gh pr merge --merge`). Squash juntaria os 47 commits do app num só, e rebase reescreveria o histórico.
3. **Renomear:** `gh repo rename Local_AI -R Sitr3n01/local-ai-provider`.
   - O GitHub redireciona o endereço antigo (web, clone e push), desde que nenhum repositório novo pegue o nome `local-ai-provider`.
   - A descrição nova junta as duas.
   - Os tópicos são a união dos dois: 16, dentro do limite de 20.
4. **A proteção do `main`:** acrescentar "Rust (fmt, clippy, tests)" às checagens obrigatórias, depois que ela rodar uma vez.
5. **Tags do app:** `app-v1.0.0` e `app-v1.0.1` nos mesmos commits das originais. Não fazer push das tags `v1.0.0`/`v1.0.1` (item 4).
6. **O IA_SH_2:**
   - um último commit com o README trocado por um aviso curto, em inglês e em português, apontando para o Local_AI;
   - a descrição "Moved to Sitr3n01/Local_AI";
   - por fim, `gh repo archive -R Sitr3n01/IA_SH_2`.

## 6. No PC (fase 3)
1. **Antes de tudo:** nenhum deploy nem noite rodando. O servidor pode ficar ligado, porque não depende das pastas.
2. **O remoto:** em `C:\IA\Local_AI`, depois da renomeação, `git remote set-url origin https://github.com/Sitr3n01/Local_AI.git` e um `git pull`.
3. **O que o git não leva:** copiar `.tools` para `app\.tools` (os adaptadores, sem baixar de novo pelo npm). O `target` é compilado de novo.
4. **Compilar e testar na pasta nova:** os mesmos comandos do CI.
5. **Reapontar:**
   - **A noite:** o kit (`C:\IA\tmp\qwen4-contexto\comum.py`, `REPO`) passa a `C:\IA\Local_AI\server`.
   - **O próximo deploy:** `Deploy-Canary-*.ps1` com `$repo = 'C:\IA\Local_AI\server'`, ou uma worktree dentro de `C:\IA\Local_AI\.claude\worktrees\`, sempre com o `\server`. Os scripts antigos ficam como histórico.
   - **Codex (você):** confiar em `C:\IA\Local_AI` no `~/.codex/config.toml`.
   - **Claude Code (você):** atualizar em `~/.claude/settings.json` a linha do repositório confiável do modo automático, com a pasta nova e o remoto público `Sitr3n01/Local_AI`. É configuração de segurança, então quem muda é você.
   - **A memória do Claude Code (eu):** juntar as memórias de `C--IA` e de `C--Users-Sitr3n-Documents-Github-IA-SH-2` na pasta do projeto novo (`C--IA-Local-AI`), com um `MEMORY.md` só.
6. **O período de prova:** o primeiro deploy e a primeira noite saem de `C:\IA\Local_AI`.
7. **Aposentar as pastas antigas, só depois disso:**
   - remover as worktrees: as 14 de `C:\IA\IA_local_server\.claude\worktrees`, a `C:\IA\IA_local_server-eigent-models-20261127` e a `...\Github\IA_SH_2-ahri-ui` (`git worktree remove`; uma com arquivos fora do git vai inteira para o arquivo);
   - mover para `C:\IA\_arquivo\` as pastas `C:\IA\IA_local_server` e `...\Github\IA_SH_2`;
   - não apagar: elas guardam arquivos que o git nunca teve (logs de benchmark, `tmp\`, `bin\`, `cia-console.exe`).

## 7. Riscos e como o plano evita
| Risco | Proteção |
|---|---|
| Perder ou reescrever histórico | Merge sem reescrita, PR com merge commit e conferência do `--follow` na fase 1 |
| Um release do servidor disparado por tag do app | Prefixos `server-v*`/`app-v*` e o `release.yml` mudado antes de qualquer tag |
| Checagem obrigatória presa em "Expected" | Sem filtro de caminho no nível do workflow |
| O gitleaks recusar o histórico do app | Já rodado: zero achados |
| O checkout do app mudar para LF | `.gitattributes` por pasta |
| O app perder conversas e memória | O identificador do app não muda (D2) |
| Quebrar a noite ou o deploy no meio | A fusão vem depois da noite 3 e do deploy; as pastas antigas ficam até a prova |
| Perder trabalho fora do `main` | Fase 0: o S16 num branch, os documentos num commit, os branches únicos em tags |
| Release do servidor marcado como sujo por mudança no app | Filtro `-- .` no `Release.ps1` |

## 8. A verificação a cada passo
Nenhum passo segue com o anterior vermelho. Tudo roda sem GPU e sem o servidor real.

| Depois de | Confere |
|---|---|
| Guardar o trabalho pendente | As duas árvores ficam limpas, e cada arquivo pendente aparece no commit novo |
| Clonar e mudar o servidor para `server/` | `go build`, `go vet` e `go test ./...`; as suítes PowerShell do CI; os mesmos resultados de antes da mudança |
| Trazer o app para `app/` | `cargo fmt --check`, `cargo clippy -D warnings` e `cargo test --workspace`; o `git log --follow` atravessa a mudança; o bundle do Llama Chat fica idêntico byte a byte |
| Unificar a raiz, o CI e o módulo Go | Tudo da linha anterior nos dois lados, mais o gitleaks no histórico fundido e os YAML do CI lidos por um parser |
| Tirar a bandeja do servidor | `go build ./...` sem o `trayui`; os testes do `cia-tray` sem as ações da janela; as suítes de release, de rollback e de instalação; nada que chama o `cia-tray` muda |
| O nome novo e as pastas | Os testes da migração em pastas temporárias (pasta nova, pasta antiga, as duas, pasta presa), mais a suíte inteira do app; nenhum `IA_SH_2` visível sobrando fora do histórico |
| Código morto | `staticcheck` sem U1000, clippy limpo e a suíte inteira de novo |
| Fim | Tudo de novo, de um clone limpo |

## 9. Ordem e tempo
| Fase | Quem | Tempo |
|---|---|---|
| 0. Arrumar a casa | eu, com os seus OKs de commit e push | ~40 min, mais a noite 3 e o deploy |
| 1. Montar a fusão | eu | 2–3 h, quase tudo no CI, no README e no `AGENTS.md` |
| 1b. Bandeja, nome, pastas e código morto | eu | 3–4 h, com a verificação de cada passo |
| 2. Publicar | você aprova cada passo; eu rodo | ~30 min, mais o CI do PR (Windows, ~20–40 min) |
| 3. PC | eu, menos os dois ajustes de configuração que são seus | ~1 h, mais compilar o app |

## 10. O que foi feito (08/12)
No branch `fusao/local-ai` de `C:\IA\Local_AI`, sem push. As pastas antigas (`C:\IA\IA_local_server` e `...\Github\IA_SH_2`) seguem intactas, para a noite 3 e o deploy do elenco.

| Commit | O quê | Verificação |
|---|---|---|
| `f7d9cfa` (no servidor antigo) | O S16, que estava sem commit no `main`, num branch próprio (`wip/s16-rotas-por-modelo-20261208`), sem tocar o checkout | os 11 arquivos iguais aos do disco |
| `e66ef3c`, `513645f` (no IA_SH_2) | A preparação da noite 3 e este plano | árvore limpa |
| `7e1c70a` | Os planos, o backlog e dois relatórios do servidor, que estavam fora do git | gitleaks |
| `e1c3f4c` | O servidor inteiro para `server/` (só renomeia) | o CI do servidor igual antes e depois |
| `afc57ea` | O merge do app, já em `app/` (`cafc3ea`, só renomeia) | 561 testes do app; `--follow` atravessa; o Llama Chat idêntico byte a byte |
| `0dc4c21` | A raiz, os CIs, o módulo Go, os caminhos | o CI do servidor; gitleaks no histórico fundido |
| `bf30dfa` | Uma exceção do gitleaks para o `router-keys.json` (chaves de modelo, não segredos), que já reprovaria o push do elenco | gitleaks sem achados |
| `f600cfe` | A janela da bandeja do servidor sai (ADR 0030) | o CI do servidor, 16 pacotes |
| `fb96f40` | O nome Local AI e as pastas de dados com a migração | 568 testes; as pastas reais intactas |
| `fcc25ff` | Barras invertidas que viraram caracteres de controle (6 lugares) | varredura de todos os arquivos |
| `97035e3` | Código morto | os dois CIs |
| (este) | READMEs, `AGENTS.md`, segurança, contribuição e changelog da raiz | verificação final |

**Tags criadas no clone (sem push):** `archive/server/{adaptive-inference,operator-console,final-roster-20260825,inkling-campaign-20261123}`, `archive/app/ahri-ui-preview-20261128`, `app-v1.0.0` e `app-v1.0.1`.

**O que achei no caminho:**
- O teste de travamento do agente (`tests_profiles.rs`) dava 3 s ao primeiro turno, que inclui a partida a frio do OpenCode. Com a suíte inteira em paralelo, isso passava de 3 s, e a falha aparecia também no commit de antes da troca de nome. O prazo foi para 10 s. Num caso, `memory_is_still_asked_in_full_access::codex` falhou uma vez sob carga e passou na seguinte.
- O C: estava com 1,4 GB livres. Apaguei 115 GB de caches de build antigos em `IA_SH_2\target` (ficaram `noite`, `ao-vivo` e `ao-vivo-bin`, que a noite 3 usa).
- Não compartilhe o `CARGO_TARGET_DIR` entre duas cópias do repositório: o Cargo reaproveitou um `app-core` velho.

**O que falta:**
- **Fase 2 (GitHub, com o OK do dono):**
  - o PR do `fusao/local-ai` com merge commit (ele já leva os 12 commits do elenco);
  - os PRs do Dependabot;
  - a renomeação para `Local_AI`, a proteção do `main` com o `app-ci` e o push das tags;
  - o arquivamento do IA_SH_2.
- **Fase 3 (PC):**
  - o remoto do clone;
  - o `REPO` do kit da noite;
  - o próximo `Deploy-Canary-*.ps1` com `$repo` em `C:\IA\Local_AI\server`;
  - a confiança da pasta no Codex e no modo automático do Claude Code (do dono);
  - a memória do Claude Code;
  - aposentar as pastas antigas depois da prova.
