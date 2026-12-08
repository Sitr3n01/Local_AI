# Interface Ahri → IA_SH_2

## Ponto de design aprovado — 28/11/2026

O estado atual foi aprovado pelo dono para versionamento local, incluindo seletores sem cápsula e cabeçalho apenas com o título da conversa. As seções seguintes registram a evolução e os estados anteriores à aprovação. Integração no app principal continua pendente; sem push ou merge.

## Revisão atual — seletores sem cápsula

Conversa sem avatares versionada primeiro em `1b30a6b`. Em seguida, retirada a cápsula de modo, motor e modelo: botões sem fundo/contorno visível/sombra, inclusive no hover e com menu aberto. Mantidos menus contextuais e foco visível de teclado. Estados dos três seletores e temas claro/escuro conferidos no navegador. Evidência: [seletores-sem-capsula-claro.jpg](evidencias/seletores-sem-capsula-claro.jpg). Este ajuste permanece sem novo commit.

## Revisão atual — resposta livre e usuário em balão

Área de conversa sem avatares ou cabeçalhos de perfil/modelo. Apenas o usuário fica em balão à direita; a resposta do assistente é texto sobre o fundo, sem cartão. Controle de cópia compacto abaixo da resposta. Montagem de novas respostas e conversas alternativas adaptada, incluindo o exemplo de agente. Streaming demonstrativo, navegação e temas claro/escuro conferidos; sem erros no console. Evidências: [claro](evidencias/chat-resposta-livre-claro.jpg) e [escuro](evidencias/chat-resposta-livre-escuro.jpg). Sem novo commit após `1dece1b`.

## Revisão atual — destaques neutros e imagens coloridas

Monocromático se aplica à paleta do tema, preservando as cores das imagens. Filtro de cinza do avatar retirado; contraste de seleções e reflexos do vidro reforçado. Seletores abertos recebem fundo e borda de destaque neutros. Validado nos temas claro/escuro, com imagens sem filtros e console sem erros. Evidências: [claro](evidencias/tema-neutro-imagens-coloridas-claro.jpg) e [escuro](evidencias/tema-neutro-imagens-coloridas-escuro.jpg). Sem novo commit. A dessaturação descrita na revisão anterior foi desfeita.

## Revisão atual — paleta monocromática

Temas claro e escuro em branco, preto e tons de cinza. Rosa e violeta retirados dos tokens, superfícies, mensagens, controles, bordas, foco e sombras. Avatar decorativo da assistente em escala de cinza. Vidro preservado pelo desfoque e pelas transparências. Conversa, menu de modelo e configurações conferidos no navegador; console sem erros. Evidências: [claro](evidencias/tema-monocromatico-claro.jpg) e [escuro](evidencias/tema-monocromatico-escuro.jpg). Sem novo commit.

## Revisão atual — sidebar estática e uniforme

Destaque do item atual agora uniforme, no mesmo fundo discreto do botão de usuário. Novo, projeto e conversas com altura de 40px, fonte de 14px e raio de 8px. Cabeçalho apenas com apelido do perfil, sem logo nem frase. Animações e transições removidas da sidebar, incluindo a entrada e os movimentos de hover. Medidas, navegação, recolhimento, sincronização do apelido e temas conferidos no navegador. Evidência: [sidebar-uniforme.jpg](evidencias/sidebar-uniforme.jpg). Sem novo commit.

## Revisão atual — menu do usuário e navegação direta

Perfil agora abre menu contextual com acesso ao perfil local, configurações, submenu de aparência, memória e Sobre. Mantidos os atalhos compactos de configurações e tema. Sidebar sem Conversar, Trabalhar com agente e Minha memória: após Novo, vêm Projetos, Fixados e Recentes. As conversas e a fixação continuam demonstrativas. Ações, teclado, retorno de foco e temas conferidos no navegador; console sem erros. Evidência: [menu-usuario.jpg](evidencias/menu-usuario.jpg). Sem novo commit.

## Revisão atual — rodapé compacto da sidebar

Tema movido para junto do perfil e das configurações, em uma linha de 36px com avatar de 20px e ícones de 14px. Mantidos os fluxos de perfil e tema; o botão separado de configurações abre Preferências. Acessos, alternância e persistência do tema conferidos em aba de teste, com restauração da preferência original. Evidência: [sidebar-rodape.jpg](evidencias/sidebar-rodape.jpg). Sem novo commit.

## Revisão atual — motor antes do modelo

Ambiente foi substituído por um seletor de motor abaixo da barra, antes do modelo, com o mesmo componente de botão e menu. Exibe o motor escolhido e mantém sincronização nos dois sentidos com as configurações existentes, incluindo salvamento demonstrativo conferido após recarregar. OpenCode, Claude Agent e Codex são selecionáveis; Hermes continua indisponível. Nenhum motor foi executado. Evidência: [seletor-motor-detalhe.jpg](evidencias/seletor-motor-detalhe.jpg). Sem novo commit.

## Revisão atual — barra compacta e rodapé único

