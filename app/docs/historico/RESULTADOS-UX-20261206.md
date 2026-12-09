# Revisão funcional e de UX — 06/12/2026

## Resultado e ambiente

Revisão da interface Ahri reorganizada, no navegador e no aplicativo **Tauri/WebView2 em demonstração**, com o Llama Chat ligado ao `mock-llm`. Corrigidos o envio inesperado por Enter, a sobreposição do painel do servidor, a leitura da gaveta estreita e textos residuais em inglês. O desenho aprovado foi preservado.

Não foram acessados o edge/monitor instalados (18090, 18091 e 18095), a GPU, as credenciais nem o `~/.claude` real. O app foi aberto com `IA_SH_DEMO=1`, `IA_SH_DEMO_CHAT_PORT=18197` e um `WEBVIEW2_USER_DATA_FOLDER` temporário. O servidor do iframe é o teste manual `chat_ui_preview`, com banco temporário. Os números e nomes das capturas são simulados; o `mock-agent` da resposta não é o modelo escolhido no backend de demonstração.

## Problemas reproduzidos e corrigidos

### Correção posterior: fundo da busca, apontado pelo dono

A captura do dono mostrou um caso que a revisão anterior deixou passar: a busca escurecia o iframe, mas o cabeçalho externo continuava claro, recortando o fundo na altura de 64 px. **Esse problema ainda não estava corrigido quando o primeiro relatório foi entregue.**

O Llama Chat agora informa a presença de seus diálogos ao app. O cabeçalho recebe o mesmo preto a 40% e desfoque de 2 px do b12973; os controles transparentes e o painel externo acompanham o efeito. Cabeçalho, seletor Chat/Agente e painel ficam `inert` durante o diálogo. A origem e a janela remetente continuam sendo conferidas. Ao fechar, o efeito e o bloqueio são retirados; trocar de superfície também restaura os controles externos.

Conferido no Tauri/WebView2 em demonstração: busca aberta com e sem o painel do servidor; cabeçalho sombreado, controles externos ausentes da árvore acessível enquanto bloqueados e presentes de novo após Escape. Sem servidor/GPU reais. Os 26 testes do chat passaram novamente (1 prévia manual ignorada), assim como build, sintaxe JS e `diff --check`.

![Busca com o cabeçalho também sombreado](../../design/ahri/evidencias/ux-20261206/nativa-busca-sombra-corrigida.jpg)

### Revisão inicial

| Problema | Reprodução | Correção e conferência |
|---|---|---|
| Enter enviava apesar de Preferências → Ctrl + Enter | No WebView2, escolher Ctrl + Enter, escrever e apertar Enter enviava ao mock | A preferência salva é repassada ao store do Llama Chat sem recarregar o editor. A opção duplicada dos ajustes internos saiu. Conferido no Windows: Enter mantém o texto e cria uma linha; Ctrl + Enter envia e recebe a resposta do mock. |
| Painel lateral ficava aberto por cima da página completa | Em 960 × 640, abrir Servidor e clicar Abrir o painel completo | A entrada na página completa fecha o painel, inclusive pelo menu do usuário, sem substituir a preferência de abertura. O foco vai para o título. Conferido no navegador com CSP e no WebView2. |
| Texto da conversa atravessava a gaveta do servidor | Abrir a gaveta estreita sobre uma conversa | Fundo `--surface-strong` na gaveta. O conteúdo de trás deixa de competir com os números. Conferido em 960 × 640. |
| Busca e recusa de anexos misturavam idiomas | Ctrl + K no Windows; anexar imagem com o mock sem visão | Busca, rodapé, Recentes, tempos relativos, recusa de imagem/áudio/vídeo e nome acessível de Parar traduzidos. O modificador desenhado como ⌘ passa a Ctrl neste app Windows. Conferidos busca nativa, Parar e recusa de imagem. |

