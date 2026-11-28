# Acompanhamento da prévia Ahri

Este arquivo acompanha somente a worktree `codex/ahri-ui-preview-20261128`. O backlog geral continua na pasta principal do IA_SH_2 e não foi editado.

## UI-AHRI-16 — Cabeçalho apenas com o nome do chat

- **Estado:** feito em 28/11/2026 na prévia; aprovado pelo dono para versionamento como ponto de design.
- **Pedido:** mostrar somente o nome do chat no cabeçalho, sem barra e contexto de espaço.
- **Arquivos:** `apps/desktop/ui/{painel.html,painel.js}` e documentação de acompanhamento.
- **Resultado:** removidos o separador `/`, o contexto ao lado do título e sua atualização no JavaScript.
- **Validação:** prévia recarregada no navegador com apenas o título; sintaxe JavaScript e diff sem erros.
- **O que ficou:** integração no app principal; revisão versionada localmente junto aos seletores, sem alteração do backend.

## UI-AHRI-15 — Seletores sem cápsula

- **Estado:** feito em 28/11/2026 na prévia; aprovado pelo dono para versionamento como ponto de design.
- **Pedido:** salvar a revisão anterior em commit e retirar o formato oblongo dos seletores destacados.
- **Base salva antes do ajuste:** `1b30a6b` — conversa sem avatares e resposta livre.
- **Arquivos:** `apps/desktop/ui/ahri.css`, documentação e capturas da prévia.
- **Resultado:** modo, motor e modelo sem preenchimento, contorno, sombra ou cantos arredondados no botão, inclusive no hover e com menu aberto. Destaque pelo texto; foco visível de teclado preservado.
- **Validação:** três menus abriram; fundo/borda transparentes e raio de 0px conferidos no DOM. Escape retornou o foco ao seletor e o foco de teclado permaneceu visível. Temas claro/escuro e diff conferidos; tema claro original restaurado.
- **O que ficou:** integração no app principal; revisão versionada localmente junto ao cabeçalho, sem push, merge ou alteração do backend.

## UI-AHRI-14 — Respostas livres, balão apenas do usuário

- **Estado:** feito em 28/11/2026 na prévia; aprovado pelo dono para versionamento.
- **Pedido:** nenhum avatar na área de conversa; somente as mensagens do usuário em balões, conforme a referência fornecida.
- **Arquivos:** `apps/desktop/ui/{painel.html,painel.js,ahri.css}`, documentação e capturas da prévia.
- **Resultado:** respostas do assistente sobre o fundo, sem cartão, foto, nome ou cabeçalho de modelo. Usuário em balão arredondado à direita. Cópia compacta abaixo da resposta. Removidos o marcador de data em cápsula e o aviso repetido por resposta; indicação global de demonstração mantida. Mesma apresentação nos exemplos de agente e nas novas respostas.
- **Validação:** estilos computados sem fundo, borda, sombra ou blur na resposta; sem avatares nas mensagens. Envio demonstrativo com streaming, troca de conversa e navegação ao agente passaram. Temas claro/escuro, console, sintaxe JavaScript e diff conferidos. Preferência clara restaurada.
- **O que ficou:** integração no app principal; revisão salva no commit local `1b30a6b`, sem execução de motor, acesso ao servidor de IA ou alteração do backend.

## Versionamento — 28/11/2026

O dono aprovou o versionamento dos refinamentos UI-AHRI-06 a UI-AHRI-13: compositor compacto, seletores de modo/motor/modelo, menu do usuário, sidebar simplificada e estática, temas com destaques neutros e imagens coloridas. Código, documentação e capturas incluídos no commit desta revisão. As anotações de ausência de commit nos cards abaixo registram o estado durante cada comparação. Integração no app principal continua pendente; sem push ou merge.

## UI-AHRI-13 — Destaques neutros com imagens coloridas

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Correção do pedido:** monocromático se refere à paleta e aos destaques do tema; imagens devem manter as cores e a interface deve ter presença.
- **Resultado:** retirado o filtro de cinza do avatar; reforçados contraste das seleções e reflexos do vidro escuro. Seletores abertos têm fundo e borda de destaque, e ações preenchidas têm hover preto/branco mais definido.
- **Arquivos:** `apps/desktop/ui/ahri.css`, documentação e capturas da prévia.
- **Validação:** avatar e ancestrais sem filtro nos dois temas; imagem colorida conferida visualmente. Menu aberto com destaque neutro; console e diff sem erros. Preferência clara restaurada. Nova aba com a revisão aberta para preservar a conversa demonstrativa do dono na aba anterior.
- **O que ficou:** revisão visual; sem novo commit, push, merge ou alteração do backend.

