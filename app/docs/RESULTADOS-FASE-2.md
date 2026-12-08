# Fase 2: núcleo, memória, chat, sessão de agente e app (28/11/2026)

Tudo foi testado contra o `mock-llm`. Nada usou a GPU nem o servidor que está rodando.

## O que existe agora

| Peça | Onde | O que faz |
|---|---|---|
| Árbitro de modos | `crates/app-core/src/arbiter.rs` | Concede uma vaga por vez. A fila é única, em ordem de chegada, para chat e agente. O servidor tem a palavra final: se outro app o estiver usando, nada é liberado. A vaga se devolve sozinha quando o pedido termina ou é cancelado. |
| Configurações | `crates/app-core/src/settings.rs` | Gravam em `%APPDATA%\IA_SH_2\settings.toml` de forma atômica. Um valor inválido volta ao padrão sozinho, com um aviso que diz qual campo caiu. Só um arquivo que nem é TOML vira `.bak`. |
| Conversas | `crates/app-core/src/conversations.rs`, `apps/desktop/src/real/history.rs` | Ficam em `%APPDATA%\IA_SH_2\conversas.db`, separado da memória. Cada rodada grava a fala e a resposta. O chat monta o histórico pelo banco. Uma sessão de agente nova numa conversa antiga recebe o contexto no primeiro prompt. |
| Papéis dos modelos | `crates/app-core/src/roles.rs`, `apps/desktop/modelos.toml` | Cada modelo é chat, agente ou ambos. A primeira regra que casar vale. Um modelo sem regra só aparece no chat. Uma cópia em `%APPDATA%\IA_SH_2\modelos.toml` substitui a embutida. |
| Cliente do servidor | `crates/edge-client` | Lista modelos com `context_length`, faz chat em streaming (texto, raciocínio, uso de tokens) e lê o status da porta de controle. Toda requisição leva `X-CIA-Client: ia-sh-2`. As chaves vêm do Gerenciador de Credenciais do Windows: `CIA Local AI/inference` e `CIA Local AI/claude-gateway`. |
| Memória pessoal | `crates/memory` | SQLite com FTS5: perfil, projetos, memórias e auditoria. O banco fica em `%APPDATA%\IA_SH_2\memoria.db`. |
| Concessões | `crates/memory/src/broker.rs` | Named pipe local, que só abre para o usuário dono do processo (DACL com o SID dele). Cada leitura de agente pede autorização, com token por sessão. As respostas possíveis são permitir uma vez, permitir na sessão ou negar. Erro, tempo esgotado ou token errado contam como negação. Toda decisão é auditada, e o token nunca entra na auditoria. A ponte avisa o que entregou, e a auditoria guarda os ids. |
| Ponte MCP | `apps/central-mcp` | Servidor MCP por stdio, com rmcp 3.12. Abre o banco só para leitura. Ferramentas: `perfil_ler`, `projetos_listar`, `memoria_buscar` e `memoria_ler`. |
| Sessão de agente | `crates/engines/src/session.rs` | Sessão ACP longa, com várias rodadas, permissão interativa, cancelamento, fechamento e servidores MCP anexados. Nunca aprova sozinha. Se a opção pedida não existir, a rodada é negada ou cancelada. |
| Claude com as suas skills e hooks (D2) | `crates/engines/src/claude_user.rs` | Usa uma pasta de configuração do próprio app. Copia `skills/` e mescla só a seção `hooks` do seu `settings.json`. Nunca lê credenciais, `env`, `apiKeyHelper` nem `permissions`. |
| App desktop | `apps/desktop` | Tauri 2, com a interface Ahri (definitiva desde 28/11) e o backend real. Com `IA_SH_DEMO=1`, roda o backend de demonstração. Tem o seletor da pasta de trabalho, o interruptor das skills do Claude, a tela de memória (perfil, projetos, memórias e auditoria só de leitura) e as conversas guardadas na barra lateral. |
| Empacotamento | `scripts/empacotar.ps1` | Monta `dist/IA_SH_2/` com o app, a ponte, o `modelos.toml` e os adaptadores. |

## Resultados por motor (mock)

| Teste | OpenCode | Claude | Codex |
|---|---|---|---|
| Várias rodadas na mesma sessão | passa | passa | passa |
| Permissão interativa (uma vez e depois negar) | passa | passa | passa (negar encerra a rodada como `Cancelled`) |
| Cancelar no meio de uma resposta lenta | passa | passa | passa |
| Ponte de memória: permitir e negar | passa | passa | passa |
| Esforço no corpo e `X-CIA-Client` em toda requisição | passa | passa (`output_config.effort`) | passa (`reasoning.effort`) |
| App completo (`RealBackend`): sessão, permissão, prazo, memória | passa | passa | passa |

