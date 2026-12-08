# Guia para agentes: o app (`app/`)

Leia este arquivo antes de mexer em `app/`. As regras gerais e o mapa do repositório Local_AI estão no [`AGENTS.md` da raiz](../AGENTS.md); aqui ficam os detalhes do app. O backlog com as tarefas abertas está em [`docs/PROXIMOS-PASSOS.md`](docs/PROXIMOS-PASSOS.md).

**Chegando agora?** A fusão no Local_AI (08/12) está em [`docs/PLANO-FUSAO-LOCAL-AI.md`](docs/PLANO-FUSAO-LOCAL-AI.md). Antes dela, [`docs/PASSAGEM-20261203.md`](docs/PASSAGEM-20261203.md) tem o estado dos dois repositórios, as decisões do dono e as armadilhas conhecidas; para o contexto geral (máquina, histórico, regras), a anterior é [`docs/PASSAGEM-20261129.md`](docs/PASSAGEM-20261129.md). Elas citam os caminhos de antes da fusão: `C:\IA\IA_local_server` é hoje `server/`, e a pasta do IA_SH_2 é `app/`.

## O que é
O Local AI (até 08/12, IA_SH_2) é um app desktop pessoal em Rust (Windows 11, Tauri 2) que centraliza o uso de modelos locais:
- **Modo chat:** fala direto com o servidor local de IA, o "edge".
- **Modo agente:** usa harnesses prontos via ACP (Agent Client Protocol): OpenCode, Claude Agent e Codex. O Hermes está desativado.
- **Memória pessoal:** perfil, projetos e memórias num SQLite local. Um agente só lê com a concessão do dono, pedida a cada leitura.

Chat e agente nunca rodam juntos. Os dois dividem uma vaga só, numa fila em ordem de chegada, porque o servidor tem uma GPU e uma vaga de inferência.

**O repositório é público** (`github.com/Sitr3n01/Local_AI`, licença Apache-2.0; o app está na versão 1.0.1). Nada de chave, token, dado pessoal ou captura com dados reais num commit. O push segue a regra 2.

O servidor fica ao lado, em [`../server/`](../server/) (Go; guia em [`../server/AGENTS.md`](../server/AGENTS.md)). A instalação ativa fica em `C:\IA\local-ai-v2`. A API OpenAI/Anthropic responde em `http://127.0.0.1:18090` e o status em `http://127.0.0.1:18091/api/v1/status`. As tarefas do servidor estão em [`../server/docs/plans/PROXIMOS-PASSOS-20261128.md`](../server/docs/plans/PROXIMOS-PASSOS-20261128.md).

## Regras que não se negociam
As mesmas do [`AGENTS.md` da raiz](../AGENTS.md), com os detalhes do app.

1. **GPU e servidor real só com o OK explícito do dono.** Não chame `127.0.0.1:18090/18091` nem o monitor em `18095`, não carregue modelos e não inicie `llama-server`. Os testes usam o `crates/mock-llm`. O dono revisa cada modelo antes de qualquer teste com GPU.
   - A bandeja do app tem botões que carregam modelos e iniciam ou encerram o servidor: são ações do dono, nunca de um agente. Nos testes, `Deps.server_control` é sempre o falso (`RecordingControl`); não rode o `InstalledControl`, o pipe `cia-local-ai-admin-*`, as tarefas agendadas nem o `cia-tray.exe`.
   - Com "Iniciar o servidor junto" ligado (o padrão), o app real sobe o servidor ao abrir. Um agente não abre o app real: use `IA_SH_DEMO=1` ou a prévia da interface.
   - A abertura com o Windows muda a chave `Run` do usuário e a aprovação da bandeja antiga: é ação do dono. Nos testes, `Deps.system` é sempre o falso (`FakeSystem`); o `WindowsSystem` lê e muda o registro de verdade.
   - O teste ao vivo (`apps/desktop/src/real/tests_live.rs`) fala com o servidor real e usa a GPU. Ele é `#[ignore]` e só começa com `IA_SH_LIVE=1`. Nunca defina essa variável: quem roda é o dono, seguindo `docs/ROTEIRO-TESTES-LLM.md`.
