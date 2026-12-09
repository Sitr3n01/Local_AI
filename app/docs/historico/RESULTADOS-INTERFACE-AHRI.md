# Interface Ahri — revisão de 28/11/2026

Prévia isolada numa cópia do repositório, ao lado da principal.

## Ponto de design aprovado — 28/11/2026

O dono aprovou o estado atual e pediu seu versionamento. Este commit consolida os seletores de modo, motor e modelo sem cápsula e o cabeçalho apenas com o nome do chat, junto à documentação e às capturas. A conversa sem avatares já estava salva em `1b30a6b`. Sintaxe de `painel.js` e diff conferidos novamente antes do commit; as validações no navegador estão registradas nas etapas abaixo. Integração no app principal continua pendente; sem push ou merge.

## Revisão atual — cabeçalho só com o título

O cabeçalho exibe apenas o nome do chat. O separador `/` e o contexto Espaço pessoal/Projeto foram retirados da marcação, junto da atualização do contexto no JavaScript. O título continua sendo atualizado pelo mecanismo existente de navegação.

Prévia recarregada e cabeçalho conferido no navegador; `node --check apps/desktop/ui/painel.js` e `git diff --check` passaram. Sem novo commit ou alteração do backend.

## Revisão atual — seletores sem formato oblongo

A revisão da área de conversa foi salva primeiro no commit local `1b30a6b`, a pedido do dono. Depois, modo, motor e modelo passaram a usar apenas texto e seta, sem fundo, borda visível, sombra ou cápsula nos estados de hover e menu aberto. A cor do texto destaca o controle ativo, e o foco visível de teclado permanece.

No navegador, os três menus abriram normalmente. Os botões apresentaram fundo e borda transparentes e raio de 0px. Escape devolveu o foco ao seletor; o contorno de foco de teclado permaneceu visível. Os temas claro e escuro foram conferidos e a preferência clara original foi restaurada. `git diff --check` passou. Este ajuste de seletores continua sem novo commit para revisão.

Captura: [seletor aberto sem cápsula](../../design/ahri/evidencias/seletores-sem-capsula-claro.jpg). As seções seguintes registram revisões anteriores.

## Revisão atual — conversa sem avatares e resposta sem cartão

Revisão aprovada pelo dono para commit local em 28/11/2026, antes do próximo ajuste dos seletores. Código, documentação e capturas incluídos. As observações abaixo registram a validação da etapa; sem push ou merge.

As mensagens da área de conversa não exibem fotos ou cabeçalhos de perfil/modelo. O assistente responde diretamente sobre o fundo, sem preenchimento, borda, sombra, desfoque ou padding de cartão. Apenas o usuário mantém um balão à direita, com preenchimento neutro, cantos de 18px e sem borda/sombra. O texto do assistente usa a largura da coluna e os parágrafos têm espaçamento de leitura.

O botão de copiar ficou em 28px abaixo da resposta. O marcador Hoje e o aviso repetido de demonstração por resposta foram retirados; a indicação geral no rodapé permanece. O exemplo de texto foi ajustado à nova apresentação. Os pontos de montagem de novas respostas e de conversas alternativas foram adaptados para não depender do antigo cabeçalho; seleção de modelo e streaming continuam pelos mesmos contratos. A mudança de avatares é restrita às mensagens; o perfil da sidebar e das configurações mantém sua apresentação existente.

Conferidos no navegador: resposta com fundo transparente, borda de 0px, sombra e blur ausentes; nenhuma foto ou avatar nas mensagens; envio demonstrativo concluído em streaming; conversa alternativa e página de agente sem falhas. Temas claro/escuro inspecionados e preferência clara restaurada. Console, `node --check apps/desktop/ui/painel.js` e `git diff --check` passaram. Nenhum servidor de IA ou motor real foi chamado. Sem novo commit após a base `1dece1b`.

Capturas: [claro](../../design/ahri/evidencias/chat-resposta-livre-claro.jpg) e [escuro](../../design/ahri/evidencias/chat-resposta-livre-escuro.jpg). As seções seguintes registram revisões anteriores.