O Claude no app completo roda com uma pasta de configuração falsa nos testes. O `~/.claude` real nunca é lido.

## Achados de segurança
- **Ferramentas MCP:** o OpenCode e o Codex não pedem permissão ao usuário para usá-las. Para eles, a concessão de memória é a única barreira, e ela bloqueia por padrão. O Claude pergunta.
- **Configuração de projeto no Claude:** o adaptador do Claude carrega `settingSources` de usuário, de projeto e local. Um projeto com regras de "permitir sempre" no próprio `.claude/` pode liberar ferramentas sem perguntar, como no Claude Code normal. O modo `default` continua sendo aplicado e falha fechado.
- **Seu `~/.claude` hoje:** não tem hooks, então só as 5 skills são importadas. `local` e `opencode` não funcionam dentro do app.
- **Pipe:** desde 28/11, só o seu usuário abre o pipe. Processos do mesmo usuário continuam passando, e quem os barra é o token de sessão.
- **Codex e acentos:** o defeito não se reproduziu em 28/11. As descrições chegam em UTF-8 correto ao mock, e há um teste de regressão.
- **Codex e esforço:** sem configuração, o Codex manda `reasoning.effort: "medium"`, que o edge recusa (400) em modelo sem `reasoning`. O app agora manda `"none"` quando não há esforço.
- **Claude e esforço:** o gateway Anthropic do edge descarta `output_config` e `thinking`. Então, hoje, o esforço do Claude não muda nada no servidor.
- **Conversas e memória:** o histórico fica num banco separado. A ponte MCP nunca o alcança, e um teste confere que o texto das conversas não aparece no `memoria.db`.

## Números
- O executável de release tinha 9,1 MB na primeira medição. Em 28/11, com o plugin de diálogo, a tela de memória, as conversas e a interface Ahri, o `dist/IA_SH_2/desktop.exe` tem 19,8 MB. O `dist/` inteiro, com os adaptadores, tem 991 MB.
- Primeira medição: o app usava uns 361 MB de RAM no total, com o processo próprio em 35 MB e o restante no WebView2. A memória privada era de uns 183 MB.

### RAM com o app parado (A10, 28/11)
O `dist/IA_SH_2/desktop.exe` rodou em modo de demonstração, sem rede, com pastas de dados temporárias. Cada coluna soma o app e os processos filhos do WebView2. "Privada" é o `PrivateMemorySize64` (commit privado). Por isso a coluna privada não se compara direto com os 183 MB da primeira medição, que usou outro método.

| Tempo | Processos | Memória em uso, total | Privada, total | Memória em uso, só o app | Privada, só o app |
|---|---|---|---|---|---|
| 30 s | 7 | 388 MB | 277 MB | 30 MB | 7 MB |
| 1 min | 7 | 382 MB | 271 MB | 30 MB | 7 MB |
| 2 min | 8 | 412 MB | 281 MB | 30 MB | 7 MB |
| 5 min | 7 | 395 MB | 273 MB | 30 MB | 7 MB |
| 10 min | 7 | 397 MB | 275 MB | 31 MB | 7 MB |

- O consumo fica estável, sem crescer em 10 minutos.
- Uns 92% são do WebView2. O processo do app fica em 30 MB.

**Recomendação:**
- Não mexer agora nas opções do WebView2 (`additionalBrowserArgs`). O que ele ocupa é sobretudo a base fixa dos seus processos, que nenhuma opção remove. Desligar a GPU economizaria pouco e passaria o vidro da Ahri (`backdrop-filter`) para a CPU.
- Medir antes de decidir o encerramento de sessões de agente ociosas, que hoje ficam até 3 por conversa guardada. Cada sessão é um processo de motor à parte (OpenCode, Node com Claude ou Codex).

**Falta medir:** conversa longa e sessão de agente aberta. As duas precisam de interação na janela, e o acesso de tela não estava disponível.

## Pendências
- **Modelos reais:** os testes com modelo de verdade só acontecem com o seu OK para usar a GPU (A15).
- **Esforço do Claude:** depende de o servidor repassar `output_config`.
- **Conversas:** não se ligam a projetos, não têm busca nem fixar, e o `session/load` do ACP não foi verificado.
- **Instalador:** MSI com `tauri-cli`, só com o seu OK.