O + foi colocado antes do campo, na mesma linha do envio. A altura inicial caiu para aproximadamente 54px, mantendo expansão para várias linhas. Aviso de memória e indicação de prévia passaram a uma única linha no rodapé, com menos espaçamento para baixar o compositor. Abertura, conversa, expansão e envio demonstrativo conferidos em aba de teste separada; console sem erros. Evidência: [barra-compacta-detalhe.jpg](evidencias/barra-compacta-detalhe.jpg). Sem novo commit.

## Revisão atual — modo com seletor e menu de modelo

A base anterior foi salva em `1edabe0`. O seletor de modo agora usa as mesmas classes e o mesmo componente de menu do seletor de modelo, sem os ícones de chat e agente. Troca por clique e teclado, retorno de foco, rascunho preservado e viewport de 390px conferidos. `ligacao.js` teve apenas a adaptação do bloqueio de ativação de opções indisponíveis ao menu; os contratos da API continuam iguais. Evidência: [seletor-modo.jpg](evidencias/seletor-modo.jpg). Esta variação está sem commit para revisão.

## Revisão atual — painel alinhado e caixa mais fina

O painel de recursos acompanha toda a largura da caixa, com bordas alinhadas e sem cobrir a área de texto. Ele escolhe o lado com espaço e adapta as duas colunas à largura disponível. A medição não usa a escala animada do vidro. A altura inicial da caixa caiu de aproximadamente 134 para 110px. Abertura, conversa e viewport de 390px conferidos; evidência em [recursos-alinhados.jpg](evidencias/recursos-alinhados.jpg). Segue sem novo commit para revisão.

## Variação atual — seletores abaixo

Chat/Agente e modelo agora ficam abaixo e fora do vidro da caixa de mensagem. O + e o envio permanecem dentro. A posição externa, a troca de modo, o menu de modelo e a largura de 390px foram conferidos no navegador. Esta variação ainda está sem commit para revisão. Evidência: [barra-abaixo.jpg](evidencias/barra-abaixo.jpg).

## Variação anterior — controles dentro da caixa

Depois do versionamento da base em `51fb164`, Chat/Agente e o modelo foram movidos para a faixa inferior interna da caixa de mensagem, ao lado do + e do envio. O texto fica acima. A estrutura foi aplicada aos dois compositores, mantendo seus IDs e eventos. Troca de modo, seleção de modelo, envio demonstrativo em streaming e layout de 390px foram conferidos no navegador. Esta variação ainda está sem commit, para revisão visual. Evidência: [barra-interna.jpg](evidencias/barra-interna.jpg).

## Revisão atual — fundo neutro

Em 28/11/2026, por pedido do dono, foram removidos as partículas e os fundos ilustrados da interface. As imagens de fundo permanecem guardadas entre os assets, sem referência no HTML/CSS ativo. O botão lateral passou a “Novo”, com borda zero, fundo transparente em repouso e sem sombra. O vidro e as animações de interação foram preservados. O controle de modo foco foi retirado porque apenas alternava os efeitos removidos.

Conferência no navegador: nenhum elemento de fundo ou partículas no DOM; `background-image: none` no body; botão com borda `0px` e sombra `none`; dock com `blur(25px) saturate(1.8)`; clique em Novo abre a rota inicial; console sem erros. Evidência: [inicio-neutro.jpg](evidencias/inicio-neutro.jpg). Sintaxe de `ahri.js` e `git diff --check` conferidos.

As seções seguintes registram a análise e a validação da primeira adaptação; referências a fundo ilustrado, partículas e modo foco descrevem aquela versão anterior.

## Conclusão

É viável substituir a apresentação atual pela linguagem visual do Ahri. O esforço é moderado e se concentra no frontend: adaptar a marcação, os estilos e as animações ao HTML do IA_SH_2. A prévia já demonstra essa adaptação com os mesmos pontos de ligação da interface atual.

Isso não significa executar o Streamlit dentro do Tauri. O CSS do Ahri contém seletores específicos do DOM gerado pelo Streamlit; copiá-lo literalmente não produziria o mesmo resultado aqui. A adaptação recria as superfícies e os movimentos em elementos próprios do IA_SH_2.

A avaliação se limita à interface. Não foi feita auditoria dos modelos, da memória, do Spotify ou do processamento de mensagens do Ahri.

## Referência examinada