## Versionamento aprovado — 28/11/2026

Por pedido do dono, os refinamentos acumulados desde `1edabe0` foram reunidos para versionamento: compositor compacto, seletores abaixo da barra, navegação e menu do usuário, sidebar estática e destaques monocromáticos preservando as cores das imagens. Foram incluídas documentação e capturas das etapas. As verificações de sintaxe dos quatro JavaScripts alterados e de whitespace do diff foram repetidas antes do commit. As conferências visuais e funcionais no navegador estão descritas nas revisões abaixo. Sem push, merge, compilação Tauri ou acesso ao servidor de IA.

## Revisão atual — destaque monocromático, imagens com cor

O dono esclareceu que monocromático descreve a paleta e os destaques do tema, sem dessaturar imagens. O filtro de cinza do avatar foi retirado. Os destaques preto/branco receberam mais contraste; os seletores abertos têm fundo e borda neutros visíveis, as ações preenchidas têm hover definido e o vidro escuro tem reflexos ligeiramente mais presentes. A sidebar continua sem animações.

Imagem colorida conferida visualmente nos temas claro e escuro; avatar e ancestrais com filtro computado `none`. Menu de modelo aberto apresentou fundo e borda neutros de destaque. Console e `git diff --check` passaram; preferência clara restaurada. A versão corrigida ficou em uma nova aba, preservando a conversa demonstrativa do dono na anterior. Sem novo commit.

Capturas: [claro com imagem colorida](../../design/ahri/evidencias/tema-neutro-imagens-coloridas-claro.jpg) e [escuro com menu aberto](../../design/ahri/evidencias/tema-neutro-imagens-coloridas-escuro.jpg). As seções seguintes registram revisões anteriores, inclusive a dessaturação que foi desfeita.

## Revisão atual — temas monocromáticos

Os dois temas agora usam apenas branco, preto e tons de cinza. A revisão inclui superfícies, textos, ícones, destaques de seleção, bordas, foco, sombras e sobreposições. O tema claro combina fundo cinza muito claro com vidro branco; o escuro combina fundo próximo do preto e superfícies em cinza escuro. O envio é preto com ícone branco no claro e branco com ícone escuro no escuro.

Mensagens do usuário usam uma superfície cinza uniforme, substituindo o degradê rosa. O avatar decorativo da assistente recebe escala de cinza em CSS. As superfícies mantêm o desfoque de vidro, sem intensificação de saturação. Tokens semânticos de aviso e superfícies também foram ligados à paleta neutra.

No navegador, conversa e menu de modelo não apresentaram cores computadas com canais RGB diferentes em texto, fundo, bordas ou sombras. Temas claro/escuro foram inspecionados visualmente; configurações abriram com superfícies e item ativo neutros. Console e `git diff --check` passaram. A preferência clara original foi restaurada. A revisão altera apenas a apresentação da prévia, sem novo commit nem acesso ao servidor de IA.

Capturas: [tema claro](../../design/ahri/evidencias/tema-monocromatico-claro.jpg) e [tema escuro](../../design/ahri/evidencias/tema-monocromatico-escuro.jpg). As seções seguintes registram revisões anteriores.

## Revisão atual — sidebar estática e uniforme

O item atual usa o mesmo fundo discreto do botão de usuário, sem degradê, faixa lateral ou sombra. Novo, projetos e conversas têm altura de 40px, fonte de 14px, linha de 20px, padding de 10px e raio de 8px. Rótulos de seção passam a 13px com espaçamento uniforme. O rodapé mantém os controles pequenos em uma linha de 40px.

No topo, apenas o apelido do usuário substitui nome do projeto, logo e frase. Ele usa o mesmo vínculo de atualização do perfil e reticências para nomes longos. A animação de entrada saiu do ancestral de toda a interface e passou ao conteúdo principal, deixando a sidebar estática. Transições e animações internas da sidebar foram desativadas; os deslocamentos de hover foram retirados.