2. **Git:** commit, push, criação de branch e merge só quando o dono pedir. Nunca reescreva histórico.
3. **Downloads:** pacotes de build do crates.io são permitidos. Modelos, binários, adaptadores novos e instaladores pedem OK (diga o nome, a origem e o tamanho).
4. **Segredos:**
   - As chaves do edge ficam no Gerenciador de Credenciais do Windows (`CIA Local AI/inference` e `CIA Local AI/claude-gateway`). Leia com `edge_client::WindowsCredential`. Nunca imprima, registre em log ou grave uma chave em arquivo. Nos testes, use `IA_SH_EDGE_KEY` com valores falsos.
   - Nunca use o login do claude.ai dentro do app. O Claude fala com o edge por `ANTHROPIC_BASE_URL` e a chave do gateway.
5. **O `~/.claude` real do dono:** nunca rode nada contra ele, porque os hooks dele executariam. Nos testes, use uma pasta falsa (veja `apps/spike-acp/tests/claude_user.rs`).
6. **Permissões falham fechadas:**
   - O app abre a sessão no modo de permissão que o dono escolheu ao lado da pasta (decisão do dono, 04/12). O padrão é Perguntar: Claude em `default`, Codex em `read-only` e OpenCode perguntando antes de editar ou rodar comandos. Se o motor não oferecer o modo, a rodada falha.
   - Fora do modo que o dono escolheu, nenhum caminho aprova uma ação sozinho. Os testes e os agentes nunca ligam o Controle total contra o computador real. No Controle total o motor pode ler o `memoria.db` direto, fora da concessão.
   - Em concessões de memória, erro, tempo esgotado ou token errado significam negar.