Repositório [Sitr3n01/Ahri](https://github.com/Sitr3n01/Ahri), commit `f05f1907317ab49bb3fad87c45b2f26b24902ddb` (`Ahri_v2.0`), obtido pelo Git autenticado.

| Arquivo original | O que informa a adaptação |
| --- | --- |
| [`src/web_ui.py`](https://github.com/Sitr3n01/Ahri/blob/f05f1907317ab49bb3fad87c45b2f26b24902ddb/src/web_ui.py) | Paleta, temas claro/escuro, sidebar de vidro, fundo desfocado, avatares, balões e partículas |
| [`src/components/glass_input/index.html`](https://github.com/Sitr3n01/Ahri/blob/f05f1907317ab49bb3fad87c45b2f26b24902ddb/src/components/glass_input/index.html) | Dock de 26px, vidro com blur de 25px e saturação de 180%, botões circulares e animação de entrada |
| `src/components/ahri_board/index.html` | Janela visual independente para o quadro Miro; examinada como componente de UI |
| `assets/background_ahri.png`, `background_ahri_mobile.png`, `ahri_1.png` | Imagens originais usadas sem modificação |

## O que está na worktree

- Abertura livre, sem seletor de aparência, blocos de ponto de partida ou painel de boas-vindas.
- Compositor flutuante: modos e modelo acima do vidro; anexo, texto e envio na mesma linha.
- Fundo Ahri original, com recorte próprio para a largura estreita.
- Sidebar translúcida com blur de 40px e saturação de 160%; dock com blur de 25px e saturação de 180%; mensagens com blur de 15px.
- Bordas iluminadas, reflexo interno discreto e sombras para dar profundidade ao vidro.
- Entrada do compositor, entrada de mensagens, transições de seleção, efeitos de hover e sete partículas com durações distintas.
- Temas claro e escuro, sem troca de personagem. Redução de movimento respeita a preferência do app e a preferência do sistema.
- Conversa, agente, pedidos de permissão, memória e configurações apresentados no novo visual.

Os estilos são uma adaptação da referência, não uma reprodução pixel a pixel. A estrutura de navegação e os fluxos pertencem ao IA_SH_2. A fonte usa Inter quando instalada, com fallback local para Segoe UI; o Ahri original carregava Inter pela rede. Os tons das ações e dos balões foram ajustados para leitura.

## Viabilidade por parte

| Parte | Viabilidade | Trabalho necessário |
| --- | --- | --- |
| Fundo, vidro, paleta e sombras | Alta; implementados na prévia | QA final em WebView2 e ajuste fino de contraste |
| Compositor e animações | Alta; implementados na prévia | Validar redimensionamento e foco no executável desktop |
| Navegação, conversa e menus | Alta; adaptados | Revisão visual com dados reais e conversas longas |
| Ferramentas, permissões e memória do IA_SH_2 | Alta para a apresentação | Testar no desktop com os eventos reais, preservando os contratos existentes |
| Quadro Miro arrastável e integração Spotify do Ahri | Fora desta prévia | São recursos próprios; sua adoção exigiria escopo separado de UI e integração |

Não é necessário introduzir React, Streamlit, SDK do Miro ou bibliotecas de animação para este visual. A prévia usa CSS e JavaScript locais, com os três PNGs originais (aproximadamente 3,8 MB no total).

## Isolamento e integração

A worktree parte do commit `2654653`. Como o app desktop ainda estava sem commit na pasta principal, foi copiado apenas seu frontend para uma base isolada (`ef8cec9`). O backend em desenvolvimento não foi copiado.

As alterações visuais posteriores estão na worktree e não foram aplicadas na `main`. Não houve push ou merge. A pasta de trabalho do Claude não foi editada.

Arquivos de apresentação da proposta:

- `apps/desktop/ui/painel.html`: composição visual e remoção dos blocos.
- `apps/desktop/ui/painel.js`: apenas o rótulo inicial passou de “Nova seção” para “Nova conversa”.
- `apps/desktop/ui/ahri.css`: estilo e animações.
- `apps/desktop/ui/ahri.js`: tema, modo foco e crescimento visual do campo de texto.
- `apps/desktop/ui/assets/ahri/`: as três imagens.

`api.js`, `ligacao.js`, `configuracoes.js`, os tokens e os componentes de base estão iguais ao snapshot isolado. A mudança visual preserva os IDs e os eventos usados pela ponte atual.

Para integrar depois da revisão visual, transportar somente os arquivos acima e reconciliar o HTML com a versão que o Claude estiver usando. O commit de snapshot não deve ser usado como substituto dos arquivos de backend em andamento. A raiz desta worktree ainda representa a base antiga do Rust: esta entrega é uma prévia de frontend, não um executável Tauri compilado.

## Validação realizada

- Sintaxe JavaScript de `ahri.js` e `painel.js`, e `git diff --check` sem erros.
- Renderização no navegador integrado em 1280×820, no mínimo declarado pelo app (960×640) e em 390×844; sem overflow horizontal nas larguras inspecionadas.
- Abertura sem seletor de aparência e sem sugestões, confirmada também no DOM.
- Envio com resposta demonstrativa em streaming após a reorganização do compositor.
- Menus de modelo e recursos abrem junto aos novos controles e fecham por Escape.
- Navegação para agente e memória, negação de permissão demonstrativa, seleção de escopo e configurações conferidas.
- Modo foco e redução de movimento conferidos; preferência restaurada com movimento ativado na prévia entregue.
- CSS computado confirmou `blur(25px) saturate(1.8)` no dock, animação de entrada e sete partículas com animação ativa.

As imagens em `evidencias/` registram a revisão visual. Não foi medido FPS, consumo de GPU ou custo energético. Não foi compilado nem testado o executável Tauri; não houve inferência no servidor real. Antes da substituição definitiva, ainda é necessário verificar vidro, contraste e fluidez no WebView2 do aplicativo com conteúdo real.