Conferidos no navegador: medidas idênticas de todos os itens visíveis, nenhum elemento da sidebar com animação ou transição ativa, destaque sem imagem de fundo nem sombra e hover sem transformação. Recolher/reabrir, expandir projeto, navegar para conversa e atualizar/restaurar o apelido passaram. Temas claro e escuro inspecionados; preferência clara original restaurada. Console e `git diff --check` sem erros. Apenas a prévia foi alterada, sem novo commit ou acesso ao servidor de IA.

Capturas: [sidebar clara](../../design/ahri/evidencias/sidebar-uniforme.jpg) e [sidebar escura](../../design/ahri/evidencias/sidebar-uniforme-escura.jpg). As seções seguintes registram revisões anteriores.

## Revisão atual — menu do usuário e sidebar simplificada

O botão do usuário abre um menu contextual ancorado acima do rodapé, com cabeçalho de perfil local, separadores e ícones pequenos. O cabeçalho abre Conta; as outras ações levam a Preferências, ao submenu de aparência, à página de memória e a Sobre. Foram usados apenas destinos existentes do aplicativo. O submenu de aparência acompanha a seleção do tema e o atalho do rodapé.

Os atalhos Conversar, Trabalhar com agente e Minha memória foram removidos da sidebar. Após Novo, aparecem Projetos, Fixados e Recentes. A conversa demonstrativa sobre a interface passou a Fixados; as outras duas continuam em Recentes. Esta é uma organização da prévia, sem implementação nova de fixação persistente.

Em aba de teste, o perfil abriu o menu sem abrir configurações. Conta, Preferências e Sobre abriram as categorias corretas e o fechamento devolveu o foco ao usuário. Memória abriu a página existente. ArrowRight abriu aparência, ArrowLeft retornou ao menu e Escape devolveu o foco ao botão. Tema e rótulos foram sincronizados; a preferência clara original foi restaurada. Inspeção visual dos temas claro/escuro, console, sintaxe JavaScript e `git diff --check` passaram. Sem novo commit e sem acesso ao servidor de IA.

Capturas: [menu do usuário](../../design/ahri/evidencias/menu-usuario.jpg) e [sidebar sem atalhos](../../design/ahri/evidencias/sidebar-projetos-fixados.jpg). As seções seguintes registram as revisões anteriores.

## Revisão atual — rodapé compacto da sidebar

Perfil, configurações e tema passaram a uma única linha no rodapé da sidebar. A linha tem 36px, avatar de 20px e botões de 28px com ícones de 14px. Nome com truncamento para preservar o espaço dos controles. O ícone irregular de configurações foi substituído nesse trecho por ajustes com traço fino; os controles não têm os círculos grandes anteriores. Uma linha discreta separa o rodapé da navegação.

O perfil continua abrindo Conta. O botão separado de configurações abre Preferências. O controle de tema saiu do cabeçalho e mantém o comportamento e salvamento existentes. Em aba de teste, os dois acessos abriram as categorias previstas; o tema escuro permaneceu após recarregar e a preferência original clara foi restaurada. Medidas conferidas no DOM e console sem erros. `git diff --check` passou. Sem novo commit.

Capturas: [claro](../../design/ahri/evidencias/sidebar-rodape.jpg), [escuro](../../design/ahri/evidencias/sidebar-rodape-escuro.jpg) e [interface](../../design/ahri/evidencias/sidebar-compacta.jpg). As seções seguintes registram as revisões anteriores.

## Revisão atual — seletor de motor junto ao modelo

Ambiente local saiu do cabeçalho. Abaixo da caixa, o motor aparece imediatamente antes do modelo, com o nome selecionado e a mesma seta, estilo e menu contextual dos outros seletores. A disposição vale para abertura e conversas, inclusive enquanto o modo atual é Chat.

O menu altera o campo existente `#engine-select` e dispara seu evento de mudança. Assim, reaproveita a sincronização e o salvamento já existentes. Alterar o motor nas configurações também atualiza os dois botões da barra. Os itens refletem a seleção e a indisponibilidade do campo existente; Hermes continua indisponível. Não houve alteração do backend ou dos contratos da API.