## UI-AHRI-12 — Temas monocromáticos

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Pedido:** temas elegantes e coesos em branco, preto e cinza, sem rosa.
- **Arquivos:** `apps/desktop/ui/ahri.css`, documentação e capturas da prévia.
- **Resultado:** tokens de superfícies, texto, bordas, foco, seleção, controles e sombras neutros nos dois temas. Mensagens do usuário sem degradê; envio preto no claro e branco no escuro. Avatar decorativo da assistente em escala de cinza. Vidro e layout preservados.
- **Validação:** inspeção visual clara/escura, cores computadas da conversa e menu sem canais RGB coloridos, configurações conferidas e console sem erros. Tema claro original restaurado; diff sem erros.
- **O que ficou:** revisão visual; sem novo commit, push, merge ou alteração do backend.

## UI-AHRI-11 — Sidebar estática e proporções uniformes

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Pedido:** retirar degradê e faixa do item atual, usar o padrão discreto do usuário, remover animações da sidebar, mostrar apenas o nome de usuário no topo e uniformizar os tamanhos conforme a referência.
- **Arquivos:** `apps/desktop/ui/{painel.html,ahri.css}`, documentação e capturas da prévia.
- **Resultado:** destaque uniforme no mesmo fundo do botão de usuário; itens de 40px com texto de 14px e cantos de 8px. Cabeçalho sem logo/frase, sincronizado com o apelido do perfil e com truncamento. Sidebar sem animação de entrada, transições ou deslocamentos de hover; o restante da interface mantém suas animações.
- **Validação:** medidas dos itens e ausência de animações/transições conferidas no DOM; navegação de projeto, recolher/reabrir sidebar, mudança/restauração de apelido e temas claro/escuro conferidos. Console e diff sem erros.
- **O que ficou:** revisão visual; sem novo commit, push, merge ou alteração do backend.

## UI-AHRI-10 — Menu do usuário e navegação direta

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Pedido:** usuário com menu contextual; retirar Conversar, Trabalhar com agente e Minha memória da sidebar e seguir de Novo para Projetos e Fixados.
- **Arquivos:** `apps/desktop/ui/{painel.html,painel.js,configuracoes.js,ahri.css,ahri.js}`, documentação e capturas da prévia.
- **Resultado:** menu com perfil local, configurações, aparência em submenu, memória e Sobre. Navegação lateral em Novo, Projetos, Fixados e Recentes. Os itens de conversa continuam demonstrativos; não foi criada persistência de fixação.
- **Validação:** abertura do menu sem abrir diálogo; Conta, Preferências, Sobre e Memória acessíveis; tema e indicação de seleção sincronizados; ArrowRight, ArrowLeft e Escape com retorno de foco conferidos. Temas claro/escuro, console, sintaxe JavaScript e diff sem erros. Tema original restaurado.
- **O que ficou:** revisão visual; sem novo commit, push, merge ou alteração do backend.

## UI-AHRI-02 — Simplificar fundo e botão de criação

- **Estado:** feito em 28/11/2026 na prévia; aprovado pelo dono para versionamento.
- **Pedido:** retirar partículas e imagens de fundo por enquanto; trocar “Nova conversa” por “Novo”, sem contorno.
- **Arquivos:** `apps/desktop/ui/{painel.html,ahri.css,ahri.js}`, documentação da prévia e captura em `design/ahri/`.
- **Validação:** inspeção visual e DOM no navegador, clique em Novo, console, sintaxe JavaScript e verificação do diff.
- **O que ficou:** eventual integração no app; versão salva no commit local `51fb164`, sem compilação Tauri, push ou merge.
- **Resultados:** [RESULTADOS-INTERFACE-AHRI.md](RESULTADOS-INTERFACE-AHRI.md).

## UI-AHRI-03 — Seletores na faixa inferior da caixa de mensagem

- **Estado:** comparação realizada em 28/11/2026; substituída pela variação UI-AHRI-04.
- **Pedido:** Chat/Agente e modelo dentro da caixa de mensagem, na parte inferior, conforme a referência fornecida.
- **Arquivos:** `apps/desktop/ui/{painel.html,ahri.css}`, documentação e capturas em `design/ahri/evidencias/`.
- **Resultado:** texto na área superior; adicionar recursos, modo, modelo e envio na faixa inferior interna. Mesma estrutura na abertura e nas conversas.
- **Validação:** troca de modo, troca de modelo, envio demonstrativo em streaming e ausência de overflow horizontal em 390px. Controles contidos nos limites da caixa; console sem erros.
- **O que ficou:** variação ainda sem commit para avaliação; a base anterior está versionada em `51fb164`. Backend e pasta principal preservados.

## UI-AHRI-04 — Seletores abaixo da caixa de mensagem

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Pedido:** experimentar Chat/Agente e modelo abaixo da input bar.
- **Resultado:** seletores abaixo e fora do vidro; +, parar e enviar permanecem dentro. Aplicado na abertura e nas conversas.
- **Arquivos:** `apps/desktop/ui/{painel.html,ahri.css}`, documentação e capturas em `design/ahri/evidencias/`.
- **Validação:** troca de modo, abertura e fechamento do menu de modelo, posição externa confirmada no DOM; largura de 390px sem overflow; console sem erros; diff sem erros.
- **O que ficou:** revisão visual; sem novo commit, push, merge ou alteração de backend.

