# Composer

Principal elemento interativo: Parchment, borda Warm Mist de 1px, raio de 12px, padding de 16px.

- Mensagem de 16px/1,43. Placeholder em Graphite, campo com nome acessível.
- Largura inicial de até 640px; em conversa, mantém o mesmo eixo de leitura de até 640px.
- Home, conversa e agente usam o mesmo componente: + e slider Chat/Agente à esquerda; modelo à direita, antes do envio em Ink. Os controles têm 40px de altura, ícones de 16px e texto de 14px. Envio tem raio de 12px.
- O + abre um painel contextual com anexo local e recursos futuros identificados como Em breve. Os futuros recursos exibem uma descrição e não executam ações.
- Esforço fica dentro do contexto do modelo, em submenu com Baixo, Médio e Alto; a escolha é visual nesta prévia. Os menus indicam a seleção atual e aceitam teclado, Escape e fechamento por clique fora.
- Os grupos dos menus se separam apenas por espaçamento, sem divisores horizontais.
- A abertura do menu e o retorno do foco seguem o compositor em uso. Trocar Chat/Agente preserva o rascunho; o modo selecionado é aplicado no envio.
- Foco do conjunto: contorno sólido Deep Teal de 2px e afastamento de 2px; nenhum gradiente ou blur.
- Enter envia; Shift Enter insere linha. Mensagem vazia mantém envio desativado.
- A prévia guarda apenas o nome do anexo, sem ler nem transmitir seu conteúdo.