7. **O design está definido: é a interface Ahri, aprovada pelo dono em 28/11.** Daqui para frente o trabalho é só refinar, sem redesenhar.
   - **Guia:** `design/ahri/README.md` registra as decisões aprovadas e as capturas em `evidencias/`. `design/ahri/PORTABILIDADE.md` explica como a interface entrou no app.
   - **Implementação:** fica em `apps/desktop/ui/`. A camada `ahri.css` vem por cima da base Pergaminho (`tokens.css`, `components/bundle.css`, `painel.css`).
   - **Tokens:** a fonte é `design/pergaminho/tokens.json`. Gere com `python -I design/pergaminho/build_tokens.py` e copie o `tokens.css` para `apps/desktop/ui/`, porque os dois precisam ficar idênticos.
   - **O que não muda sem o dono pedir:**
     - fundo neutro e paleta monocromática nos temas claro e escuro;
     - só as imagens têm cor;
     - vidro discreto;
     - sem avatares;
     - só o usuário em balão;
     - o seletor Chat | Agente (decisões do dono, 05/12) troca de interface e decide o modo da conversa nova (o seletor de modo saiu do compositor). No refino pedido em 05/12, o botão de abrir/recolher e o seletor ficam juntos no canto superior esquerdo, nessa ordem, nas mesmas posições com a barra aberta ou recolhida e nos dois modos. A escolha de abertura é única e persiste entre modos; trocar de modo só anima o conteúdo da barra e da conversa. O cabeçalho fica com o título (no Chat, com o modelo);
     - **o chat é o Llama Chat** (decisão do dono, 05/12): a interface do llama.cpp (`apps/desktop/llama-chat/b12973`, MIT), servida pelo backend em `127.0.0.1:18120` (`src/real/chat_ui.rs`) e ligada ao edge pela vaga única. Ele não pode parecer embutido (decisão do dono, 05/12): ocupa a janela toda, sem moldura; o cabeçalho do app fica por cima dele, começando onde a conversa dele começa; a barra lateral dele é a coluna do app; as cores e a fonte vêm do `ahri.css` (o build gera o `ahri-tema.css` com o prefixo `--ahri-`); ele fala português (a tabela `TRANSLATIONS` em `chat_ui.rs`, presa à versão); o modelo e o esforço ficam só no menu de modelos do app; a interface, a pesquisa na web e os ajustes dele ficam em Configurações → Chat (as partes dos ajustes do Llama Chat em abas, com uma cópia dele em `?ajustes=1` dentro do balão). Sem a logo do llama; o tema segue o do app; cada interface tem a sua barra lateral (no Chat, só a do Llama Chat; no Agente, só a do app); as conversas dele são copiadas para o `conversas.db` (id `llama-<id>`), mas não aparecem nos Recentes do app. A interface própria do chat fica como reserva, a "Interface personalizada" (Preferências → Chat). O agente segue como está. Veja `apps/desktop/llama-chat/ORIGEM.md`;
     - seletores sem cápsula; o motor é o submenu "Motor" do menu de modelos (decisão do dono, 29/11);
     - barra lateral (Novo, Projetos, Recentes) com o rodapé compacto; ela recolhe e abre deslizando (decisão do dono, 29/11);
     - na barra lateral, cada projeto abre a lista das conversas dele, sem botão + (decisão do dono, 05/12); "Recentes" fica com as conversas sem projeto. As conversas não têm ícone, e a que está respondendo mostra três pontos animados à direita do nome (decisões do dono, 04/12);
     - um projeto é uma pasta do computador: "Novo projeto" abre o seletor de pastas do Windows, e o projeto leva o nome da pasta. A página dele fica nas configurações (Ambiente → Projetos), com Sobre o projeto, Pasta de trabalho, Conversas, Memórias e Apagar. A conversa nasce no projeto (o botão da pasta ou "Nova conversa" na página) ou é movida pelo menu dela; o projeto não entra no prompt (decisões do dono, 03/12 e 04/12);
     - no modo agente, o primeiro botão embaixo da caixa de texto mostra onde o agente trabalha e abre o menu dos projetos (busca, cada um com a pasta, "Sem projeto", "Novo projeto" e "Gerenciar projetos"). A pasta de cada projeto fica no `conversas.db`, fora da memória que os agentes leem; sem pasta, vale a padrão de Modelos e agentes (decisão do dono, 04/12);
     - o pedido de permissão do agente fica preso ao compositor, acima da caixa de texto e com o mesmo contorno; à direita da pasta, as permissões do agente: Perguntar (o padrão), Aceitar edições, Planejar e Controle total (decisões do dono, 04/12);
     - enquanto a resposta não mostra nada novo, uma linha discreta diz o que o servidor faz (carregando o modelo, lendo o contexto, pensando, na fila), no lugar dos três pontos (decisão do dono, 04/12);
     - uma recusa por memória do servidor aparece na própria resposta: "Não cabe agora.", o texto do edge como veio e "Tentar com <o degrau que cabe>", que repete a mensagem só nesta rodada, sem gravá-la de novo (decisão do dono, 04/12);
     - a memória fica só nas configurações (Personalização → Sobre você; Memória → acesso, memórias salvas e histórico), sem página própria;
     - painel "Servidor" à direita, que abre e fecha deslizando, e, depois do modelo, a velocidade e o anel de contexto (o anel só mostra, não abre nada). O painel e a página completa só leem;
     - o Local AI na bandeja do Windows (decisão do dono, 29/11): um ícone abre uma janela pequena perto do relógio com a central do servidor, como a bandeja do servidor (`cia-tray`), no design do app. Ela carrega, troca e descarrega modelos, inicia e encerra o servidor e abre o Claude Desktop (`ui/bandeja.*`, `src/tray.rs`, `src/server_control.rs`). Clique direito: abrir o app, o painel do servidor e sair. Fechar a janela principal só a esconde: o app fica na bandeja, e "Sair" encerra; abrir de novo traz a janela (instância única; decisão do dono, 03/12);
     - menu do usuário só com Perfil, Painel do servidor (a página completa, só de leitura) e Todas as configurações;
     - configurações só com Conta (o apelido), Preferências, Personalização, Memória, Projetos, Chat e Modelos e agentes (decisões do dono, 29/11 e 05/12): tudo num balão só, inclusive os ajustes do Llama Chat;
     - o + do compositor fica à esquerda do texto e anexa fotos e vídeos, só no modo chat e só para um modelo que o servidor diz que lê imagens (`capabilities.vision`). A interface reduz a foto e tira até 8 quadros do vídeo (`ui/anexos.js`); os anexos ficam no `conversas.db` (esquema 4) e aparecem como miniaturas no balão (decisão do dono, 05/12);
     - Preferências tem "Ao ligar o computador": o app abre com o Windows, na bandeja, no lugar do `cia-tray` (decisão 2 do plano), e sobe o servidor junto, sem carregar modelo (decisão 6, ligado por padrão). Modelos e agentes começa pelo diagnóstico, com o conserto de cada item; na abertura, se faltar algo, uma linha discreta embaixo do compositor do início leva até ele (decisão 7; decisões do dono, 04/12);
     - nada de placeholder "Em breve" fora do roadmap: um recurso entra na interface quando tiver backend e card no backlog;
     - barra de título nativa do Windows, pintada nas cores do tema (DWM, `src/title_bar.rs`), sem o nome do app (só na barra de tarefas e no Alt+Tab).
   - **Cada refino:** registre-o no `design/ahri/README.md` com uma captura nova em `evidencias/`. Respeite a redução de movimento (`data-reduce-motion` e `prefers-reduced-motion`).