Arquivos de comportamento: `ui/ligacao.js`, `ui/superficie.js`, `llama-chat/ia-sh/estado.js`, `llama-chat/ia-sh/llama.js`, `ui/servidor-pagina.js`, `ui/servidor.css` e `src/real/chat_ui.rs` (todos em `apps/desktop`).

## Cobertura funcional pela interface

“Demonstração” abaixo significa a implementação falsa da API; não comprova uma ação no Windows ou no servidor instalado.

| Área | Exercitado | Resultado |
|---|---|---|
| Abertura | Navegador, CSP do `tauri.conf.json`, janela Tauri, carregamento do iframe | Abrem contra o mock. |
| Navegação | Chat/Agente, abrir/recolher, alternar com a barra recolhida, recarregar, sair da página Servidor | Escolha da barra preservada. Controles em x=12 e x=52 nas dimensões medidas. |
| Chat Llama | Enviar, streaming, abrir raciocínio, editar/cancelar edição, gerar de novo, abrir/cancelar ramificar e apagar | Resposta do mock visível; confirmações em português. Nenhuma exclusão permanente foi confirmada pela interface. |
| Busca do chat | Abrir por botão e Ctrl + K nativo, fechar por Escape, resultados recentes | Rótulos, tempos relativos e Ctrl corrigidos; conferidos no WebView2. |
| Rascunho | Escrever, abrir ajustes, alterar mensagem de sistema, salvar, fechar e alternar modos | O texto não enviado permanece. |
| Anexo Llama | Selecionar JPEG de teste com modelo sem visão | Recusado com diálogo em português; não foi enviado ao modelo. |
| Agente | Escolher projeto/pasta de demonstração, abrir permissões, enviar, ver status, negar uma solicitação | Pedido preso ao compositor; negativa encerra a espera e devolve o foco. Controle total não foi ativado. |
| Modelos | Menu; motor Codex; contexto 32k; esforço Baixo; Hermes indisponível | Menus operáveis e sem corte na janela mínima. Nenhum motor foi iniciado por essas escolhas na prévia. |
| Conversas do app | Renomear, mover para projeto, abrir confirmação de apagar e cancelar, expandir projetos | Nome e agrupamento atualizam nos dados simulados. |
| Conta | Apelido vazio, salvar apelido válido, restaurar o apelido | Erro de campo e confirmação de salvamento visíveis. |
| Preferências | Ctrl + Enter, reduzir movimento, alternar temas | Atalho conferido no WebView2; redução marcada no app; temas conferidos visualmente. As opções reais de inicialização do Windows não foram acionadas. |
| Personalização | Editar como chamar, salvar, adicionar fato e descartar | Salvamento e descarte funcionam na demonstração. |
| Memória/projetos | Buscar projeto, abrir página, editar descrição, criar memória com etiquetas, ver memória na lista global | Dados e contagens atualizam. Concessões reais ficam nos testes com o broker falso. |
| Configurações | Sete categorias; pesquisa sem resultados e Escape; sete abas do Chat | Conteúdo acessível por rolagem na janela mínima. |
| Ajustes por modelo | Temperatura -1 e 0,7; salvar | Valor fora de faixa avisa que usará o padrão; válido confirma Salvo. |
| Servidor | Lateral, página completa, quatro abas, teclado com setas, estados sem requisições | Página completa fecha a lateral e recebe foco no título; verificado também no Tauri. |
| Interface personalizada | Selecionar reserva, anexar JPEG de teste, enviar, cancelar outra rodada, copiar resposta, voltar ao Llama Chat | Miniatura no compositor/mensagem; resposta simulada; interrupção confirmada; conteúdo copiado conferido. |
| Bandeja no navegador | Selecionar, carregar, trocar, descarregar, Claude oficial/Local, abrir app/Painel, encerrar, iniciar | Estados e avisos simulados conferidos. Não iniciou/encerrou serviço nem abriu o Claude real. |

## Acabamento visual

