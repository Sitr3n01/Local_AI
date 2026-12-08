# Próximos passos do IA_SH_2 (backlog para agentes, 28/11/2026)

Leia antes o [`AGENTS.md`](../AGENTS.md), que tem as regras, o mapa do código e os comandos. O que já existe está em [`RESULTADOS-FASE-2.md`](RESULTADOS-FASE-2.md). O backlog do servidor e da campanha com GPU fica em `C:\IA\IA_local_server\docs\plans\PROXIMOS-PASSOS-20261128.md`.

## Estado em 07/12
- **1.0.0 publicada no GitHub** (pedido do dono, 07/12, para candidaturas a vagas): `Sitr3n01/IA_SH_2`, público, só com o `main` e a tag `v1.0.0`. A release traz o instalador NSIS e o `SHA256SUMS`.
  - Muda a decisão de 04/12 ("para o PC do dono, não é para publicar"): veja a decisão 1 do [plano](PLANO-MIGRACAO-LANCAMENTO.md#8-decisões-do-dono).
  - **Antes de publicar:** o histórico do `main` foi conferido. Não há chaves nem tokens, o único e-mail é o do autor (já público nos outros repositórios dele), e as capturas usam dados de demonstração. A arte do branch `codex/ahri-ui-preview-20261128` não foi publicada.
  - **Licença:** Apache-2.0, como o `local-ai-provider`. O `NOTICE` lista o Llama Chat e o Marked (MIT). O ícone fica fora da licença.
  - **Ícone novo**, escolhido pelo dono: `apps/desktop/icons/origem.png`, com o `gen_icon.py` gerando o `icon.png` e o `icon.ico`.
- **CI no GitHub Actions** (pedido do dono, 07/12): `.github/workflows/ci.yml` roda o `fmt`, o `clippy -D warnings` e os testes do workspace no `windows-latest`, com o Rust 1.99.1 preso e as actions presas por SHA. O runner não tem OpenCode nem `.tools`, então os testes dos motores reais são pulados lá; aqui eles rodam. O selo fica nos dois READMEs.
- **1.0.1 (07/12, pedido do dono):** o ícone nítido nos tamanhos pequenos. De 16 a 48 px o `.ico` traz só a cabeça, sem a lâmpada, e a janela e a bandeja usam o quadro do tamanho da escala (`src/icons.rs`). Conferido no app em demonstração, numa tela em 125%: a barra de título e a barra de tarefas mostram a cabeça nítida. A bandeja não foi capturada (o Windows 11 põe o ícone novo entre os ocultos); os testes conferem o quadro de cada escala.
- **README e docs para o repositório público (07/12, aprovado pelo dono):** capturas novas do app 1.0.1 em demonstração em `docs/images/` (o Llama Chat contra o `mock-llm`, pelo build de desenvolvimento), seção de versões, estrutura do repositório, o índice `docs/README.md` e o `SECURITY.md`. Corrigido no README: o app importa as skills, os hooks e o `CLAUDE.md` do Claude (ligado por padrão), e a pesquisa na web do chat passa pelo Exa.
- **O repositório é público:** um commit não pode levar chave, token, dado pessoal nem captura com dados reais. O push continua só com o pedido do dono (regra 2 do `AGENTS.md`).
- **A rodada do Qwen 4 fica para a noite de 07/12, com o OK do dono.** Siga o [`GUIA-OPERADOR-NOITE.md`](GUIA-OPERADOR-NOITE.md) e o [`NOITE-FASE3.md`](NOITE-FASE3.md) (a mix b13042, `-RuntimeQwen4`).

## Estado em 04/12
- **Plano de migração e lançamento:** [`PLANO-MIGRACAO-LANCAMENTO.md`](PLANO-MIGRACAO-LANCAMENTO.md).
  - O pedido: o IA_SH_2 como frente do IA Local, com o servidor novo, antes de testar os modelos.
  - O plano traz o que falta, os fluxos, a ordem em fases e as decisões. Os cards novos entram aqui quando o dono aprovar o plano.
  - **Aprovado em 04/12, para o PC do dono** (não é para publicar).
  - **Fase 0, no mesmo dia:**
    - os commits do app;
    - o bundle de backup em `C:\IA\backup\git\`;
    - o mapeamento do servidor: um PR só integra tudo e espera o OK de push.
  - **Tudo local antes** (decisão do dono): sem push e sem PR no servidor por enquanto.
  - **Fase 1, no mesmo dia:**
    - **Servidor novo:** commit local `fc23428` no `feat/roster-qwen4-20261204`, com o roster novo, o runtime b12973, o esforço do Qwen 4 no topo e a recusa por VRAM livre medida em vez do transbordo.
    - **Deploy:** `C:\IA\Deploy-Canary-20261204.ps1`, com a prévia aprovada. **Aplicado pelo dono em 04/12 (00:58):** o `release.canary.json` mostra `v2-canary-20261204.1`, `fc23428`, `installed`.
    - O detalhe está no plano (seção 6).
- **Decisões do dono (03 e 04/12):**
  - **Ficam:** os Gemma 12B (QAT público, Uncensored e Coding-Monkey) e o gpt-oss-20b.
  - **Saem:**
    - os Qwen 3.6 e 3.8 (agent, deep, HauhauCS, Swift-1.5 e byteshape);
    - o Inkling 2 Mini;
    - o Gemma 26B A4B agentic.
  - **Entra:** o **Qwen 4 35B-A3B** (Unsloth UD-IQ3_XXS e UD-IQ1_M). O dono quer testar contexto longo: 512k e, como experimental, 1M.
- **Feito em 04/12, sem GPU:**
  - **Arquivos apagados:** 111,8 GB em `C:\IA\models`. A origem de cada um (repositório, revisão e SHA-256) ficou em `C:\IA\models\REMOVIDOS-20261203.json`, para baixar de novo se preciso.
  - **Baixados e conferidos pelo SHA-256 do LFS:** `C:\IA\models\Qwen4-35B-A3B-GGUF` (`PROVENANCE.json`, revisão `a1d33fca`).
    - O IQ1_M usa por hard link a mesma tabela de n-gramas do IQ3_XXS (11,5 GB), que é idêntica no Hugging Face.
    - O runtime oficial **b12973 ROCm 10.0** está em `C:\IA\runtimes\llama.cpp\b12973-rocm-10.0`. O primeiro release com o Qwen 4 é o b12969, e o b10549 de produção não o carrega.
  - **App:** `modelos.toml` sem as regras dos modelos que saíram e com `qwen4` → ambos. Os testes de `roles.rs` e `tests.rs` acompanham, e o agente padrão do teste ao vivo passou ao Gemma 4 12B QAT. `app-core` (papéis) 6/6 e `desktop` 145 aprovados.
  - **Kit do teste de contexto longo:** `C:\IA\tmp\qwen4-contexto` (veja `COMO-RODAR.md`).
    - Grupos: fumaça, longo (256k, 512k e 1M), divisão a 128k e qualidade.
    - Tem vigia de transbordo e passou no teste simulado. **Espera o "start" do dono para usar a GPU.**
- **Consequências, até o próximo deploy:**
  - O canary instalado (`dfa7668`) ainda lista o Qwen 3.8 agent e deep, o Qwen 3.6 e o HauhauCS. Os arquivos sumiram, então carregá-los falha; o Gemma 4 12B QAT segue normal.
  - **O deploy da Fase B (`C:\IA\Deploy-Canary-20261203.ps1`) não serve mais:**
    - o manifest do `e4d19f6` inclui os modelos apagados;
    - tirá-los pede um commit novo no servidor e um script de deploy refeito.

    Isso fica no backlog do servidor, em "Decisões do dono em 04/12".
  - O roster do Eigent aponta para o HauhauCS.
- **Para o Qwen 4 entrar no edge:**
  - **Runtime:** a entrada do b12973 no manifest.
  - **Esforço:** o `reasoning_effort` tem de ir no topo da requisição. Só dentro do `chat_template_kwargs`, o llama.cpp responde 500 ("Conflicting thinking settings"), e o schema hoje só tem `chat_template_kwargs`.
  - **Carga:** campos para `--lazy-mode on` e `--load-mode mmap`.
  - **Degraus:** com os recursos medidos pelo kit.

## Estado em 03/12
- **Decisões do dono (03/12):**
  - hoje à noite, a Fase A do roteiro (o teste ao vivo contra o servidor instalado), com os modelos padrão;
  - no próximo deploy, o atalho do ping do Claude Desktop fica ligado e os 6 modelos novos entram no canary (sem cópia de arquivo, com as capacidades desligadas);
  - S9 com commit local no servidor (`e4d19f6`);
  - as conversas se ligam aos projetos (A23), fechar a janela deixa o app na bandeja (A22) e uma sessão de agente parada por 15 min é fechada (A10).
- **Rótulo do app no edge:** resolvido. O app e os motores mandam `X-CIA-Client: ia-sh`, que é o `clientCentralApp` do edge.
- **Servidor instalado:** continua o `dfa7668` (27/11), sem os degraus. Já há 5 modelos com `function_calling` no canary: Gemma 4 12B QAT, Qwen 3.8 agent, Qwen 3.8 deep, Qwen 3.6 e HauhauCS.
- **Disco C::** 35 GiB livres (97% usado).
- **Noite de 03/12 (GPU, com o OK do dono):**
  - **Fase A do app:** feita; o relatório está em [`RESULTADOS-FASE-3.md`](RESULTADOS-FASE-3.md).
  - **Primeira noite da G1 do servidor:** feita; o relatório está em `IA_SH_2\docs\RESULTADOS-G1-20261203.md` (dados brutos em `C:\IA\tmp\g1-20261203\`).
  - **O que muda para o app:**
    - o `qwen38-27b-agent-128k`, agente padrão do roteiro, não cabe na convivência em nenhum degrau;
    - o Gemma 4 12B QAT público cabe até 128k, acerta todas as suítes de ferramentas e passou nos passos de agente pelo app;
    - a escolha do agente padrão é do dono (A16).

## Estado em 28/11
- **Testes (fim do dia 28/11):** `cargo test --workspace` passa com 286 testes, 0 falhas. Fica 1 ignorado (o teste de escrita do Hermes), e os 2 testes do Hermes são pulados porque ele está desativado. Clippy e fmt estão limpos. Os cards A1–A8, A11, A13 e A14 foram fechados contra o `mock-llm`.
- **GPU e servidor real:** nada rodou com GPU. Uma única vez, por engano, uma instância do app consultou a lista de modelos e o status do servidor real, por uns 25 s, sem inferência. Veja a nota no A10.
- **Commits:** a fase 2 e os cards de 28/11 estão no commit local `a8cda1c` do `main`, sem o `design/`. O repositório não tem remoto. Commit só quando o dono pedir.
- **Atenção:** o `desktop` não compila nesse commit. Faltam as 2 linhas do A3 em `apps/desktop/src/real/mod.rs`, que serão aplicadas quando o design do Codex terminar.
- **Pendente do dono em `design/`:** os ajustes de design feitos com o GPT (Pergaminho v2) também não foram commitados. Veja A9.

## Como pegar uma tarefa
1. Escolha um card com **Estado: aberto** cujas dependências estejam prontas.
2. Mexa só nos arquivos listados em **Arquivos**. Se precisar de outro, registre no card e combine antes.
3. Ao terminar, rode o que está em **Testes**, marque o card como "feito em <data>" e anote o que ficou.
4. Cards com **Autorização** diferente de "não" esperam o OK do dono para a parte indicada.

## Grupos que podem rodar em paralelo (sem arquivos em comum)
- **Grupo 1:**
  - A1 (`crates/engines/src/launch.rs`, `opencode.rs`)
  - A5 (`crates/memory/src/broker.rs`)
  - A11 (`apps/central-mcp`)
  - A13 (`crates/app-core/src/settings.rs`)
- **Grupo 2:**
  - A3 (`apps/desktop/ui`, Tauri e `src/commands.rs`)
  - A2 (`scripts/`, empacotamento)
- **Grupo 3, depois do Grupo 2:** A6 e A7 mexem em `apps/desktop` e em `crates/memory`, então rodam em sequência.
- **Precisam da GPU e do OK do dono:** A15 e o fim do A4.

---

## A1. O seletor de esforço chega aos motores de agente
- **Estado:** feito em 28/11 nos motores. O teste do `desktop` espera o patch do A3 em `real/mod.rs`.
- **O que cada motor manda** (provado pelos corpos gravados em `apps/spike-acp/tests/effort_headers.rs`):
  - **OpenCode:** `reasoning_effort` via `options.reasoningEffort` na entrada do modelo. O `"reasoning"` do modelo continua `false`: com `true`, o OpenCode abre a sessão na variante `low` e ignora o pedido.
  - **Codex:** `reasoning.effort` via `model_reasoning_effort`. **Sem esforço, o app escreve `"none"`:** o Codex mandava `"medium"` por conta própria para modelo desconhecido, e o edge recusa (400) esforço em modelo sem `reasoning`.
  - **Claude:** `output_config.effort` via `CLAUDE_CODE_EFFORT_LEVEL`. Sem efeito real hoje: o gateway Anthropic do edge descarta `output_config` e `thinking`. Sem a variável, o CLI manda `"high"` por padrão, também descartado.
- **No app** (`apps/desktop/src/real/agent.rs`): o esforço só vai quando o modelo tem `capabilities.reasoning`, como no chat. Ele faz parte do `SessionKey`: mudar o esforço troca a sessão.
- **Testes:** `cargo test -p engines` (17) e `-p spike-acp --test effort_headers` (9, nenhum motor pulado).
- **Ficou:** o esforço do Claude depende de o servidor repassar `output_config`. Isso vai para o backlog do servidor.
- **Contexto original:**
- **Objetivo:** o esforço (Baixo, Médio, Alto) já vai para o chat como `reasoning_effort` (`apps/desktop/src/real/chat.rs`, `effort_label`). No modo agente, porém, ele não chega a nenhum motor.
- **Arquivos:**
  - `crates/engines/src/launch.rs`: `ModelEndpoint` ganha `effort: Option<String>`;
  - `crates/engines/src/opencode.rs` (`config_for`);
  - `crates/engines/src/launch.rs` (`codex_config_toml` e o ambiente do Claude);
  - `apps/desktop/src/real/agent.rs` (`model_endpoint`).
- **Pontos de partida (confira cada um no código ou na documentação do motor antes de usar):**
  - **Codex:** `model_reasoning_effort = "low|medium|high"` no `config.toml`.
  - **OpenCode:** opções do modelo no provider dentro de `OPENCODE_CONFIG_CONTENT` (por exemplo `options.reasoningEffort`).
  - **Claude:** variável de ambiente ou configuração de pensamento do Claude Code. Veja também como o gateway Anthropic do edge traduz `thinking` para o llama.cpp: `C:\IA\IA_local_server\internal\edge\anthropic.go`.
- **Pronto quando:** cada motor envia ao `mock-llm` o campo de esforço correspondente, e um teste prova isso pelos corpos gravados (`Recorded.body`).
- **Testes:**
  - `cargo test -p engines -p spike-acp`;
  - um teste novo por motor em `apps/spike-acp/tests/`.
- **Autorização:** não.

## A2. Empacotar o app com a ponte e os adaptadores
- **Estado:** passo 1 feito em 28/11.
  - O `scripts/empacotar.ps1` rodou e montou `dist/IA_SH_2/`, com 991 MB:
    - `desktop.exe` release, com 19,8 MB;
    - `central-mcp.exe`, com 5,4 MB;
    - `modelos.toml`;
    - `.tools`.
  - O `dist/IA_SH_2/desktop.exe` abriu sem `IA_SH_CENTRAL_MCP` e sem `IA_SH_TOOLS`. Os dados ficaram numa pasta temporária, e o edge apontou para uma porta fechada. O processo ficou de pé, criou os bancos e o log saiu vazio.
  - Pelo código, a ponte é achada ao lado do executável, e o `.tools`, na pasta dele.
  - A janela não foi vista, porque o dono negou o acesso de tela ao executável empacotado.
- **O que existe:** `scripts/empacotar.ps1`.
  - Compila em release `desktop` e `central-mcp`, respeitando `CARGO_TARGET_DIR`.
  - Monta `dist\IA_SH_2\` com `desktop.exe`, `central-mcp.exe`, `modelos.toml` e `.tools\`, que tem cerca de 1 GB.
  - Opções: `-SkipTools`, `-SkipBuild` e `-Out`, que precisa ficar dentro de `dist\`.
  - Não apaga nada. `/dist/` foi para o `.gitignore`.
  - O app já acha a ponte ao lado do executável e o `.tools` na pasta dele, sem mudança de código.
- **Ficou:**
  - Rodar o script.
  - Abrir o `desktop.exe` com um `APPDATA` temporário apontado para uma porta fechada.
  - O MSI e o `tauri-cli`, que pedem OK.
- **Contexto original:**
- **Objetivo:** hoje o `central-mcp.exe` só é encontrado quando está ao lado do executável (`resolve_central_mcp` em `apps/desktop/src/real/mod.rs`) ou em `IA_SH_CENTRAL_MCP`. Os adaptadores Node vêm de `.tools/` ou de `IA_SH_TOOLS`. Sem a ponte, o agente roda sem memória e mostra um aviso.
- **Arquivos:**
  - `scripts/empacotar.ps1` (novo);
  - `apps/desktop/tauri.conf.json` (o bloco `bundle` hoje está com `active: false`).
- **Caminho sugerido:**
  1. Primeiro, um script sem dependência nova. Ele compila em release `desktop` e `central-mcp` e monta `dist/IA_SH_2/` com `desktop.exe`, `central-mcp.exe` e `modelos.toml`. Os adaptadores entram por `.tools` copiado ou por um passo de `npm install --prefix`.
  2. Depois, se o dono quiser um instalador: `bundle.externalBin` do Tauri, com o nome do binário levando o sufixo do alvo (`central-mcp-x86_64-pc-windows-msvc.exe`). Isso exige o `tauri-cli`, que é download novo.
- **Pronto quando:** `dist/IA_SH_2/desktop.exe` abre, encontra a ponte e mostra "servidor não está rodando" quando o edge está parado.
- **Autorização:** só para instalar o `tauri-cli` ou gerar um MSI.

## A3. Configurações: pasta de trabalho, skills do Claude e esforço
- **Estado:** feito em 28/11. As 2 linhas de `real/mod.rs` entraram junto com a interface Ahri. O `cargo test -p desktop` tem 40 testes verdes, e o clippy está limpo.
- **O que existe:**
  - O comando `workdir_pick` abre o diálogo nativo de pasta pela API Rust do `tauri-plugin-dialog` 2.7.3. A UI não ganhou nenhuma permissão `dialog:*`, só `allow-workdir-pick`.
  - O botão "Escolher…" fica ao lado do campo, que continua editável.
  - O interruptor "Claude carrega minhas skills e hooks" vem ligado por padrão.
  - Na prévia do navegador, o botão usa uma pasta de exemplo.
- **Testes:** 38 passaram, numa cópia com o patch.
- **Ficou:** abrir o diálogo nativo no app real. A UI não tem tema escuro.
- **Contexto original:**
- **Objetivo:**
  - Seletor de pasta para `agent_workdir`. Hoje é um campo de texto, e o modo agente se recusa a rodar sem ele.
  - Um interruptor "Claude carrega minhas skills e hooks" (`claude_load_user_config`, padrão ligado por decisão do dono).
- **Arquivos:**
  - `apps/desktop/ui/{painel.html,configuracoes.js,configuracoes.css,api.js}`;
  - `apps/desktop/src/commands.rs`;
  - `apps/desktop/Cargo.toml`;
  - `apps/desktop/capabilities/main.json`.
- **Caminho sugerido:** usar o `tauri-plugin-dialog` (crates.io) com só a permissão `dialog:allow-open`, em modo diretório. Ou um comando Rust que abra o diálogo nativo. Não abra outras permissões de plugin e mantenha a CSP.
- **Pronto quando:** a pasta escolhida aparece em `settings.toml`. O interruptor muda o que `apps/desktop/src/real/agent.rs` passa para `isolated_command_with`.
- **Testes:** `cargo test -p desktop`, mais a conferência visual com a prévia em `apps/desktop/ui`.
- **Autorização:** não.

## A4. Modo agente do Claude e do Codex pelo app completo
- **Estado:** feito em 28/11.
- **O que mudou:**
  - `Deps.claude_user_dir` diz de onde o Claude importa skills e hooks. Em produção é `~/.claude`. Nos testes é uma pasta falsa, com skill, hook, credencial e `bypassPermissions` de mentira.
  - O app só importa essa configuração quando o motor é o Claude.
- **Testes nos três motores, pelo `RealBackend`** (`apps/desktop/src/real/tests.rs`):
  - reuso de sessão e histórico;
  - rota e chave certas: Claude em `/v1/messages` com a chave do gateway, os outros com a de inferência;
  - permitir uma vez e negar, com o arquivo escrito ou não;
  - a permissão não passa para o turno seguinte, e um pedido sem resposta é negado quando o prazo acaba;
  - memória liberada e negada pela ponte real, com auditoria.
- **Só no Claude:** o interruptor ligado importa a pasta falsa, e nunca a real nem a credencial; desligado, não importa nada; trocá-lo troca a sessão.
- **Só no Codex:** sem esforço vai `"none"`; com `reasoning`, vai o esforço pedido.
- **Resultado:** `cargo test -p desktop` com 74 testes, junto com o A6, nenhum motor pulado. Não apareceu defeito no app.
- **Ficou:**
  - "permitir na sessão" fazendo o motor parar de perguntar;
  - o esforço do Claude e do OpenCode conferido pelo app.
- **Contexto original:**
- **Objetivo:** os testes do `RealBackend` (`apps/desktop/src/real/tests.rs`) só cobrem o OpenCode. Pela sessão de motor (`apps/spike-acp/tests/session.rs`), o Claude e o Codex já passam.
- **Arquivos:** `apps/desktop/src/real/{tests.rs,agent.rs}`.
- **Pontos de atenção:**
  - O Claude usa a rota Anthropic do edge com a credencial `claude-gateway`. Nos testes, use uma chave falsa por ambiente.
  - O Claude adia as ferramentas MCP: o modelo precisa chamar `ToolSearch` antes. O `mock-llm` já trata isso.
  - O Codex encerra uma rodada negada como `Cancelled`.
  - O Codex não pede permissão para ferramentas MCP, só a concessão de memória.
- **Pronto quando:** existem testes equivalentes aos do OpenCode (reuso de sessão, permissão uma vez ou negada, eventos de ferramenta, arquivo escrito ou não) para o Claude e o Codex.
- **Autorização:** não para o mock. A rodada com modelo real entra no A15.

## A5. Restringir o named pipe ao usuário atual
- **Estado:** feito em 28/11.
- **O que mudou:** `crates/memory/src/pipe_security.rs` monta o descritor `D:P(A;;GRGW;;;<SID do usuário>)`. É uma DACL protegida, com um único ACE. O `GENERIC_WRITE` já cobre `FILE_CREATE_PIPE_INSTANCE`. Toda instância do pipe, inclusive as do laço de aceite, nasce com esse descritor e com `reject_remote_clients(true)`. Sem descritor, o `bind` falha.
- **Testes:** um teste lê a DACL de volta (`GetSecurityInfo`) e acha 1 ACE, do usuário, protegida. Outro faz 6 conexões seguidas. Os testes da ponte passam com os três motores.
- **Ficou:** não foi testado que outro usuário fica de fora, porque não há outra conta para tentar. Processos do mesmo usuário continuam passando, e quem os barra é o token por sessão.
- **Contexto original:**
- **Objetivo:** o pipe de concessões (`crates/memory/src/broker.rs`, `Broker::bind`) usa as permissões padrão do Windows. Hoje quem protege é o token por sessão. O objetivo é que só o usuário dono do processo consiga abrir o pipe.
- **Arquivos:** `crates/memory/src/broker.rs` e `crates/memory/Cargo.toml` (`windows-sys`).
- **Caminho sugerido:**
  1. Montar um descritor de segurança a partir de SDDL com o SID do usuário atual: `ConvertStringSecurityDescriptorToSecurityDescriptorW`, com uma DACL só para o usuário e `GENERIC_READ|GENERIC_WRITE`.
  2. Criar o pipe com `ServerOptions::create_with_security_attributes_raw` do tokio, que é `unsafe`. Documente o invariante.
  3. Manter `reject_remote_clients(true)`.
- **Pronto quando:** um teste confirma que o pipe abre para o próprio usuário. A DACL é lida de volta (`GetSecurityInfo`) e só tem o SID do usuário. Os testes do broker continuam verdes.
- **Autorização:** não.

## A6. Tela de memória: perfil, projetos, memórias e auditoria
- **Estado:** feito em 28/11.
- **Comandos**, cada um com uma permissão `allow-*`:
  - memórias: `memory_list`, `memory_save` e `memory_delete`;
  - projetos: `project_list`, `project_save` e `project_delete`;
  - perfil: `profile_get`, `profile_set` e `profile_delete`;
  - auditoria: `audit_recent`. Não existe comando que edite ou apague a auditoria.
  - A validação fica num lugar só (`backend.rs`), com limites alinhados aos cortes da ponte.
- **Tela:** é a página de memória da Ahri (`ui/memoria.js` e `memoria.css`).
  - Abas Perfil, Projetos, Memórias e Auditoria, com busca. Apagar pede confirmação na própria linha.
  - A auditoria mostra os itens entregues como lista. Ela nunca mostra o token nem o id de sessão.
  - O fluxo de concessão continua igual.
- **Testes:** 16 novos, entre eles o de ponta a ponta. Uma memória cadastrada pela tela é achada pelo OpenCode com `memoria_buscar`, e o `audit_recent` mostra a leitura com o id. O `memory` ganhou `list_memories` e `count_memories` (43 testes).
- **Ficou:**
  - Não há paginação: a lista vai até 1000 memórias.
  - Uma chave do perfil não se renomeia: é preciso apagar e criar de novo.
  - A tela foi conferida só no navegador, não no app Tauri.
- **Contexto original:**
- **Objetivo:** hoje a memória só existe pela API (`MemoryStore`). O dono precisa ver, criar, editar e apagar perfil, projetos e memórias, e consultar a auditoria (quem leu o quê e quando, e o que foi negado).
- **Arquivos:**
  - `apps/desktop/src/{backend.rs,commands.rs,real/mod.rs,demo.rs}` com comandos novos: `memory_list`, `memory_save`, `memory_delete`, `profile_get`, `profile_set`, `audit_recent`;
  - `apps/desktop/build.rs` e `capabilities/main.json` (registrar os comandos);
  - `apps/desktop/ui/*`.
- **Regras:**
  - Só o app escreve no banco.
  - A ponte MCP continua só leitura.
  - Apagar pede confirmação na UI.
  - A auditoria não pode ser editada.
- **Pronto quando:** dá para cadastrar uma memória na UI e encontrá-la pelo `memoria_buscar` de um agente com concessão. A auditoria mostra a leitura.
- **Autorização:** não.

## A7. Guardar as conversas
- **Estado:** feito em 28/11, com o banco e a ligação. `cargo test -p desktop` passa com 89 testes, nenhum motor pulado, e clippy e fmt estão limpos.
- **Ligação** (`apps/desktop/src/real/history.rs` e `ui/conversas.js`):
  - **O que é gravado:** em `chat_send`, a fala do usuário antes de rodar. A resposta em `Completed`; o parcial não vazio em `Cancelled`; nada do assistente em erro. Raciocínio e ferramentas não entram.
  - **Histórico do chat:** o backend real monta pelo banco e ignora o `history` da UI.
  - **Agente:** uma sessão nova numa conversa com mensagens recebe, só no primeiro prompt, o bloco "Contexto desta conversa até aqui:", com as mensagens mais recentes que cabem em 12.000 caracteres.
  - **Modo:** a conversa fica no modo em que nasceu.
  - **Comandos:** `conversation_list`, `conversation_get`, `conversation_rename` e `conversation_delete`. O último também fecha a sessão de agente.
  - **Barra lateral:** "Recentes" lista as conversas reais, e "Projetos" vem da memória. "Fixados" e as conversas de exemplo saíram, e o rodapé de prévia só aparece fora do Tauri.
  - **Teste de separação:** um teste confere que o texto das conversas não aparece no `memoria.db`.
- **Ficou:**
  - ~~a conversa não se liga a um projeto~~ (feito em 03/12, card A23);
  - não há busca nem fixar;
  - ao reabrir uma conversa de agente, aparece só o texto, sem ferramentas e permissões do passado;
  - o `session/load` do ACP não foi verificado.
- **Conferência no app Tauri:** não houve. O "Spotifast", fixado por cima, impediu os cliques. O fluxo foi conferido no navegador pelo agente e pelos testes.
- **O que existe:** `app_core::conversations::ConversationStore`, em `%APPDATA%\IA_SH_2\conversas.db`.
  - Recusa um arquivo chamado `memoria.db`.
  - Usa `foreign_keys`, `secure_delete` e `user_version = 1`.
  - Operações: `create`, `append_message`, `list_recent`, `get`, `rename` e `delete`.
  - O id vem de quem chama (o `conversationId` da UI), com até 128 bytes. A API é síncrona: em tokio, chame em `spawn_blocking`.
  - Testes: `cargo test -p app-core` (43, 12 do módulo).
- **Falta na ligação:**
  - Gravar a mensagem do usuário ao enviar e a do assistente ao fim do stream. Decidir o que fazer com uma resposta parcial em erro ou cancelamento.
  - Comandos para a barra lateral listar, abrir, renomear e apagar conversas.
  - No chat, montar o histórico pelo banco e não mais pelo que a UI reenvia, sem duplicar a mensagem atual.
  - No agente, uma conversa antiga ganha sessão nova, que não conhece o histórico. É preciso reinjetar o contexto. O `session/load` do ACP não foi verificado.
  - Tirar as sobras de demonstração da interface Ahri, que aparecem também no app real:
    - as conversas fixas da barra lateral ("Pensar a interface do projeto", "Organizar minhas referências", "Comparar os motores de agente");
    - o rodapé "Prévia Ahri · conteúdo de demonstração";
    - o envio a partir de "Nova conversa", que hoje cai na conversa fixada de exemplo.
- **Contexto original:**
- **Objetivo:** hoje as conversas vivem só na aba (a UI reenvia o histórico). Elas precisam persistir entre aberturas do app, e a barra lateral precisa listar as recentes e os projetos de verdade.
- **Arquivos:**
  - um módulo novo, por exemplo `crates/app-core/src/conversations.rs` ou um crate próprio;
  - `apps/desktop/src/*`;
  - `apps/desktop/ui/*`.
- **Regra importante:** as conversas ficam num banco separado (por exemplo `%APPDATA%\IA_SH_2\conversas.db`), e não no `memoria.db`. A ponte MCP só pode alcançar a memória que o dono cadastrou, nunca o histórico.
- **Pronto quando:**
  - abrir o app de novo mostra as conversas anteriores;
  - a sessão de agente de uma conversa antiga é recriada sob demanda (o `AgentSession` não sobrevive ao fechamento do app);
  - apagar uma conversa a remove do banco.
- **Autorização:** não.

## A8. Rotular o tráfego dos motores no edge
- **Estado:** feito em 28/11.
- **O que mudou:** os três motores mandam `X-CIA-Client: ia-sh-2` em toda requisição. O teste confere todas as requisições gravadas, não só as de geração.
  - Claude: `ANTHROPIC_CUSTOM_HEADERS`.
  - Codex: `http_headers` no provedor.
  - OpenCode: `headers` nas opções do provedor.
  - As constantes são `engines::CLIENT_HEADER` e `engines::CLIENT_LABEL`.
- **Nome:** ficou `ia-sh-2`. O edge do `feat/edge-gate-fifo` aceita qualquer rótulo explícito válido, e o cabeçalho vale mais que o palpite pelo User-Agent, então o servidor não precisa de mudança. A constante `clientCentralApp = "ia-sh"` de lá só serve ao palpite pelo User-Agent. Renomear é opcional, no S1.
- **Contexto original:**
- **Objetivo:**
  - O app envia `X-CIA-Client: ia-sh-2` nas requisições dele, mas os motores (opencode, claude, codex) falam direto com o edge, e o edge os rotula pelo User-Agent. No status, então, não dá para saber se o agente do app está usando a vaga.
  - O servidor conhece o rótulo `ia-sh` (`clientCentralApp` em `internal/edge/clients.go`, no branch `feat/edge-gate-fifo`), mas o app envia `ia-sh-2`. Combine um nome só com o card S1 do backlog do servidor.
- **Arquivos:** `crates/engines/src/{launch.rs,opencode.rs}` e `crates/edge-client/src/lib.rs` (se o nome mudar).
- **Pontos de partida (confira cada um antes de usar):**
  - Claude Code aceita cabeçalhos extras por `ANTHROPIC_CUSTOM_HEADERS`.
  - O Codex aceita `http_headers` no provider do `config.toml`.
  - O OpenCode aceita `headers` nas opções do provider.
- **Pronto quando:** o `mock-llm` recebe `X-CIA-Client` em toda requisição de cada motor, provado por `Recorded.headers`.
- **Autorização:** não.

## A9. Higiene do design antes de qualquer push
- **Estado:** feito em 28/11. A pedido do dono, o design entrou no commit `f32fb92`:
  - o Pergaminho v2;
  - o `design/ahri/` (guia e 34 capturas) e o `docs/RESULTADOS-INTERFACE-AHRI.md`, trazidos do branch do Codex.
  - O nome completo do dono no preview do Pergaminho foi trocado por "Usuário" antes do commit.
  - Depois, saiu o token `font-pplxsans`, que nada usava: do `tokens.json`, do `tokens.css` regenerado, da cópia do app e das notas. O README do design passou a usar a porta 8765, a mesma do `pergaminho-preview` no `.claude/launch.json`.
- **Interface definitiva (28/11):** é a "Ahri", feita pelo Codex no branch `codex/ahri-ui-preview-20261128`, na worktree `IA_SH_2-ahri-ui`.
  - Ela entrou em `apps/desktop/ui/` por merge de três vias, arquivo por arquivo, sem `git merge`: base `ef8cec9`, `main` com o A3 e `275ac88`. Não houve conflito.
  - Só as 3 imagens de `assets/ahri/` (3,8 MB) ficaram no branch, porque a interface ativa não as usa.
  - Foi conferida no app Tauri, em modo de demonstração: WebView2 com a CSP do app, envio pela ponte IPC, temas claro e escuro, e o log sem erros.
- **Pergaminho:** é o design system anterior. Fica no repositório como referência, mas o app usa a Ahri.
- **Ficou:** nada.

## A10. Medir o peso do app
- **Estado:** parcial em 28/11.
- **Medido:** o app parado por 10 minutos (`dist/`, modo de demonstração).
  - A memória em uso total fica estável em uns 395 MB, e a privada em uns 275 MB, em 7 processos.
  - O processo do app fica em 30 MB, e o resto é do WebView2.
  - A tabela e a recomendação estão em `docs/RESULTADOS-FASE-2.md`: não mexer no WebView2 agora.
- **Falta:**
  - Medir com conversa longa e com sessão de agente aberta. As duas precisam de interação na janela, e o acesso de tela foi negado ao executável empacotado e bloqueado por uma janela fixada por cima.
  - ~~Decidir se vale encerrar sessões de agente ociosas.~~ Decidido e feito em 03/12: uma sessão parada por 15 min é fechada (`Deps::agent_idle_timeout`, `agent::DEFAULT_IDLE_TIMEOUT`). A próxima mensagem abre outra, com o histórico guardado reinjetado no primeiro prompt. Testes: `an_idle_agent_session_is_closed_and_the_next_turn_gets_the_history` e `a_session_used_again_before_the_idle_timeout_stays_open`.
  - O script de medição está em `scripts/medir-ram.ps1`.
- **Nota (28/11):** numa tentativa de trazer a janela de teste para a frente, uma segunda instância do app abriu sem as pastas temporárias. Por uns 25 s, ela consultou a lista de modelos e o status do servidor real, sem inferência, e criou um `conversas.db` vazio em `%APPDATA%\IA_SH_2`. Para testes, o app só abre pelo terminal, com pastas temporárias.
- **Contexto original:**
- **Objetivo:** com o WebView2, o app soma ~361 MB de RAM, dos quais ~183 MB são privados. O processo do app é de 35 MB. Falta medir com o app ocioso por 10 min, com conversa longa e com sessão de agente aberta. Depois, avaliar opções do WebView2 (`additionalBrowserArgs` no `tauri.conf.json`) e se vale encerrar sessões de agente ociosas (hoje são até 3 por conversa, guardadas).
- **Pronto quando:** existe uma tabela de medições em `docs/RESULTADOS-FASE-2.md` ou num relatório novo, com a recomendação.
- **Autorização:** não. O servidor fica parado, e o app roda em modo real mostrando "servidor parado" ou em `IA_SH_DEMO=1`.

## A11. Acentos embaralhados nas descrições MCP vistas pelo Codex
- **Estado:** não reproduzido em 28/11, com teste de regressão.
- **O que se viu:**
  - O Codex (adaptador 2.12.1) manda as 4 descrições em UTF-8 correto ao `mock-llm`, inclusive sob `chcp 850`, `1252` e `437`.
  - O stdout do `central-mcp` é UTF-8 limpo.
  - O relato original pode ter sido de exibição (console com outra página de código), de outra versão do Codex ou da UI.
- **Teste:** o `bridge()` de `mcp_bridge.rs` compara cada descrição recebida com a esperada, em todo motor.
- **Ficou:** rever no A15, com o Codex e um modelo reais.
- **Contexto original:**
- **Objetivo:** o Codex mostra as descrições das ferramentas do `central-mcp` com os acentos quebrados (mojibake). Os resultados das ferramentas chegam certos.
- **Arquivos:** `apps/central-mcp/src/*` e um teste em `apps/spike-acp/tests/mcp_bridge.rs`.
- **Caminho sugerido:** capture com `IA_SH_ACP_TRACE=1` e com o corpo gravado pelo `mock-llm`. Veja se o defeito está no stdout do `central-mcp` (UTF-8 garantido?) ou na leitura do Codex. Se for do Codex, contorne no texto: descrições sem acento ou com escape, o que for mais limpo.
- **Autorização:** não.

## A12. Travamento do Hermes (adiado pelo dono)
- **Estado:** adiado. Só comece se o dono pedir.
- **Sintoma:** depois de uma escrita aprovada, o Hermes trava em "Creating new local environment" (`tools/environments/local.py`). O `HERMES_GIT_BASH_PATH` não resolveu.
- **Hipóteses:**
  - o `bash.exe` do WSL em WindowsApps, que vem antes no PATH;
  - `_find_bash` recusando o Git do sistema;
  - o bash de login herdando o stdin do ACP;
  - o `.bashrc` do dono.
- **Como reativar para testar:** `IA_SH_ENABLE_HERMES=1`. O teste de permitir escrita fica com `#[ignore]` em `apps/spike-acp/tests/engines_mock.rs`.

## A13. Configurações mais tolerantes
- **Estado:** feito em 28/11.
- **O que mudou:** o `settings.toml` é lido primeiro como tabela TOML. Se algum valor não serve (enum inválido ou tipo errado, inclusive dentro de `[profile]`), o app parte dos padrões e aceita um campo por vez. Cai só o que é inválido, e o aviso diz qual (`effort = "enorme"`). O `.bak` ficou só para o arquivo que nem é TOML. O arquivo não é regravado na leitura.
- **Testes:** `cargo test -p app-core` (31 testes, 4 novos) e clippy limpo.
- **Ficou:** nada.

## A14. A auditoria registra o que foi entregue
- **Estado:** feito em 28/11. Falta rodar o `cargo test -p desktop`, que espera o patch do A3.
- **Protocolo (aditivo no v1):**
  - O pedido ganha `notify_delivery: true`.
  - A permissão volta com `audit_id`.
  - A ponte manda `{"type":"delivered","audit_id","result_ids"}` pela mesma conexão e recebe `{"ack":"delivered"}` ou `{"ack":"ignored"}`. Essa resposta não tem `decision`, então nunca é lida como permissão.
- **Regras:**
  - O aviso só preenche `result_ids` de uma permissão que aquela conexão recebeu, uma vez.
  - Token errado, sessão errada, aviso repetido ou aviso desconhecido viram `ack ignored` e uma linha `delivered_*` na auditoria.
  - Se a ponte prometeu avisar e a conexão fechou sem o aviso, a auditoria ganha uma linha `delivery_unconfirmed`.
  - Pontes antigas recebem a mesma resposta de antes, byte a byte.
  - A lista guarda no máximo 100 ids, cada um com até 64 caracteres.
- **Testes:** `memory` (42), `central-mcp` (8) e `mcp_bridge` (6). Na ponte, permitir grava `("allow_once","1")` e negar grava `("deny","")`.
- **Ficou:** uma leitura com zero resultados não se distingue de uma ponte antiga. O A6 deve mostrar `result_ids` como lista, porque ele pode trazer chaves do perfil.
- **Contexto original:**
- **Objetivo:** a coluna `result_ids` da auditoria fica vazia, porque o broker só vê o pedido. A ponte deve mandar um segundo aviso, "entregue", com os ids devolvidos.
- **Arquivos:**
  - `crates/memory/src/broker.rs`: mensagem nova do protocolo v1, aditiva;
  - `apps/central-mcp/src/server.rs`.
- **Regra:** o aviso de entrega nunca conta como permissão. Se ele falhar, a leitura já aconteceu, e o broker registra a falha.
- **Autorização:** não.

## A15. Primeira rodada com modelo real (precisa da GPU)
- **Estado:** Fase A feita em 03/12, de madrugada, com o "start" do dono. O relatório está em [`RESULTADOS-FASE-3.md`](RESULTADOS-FASE-3.md).
  - **Chat (Gemma 12B):** 3/3.
  - **Agente com o Gemma 12B:** OpenCode 4/5, Claude 5/5 e Codex 4/5, depois de duas correções no app (a chave do Claude como Bearer e a busca na web do Codex desligada). Os inconclusivos são do modelo.
  - **O Qwen 3.8 agent 128k não coube** no modo de convivência: 2,1 GiB na memória compartilhada. O vigia parou o teste. Repetir na Fase B, num degrau menor.
  - **Falta:** a Fase B, depois do deploy do `feat/context-tiers-edge`.
  - **Noite de 08/12 (noite 1 da fase 3, segunda rodada):**
    - o `ao-vivo-gemma` passou: 22 passaram, 0 falharam e 6 inconclusivos, todos do modelo;
    - o Qwen 4 no agente (`ao-vivo-qwen4`) espera o deploy do elenco definitivo (A16), porque o b12973 do manifesto instalado não enxerga a GPU.
- **Preparo (30/11):** feito antes da primeira rodada; o detalhe segue abaixo.
- **Preparo (30/11):**
  - o roteiro está em [`ROTEIRO-TESTES-LLM.md`](ROTEIRO-TESTES-LLM.md): o que falta antes, o checklist da noite, a ordem das rodadas e quando parar;
  - o teste ao vivo `apps/desktop/src/real/tests_live.rs` faz o roteiro abaixo pelo backend real e grava `RESUMO.md` e `resultados.jsonl` em `target/ao-vivo/<data>`. Ele é `#[ignore]` e só começa com `IA_SH_LIVE=1`;
  - travas: dados temporários; nunca o `~/.claude` real; a interface do teste só libera o arquivo combinado e as ferramentas da memória; o controle do servidor é o falso; ele recusa o servidor ocupado;
  - provado sem servidor: as travas (4 testes) e a saída antes de qualquer conexão sem a variável;
  - **ainda não rodou contra o servidor real.** Com o servidor atual (`dfa7668`) ele cobre chat, agentes, permissões, memória e cancelamento; os degraus dependem do deploy do `feat/context-tiers-edge`.
- **Pré-requisitos:**
  - o servidor com o branch `feat/edge-gate-fifo` em produção (veja o backlog do servidor);
  - o edge ocioso;
  - o Eigent e o Claude Local fechados.
- **Roteiro:**
  1. Chat com o modelo público (Gemma 4 12B QAT).
  2. Modo agente com o OpenCode e um modelo de agente que já tenha `function_calling` (desde 04/12, o Gemma 4 12B QAT; o Qwen 3.8 saiu), numa pasta de teste descartável.
  3. Repetir com o Claude e o Codex.
  4. Concessão de memória liberada e negada.
  5. Cancelar no meio.
- **O que medir:** tempo até o primeiro token, t/s, RAM e VRAM (com `C:\IA\tmp\ram-otimizacao-20261127\Medir-Memoria.ps1`), e o peso do prompt de sistema de cada motor (`--dump-requests` no `spike-acp`).
- **Pronto quando:** existe um relatório `docs/RESULTADOS-FASE-3.md` com os números e os problemas encontrados.
- **Autorização:** sim, o "start" do dono para usar a GPU.

## A16. Papéis dos modelos (chat, agente, ambos)
- **Estado:** contínuo.
- **Onde:** `apps/desktop/modelos.toml`. Uma cópia em `%APPDATA%\IA_SH_2\modelos.toml` substitui a embutida. Vale a primeira regra que casar com o nome do modelo, e um modelo sem regra só aparece no chat.
- **Elenco definitivo (decisão do dono, 08/12):**
  - **Gemma 4 12B QAT:** o modelo padrão do chat e do agente.
  - **Qwen 4 35B-A3B:** o de contexto longo, em dois arquivos:
    - UD-IQ3_XXS, o de qualidade;
    - UD-IQ1_M, o rápido, com o 1M experimental.
  - **gpt-oss 20B.**

  - **Validação preparada (08/12):** a noite 3 (`scripts/noite-fase3.ps1 -Noite 3`, guia no `NOITE-FASE3.md`, seção 6) e o deploy do elenco (`C:\IA\Deploy-Canary-20261208.ps1`, que o dono aplica elevado).
  - **gpt-oss a 256k (decisão do dono, 08/12):** testar, além do 128k, um 256k experimental. É o passo `kit-gptoss` da noite: a retenção a ~230 mil tokens, com o YaRN do arquivo e com o dobrado.

  Os três ficam em "ambos". As regras não mudaram, só as notas. Os perfis medidos estão no branch `config/elenco-definitivo-20261208` do servidor (commit local, sem push). Os números estão em [`RESULTADOS-FASE-3.md`](RESULTADOS-FASE-3.md), seção "Elenco definitivo".
- **Para o dono decidir (03/12):**
  - **Agente padrão:** os Qwen 3.8 de 27B só rodam no modo dedicado. O Gemma 4 12B QAT cabe na convivência e passou nos testes de agente.
  - **Candidatos:** o Coding-Monkey perde a instrução a partir de 48k, e o gpt-oss decodifica a 31 t/s. Os números estão no `RESULTADOS-G1-20261203.md` da G1.
- **Classificação do dono (28/11):**
  - **Ambos:** gpt-oss-20b, Swift-1.5 Qwen3.8, Qwen 3.8 byteshape, Qwen 3.6, Qwen 3.8.
  - **Agente:** gemma-4-26B-A4B-agentic, Coding-Monkey.
  - **Só chat:** Gemma Uncensored, HauhauCS, Grug, Inkling. O Inkling ainda não foi avaliado para agente.
  - **Mudança de 29/11:** o Gemma 4 12B QAT passou a "ambos", por causa do degrau 1M experimental no chat e no agente. A regra do gpt-oss passou a casar com o id `gptoss-...`.
  - **Mudança de 04/12:**
    - saíram as regras dos Qwen 3.6 e 3.8, do Swift, do byteshape, do Gemma 26B e do Inkling, porque os modelos foram apagados;
    - entrou `qwen4` → ambos;
    - a regra `hauhaucs` → só chat ficou, como proteção para variantes futuras.
- **Ao mudar:** quando a campanha com GPU aprovar ou reprovar um modelo, atualize a regra e os testes de `crates/app-core/src/roles.rs`.

## A17. Perfis por modelo: contexto adaptável e ajustes de chat e agente
- **Estado:** a parte do app foi feita em 29/11, contra o `mock-llm`. A do servidor está em andamento (backlog do servidor, S2/S3). O contrato está em [`CONTRATO-PERFIS.md`](CONTRATO-PERFIS.md).
- **O que existe no app:**
  - **Preferências:** `crates/app-core/src/{profiles,model_prefs}.rs` guardam as suas sobrescritas por modelo e modo em `%APPDATA%\IA_SH_2\model-prefs.toml`. O "Liberar esforço experimental" fica no `settings.toml`.
  - **Cliente do servidor:** `crates/edge-client/src/profile.rs` lê o bloco `cia`, os cabeçalhos de degrau e o erro de estouro.
  - **Chat:** manda `X-CIA-Context` e `X-CIA-Sampling` e ajusta o histórico à janela do degrau. Num estouro, apara e tenta de novo uma vez.
  - **Motores** (OpenCode, Claude, Codex): levam os dois cabeçalhos em toda chamada, com a janela e o ponto de compactação de cada motor. O `SessionKey` reinicia a sessão quando um ajuste muda.
  - **Proteção contra repetição:** quando o contexto estoura, o OpenCode repete a mesma chamada sem parar. O app cancela o turno que fica 90 s sem avançar.
  - **Interface Ahri:** submenus Contexto e Esforço, o interruptor experimental e "Ajustes por modelo" nas configurações. As capturas estão em `design/ahri/evidencias/perfis-*.jpg`.
- **Limitações conhecidas:**
  - **Compactação do Claude:** ele compacta em `janela − min(saída, 20000) − 13000`, antes do ponto do degrau. Em janelas pequenas, ele também esconde as descrições das skills importadas.
  - **Migração do esforço:** o esforço global antigo pode virar um nível que não é livre num modelo pesado. Nesse caso aparece um aviso por execução, e o app usa o padrão.
- **Falta (com GPU, depois do "start"):** os itens 1 a 8 da seção de GPU do plano aprovado. Em resumo: medir cada degrau e o 1M experimental, confirmar o estouro e a subida de degrau no servidor real, e conferir que cada campo de amostragem chega ao llama.cpp.
- **Autorização:** sim, para a GPU.

## A18. Painel do servidor, velocidade e anel de contexto
- **Estado:** feito em 29/11, contra o `mock-llm` e na prévia do navegador. Pedido e aprovado pelo dono; registrado em `design/ahri/README.md`.
- **Interface** (`ui/servidor.js`, `ui/servidor.css`, `painel.html`):
  - painel "Servidor" à direita, com estado, recursos (a lente e o veredicto "cabe / não cabe" do monitor), sensores, avisos e modelos;
  - depois do seletor de modelo, a velocidade e o anel de contexto, que só mostra (balão no hover e no foco);
  - o motor virou o submenu "Motor" do menu de modelos, nos dois modos;
  - **página completa** (`ui/servidor-pagina.js`), aberta por "Painel do servidor" no menu do usuário: Visão geral, Modelos (com as habilidades de cada modelo), Requisições e Conexão. É a UX do `feat/monitor-ux` no padrão do app, só de leitura.
- **Backend:**
  - comando `server_detail` para a página completa: o resumo do painel, o snapshot do monitor como veio (ou o status e a telemetria do edge) e os endereços;
  - comando `server_snapshot` (`src/server_view.rs`, `src/real/server.rs`): lê o snapshot do monitor (`/api/snapshot`, 5 portas acima do edge, ou `monitor_url` no `settings.toml`). Sem o monitor, usa o status e a telemetria do edge (`/api/v1/inference`). Só o plano de controle, sem a chave de inferência;
  - modo agente: durante o turno, o app lê a telemetria do edge a cada 1 s e manda `ChatEvent::Metrics` (velocidade e contexto da última chamada do motor). A janela vai no começo do turno. No chat, a velocidade e o contexto saem do `usage` do stream.
  - `mock-llm` ganhou `set_inference` e `set_monitor_snapshot` (só acréscimo).
- **Testes:** `cargo test -p desktop` (120, inclusive `tests_server`, com o OpenCode), `-p edge-client`, `-p app-core`, `-p mock-llm`; clippy e fmt limpos.
- **Ficou:**
  - conferir no app Tauri e com o monitor e o edge reais (precisa do OK do dono);
  - uma conversa reaberta mostra o anel vazio até a próxima resposta (o contexto não é guardado);
  - o contexto do agente é o da última chamada do motor; a compactação de cada motor não aparece no anel;
  - o `context_tokens` da requisição em andamento é a janela, não o prompt: durante a leitura do prompt, o painel não mostra quantos tokens entram;
  - a página completa não carrega nem troca modelos (fica no monitor) e não exporta a Rodada (o app não tem permissão de arquivo).
- **Contrato com o servidor:** o app lê campos do `/api/snapshot` do monitor e do `/api/v1/inference` do edge. Mudanças nesses formatos devem só acrescentar (nota no S10 do backlog do servidor).

## A19. Profundidade e movimento da interface
- **Estado:** feito em 29/11 na prévia; registrado em `design/ahri/README.md`.
- **O que mudou** (`ahri.css`, `painel.js`, `ahri.js`, `ligacao.js`, `servidor.css`):
  - início com o compositor no centro, que desliza para a base na primeira mensagem (View Transitions);
  - escala de sombras em três níveis;
  - menus, diálogo e avisos com entrada curta;
  - três pontos enquanto a resposta não começa;
  - a troca de tema esmaece.
- **Ficou:** conferir no WebView2 do app (a prévia é Chromium; o WebView2 do Windows 11 também tem View Transitions e `@starting-style`).

## A20. Barra do Windows, barras animadas, Memória e Projetos
- **Estado:** feito em 29/11 na prévia e com `cargo check`/`clippy`/testes; falta o dono validar no app (ele pediu para fazer o build).
- **O que mudou:**
  - `src/title_bar.rs` e o comando `window_theme`: a barra nativa pintada pelo DWM nas cores do tema. O `windows-sys` entrou como dependência só no Windows;
  - as duas barras laterais deslizam (`servidor.css`, `ahri.css`);
  - o menu do usuário ficou só com Perfil, Painel do servidor e Todas as configurações;
  - a Memória foi reescrita (`memoria.js`, `memoria.css`) e mora só nas configurações: Personalização → Sobre você; Memória → acesso dos agentes, memórias salvas e histórico. Um pedido de agente abre as configurações em Memória, e fechar sem responder nega;
  - Projetos ganhou páginas próprias (`projetos.js`): a lista e uma página por projeto (rota `p-<id>`);
  - o `show()` passou a avisar a troca de tela com o evento `ia:route`. Com a transição de visualização, a troca acontece depois do `hashchange`; quem dependia dele (o painel completo, o anel e os projetos) agora escuta o evento.
- **Ficou:**
  - a barra de título só foi conferida na compilação; falta ver no Windows 11;
  - as conversas ainda não se ligam a um projeto (continua como no A7).

## A21. Revisão de ponta a ponta da interface
- **Captura do dono, depois da revisão de 06/12:** corrigido o cabeçalho que ficava claro quando a busca do Llama Chat escurecia a conversa. `llama.js` informa os diálogos, `superficie.js` sincroniza o bloqueio e `ahri.css` completa o fundo na camada externa. Conferidos abertura e fechamento no Tauri/WebView2 com mock, com e sem painel lateral. 26 testes do chat passaram novamente; build e sintaxe JS limpos. [Evidência e detalhes](RESULTADOS-UX-20261206.md#correção-posterior-fundo-da-busca-apontado-pelo-dono).
- **Revisão da reorganização em 06/12:** [cobertura, limites e evidências](RESULTADOS-UX-20261206.md). Conferidos navegador com CSP e Tauri/WebView2 em demonstração, com `mock-llm`, temas claro/escuro e janela mínima. Corrigidos: Ctrl + Enter ignorado pelo Llama Chat, painel lateral sobre a página completa, transparência da gaveta e textos/atalhos residuais. 238 testes do desktop aprovados (2 ignorados), sem aviso de motor/ponte ausente na rodada final; build, clippy, fmt e sintaxe JS limpos. **Ficam:** integração real/GPU/Exa, inicialização do Windows, operação física da bandeja, seleção nativa de pastas e importação completa; alvos de texto compactos registrados no relatório. **Arquivos deste refino:** `ui/{ligacao.js,superficie.js,servidor-pagina.js,servidor.css}`, `llama-chat/ia-sh/{estado.js,llama.js}`, `src/real/chat_ui.rs`, este card, relatório e guia/capturas Ahri.
- **Estado:** revisão inicial feita em 29/11 na prévia com CSP; a revisão de 06/12 também conferiu o Tauri/WebView2 em demonstração. A validação do app instalado contra o servidor real continua com o dono.
- **Bugs corrigidos:**
  - **as barras de recursos ficavam vazias no app real.** O `el()` do `servidor.js` punha `style` com `setAttribute`, que a CSP (`style-src 'self'`) barra. Na prévia, sem CSP, elas apareciam. Agora a largura vai pelo CSSOM (`node.style.cssText`);
  - **telas abaixo de 760 px:** a coluna da barra lateral continuava com 260 px vazios, e no celular a conversa ficava com 115 px. A regra estreita do `ahri.css` perdia para o `.app { --nav-col }` do `servidor.css`, que vem depois. Ela foi para o `servidor.css`, depois da base;
  - **recarregar a janela numa conversa** abria o início, e clicar nessa conversa não fazia nada, porque o endereço não mudava. O `conversas.js` mostra a conversa quando a lista chega, ou limpa o endereço se ela não existe mais;
  - **a grade `.app` rolava de lado** (por foco, Ctrl+F ou `scrollIntoView`), porque o painel fechado fica além da borda. Agora é `overflow: clip`;
  - **trocar de tela depressa** deixava um `AbortError` sem tratamento no console, e a transição pulada tirava a marca `data-vt` da que ainda rodava. Agora o `withTransition` ignora o pulo, e só a transição mais recente limpa a marca.
- **Refinos visuais:** estão no `design/ahri/README.md` (seção "Revisão de ponta a ponta").
- **Auditoria dos botões e menus contra o backend** (29/11, pelo código):
  - as 30 chamadas da interface têm cada uma o seu comando Rust, registrado no `build.rs` e liberado em `capabilities/main.json`;
  - corrigido: "Copiar resposta" levava junto o texto do raciocínio;
  - corrigido (o dono viu no app): ao fechar, o menu + se empilhava numa coluna e crescia 128 px por cima da caixa de texto enquanto esmaecia. As colunas e a largura dependiam de `:popover-open`, que deixa de valer no primeiro quadro do fechamento. Agora só o `display: grid` depende dele;
  - corrigido: textos de prévia que apareciam no app ("Permitir nesta aba", o rodapé das configurações, "Alterações salvas nesta aba", a nota de Uso e desempenho). No app, o perfil só diz "salvas" depois que o backend confirma;
  - **Placeholders fora do roadmap, removidos a pedido do dono:** as abas Notificações, Conectores, Plugins e Skills, Uso e desempenho e Sobre; o menu + inteiro (seis itens "Em breve" e o anexo, que não ia para o modelo); em Conta, a foto e o nome completo. O anexo volta quando houver backend e card para ele. Veja `design/ahri/README.md` ("Fora do roadmap").
- **Barra de título sem o nome do app** (pedido do dono): `title_bar.rs` usa `SetWindowThemeAttribute` (`WTNCA_NODRAWCAPTION`); o `windows-sys` ganhou a feature `Win32_UI_Controls`. Passou em `fmt`, `clippy` e nos testes; falta ver no próximo build.

---

## A22. O IA_SH_2 na bandeja do Windows, com a central do servidor
- **Estado:** feito em 29/11 na prévia (`ui/bandeja.html` no navegador, com a CSP do app e o servidor de mentira do `api.js`) e com `fmt`, `clippy` e os testes do desktop; falta o dono conferir no app, que não foi compilado de novo a pedido dele.
- **O que mudou:**
  - `src/tray.rs`: o ícone (feature `tray-icon` do Tauri, o crate já estava no `Cargo.lock`), o menu do clique direito e a janela `bandeja`, criada oculta no `setup` (criar janelas em eventos trava no Windows). A posição junto do ícone é uma função pura, com testes. Como a janela oculta fica viva, fechar a principal chama `exit`;
  - `src/server_control.rs`: as ações, atrás da trait `ServerControl`. Carregar, trocar e descarregar vão pelo pipe de administração do edge, com o dono do pipe conferido (`GetNamedPipeServerProcessId` e o caminho do `cia-edge.exe`), sem credencial e sem o HTTP antigo. Iniciar e encerrar rodam as tarefas agendadas pelo PowerShell do sistema (caminho absoluto, nomes fixos). O Claude Desktop abre pelo `cia-tray.exe`. Os testes usam um pipe criado dentro do teste;
  - `server_view.rs` ganhou `health` (pronto, roteador, capacidade e o motivo, ambiente);
  - comandos `server_action`, `server_claude`, `tray_open` e `tray_hide`. A capacidade `bandeja` (só a janela da bandeja) é a única com as ações; a `main` não as tem;
  - a janela principal obedece ao "Painel" da bandeja pelo evento `ia:navegar`.
- **Ficou:**
  - conferir no Windows 11: a posição junto do ícone, o fechar ao perder o foco, o menu, e uma ação de verdade (só com o OK do dono, porque carrega modelo na GPU);
  - a redução de movimento das configurações do app não chega à janela da bandeja (só a do sistema);
  - ~~o app continua fechando junto com a janela principal~~. Feito em 03/12, por decisão do dono: fechar pelo X ou Alt+F4 só esconde a janela, e "Sair", no menu do ícone, encerra. Entrou o `tauri-plugin-single-instance` (crates.io): abrir o app de novo mostra a janela escondida, em vez de criar uma segunda instância com o mesmo banco e o mesmo pipe da memória. Falta conferir no Windows 11, no próximo build.

## A24. O que a primeira rodada real deixou
- **Estado:** aberto (03/12). Detalhes em [`RESULTADOS-FASE-3.md`](RESULTADOS-FASE-3.md), seção "Achados".
- **Itens:**
  1. **Erro devolvido como texto:** um erro do edge que o Codex devolve como mensagem aparece como resposta concluída. O app devia mostrá-lo como erro.
  2. ~~**Mensagem da proteção de 90 s**~~ (feito em 03/12): agora ela diz que nem o motor nem o servidor avançaram e cita as duas causas. A proteção também passou a contar como progresso o que a telemetria do edge mostra avançando (tokens gerados ou leitura do prompt na mesma requisição), porque o Claude pensava mais de 90 s em silêncio e era cancelado vivo.
  3. ~~**Metadados do modelo no Codex**~~: o catálogo na casa isolada resolveu. Na noite de 07/12 a mensagem "Model metadata … not found" não apareceu mais.
  5. **Pedidos 400 de 0 ms na rota Anthropic:** durante os passos do Claude, o edge recusou algumas chamadas auxiliares do CLI sem parar o turno. Na noite de 07/12 foram seis, em duas rajadas de três.
     - Contra o falso, o pedido de título do Claude não explica os 400 (o conversor do edge aceita o `output_config.format`).
     - Para fechar: o edge registrar o motivo do 4xx no `cia-edge.jsonl`, ou passar os pedidos do Claude gravados no `mock-llm` pelo conversor Anthropic num teste do servidor.
     - Desde 07/12 o Claude também não pede mais título (item 6), então vale olhar de novo na próxima rodada real.
     - **Na noite de 08/12, de novo:** seis `400 /v1/messages` de 0 a 1 ms, em duas rajadas de três, só nos passos do Claude. Nenhum 404. Segue aberto.
  4. ~~**Peso do prompt de sistema do Claude**~~ (fechado em 08/12):
     - **Em 07/12:** o contexto inicial do `agente-escrever` foi de 3.146 tokens, e o final, de 13.220. O inicial era a chamada auxiliar do título.
     - **Em 08/12:** sem a chamada do título, o contexto foi de 13.220 tokens desde o primeiro pedido. O prompt com as ferramentas pesa ~13,2 mil.
  6. ~~**404 de `/v1/responses` no Codex**~~ (feito em 07/12):
     - **Causa:** o `codex-acp` pedia o título da sessão a um modelo fixo (`gpt-5.6-luna`), que o edge não tem.
     - **Correção:** o app dá o título pelo `session/set_title` do ACP logo depois do `session/new` (`crates/engines/src/session.rs`, `SessionConfig::title`), e o motor não gera outro. Vale para todo motor que anuncia `sessionCapabilities.title`: o Codex e o Claude, que também deixa de gastar uma chamada ao modelo com o título.
     - **Teste:** o `assert_route_and_key` exige o modelo da sessão em todo pedido gravado no falso.
- **Arquivos:** `apps/desktop/src/real/{agent.rs,sink.rs}`, `crates/engines/src/{launch.rs,session.rs}`.
- **Autorização:** não, para o código. Conferir contra o servidor real pede o OK do dono.

## A25. Caber modelos maiores: o lado do app
- **Estado:** proposto em 03/12 e esperando o dono. A proposta está em [`PROPOSTA-MODELOS-MAIORES.md`](PROPOSTA-MODELOS-MAIORES.md); o lado do servidor é o card S12 do backlog do servidor.
- **O que cabe ao app:**
  - mostrar em que modo o modelo está (convivência ou dedicado) e, quando o edge recusar por falta de VRAM, o motivo e o que fechar. O painel do servidor já mostra o veredito "cabe / não cabe" do monitor;
  - escolher o agente padrão entre os que cabem na convivência: hoje, o Gemma 4 12B QAT (decisão do dono, A16).
- **Medido em 08/12 (Qwen 4, a 128k):**
  - devolver camadas de experts à GPU acelera:
    - IQ1_M: de 25 t/s (todas na CPU) para 35 (24 na CPU) e 50 (12 na CPU);
    - IQ3_XXS: de 24 t/s para 28 (30 na CPU) e 34 (20 na CPU);
  - cada camada devolvida custa ~210 MiB (IQ1_M) ou ~370 MiB (IQ3_XXS) de VRAM;
  - o elenco definitivo usa 24 camadas na CPU (IQ1_M) e 30 (IQ3_XXS) nos degraus de 32k e 128k, que cabem com o desktop pesado;
  - o agente padrão continua o Gemma 12B (decisão do dono, 08/12).
- **Antes:**
  - o teste rápido da aceleração de hardware (item 2 da proposta);
  - a varredura da divisão para a RAM (item 3), que pede o OK do dono para a GPU.
- **Autorização:** sim, para a GPU.

## A23. Conversas nos projetos
- **Estado:** feito em 03/12, contra o `mock-llm` e na prévia do navegador. Decisão do dono; registrado em `design/ahri/README.md`.
- **Banco:** o `conversas.db` passou ao esquema 2, com a coluna `project_id` (o id do projeto no `memoria.db`). Um banco v1 migra sozinho e mantém as conversas. Sem chave estrangeira, porque são dois bancos: apagar o projeto chama `unlink_project`. `ConversationStore` ganhou `list_by_project`, `set_project` e `unlink_project`.
- **Backend:** `ChatRequest.project_id` vale só na primeira mensagem, e o projeto precisa existir. `conversation_list` ganhou o filtro `projectId`, e o comando novo `conversation_move` (com a permissão `allow-conversation-move`) põe ou tira a conversa de um projeto. `project_delete` deixa as conversas sem projeto. O demo segue o mesmo contrato.
- **Segurança:** o projeto não entra no prompt. Um agente só lê a memória, inclusive a descrição do projeto, com a concessão do dono. O teste confere que a descrição não chega ao modelo.
- **Interface:** a seção "Conversas" na página do projeto, "Nova conversa" no projeto (o início abre com "Nova conversa em <projeto>") e "Mover para projeto" no menu da conversa.
- **Testes:** `cargo test -p app-core conversations` (15, com a migração do v1) e `a_conversation_belongs_to_a_project_moves_and_outlives_it` no `desktop`.
- **Ficou:** conferir no app Tauri. "Recentes" mostra todas as conversas, inclusive as dos projetos, e não diz qual é de qual projeto.

## A26. Fase 2 do plano de migração: o app pronto para instalar
- **Estado:** em andamento (04/12), sem commit. O plano está em [`PLANO-MIGRACAO-LANCAMENTO.md`](PLANO-MIGRACAO-LANCAMENTO.md), seção 3.2.
- **Feito, contra o `mock-llm` e na prévia:**
  - **Textos e demonstração ao roster novo:** o `api.js`, o `demo.rs` e o `painel.html` mostram o Gemma 12B QAT, o Qwen 4 35B e o gpt-oss 20B.
  - **Erro do Codex como erro (A24.1):** uma resposta que é só o envelope de erro do edge vira `ChatEvent::Error { retract: true }`. A interface troca o texto pela mensagem, e a resposta não é gravada (`agent::engine_error_reply`).
  - **Adaptadores com versão presa:** `ferramentas/package.json` e o lock, mais o `scripts/instalar-ferramentas.ps1` (`npm ci`). O script não rodou, porque baixa do npm.
  - **O app sobe o monitor:** com o edge no ar e o monitor fora, o `ServerControl::ensure_monitor` sobe o `cia-monitor` sem janela, num job que fecha com o app, no máximo uma vez por minuto. Os falsos dos testes não sobem nada.
  - **Linha de estado na resposta** (decisão do dono, 04/12):
    - o evento `ChatEvent::Status` sai do `real/status.rs`, que lê o retrato do painel a cada segundo durante a rodada;
    - as fases são `loading` (com a porcentagem), `reading`, `thinking`, `waiting` e `none`;
    - na interface, uma linha no lugar dos três pontos.
  - **Pasta de trabalho por projeto** (decisão do dono, 04/12):
    - fica no `conversas.db`, esquema 3, tabela `project_folders`;
    - comandos `project_workdir_get` e `project_workdir_set`;
    - o agente usa a pasta do projeto da conversa antes da das configurações. A pasta entra na chave da sessão, então mover a conversa reabre o agente na pasta nova.
  - **Projetos e botão da pasta** (decisões do dono, 04/12, aprovadas numa prévia):
    - na barra lateral, cada projeto abre as conversas dele, com um + (que saiu em 05/12, a pedido do dono);
    - a página do projeto foi para Configurações → Projetos, e um projeto é uma pasta: "Novo projeto" abre o seletor do Windows (`workdir_pick` com título);
    - no modo agente, um botão ao lado do seletor de modo escolhe o projeto (`ui/pasta.js`).
  - **"Não cabe agora" (A25, 3.2-5 e 7c):**
    - o 503 `insufficient_capacity` vira `EdgeError::Capacity` com o texto do edge, e a rodada sai como `ChatEvent::Error { refusal: { model, fits } }`;
    - `fits` é o degrau do veredicto do status quando o teto não cabe (`CapacityView::tier`). Quando o teto cabe, o edge não nomeia degrau, e desde 07/12 o app oferece o teto do perfil (`auto_ceiling`). Na noite de 07/12 o 1M foi recusado e o "Tentar com" sumiu. O teste é `tests_qwen4::a_refused_1m_offers_the_ceiling_when_the_status_names_no_tier`, com o `set_capacity_ceiling_fits` novo do `mock-llm`;
    - "Tentar com 512k" manda `ChatRequest { context, retry }`: o degrau vale só nesta rodada, e a mensagem repetida não é gravada de novo;
    - a bandeja mostra o texto do edge como veio;
    - o `mock-llm` ganhou `set_capacity_refusal`, só acrescentando.
  - **Diagnóstico (3.2-3):**
    - `real/diagnostics.rs` monta nove itens a partir de `system::System`, do retrato do servidor, das chaves e das configurações, e o comando é `diagnostics_run`;
    - na interface (`ui/diagnostico.js`), o diagnóstico fica no topo de Modelos e agentes, e uma linha leva até ele na abertura, se faltar algo.
  - **Início com o Windows (3.2-7):**
    - `startup_get` e `startup_set` cuidam da chave `Run` do usuário, que abre o app com `--bandeja`, e desabilitam a bandeja antiga (`StartupApproved`, desfeito só se foi o app quem gravou);
    - a janela nasce oculta e só aparece quando o app não foi aberto pelo logon;
    - `start_server` (padrão ligado) faz o app subir o servidor ao abrir, se estiver instalado e parado.
  - **Testes:**
    - `desktop`: 160, com 15 novos (o erro do Codex, a ligação do monitor, a linha de estado, a pasta do projeto, a recusa com nova tentativa, o diagnóstico, a inicialização e o `system`);
    - `app-core`: 78;
    - `edge-client`: 25, com 1 novo;
    - `clippy` e `fmt` limpos;
    - a prévia conferida com a CSP do app, sem violações, com as capturas no `design/ahri/README.md`.
  - **Instável sob carga, de antes:** o `an_idle_agent_session_is_closed_and_the_next_turn_gets_the_history` falhou uma vez com a suíte inteira e passou sozinho e na rodada seguinte. O prazo de 600 ms pode vencer antes da conferência.
  - **Depois do commit da fase 2 (04/12, com subagentes; commits locais):**
    - **Instalação (3.2-9 e 3.2-10):** `scripts/atualizar.ps1` instala em `%LOCALAPPDATA%\Programs\IA_SH_2`, guarda a anterior e volta (`-Voltar`); `-Ferramentas` leva os adaptadores para `%APPDATA%\IA_SH_2\tools`. O instalador NSIS está preparado (`scripts/instalador.ps1`) e espera o OK para baixar o `tauri-cli` e o NSIS. Versão 1.0.0-rc.1, `CHANGELOG.md`, `docs/INSTALACAO.md` e `docs/GUIA.md`.
    - **Catálogo de modelos do Codex (A24.3):** o engines grava o catálogo na casa isolada, e o aviso "Model metadata … not found" sumiu.
    - **Qwen 4 no app (3.2-12), contra o mock:**
      - testes com o bloco `cia` que o edge publica (`tests_qwen4.rs`);
      - três correções na interface: o anel segue o degrau escolhido, o rótulo "1M" e "Desligado" no esforço.
    - **"Não cabe agora" no agente:**
      - o Codex (a linha `unexpected status`) e o Claude (`API Error: 400`) viram a recusa com "Tentar com";
      - no OpenCode, que não mostra o erro, só a parada de 90 s confirmada pelo status do edge (`tests_refusal.rs`).
    - **Noite da fase 3 pronta:** `docs/NOITE-FASE3.md` e `scripts/noite-fase3.ps1`, que só roda com `-Iniciar`. O `tests_live.rs` ganhou os passos `chat-recusa` e `agente-projeto`.
  - **QA do dono (04 e 05/12):**
    - **Menos texto:** 9 textos removidos, 4 encurtados e 2 corrigidos.
    - **Barra lateral:** sem o ícone de raio; a conversa que responde mostra três pontos animados.
    - **O pedido de permissão** ficou preso ao compositor.
    - **Permissões do agente** (`engines::permission`, `real/tests_permissions.rs`): Perguntar, Aceitar edições, Planejar e Controle total, traduzidas para o Claude (`default`, `acceptEdits`, `plan`, `bypassPermissions`), o Codex (`read-only`, `workspace-write`, `read-only` com as edições negadas, `agent-full-access`) e a config do OpenCode. Mudar o modo troca a sessão; se o motor não oferece o modo, a rodada falha.
  - **Instalador NSIS:** `scripts/instalador.ps1 -BaixarNsis` gera `IA_SH_2_1.0.0-rc.1_x64-setup.exe`. O `tauri-cli` e o NSIS foram baixados com o OK do dono.
- **Ficou:**
  - **Limites das permissões (o design/ahri/README.md tem o detalhe):**
    - o Codex no Windows escreve por comandos: em "Aceitar edições" ele ainda pergunta (a sandbox do Windows não está ligada na casa isolada), e em "Planejar" esses comandos vão ao dono;
    - no Controle total, o motor pode ler o `memoria.db` direto, fora da concessão.
  - **Confirmar com o servidor real, na noite da fase 3:**
    - o Qwen 4 com o raciocínio qualificado (hoje o manifest o publica desligado);
    - o texto real das recusas no Claude e no OpenCode;
    - o pedido de título que o Codex manda com um modelo dele (`gpt-5.6-luna`): conferir que o edge só o recusa, sem efeito colateral.
  - **`apply_patch` como ferramenta no Codex:** o Codex 0.172 só o manda como ferramenta `custom` (freeform), que o edge recusa. Isso pede o edge aceitar ou traduzir esse tipo (backlog do servidor).
  - **Leitura com progresso exato** ("120 mil de 470 mil"): pede o edge expor o andamento da leitura do prompt (card S13 do servidor).
  - **Conferir no Windows real** (ação do dono): o seletor de pastas, a chave `Run`, a bandeja antiga desabilitada e o servidor subindo junto.
  - **Versão 1.0.0** (sai do rc depois da fase 3) e a **conferência no app Tauri real**.
- **Autorização:** não, para o código. O download do `tauri-cli` e o teste no app real pedem o OK do dono. Abrir o app real agora sobe o servidor (opção padrão), por isso um agente não o abre.

## A27. Fotos e vídeos no chat
- **Estado:** feito no app em 05/12 (decisão do dono), contra o `mock-llm` e na prévia. **Falta o servidor** (card S15 do backlog do servidor): hoje nenhum modelo do roster tem o projetor de visão carregado, então o + fica apagado com os modelos reais.
- **Feito:**
  - **Interface (`ui/anexos.js`):**
    - o + à esquerda do texto, nos dois compositores, só no modo chat;
    - com um modelo sem visão, o + fica apagado e diz o motivo;
    - a foto é reduzida a 1536 px (JPEG) e o vídeo vira até 8 quadros de 768 px, tirados em intervalos iguais;
    - a fileira de miniaturas fica acima do texto, e colar uma imagem também anexa;
    - no balão, as miniaturas ficam acima do texto.
  - **Backend (`src/attachments.rs`):**
    - `ChatRequest.attachments`;
    - a conferência (só data URL de JPEG, PNG ou WebP; até 6 anexos, 16 quadros e 8 MB por mensagem);
    - só no chat, e só para um modelo com `capabilities.vision` em `/v1/models`;
    - nada é gravado se a conferência falha.
  - **Pedido ao edge:** as partes do formato OpenAI (`image_url` com data URL), com uma legenda por anexo ("Vídeo "praia.mp4": 8 quadros em ordem, de 0:02 a 0:40."). O histórico reenvia as imagens.
    - Um modelo sem visão recebe uma nota no lugar das imagens antigas.
    - Acima de 11 MiB de imagens no pedido (o edge aceita 16 MiB), as mais antigas viram nota.
    - No corte do histórico, o custo de cada imagem depende do modelo (`attachments::ImageCost`, 08/12). Os números foram medidos na noite de 08/12:
      - Qwen 4, e qualquer modelo sem medida: ~1.800 por foto e ~360 por quadro;
      - Gemma: ~300 e ~160.
  - **Banco:** `conversas.db` esquema 4, com as tabelas `attachments` e `attachment_frames`, apagadas em cascata com a conversa.
  - **Contrato:** `ModelInfo.vision` e `ConversationMessage.attachments` (miniaturas).
  - **Testes:** 4 em `tests_attachments.rs`, 4 em `attachments.rs`, 2 em `chat.rs`, 3 no `app-core` e 1 no `edge-client`.
- **Armado para a noite (05/12):**
  - `scripts/baixar-visao.ps1` baixa os `mmproj` do Qwen 4 (858 MiB) e do Gemma 4 12B QAT (167 MiB), com o SHA-256 conferido. Só roda com `-Baixar`, depois do OK do dono. **Baixados em 05/12 com o OK do dono**, com o `PROVENANCE-mmproj.json` ao lado de cada um;
  - o passo `visao` da noite (`scripts/noite-fase3.ps1`) sobe um `llama-server` de teste com `--mmproj`. Ele manda uma foto e 4 quadros de vídeo no formato do app e mede os tokens por imagem, o tempo e a memória. Sem os arquivos, é pulado;
  - o teste ao vivo ganhou `agente-planejar` e `agente-aceitar-edicoes` (as permissões de 04/12 com o modelo real; nunca o Controle total);
  - o guia para o modelo que vai operar a noite: `docs/GUIA-OPERADOR-NOITE.md`.
- **Ficou:**
  - **o servidor (S15):** o mecanismo está pronto no commit local `d9fe894` do branch `feat/visao-adr-20261205` do servidor, que é a ADR 0029 (sem push e fora do worktree que a noite usa):
    - o `mmproj` no manifest vira `--mmproj`;
    - o edge recusa imagem a um modelo sem visão;
    - `/v1/models` publica `vision`;
    - o contrato confere a imagem.

    **Na noite de 08/12, o passo `visao` passou nos dois modelos**, com o projetor na GPU e na CPU:
    - o Gemma vê com o projetor na CPU, que economiza 0,4 GiB e custa 1 a 2 s;
    - o Qwen 4 deve ficar com o projetor na GPU, porque na CPU a foto grande passa de 20 s.

    O branch do elenco definitivo, `config/elenco-definitivo-20261208`, já está sobre o da visão. Faltam:
    - pôr o `mmproj` nos perfis do Gemma e do Qwen 4;
    - rodar de novo os contratos, com a imagem (GPU, com o OK do dono);
    - ligar `vision`;
    - o deploy;
  - um passo `chat-imagem` no teste ao vivo, quando houver um modelo com visão no servidor;
  - o agente não recebe anexos (cada motor tem o seu jeito de mandar imagem pelo ACP).

## A28. O chat é o Llama Chat; Chat | Agente no cabeçalho
- **Estado:** implementado em 05/12, com QA de usabilidade no navegador e no **Tauri/WebView2 em demonstração**, contra o `mock-llm`. O envio na janela nativa, o retorno em streaming e a cópia para o banco foram conferidos. **Faltam o modelo real e a pesquisa Exa com ferramentas qualificadas**, com o OK do dono para o servidor/GPU. Veja [o QA de 05/12](RESULTADOS-LLAMA-CHAT-20261205.md).
- **O pedido:** usar o chat do Llama Chat (a interface do llama.cpp) e o modo agente do app, com um botão como o do Claude Desktop separando as duas interfaces; sem a logo do llama; as conversas do chat no `conversas.db`; a interface de chat do app como reserva ("Interface personalizada").
- **Feito:**
  - **A interface:** `apps/desktop/llama-chat/b12973`, copiada do `llama-server` b12973 sem mudanças (MIT, `LICENSE` e `ORIGEM.md` ao lado), embutida no executável pelo `build.rs`. O que o app acrescenta fica em `llama-chat/ia-sh`:
    - `llama.css` troca a logo pelo ícone de barra lateral;
    - `llama.js` faz o tema seguir o do app, liga a pesquisa pelo Exa na primeira visita (MCP direto do navegador) e copia as conversas.
  - **O servidor local (`src/real/chat_ui.rs`, porta 18120, `IA_SH_CHAT_PORT`):**
    - serve a interface e responde o `/props` de um llama-server com o modelo de chat do app;
    - repassa o `/v1/chat/completions` ao edge (`EdgeClient::forward_chat`) com a chave do Gerenciador de Credenciais, que nunca chega à página;
    - o pedido entra na vaga única (o árbitro), com o contexto e a amostragem das preferências do modelo;
    - sem `function_calling` qualificado, o pedido segue sem ferramentas (o edge recusaria o pedido inteiro); o `reasoning_effort` do corpo sai (o esforço vem das preferências);
    - recusa outro `Host` (DNS rebinding) e, fora do `GET`, outra página (`Origin`); a página só abre dentro do app (`frame-ancestors`).
  - **As conversas:** a cada 4 s, o `llama.js` lê o IndexedDB do Llama Chat e manda o ramo atual de cada conversa que mudou para `POST /ia-sh/conversas`. Elas entram no `conversas.db` como `llama-<id>` (modo chat, `ConversationStore::mirror`), com o título e as falas do usuário e do assistente (ferramentas e raciocínio ficam fora). Apagar no Llama Chat apaga a cópia.
    - As cópias não aparecem nos Recentes do app: as conversas do Llama Chat ficam na barra lateral dele (pedido do dono, 05/12). Mesmo assim, a interface personalizada recusa continuar uma delas (o backend), porque a próxima cópia apagaria o que fosse escrito.
  - **A interface do app (`ui/superficie.js`):**
    - o seletor Chat | Agente no cabeçalho, com o seletor de modo do compositor escondido;
    - cada interface tem a sua barra lateral: no Chat, só a do Llama Chat (a do app some, com o botão de abrir); no Agente, só a do app;
    - no Chat, o cabeçalho mostra o modelo;
    - Configurações → Chat → "Interface do chat" (Llama Chat ou Personalizada);
    - sem o Llama Chat (porta ocupada, demonstração), o chat usa a personalizada e avisa uma vez.
  - **Testes:** 11 em `tests_chat_ui.rs` (a página, o `/props`, o repasse, a vaga única, o servidor fora, a guarda, a cópia, a recusa da personalizada e a porta ocupada), 2 no `app-core` e 2 no `edge-client`. A prévia manual é o `chat_ui_preview` (`#[ignore]`).
- **Sem a sensação de app embutido (05/12, pedido do dono, as cinco fases do plano):**
  - **Layout:** o Llama Chat ocupa a janela toda, sem moldura. O cabeçalho do app fica por cima dele e começa onde a conversa dele começa: a página conta a borda (`llama.js`, mensagem `barra`) e o app a usa em `--llama-borda`. A barra lateral dele vira a coluna do app (`llama.css`), e as páginas dele começam abaixo do cabeçalho (`pt-(--page-top)` e `--chat-tabs-offset`).
  - **Identidade:** o `build.rs` tira do `ui/ahri.css` os dois blocos de variáveis (com o prefixo `--ahri-` e o escuro em `:root.dark`) e o servidor local os serve em `/ia-sh/ahri-tema.css`. O `llama.css` aponta as variáveis do Llama Chat (`--surface-*`, `--fg-*`, `--line-*`, `--action-primary`, `--font-sans`) para elas, e dá ao compositor o vidro e ao balão do usuário a cor do app.
  - **Português:** a tabela `TRANSLATIONS` (`chat_ui.rs`) troca os textos ao servir os módulos, cada um com o que o cerca (para não trocar uma tecla com o mesmo nome). O teste `every_translation_finds_its_text` aponta o que sumir numa versão nova. Os arquivos saem sempre com `no-cache`: guardados como imutáveis, uma tradução nova não chegaria a quem já abriu o app.
  - **Uma coisa de cada:** o seletor de modelo e o esforço do Llama Chat saem (vale o menu do app); o botão de configurações dele sai; Preferências → Chat ganhou "Pesquisa na web" (liga ou desliga o Exa na configuração dele) e "Ajustes avançados do chat" (abre a tela de ajustes dele, sem o tema e a chave, que são do app).
  - **Comportamento:** a troca Chat | Agente usa a transição das telas; o cursor vai para a caixa de texto; o Ctrl+K começa uma conversa nova dentro do chat; o Llama Chat carrega escondido na abertura; a resposta de erro do edge vira o texto do app (`EdgeClient::error_from_response`; a recusa por memória chega como "Não cabe agora.").
  - **Testes:** 3 novos em `tests_chat_ui.rs` (a tabela de tradução, o módulo em português e a recusa com o texto do app), e o da página confere o tema Ahri, o idioma e o `no-cache`.
- **O seletor na barra e um balão só (05/12, pedido do dono):**
  - o seletor Chat | Agente fica no alto da barra lateral aberta (na do app, no lugar do apelido; na do Llama Chat, por cima, no mesmo lugar, com o botão dela à direita) e, com a barra recolhida, no cabeçalho (`placeSwitch` em `superficie.js`);
  - Configurações → Chat reúne a interface, a pesquisa na web e os ajustes do Llama Chat: uma cópia dele com `?ajustes=1` mostra só as opções, as partes viram abas do app (mensagens `secoes`, `secao` e `altura`), e mudar um ajuste avisa a cópia da conversa (o evento `storage`), que relê quando o balão fecha;
  - o Ctrl+K dentro do chat volta a ser o "Buscar" do Llama Chat (a dica dele diz isso);
  - a troca Chat | Agente tem uma transição própria (`data-vt="superficie"` em `ahri.css`): a janela se dissolve no lugar em 180 ms e o seletor fica parado. A ida ao início vai direto (`goHome`, sem `hashchange`), para não disparar a transição de tela por cima;
  - o botão "Configurações" da barra do Llama Chat (e o atalho dele, que leva a `#/settings`) abre o balão do app em Chat (mensagem `configuracoes`). Aberto num endereço de ajustes, ele volta à conversa sem abrir o balão;
  - **o "Error 500" do Llama Chat:** é a página de erro dele quando o servidor local cai e ele precisa de uma parte que ainda não carregou (reproduzido parando a prévia). No app, o servidor vive enquanto o app vive.
- **Ficou:**
  - a conferência no app real (acima);
  - a qualificação dos ajustes de amostragem e parâmetros extras contra o contrato do edge; diálogos auxiliares de MCP/importação ainda não tiveram QA completo;
  - os anexos do Llama Chat não vão para o `conversas.db` (só o texto);
  - o console mostra um erro do service worker do Llama Chat: o app não o serve, de propósito, para a interface não ficar presa em cache;
  - o agente do Llama Chat (as ferramentas do `llama-server`, `--tools`) não passa pelo edge: se o dono quiser evoluir por aí, o servidor local do app precisa implementar o `/tools` com as regras de permissão do app.

- **QA e correções de usabilidade (05/12, continuação do Codex):**
  - **Sidebar:** o hover era confundido com a abertura fixada, movia o botão durante o clique e deixava o seletor sobre ele. O layout agora usa `aside.is-expanded`, observa a classe e mantém o botão parado durante o hover. Ciclos de abrir/recolher/reabrir passaram no navegador e no WebView2.
  - **Rascunho:** salvar ajustes recarregava a conversa e apagava o texto não enviado. A ponte `ia-sh/estado.js`, presa ao b12973, relê a configuração e o modelo sem desmontar o editor ou o stream.
  - **Ajustes concorrentes:** salvar o formulário podia religar a pesquisa que o app acabara de desligar. O módulo servido relê o estado atual e aplica só os campos editados no formulário. Conferidos os dois sentidos do interruptor, seguidos de outra edição e salvamento.
  - **Acabamento:** sem o botão móvel de sidebar nem o fundo opaco dentro dos ajustes; 167 traduções de rótulos/descrições; controles do roteador e do seletor de modelos interno escondidos; troca de abas preserva o foco e a rolagem; a redução de movimento do app alcança os dois iframes.
  - **Falha na abertura:** sem resposta do iframe em 10 s, o chat volta à interface personalizada e avisa, em vez de deixar uma janela vazia.
  - **Verificação:** 14 testes do chat, 84 do app-core e 48 do edge-client; clippy do desktop com todos os alvos, fmt e sintaxe JavaScript limpos. Nenhum teste de motor foi selecionado, nem servidor/GPU real acessado. A prévia manual segue ignorada na suíte normal.

- **Segundo refino: controles, movimento e efeitos (05/12, pedido do dono):**
  - **Estado único:** `ia.sidebarExpanded` controla Chat, Agente e a interface personalizada. A escolha persiste na troca de modo e ao reabrir; a navegação e o tamanho do iframe não a sobrescrevem. A janela controla o store `mt` do Llama Chat por `estado.js`.
  - **Posições constantes:** um único grupo no canto superior esquerdo, primeiro abrir/recolher, depois Chat | Agente; sem mover os elementos entre pais. Na prévia: x=12 e x=52, respectivamente, com barra aberta ou recolhida nos dois modos. O título acompanha o espaço disponível (x=290 aberta, x=156 recolhida). A primeira ação das duas barras alinha em y=72, com altura de 40 px.
  - **Animação substituída:** sai a dissolução da janela inteira e o `placeSwitch` descritos acima. A coluna e os controles ficam parados durante a troca; a lista entra 6 px em 200 ms e a conversa 4 px em 180 ms. O indicador do seletor desliza, com novos SVGs de conversa e terminal. Abrir/recolher desliza em 220 ms. Reduzir movimento desativa tudo.
  - **Efeitos:** mesma sombra, vidro e raio nos compositores; sem halo extra ao focar e sem sombra larga nas colunas fixas. Menus e diálogos mantêm sua profundidade própria.
  - **Corridas de navegação:** trocar de modo cancela a transição anterior, inclusive a abertura da página Servidor. A troca de tema aplica direto para não engolir o clique seguinte no modo.
  - **Verificação:** ciclos abertos/recolhidos, recarga, interface personalizada, retorno de Servidor, teclado, rascunho e envio pelo mock; janela mínima de 960 × 640; posições conferidas no navegador com CSP e ciclos na demonstração Tauri. Efeitos calculados iguais nos temas claro/escuro. Reexecutados os 14 testes do chat, build, clippy, fmt e sintaxe JS. [Capturas e detalhes](RESULTADOS-LLAMA-CHAT-20261205.md#segundo-refino-controles-movimento-e-efeitos).

- **Análise da integração e terceiro refino (05/12, pedido do dono):** a [análise](ANALISE-LLAMA-CHAT-20261205.md) comparou o Llama Chat b12973, o backend e a interface; o dono pediu os itens só do app (1, 3, 5 e 6 da seção 7).
  - **Feito:** a linha de estado sobre o Llama Chat (`GET /ia-sh/estado`, pílula no cabeçalho: fila, carga do modelo, leitura do contexto); a pesquisa na web avisa quando o modelo de chat não usa ferramentas (nota em Configurações → Chat e aviso único na conversa, pelo cabeçalho `x-ia-sh-sem-ferramentas`); fora da vista o "Pular o raciocínio", a parte Voz, o microfone e os ajustes das @-menções. 228 testes do desktop, clippy e fmt limpos; conferido na prévia com o mock. [Resultado](RESULTADOS-LLAMA-CHAT-20261205.md#terceiro-refino-linha-de-estado-e-o-que-não-funciona-fora-da-vista).
  - **Compartilhar (decisão do dono, 05/12: esconder):** feito. O `MODULE_PATCHES` tira o botão e os itens de menu e fecha o diálogo; teste `sharing_to_hugging_face_is_gone`, conferido na prévia com o mock.
  - **Amostragem (decisão do dono, 05/12: esconder os campos):** feito. O `llama.js` esconde os seis campos que o app manda com `apply=override` e põe no lugar uma linha que aponta para Modelos e agentes; conferido na prévia.
  - **Menus da barra lateral em português (06/12, pedido do dono):** o menu da conversa, o submenu e a janela de grupos, renomear, apagar, a seção Fixadas, as dicas dos botões e o modo de seleção entram na tabela `TRANSLATIONS`. O item que renomeia passa de "Editar" a "Renomear".
  - **Janelas, importar e exportar e erros em português (06/12, pedido do dono):** mais cerca de 80 entradas na `TRANSLATIONS`: as janelas de mensagem (apagar, ramificar, editar, descartar), Importar e exportar, os avisos e os erros que podem aparecer aqui. Ficam em inglês os textos de recursos que o app não usa (modelos do roteador, voz, MCP, Hugging Face, chave de API).
  - **As pendências fechadas (06/12, pedido do dono; quatro subagentes Sonnet, integração minha):**
    - **App (`chat_ui.rs`, `llama.js`, `edge-client`, `mock-llm`):**
      - "Pular o raciocínio" condicionado a `capabilities.reasoning_control`, com a rota `POST /v1/chat/completions/control` repassada ao edge sem pedir a vaga e só com uma resposta do Llama Chat em andamento;
      - o `/props` com `default_generation_settings.params` do perfil e, com o edge novo, os campos reais do llama-server (uma consulta por montagem, cache de 10 s);
      - "Tentar com <degrau>" (cabeçalhos `x-ia-sh-tentar-com` e `x-ia-sh-degrau`, só naquele pedido);
      - "Ampliando o contexto" no `/ia-sh/estado`;
      - 232 traduções novas (219 no `traducoes.json`, 13 do layout);
      - o âmbar e o vermelho do Llama Chat apontando para a tinta do Ahri.
    - **Servidor (`IA_local_server`, card S16, sem commit):** `POST /v1/chat/completions/control` e `GET /v1/models/{id}/props`, que nunca carregam um modelo nem pegam a vaga, e `capabilities.reasoning_control` lido dos bytes do runtime.
    - **Motores:** a casa isolada do Codex sem plugins, apps e checagem de atualização (o `git init` da sincronização de plugins chegou a segurar a suíte).
    - **Teste instável:** `an_idle_agent_session_is_closed_and_the_next_turn_gets_the_history` passa de 600 ms para 2 s de prazo, porque corria com o fim do `chat_send`.
    - **Verificação:**
      - workspace: 554 testes passando, 0 falhas, 3 ignorados; clippy com `-D warnings` e fmt limpos; nenhum `git` do Codex sobrando;
      - servidor: `go vet`, os testes do `internal/edge` e o `gofmt` limpos;
      - prévia com o mock nos dois temas. [Resultado](RESULTADOS-LLAMA-CHAT-20261205.md#quarto-refino-as-pendências-0612).
  - **Ficou com o dono:**
    - instalar o edge novo e testar com GPU: confirmar o campo `reasoning_control` do pedido, o `id` aceito pelo controle, o formato do `/props` e o estado `ready` do `/running`;
    - levar o código do servidor aos branches `feat/roster-qwen4-20261204` e `feat/context-tiers-edge`;
    - o deploy do A27 (visão);
    - conferir no app Tauri real.
  - **Era a decisão:** a aba Amostragem do Llama Chat tem seis campos sem efeito, porque o app manda `apply=override` (esconder esses campos ou mandar `apply=fill` nos pedidos do Llama Chat).
  - **Ficou (fechado em 06/12, veja abaixo):** o botão "Tentar com <degrau>" na recusa por memória dentro do Llama Chat; preencher `default_generation_settings.params` no `/props`; no servidor, a rota `/v1/chat/completions/control` (para o "Pular o raciocínio" voltar) e um `/props` por modelo; conferir no app Tauri real a pílula e o aviso das ferramentas.

## A29. Hierarquia visual do Ahri e Markdown no Agente

- **Design final aprovado em 07/12.** Configurações, barra do Agente, cartões, Servidor e bandeja usam pesos coerentes com os papéis do texto. Seleções, foco e áreas clicáveis dos controles compactos foram refinados.
- **Respostas do Agente.** Markdown essencial no stream e no histórico, com cópia integral do texto original. A verificação incluiu o fluxo compartilhado do Chat Personalizado.
- **Verificação.** 238 testes do desktop passaram, com 2 ignorados. A revisão visual do WebView2 usou demonstração e mock. A bandeja foi conferida na prévia de navegador. [Medições, capturas e cobertura](RESULTADOS-TIPOGRAFIA-20261207.md)

## A30. Fusão no Local_AI

- **Pedido do dono, 08/12:** juntar o IA_SH_2 e o `local-ai-provider` num repositório só, o `local-ai-provider` renomeado para `Local_AI`, com um README unificado.
- **Estado (08/12):** executada no PC, sem push: o branch `fusao/local-ai` no clone novo, com o servidor em `server/`, o app em `app/`, a bandeja do servidor sem janela (ADR 0030), o nome Local AI com a migração das pastas de dados e o código morto removido. Os dois CIs passam localmente. [Plano de fusão](PLANO-FUSAO-LOCAL-AI.md), seção 10.
- **Falta:** publicar (o PR, a renomeação no GitHub, as tags e o arquivamento do IA_SH_2) e reapontar o PC, cada passo com o OK do dono.
- **Resumo:** o servidor vai para `server/` e o app para `app/`, por merge, sem reescrever histórico. O IA_SH_2 é arquivado, e no PC o clone novo fica em `C:\IA\Local_AI`. A fusão vem depois da noite 3 e do deploy do elenco.

## Decisões que esperam o dono
1. ~~Commit local da fase 2 e do design v2 (A9).~~ Feito em 28/11.
2. ~~O atalho do ping de saúde do Claude Desktop~~: fica ligado (dono, 03/12).
3. O "start" para a GPU: a Fase A do A15 foi liberada em 03/12. Falta o da campanha de qualificação dos modelos novos (backlog do servidor).
4. Instalador (A2): só o script, ou MSI com `tauri-cli`.
5. ~~Aplicar o deploy da Fase B~~: o script de 03/12 não serve mais desde a remoção dos modelos (04/12). Um deploy novo sai da fase 1 do plano de migração.
6. A proposta de modelos maiores (A25): o teste rápido, a noite de varredura e o monitor na placa-mãe.
7. O agente padrão: o Qwen 4 ou o Gemma 4 12B QAT, pelos números da fase 3 do plano de migração.
8. As 10 decisões da seção 8 de [`PLANO-MIGRACAO-LANCAMENTO.md`](PLANO-MIGRACAO-LANCAMENTO.md).
9. A fusão no Local_AI (A30): o OK para publicar (fase 2 de [`PLANO-FUSAO-LOCAL-AI.md`](PLANO-FUSAO-LOCAL-AI.md)).