## UI-AHRI-05 — Painel de recursos alinhado e caixa mais fina

- **Estado:** feito em 28/11/2026 na prévia; aprovado pelo dono para versionamento.
- **Pedido:** painel de recursos com a mesma largura horizontal da input bar e caixa de mensagem mais fina.
- **Arquivos:** `apps/desktop/ui/{painel.html,painel.js,ahri.css}`, documentação e capturas da prévia.
- **Resultado:** painel alinhado às bordas da caixa, acima ou abaixo conforme o espaço disponível, sem sobreposição. Duas colunas em largura ampla e uma em largura estreita. Caixa inicial reduzida de aproximadamente 134 para 110px; seletores continuam abaixo.
- **Validação:** abertura e conversa com caixa e painel de 800px; bordas alinhadas e sem sobreposição. Em viewport de 390px, ambos com aproximadamente 362px, dentro da tela. Abertura durante a animação e fechamento por Escape conferidos; console, sintaxe JavaScript e diff sem erros.
- **O que ficou:** integração no aplicativo; versão salva no commit local `1edabe0`, sem push, merge, backend real ou build Tauri.

## UI-AHRI-06 — Modo com o mesmo seletor de modelo

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Pedido:** retirar os ícones do seletor Chat/Agente e usar o mesmo formato e menu contextual do seletor de modelo.
- **Arquivos:** `apps/desktop/ui/{painel.html,painel.js,ligacao.js,ahri.css}`, documentação e capturas da prévia.
- **Resultado:** botão com o nome do modo e a seta, nas mesmas classes do seletor de modelo. Menu compartilhado entre os compositores, com duas opções, descrições e check de seleção, usando os mesmos estilos e comportamento do menu de modelos.
- **Validação:** seleção por clique e por setas/Enter, Escape com retorno de foco, atualização dos dois botões e rascunho preservado. Estilos dos botões conferidos em repouso e menus de 296px. Viewport de 390px sem overflow; menu dentro da tela; console, sintaxe JavaScript e diff sem erros.
- **O que ficou:** revisão visual; esta variação está sem commit. Base aprovada salva em `1edabe0`; backend e pasta principal preservados.

## UI-AHRI-07 — Barra compacta junto à base

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Pedido:** afinar verticalmente a input bar, colocar o + antes do texto, reunir os avisos em uma linha e baixar a barra.
- **Arquivos:** `apps/desktop/ui/{painel.html,ahri.css}`, documentação e capturas da prévia.
- **Resultado:** +, campo e envio na mesma linha; altura inicial de aproximadamente 54px. Aviso de memória e indicação de prévia juntos no rodapé, com menos espaçamento inferior. Mesma disposição na abertura e nas conversas.
- **Validação:** + antes do campo confirmado no DOM; texto de três linhas ampliou a barra; envio demonstrativo em streaming passou; a barra da conversa voltou a 54px; rodapé único sem quebra, console e diff sem erros.
- **O que ficou:** revisão visual, sem novo commit, push, merge ou alteração do backend.

## UI-AHRI-08 — Motor antes do seletor de modelos

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Pedido:** retirar Ambiente do cabeçalho e oferecer abaixo da barra um seletor de motor, com o mesmo padrão dos demais, antes do modelo e exibindo o motor escolhido.
- **Arquivos:** `apps/desktop/ui/{painel.html,painel.js,ahri.css}`, documentação e capturas da prévia.
- **Resultado:** botão com o nome do motor e seta antes do modelo, na abertura e nas conversas. Menu com OpenCode, Claude Agent, Codex e Hermes indisponível; estilo e teclado compartilhados com os outros menus.
- **Validação:** seleção de Claude Agent atualizou os dois botões e o campo das configurações; recarregar preservou a escolha na demonstração. Seleção de Codex nas configurações atualizou o botão. Motor original restaurado ao terminar. Posição, igualdade de estilos, abertura por teclado, Escape, console, sintaxe JavaScript e diff conferidos.
- **O que ficou:** revisão visual, sem novo commit, push, merge, execução de motores ou build Tauri.

## UI-AHRI-09 — Perfil, configurações e tema compactos

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Pedido:** tema no rodapé da sidebar, junto de configurações e usuário; conjunto menor e ícones mais elegantes.
- **Arquivos:** `apps/desktop/ui/{painel.html,ahri.css}`, documentação e capturas da prévia.
- **Resultado:** linha única de 36px com avatar de 20px, nome e dois controles de 28px. Ícones de 14px para configurações e tema, sem contornos circulares grandes. Tema removido do cabeçalho.
- **Validação:** perfil abriu Conta; configurações abriu Preferências; alternância de tema e persistência após recarregar conferidas. Temas claro/escuro registrados; preferência original restaurada; console e diff sem erros.
- **O que ficou:** revisão visual, sem novo commit, push, merge ou alteração do backend.