Em aba de teste, escolher Claude Agent atualizou os botões e a configuração; recarregar a página preservou a escolha no armazenamento demonstrativo. Trocar para Codex nas configurações atualizou os botões. O motor original OpenCode foi restaurado. Na conversa de agente, o motor permaneceu antes do modelo e os estilos computados dos dois botões coincidiram. Abertura por teclado e fechamento por Escape passaram; console sem erros. `node --check apps/desktop/ui/painel.js` e `git diff --check` passaram. Nenhum motor foi executado.

Capturas: [detalhe](../../design/ahri/evidencias/seletor-motor-detalhe.jpg), [interface](../../design/ahri/evidencias/seletor-motor.jpg) e [menu](../../design/ahri/evidencias/seletor-motor-menu.jpg). Sem novo commit; as seções seguintes registram revisões anteriores.

## Revisão atual — barra compacta junto à base

A caixa passa a uma linha com + antes do campo de texto e envio à direita. A altura inicial caiu de aproximadamente 110 para 54px. A área continua crescendo ao digitar várias linhas; os seletores permanecem abaixo.

O aviso de memória saiu da área inicial e passou ao rodapé compartilhado, na mesma linha da indicação de prévia. Foram reduzidos os intervalos e o preenchimento inferior para aproximar a barra da base. Em largura estreita, a indicação de prévia usa um rótulo curto e o aviso de memória é preservado.

A conferência foi feita em uma aba de teste separada. Na abertura e na conversa, o + ficou antes do campo e a altura inicial foi de aproximadamente 54px. Três linhas ampliaram a caixa para aproximadamente 98px. Uma mensagem recebeu a resposta demonstrativa em streaming e a barra da conversa voltou à altura compacta. O rodapé mediu 22px, com uma única linha de conteúdo e sem quebra. Console e `git diff --check` sem erros.

Capturas: [barra compacta](../../design/ahri/evidencias/barra-compacta.jpg) e [detalhe](../../design/ahri/evidencias/barra-compacta-detalhe.jpg). Esta revisão permanece sem commit; as seções seguintes descrevem as comparações anteriores.

## Revisão atual — seletor de modo igual ao de modelo

A versão aprovada de painel alinhado e caixa mais fina foi salva no commit local `1edabe0`. A variação seguinte troca o slider Chat/Agente por um botão de texto com seta, usando as mesmas classes, dimensões, fonte, borda e estados do seletor de modelo. Os símbolos de chat e agente foram removidos do seletor.

O menu usa o mesmo componente `composer-menu`: opções com descrição, check da opção atual, foco, navegação por setas, Enter e Escape. Os dois compositores compartilham o menu de modos. A troca atualiza os dois rótulos e a lista de modelos pelo mecanismo existente. O bloqueio visual de modos indisponíveis foi adaptado para clique, Enter e Espaço, mantendo as setas para navegar no menu; os contratos da API e o backend Rust não mudaram.

No navegador, clique e teclado selecionaram os modos, Escape devolveu o foco e o rascunho continuou intacto. Foram conferidos os estilos dos dois botões em repouso e a largura de 296px dos dois menus. Não há mais slider no DOM. Em 390×844, o menu ficou inteiro dentro da tela e não houve overflow horizontal. Console sem erros. Sintaxe de `painel.js` e `ligacao.js` e `git diff --check` passaram.

Capturas: [seletor-modo.jpg](../../design/ahri/evidencias/seletor-modo.jpg) e [versão estreita](../../design/ahri/evidencias/seletor-modo-mobile.jpg). Esta variação está sem commit para revisão; as seções seguintes registram as revisões anteriores.

## Revisão atual — painel alinhado e caixa mais fina

O painel de recursos usa a largura e a borda esquerda do compositor que abriu o +. A medição usa o formulário sem transformação para que a animação de entrada do vidro não desloque o painel. Ele abre acima ou abaixo da caixa conforme o espaço disponível, com 8px de intervalo e altura limitada à tela. O layout interno passa a uma coluna quando a largura da caixa é menor que 560px.

