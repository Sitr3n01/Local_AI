# Interface Ahri → IA_SH_2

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