## Mapa do código
| Caminho | Papel | Entrada principal |
|---|---|---|
| `crates/app-core` | Árbitro de modos, configurações, papéis dos modelos | `arbiter::ModeArbiter`, `settings::SettingsStore`, `roles` |
| `crates/edge-client` | Cliente do edge (modelos, chat em streaming, status, telemetria, credenciais) e do monitor do servidor | `EdgeClient`, `ChatEvent`, `EdgeStatus::busy_reason`, `EdgeClient::inference`, `MonitorClient`, `WindowsCredential` |
| `crates/memory` | SQLite + FTS5, auditoria, canal de concessões (named pipe) | `MemoryStore`, `broker::{Broker, serve, SessionRegistry, GrantDecider, GrantClient}` |
| `crates/engines` | Motores ACP | `session::AgentSession` (sessão longa), `launch::isolated_command_with`, `claude_user::ClaudeUserConfig`, `catalog::EngineKind` |
| `crates/mock-llm` | LLM falso: OpenAI Chat (com stream), Anthropic Messages, OpenAI Responses, status e telemetria do edge, snapshot do monitor | `MockServer` e os setters `set_*` |
| `apps/central-mcp` | Ponte MCP (stdio, rmcp 3.12) da memória, só leitura, com concessão por chamada | `README.md` tem o contrato de variáveis de ambiente |
| `apps/desktop` | App Tauri 2: `src/real/` (backend real), `src/demo.rs`, `src/server_view.rs` (painel do servidor), `src/server_control.rs` (ações no servidor: pipe de administração, tarefas, Claude Desktop), `src/tray.rs` (ícone e janela da bandeja), `src/real/chat_ui.rs` (o Llama Chat: servidor local e ligação ao edge), `llama-chat/` (a interface Llama Chat embutida e o que o app acrescenta), `ui/` (HTML/CSS/JS; `bandeja.*` é a janela da bandeja; `superficie.js` é o seletor Chat | Agente), `modelos.toml` (papéis) | `backend::Backend`, `commands.rs`, `server_control::ServerControl` |
| `apps/spike-acp` | CLI de teste e testes de ponta a ponta dos motores | `tests/{engines_mock,session,mcp_bridge,claude_user}.rs` |

As decisões e a arquitetura estão em `docs/ARQUITETURA.md`. A instalação e a atualização do app estão em `docs/INSTALACAO.md`, e a noite de testes com GPU em `docs/NOITE-FASE3.md` (só com o "start" do dono). Um agente que vai operar a noite começa por `docs/GUIA-OPERADOR-NOITE.md`. Os resultados ficam em `docs/RESULTADOS-SPIKE-0{1,2}.md` e `docs/RESULTADOS-FASE-2.md`.