A altura inicial da caixa caiu de aproximadamente 134 para 110px, com menos altura mínima no texto, menos espaçamento e cantos de 22px. O campo continua crescendo ao digitar. Chat/Agente e modelo permanecem abaixo.

No navegador, abertura e conversa apresentaram painel e caixa com 800px de largura, bordas alinhadas e sem sobreposição. Em 390×844, ambos tiveram aproximadamente 362px, com o painel inteiro dentro da tela. Escape fechou o menu. Console sem erros; `node --check apps/desktop/ui/painel.js` e `git diff --check` passaram. Evidências: [recursos-alinhados.jpg](../../design/ahri/evidencias/recursos-alinhados.jpg) e [versão estreita](../../design/ahri/evidencias/recursos-alinhados-mobile.jpg).

As alterações continuam na worktree para revisão, sem novo commit. As seções seguintes registram as comparações anteriores.

## Disposição atual — seletores abaixo

Por novo pedido do dono, Chat/Agente e modelo ficam abaixo e fora do vidro da caixa de mensagem. O + e os botões de envio e cancelamento permanecem dentro. A mesma estrutura atende abertura e conversas. A variação continua sem commit; a base versionada é `51fb164`.

Conferidos a troca de modo, o menu de modelo e o posicionamento externo. Em 390×844, a faixa ficou abaixo da caixa e dentro da largura disponível, sem overflow horizontal. Console e `git diff --check` sem erros. Capturas: [barra-abaixo.jpg](../../design/ahri/evidencias/barra-abaixo.jpg) e [largura estreita](../../design/ahri/evidencias/barra-abaixo-mobile.jpg).

As seções seguintes descrevem as disposições anteriores.

## Seletores dentro da caixa de mensagem

A versão de fundo neutro e botão Novo foi salva, a pedido do dono, no commit local `51fb164`. Em seguida, foi criada uma variação visual para revisão, ainda sem commit.

Na variação atual, a área de texto ocupa a parte superior da caixa. Adicionar recursos, Chat/Agente, modelo e envio ficam dentro do mesmo vidro, na faixa inferior. A mudança vale para a abertura e para as conversas. O botão de adicionar usa o símbolo + da referência. Não foram adicionados controles de voz.

A troca de modo preservou o rascunho; a seleção de Inkling 2 Mini foi refletida no botão e uma mensagem recebeu a resposta demonstrativa em streaming. O modelo Qwen 3.8 foi restaurado ao terminar a conferência. Em 390×844, todos os controles permaneceram dentro da caixa, sem overflow horizontal. O console não apresentou erros. `git diff --check` passou.

Capturas atuais: [barra interna](../../design/ahri/evidencias/barra-interna.jpg), [abertura](../../design/ahri/evidencias/inicio-barra-interna.jpg) e [largura estreita](../../design/ahri/evidencias/barra-interna-mobile.jpg).

## Base versionada

As partículas e as referências aos fundos ilustrados foram removidas da interface ativa. A abertura usa a cor neutra do tema. O botão lateral agora mostra “Novo”, sem borda nem sombra, mantendo o atalho Ctrl K e o foco visível pelo teclado. O vidro e as animações dos controles, compositor e mensagens continuam ativos.

O controle de modo foco deixou de ser exibido, pois não há fundo ou partículas para alternar. A redução de movimento continua nas Preferências. As imagens originais permanecem nos assets para uma eventual retomada, conforme o pedido de retirar os fundos por enquanto.

No navegador, o clique em Novo abriu a rota inicial. A inspeção confirmou ausência das camadas decorativas, fundo sem imagem, borda zero no botão e vidro preservado no compositor. Console sem erros. `node --check apps/desktop/ui/ahri.js` e `git diff --check` passaram.

Captura atual: [inicio-neutro.jpg](../../design/ahri/evidencias/inicio-neutro.jpg). Esta revisão não altera o backend nem comprova o comportamento do executável Tauri.