- Temas claro/escuro; 960 × 640, 1280 × 820 e 1600 × 900; bandeja em 400 × 640. A janela nativa foi conferida em 1280 × 820, mais a moldura.
- Sem rolagem horizontal do documento nas dimensões medidas; sem referência SVG quebrada nos controles renderizados. Os 96 botões estáticos do painel e os 10 da bandeja também tiveram IDs e referências HTML conferidos. Essa contagem é inventário, não uma afirmação de 106 operações reais executadas.
- Os compositores têm raio 20 px, vidro `blur(25px)` e a mesma sombra calculada no tema escuro. Colunas discretas; menus e diálogos conservam sua profundidade.
- Tokens sem alteração; as duas cópias de `tokens.css` permanecem idênticas.
- Acompanhar os controles de texto compactos: Abrir o diagnóstico tem caixa de 101 × 17 px na prévia; algumas etiquetas de projeto na memória têm 19 px de altura. Entradas de pesquisa de 20 px e switches de 20 px têm contêiner/label maior clicável. Não foi feita alteração global de densidade.

## Verificação automatizada

Usado `CARGO_TARGET_DIR=target/codex-llama-qa` e `CARGO_BUILD_JOBS=3`.

- `cargo build -p central-mcp`: passou. A ponte foi compilada também nesta pasta para os testes que a procuram ao lado do executável.
- `cargo test -p desktop -- --test-threads=3 --nocapture`: **238 aprovados, 0 falhas, 2 ignorados**, em 132,24 s na rodada final. O log não contém aviso de motor ou ponte ausente. Ignorados: teste manual da prévia (exercitado à parte) e teste ao vivo com GPU (não autorizado).
- `cargo test -p desktop chat_ui -- --test-threads=3`: 26 aprovados, 1 ignorado após as mudanças nas traduções.
- Build do desktop, clippy de todos os alvos do desktop com `-D warnings` e `cargo fmt --all --check`: passaram.
- `node --check` nos scripts da interface e de `llama-chat/ia-sh`: passou.
- HTML do painel/bandeja: nenhum ID duplicado, referência `for`/ARIA/SVG ausente ou evento inline.
- `git diff --check`: limpo.
- Console da prévia com CSP: permaneceu o 404 conhecido do service worker do Llama Chat, que deliberadamente não é servido para evitar cache preso. Não foi observado erro de CSP nos fluxos percorridos.

## Limites e continuação

Esta revisão não qualifica modelos reais, visão em produção, Exa/MCP externos, importação completa de arquivos ou todas as combinações de parâmetros avançados. A recusa de anexos sem visão foi exercitada; leitura de imagem/vídeo por modelo real depende do servidor/GPU e do OK do dono. Os testes Rust de anexos cobrem foto e quadros de vídeo; extração de vídeo pela UI não foi exercitada nesta revisão.

Não foram executados registro Run, login no Windows, InstalledControl, tarefas agendadas ou comandos administrativos reais. Posicionamento físico e ciclo completo do ícone da bandeja, seleção nativa de pastas, instalador e retorno pela instância única não foram conferidos nesta rodada pela interface; parte tem testes Rust com dependências falsas. A integração externa continua pendente do dono, conforme o AGENTS.md.

Capturas nativas: [busca antes](../../design/ahri/evidencias/ux-20261206/nativa-busca-antes.jpg), [busca corrigida](../../design/ahri/evidencias/ux-20261206/nativa-busca-corrigida.jpg), [Enter mantendo o rascunho](../../design/ahri/evidencias/ux-20261206/nativa-enter-nao-envia.jpg), [resposta ao Ctrl + Enter](../../design/ahri/evidencias/ux-20261206/nativa-chat-envio-corrigido.jpg), [painel completo](../../design/ahri/evidencias/ux-20261206/nativa-servidor-completo.jpg) e [Agente escuro](../../design/ahri/evidencias/ux-20261206/nativa-agente-escuro.jpg).