## Pré-requisitos locais
- Rust 1.88 ou mais novo (o dono usa 1.99), alvo MSVC.
- OpenCode no PATH ou no npm global: `%APPDATA%\npm\node_modules\opencode-ai\bin\opencode.exe`. Também pode vir de `IA_SH_OPENCODE`.
- Adaptadores do Claude e do Codex em `.tools/`, que fica fora do git. As versões ficam presas em `ferramentas/package-lock.json` (desde 04/12: `claude-agent-acp` 0.113.0 e `codex-acp` 2.12.1, com o Codex 0.172.0). Instale com o script, que roda `npm ci` (baixa do npm, então só com o OK do dono):
  ```powershell
  .\scripts\instalar-ferramentas.ps1
  ```
  Para atualizar um adaptador, mude a versão em `ferramentas/package.json`, gere o lock de novo e rode os testes dos motores (`cargo test -p spike-acp`).
- Node.js 22 ou mais novo no PATH: os adaptadores rodam com `node`.
- O WebView2 já vem no Windows 11.

## Como compilar e testar
```powershell
cargo build -p central-mcp          # os testes da ponte e o app usam este binário
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo run -p desktop                # o app; com IA_SH_DEMO=1 usa o backend de demonstração
```
- Testes que dependem de `opencode.exe`, de `.tools` ou do `central-mcp.exe` são pulados com aviso quando falta o binário. Quando isso acontecer, diga no seu relatório.
- Prévia da interface no navegador, sem Tauri: sirva `apps/desktop/ui` (`python -I -m http.server 8766 --bind 127.0.0.1 --directory apps/desktop/ui`). O `api.js` cai no modo de demonstração fora do Tauri.
- Variáveis úteis:
  - `IA_SH_DEMO=1`: backend de demonstração;
  - `IA_SH_CENTRAL_MCP`: caminho do `central-mcp.exe`;
  - `IA_SH_TOOLS`: pasta dos adaptadores;
  - `IA_SH_ACP_TRACE=1`: registra cada linha ACP;
  - `IA_SH_ENABLE_HERMES=1`: reativa o Hermes, que trava;
  - `IA_SH_EDGE_KEY`: chave de teste;
  - `IA_SH_CHAT_PORT`: porta do Llama Chat (padrão 18120; ela é fixa porque o Llama Chat guarda as conversas por endereço).
- Prévia do Llama Chat sem o servidor real: `cargo test -p desktop chat_ui_preview -- --ignored --nocapture` segura o Llama Chat contra o `mock-llm` em `127.0.0.1:18197`; abra `painel.html?chatui=http://127.0.0.1:18197` na prévia da interface.

## Trabalho em paralelo (vários agentes ao mesmo tempo)
- Cada agente fica com uma lista fechada de arquivos ou crates. Os cards do backlog dizem quais.
- Não edite o `Cargo.toml` da raiz nem o `Cargo.lock` à mão. Declare dependências no `Cargo.toml` do seu crate.
- Use uma pasta de build própria e limite os jobs, para o PC do dono continuar usável: `CARGO_TARGET_DIR=target/<seu-nome> CARGO_BUILD_JOBS=3`. O PC tem 16 threads e 32 GiB de RAM, e pode estar rodando um modelo.
- Compile e teste só os seus pacotes (`-p ...`). O `--workspace` fica para quem integra no fim.
- Mudanças no `mock-llm` só podem acrescentar: os testes de outros crates dependem do comportamento atual.

## Convenções
- Edition 2024. Identificadores em inglês. Comentários de documentação, mensagens ao usuário e erros em português do Brasil, curtos e diretos.
- Nada de recurso especulativo: API pública pequena, com doc comments.
- Todo teste novo de motor usa o `mock-llm`, e todo teste de memória usa um nome de pipe único.
- Interface e CSP (`tauri.conf.json`: `script-src 'self'; style-src 'self'`):
  - texto entra por `textContent`;
  - estilo dinâmico só pelo CSSOM (`node.style.width`, `style.cssText`, `setProperty`). `setAttribute("style")`, atributos `on*` e HTML montado em string são barrados no app, mas funcionam na prévia, que não tem CSP. Para pegar isso na prévia, injete a mesma CSP numa `<meta http-equiv>` e escute `securitypolicyviolation`.
- Ao terminar uma tarefa, atualize o card em `docs/PROXIMOS-PASSOS.md` (estado e o que ficou) e, se mudar comportamento, o `docs/RESULTADOS-*.md` correspondente.
