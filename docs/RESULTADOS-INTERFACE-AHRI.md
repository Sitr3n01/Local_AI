# Interface Ahri — revisão de 28/11/2026

Prévia isolada em `C:\Users\Sitr3n\Documents\Github\IA_SH_2-ahri-ui`.

## Revisão atual — painel alinhado e caixa mais fina

O painel de recursos usa a largura e a borda esquerda do compositor que abriu o +. A medição usa o formulário sem transformação para que a animação de entrada do vidro não desloque o painel. Ele abre acima ou abaixo da caixa conforme o espaço disponível, com 8px de intervalo e altura limitada à tela. O layout interno passa a uma coluna quando a largura da caixa é menor que 560px.

A altura inicial da caixa caiu de aproximadamente 134 para 110px, com menos altura mínima no texto, menos espaçamento e cantos de 22px. O campo continua crescendo ao digitar. Chat/Agente e modelo permanecem abaixo.

No navegador, abertura e conversa apresentaram painel e caixa com 800px de largura, bordas alinhadas e sem sobreposição. Em 390×844, ambos tiveram aproximadamente 362px, com o painel inteiro dentro da tela. Escape fechou o menu. Console sem erros; `node --check apps/desktop/ui/painel.js` e `git diff --check` passaram. Evidências: [recursos-alinhados.jpg](../design/ahri/evidencias/recursos-alinhados.jpg) e [versão estreita](../design/ahri/evidencias/recursos-alinhados-mobile.jpg).

As alterações continuam na worktree para revisão, sem novo commit. As seções seguintes registram as comparações anteriores.

## Disposição atual — seletores abaixo

Por novo pedido do dono, Chat/Agente e modelo ficam abaixo e fora do vidro da caixa de mensagem. O + e os botões de envio e cancelamento permanecem dentro. A mesma estrutura atende abertura e conversas. A variação continua sem commit; a base versionada é `51fb164`.

Conferidos a troca de modo, o menu de modelo e o posicionamento externo. Em 390×844, a faixa ficou abaixo da caixa e dentro da largura disponível, sem overflow horizontal. Console e `git diff --check` sem erros. Capturas: [barra-abaixo.jpg](../design/ahri/evidencias/barra-abaixo.jpg) e [largura estreita](../design/ahri/evidencias/barra-abaixo-mobile.jpg).

As seções seguintes descrevem as disposições anteriores.

## Seletores dentro da caixa de mensagem

A versão de fundo neutro e botão Novo foi salva, a pedido do dono, no commit local `51fb164`. Em seguida, foi criada uma variação visual para revisão, ainda sem commit.

Na variação atual, a área de texto ocupa a parte superior da caixa. Adicionar recursos, Chat/Agente, modelo e envio ficam dentro do mesmo vidro, na faixa inferior. A mudança vale para a abertura e para as conversas. O botão de adicionar usa o símbolo + da referência. Não foram adicionados controles de voz.

A troca de modo preservou o rascunho; a seleção de Inkling 2 Mini foi refletida no botão e uma mensagem recebeu a resposta demonstrativa em streaming. O modelo Qwen 3.8 foi restaurado ao terminar a conferência. Em 390×844, todos os controles permaneceram dentro da caixa, sem overflow horizontal. O console não apresentou erros. `git diff --check` passou.

Capturas atuais: [barra interna](../design/ahri/evidencias/barra-interna.jpg), [abertura](../design/ahri/evidencias/inicio-barra-interna.jpg) e [largura estreita](../design/ahri/evidencias/barra-interna-mobile.jpg).

## Base versionada

As partículas e as referências aos fundos ilustrados foram removidas da interface ativa. A abertura usa a cor neutra do tema. O botão lateral agora mostra “Novo”, sem borda nem sombra, mantendo o atalho Ctrl K e o foco visível pelo teclado. O vidro e as animações dos controles, compositor e mensagens continuam ativos.

O controle de modo foco deixou de ser exibido, pois não há fundo ou partículas para alternar. A redução de movimento continua nas Preferências. As imagens originais permanecem nos assets para uma eventual retomada, conforme o pedido de retirar os fundos por enquanto.

No navegador, o clique em Novo abriu a rota inicial. A inspeção confirmou ausência das camadas decorativas, fundo sem imagem, borda zero no botão e vidro preservado no compositor. Console sem erros. `node --check apps/desktop/ui/ahri.js` e `git diff --check` passaram.

Captura atual: [inicio-neutro.jpg](../design/ahri/evidencias/inicio-neutro.jpg). Esta revisão não altera o backend nem comprova o comportamento do executável Tauri.
