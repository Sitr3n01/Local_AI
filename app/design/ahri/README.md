# Prévia da interface Ahri

## Refino: a verificação de lançamento (10/12/2026, 1.2.0)

A passada a limpo para o lançamento, com nota por ponto. As notas estão em [`RESULTADOS-LANCAMENTO-20261210.md`](../../docs/historico/RESULTADOS-LANCAMENTO-20261210.md).

- **O submenu Motor mostra desativados os motores que não estão instalados,** com "não instalado · veja Modelos e agentes" na linha de baixo.
- **Sem modelos, o menu de modelos mostra a mesma frase do botão** ("Servidor desligado", "Sem modelos disponíveis") em vez de abrir vazio.
- **No Agente, sem nenhum modelo com ferramentas,** o botão diz "Nenhum modelo com ferramentas".
- **Ajustes por modelo:** um "Automático (até 256k)" só no contexto.
- **A bandeja** segue o "Reduzir movimento" do app e diz "teste" ou "estável".
- **"Pesquisa na web" some** com a interface personalizada.
- **Na rodada de estabilização** (no app nativo):
  - quando o Llama Chat não responde, "Tentar de novo" fica ao lado de "Usar a interface personalizada", com o mesmo estilo;
  - a faixa sob a caixa de texto do Llama Chat tem a cor do fundo, sem a conversa aparecendo por baixo.

As duas primeiras capturas são da prévia; a terceira, do app nativo em demonstração. Todas usam os dados de demonstração.

![O submenu Motor com o Claude Agent e o Codex desativados: "não instalado · veja Modelos e agentes"](evidencias/lancamento-20261210/motor-nao-instalado.jpg)

![O menu de modelos sem modelos: "Sem modelos disponíveis" no lugar da lista](evidencias/lancamento-20261210/menu-sem-modelos.jpg)

![O Llama Chat fora do ar, no tema escuro: "O Llama Chat não respondeu.", com "Tentar de novo" e "Usar a interface personalizada"](evidencias/lancamento-20261210/llama-nao-respondeu.png)

## Refino: os ajustes e o título do Llama Chat (10/12/2026)

Achados do dono testando a build das três rodadas.

- **Os ajustes do Llama Chat no balão gravam sozinhos.** O botão "Salvar os ajustes" saiu, e a roda do mouse rola o balão também em cima deles.
- **A opção marcada aparece marcada:** preenchida, com o ponto no meio, como a caixa marcada. O b12973 a desenhava como um anel vazio.
- **A instrução do título em português,** pedindo o título no idioma da conversa.
- **O cabeçalho mostra o título que o modelo dá** depois da primeira resposta.
- **A contagem de tokens embaixo da resposta fica sem o ícone "ab".**
- **Os botões embaixo da resposta sem sombra nem desfoque,** com o fundo liso dos botões de ícone do app no hover.
- **No Agente, o modelo sem ferramentas no servidor aparece desativado,** com o motivo numa linha e a explicação na dica.
- **O menu de modelos com o nome curto,** o mesmo das telas do servidor; as variantes do mesmo modelo levam o sufixo da quantização.
- **O menu da conversa cresce até caber o texto:** a seta de "Mover para um grupo" fica dentro dele.

![O título da conversa, dado pelo modelo, no cabeçalho](evidencias/llama-ajustes-20261210/titulo-pelo-modelo.jpg)

![A opção "Pedir um título ao modelo" marcada, com a instrução em português](evidencias/llama-ajustes-20261210/ajustes-titulo-opcao-marcada.jpg)

![O menu da conversa com "Mover para um grupo" e a seta dentro do item](evidencias/llama-ajustes-20261210/menu-da-conversa.jpg)

![O menu de modelos do Agente: os modelos sem ferramentas aparecem desativados](evidencias/llama-ajustes-20261210/agente-sem-ferramentas.jpg)

## Refino: servidor, bandeja, conversa e menus (10/12/2026)

A terceira rodada do pedido do dono: o resto do app, com o mesmo rigor. As notas de cada ponto estão em [`RESULTADOS-RESTO-20261210.md`](../../docs/historico/RESULTADOS-RESTO-20261210.md).

- **Servidor:**
  - um nome por modelo em todas as telas;
  - tudo em português, com a "memória virtual" no lugar do "commit";
  - a lente do painel sem corte, e "Cabe" sem repetir a palavra;
  - as habilidades ausentes numa linha apagada, sem risco;
  - o cabeçalho "Servidor" sobre o título "Painel do servidor";
  - o aviso de dados desatualizados.
- **Bandeja:** um estado só, "canary" discreto, e "Tentar de novo" quando o servidor não responde.
- **Conversa:**
  - o erro no meio da resposta fica dentro da mensagem;
  - o cartão de ferramenta sem detalhe perde a seta;
  - os links aparecem como texto e as citações têm estilo;
  - a interface própria do chat usa o mesmo Markdown;
  - copiar mostra um sinal de feito.
- **Permissões:** os dois pedidos com o mesmo texto; o Controle total confirma antes de ligar, com "Cancelar" focado.
- **Geral:** a seção "Atalhos" (Ctrl + K, Enter, Shift + Enter, Esc, Ctrl + ,), só de leitura.

![O painel lateral em português, com a lente inteira e a memória virtual](evidencias/resto-20261210/painel-do-servidor.jpg)

![A página do servidor: os mesmos nomes do menu e o detalhe em português](evidencias/resto-20261210/servidor-modelos.jpg)

![A bandeja com um estado só](evidencias/resto-20261210/bandeja.jpg)

![O Controle total pede confirmação](evidencias/resto-20261210/controle-total-confirma.jpg)

![Geral → Atalhos](evidencias/resto-20261210/atalhos.jpg)

## Refino: chat, agente, barra lateral e modelos (10/12/2026)

Pedido do dono, logo depois das configurações, com os mesmos objetivos. O plano, a pesquisa e as notas de cada ponto estão em [`RESULTADOS-CHAT-AGENTE-20261210.md`](../../docs/historico/RESULTADOS-CHAT-AGENTE-20261210.md).

- **O modelo no compositor, nos dois modos** (como no Claude, no Open WebUI 0.11 e no próprio llama.cpp):
  - no Chat, o botão saiu do cabeçalho e foi para a barra da caixa de texto do Llama Chat, no canto do Agente;
  - ele abre o mesmo menu do app, ancorado nele;
  - cada modelo tem uma linha do que faz ("Lê imagens · até 256k");
  - o selo embaixo da resposta usa o nome do menu.
- **O cabeçalho mostra o título da conversa nos dois modos.**
- **As duas barras laterais têm a mesma forma:**
  - "Nova conversa" com o mesmo ícone e "Ctrl K", depois "Buscar";
  - o mesmo rodapé (o nome com o menu do usuário, Configurações e o tema);
  - no Agente, "Buscar" filtra as conversas;
  - os nomes cortados têm a dica com o nome inteiro.
- **O início do Agente tem a saudação do Chat,** com a mesma fonte. A caixa de texto tem 768 px e fica na mesma altura do Llama Chat: trocar de modo não mexe no começo da tela.
- **Sem a barra do app piscando** na abertura do chat, e com um esmaecimento curto embaixo do cabeçalho no lugar do corte seco.

![Chat: o título no cabeçalho e o modelo no compositor](evidencias/chat-agente-20261210/chat-inicio.jpg)

![Agente: a mesma saudação, a mesma largura e a mesma altura](evidencias/chat-agente-20261210/agente-inicio.jpg)

![O menu de modelos aberto pelo compositor do Llama Chat, com a linha de cada modelo](evidencias/chat-agente-20261210/chat-menu-de-modelos.jpg)

![Uma conversa do Llama Chat com o título no cabeçalho](evidencias/chat-agente-20261210/chat-conversa.jpg)

![O rodapé do Llama Chat abre o menu do usuário do app](evidencias/chat-agente-20261210/chat-menu-do-usuario.jpg)

![O Chat no tema escuro](evidencias/chat-agente-20261210/chat-escuro.jpg)

## Refino: configurações sem redundância (10/12/2026)

Pedido do dono: conta, personalização e memória estavam redundantes e confusas, e era a terceira vez que o assunto voltava. As revisões anteriores conferiram se cada tela funcionava; esta conferiu **onde cada dado mora e onde ele vale**. O plano, a pesquisa (ChatGPT, Claude, Open WebUI, LibreChat, Jan e LM Studio) e as notas de cada ponto estão em [`RESULTADOS-CONFIGURACOES-20261210.md`](../../docs/historico/RESULTADOS-CONFIGURACOES-20261210.md).

- **Seis itens, numa lista só:** Geral, Personalização, Memória, Projetos, Chat e Modelos e agentes. "Conta" (só o apelido) entrou em Personalização; "Preferências" virou "Geral", para não disputar o sentido com Personalização. Os endereços antigos continuam abrindo a página certa.
- **Um nome só:** "Seu nome" aparece na barra lateral e é como os modelos te chamam. Antes, o apelido e "Como os modelos devem te chamar?" eram dois campos.
- **Personalização diz onde vale:** entra no começo de cada conversa do chat (o interruptor "Usar no chat", ligado por padrão), mostra quanto ocupa e avisa quando passa do limite. Os agentes só leem com permissão, a cada pedido.
- **Memória sem interruptores de um clique:** saiu o "Acesso dos agentes" (três interruptores que eram uma pré-liberação para a próxima conversa). Ficam a explicação, as memórias salvas e o histórico.
- **O pedido de memória fica preso ao compositor,** como o de ferramenta: "Posso ler o seu perfil?", o motivo, "Ver o que está salvo", "Negar" e "Permitir nesta sessão". As configurações não abrem mais sozinhas. Os dois pedidos saem da tela quando o prazo vence, com o aviso de que foram negados.
- **Geral:** tema Claro, Escuro ou Automático (segue o Windows), junto de Reduzir movimento.
- **Modelos e agentes:** saíram os seletores de Modelo e de Motor, que repetiam o menu do compositor. Ficam Diagnóstico, Agentes e Modelos.
- **Menu de modelos:** o submenu Motor só aparece no modo Agente.
- **Menu do usuário:** o nome abre Personalização; "Configurações" e o ícone da barra lateral abrem Geral.
- **Vocabulário:** "permissão" em toda a interface.

![Geral: Aparência com o tema Automático, Conversas e Ao ligar o computador](evidencias/configuracoes-20261210/geral.jpg)

![Personalização: um formulário só e "Onde isso vale", com o tamanho no chat](evidencias/configuracoes-20261210/personalizacao.jpg)

![Memória: como funciona, memórias salvas e histórico, sem interruptores de um clique](evidencias/configuracoes-20261210/memoria.jpg)

![O pedido de memória preso ao compositor, como o de ferramenta](evidencias/configuracoes-20261210/pedido-de-memoria.jpg)

![O mesmo no tema escuro, numa janela de 960 × 640](evidencias/configuracoes-20261210/pedido-de-memoria-escuro.jpg)

![Modelos e agentes: Agentes e Modelos, sem os seletores repetidos](evidencias/configuracoes-20261210/modelos-e-agentes.jpg)

![Chat: a linha sobre o "Sobre você" acima da mensagem de sistema do Llama Chat](evidencias/configuracoes-20261210/chat-mensagem-de-sistema.jpg)


## Hierarquia visual e respostas do Agente em 07/12/2026

O dono aprovou esta versão do Ahri como design final em 07/12/2026.

- As descrições usam peso 400, rótulos e nomes de ferramentas usam 500, e títulos de seção e avisos que exigem atenção usam 600. A conversa atual, a aba do Servidor e o modelo selecionado na gaveta ficam visíveis em repouso. O foco de teclado do cartão de ferramenta fica dentro do contorno.
- **Abrir o diagnóstico** ganhou uma área de 28 px de altura. As etiquetas de projeto da Memória têm no mínimo 24 px.
- As respostas do Agente exibem Markdown essencial durante a geração e no histórico. O negrito usa peso 700 no corpo da resposta. Copiar leva o texto original, incluindo a marcação. [Verificações e comparação](../../docs/historico/RESULTADOS-TIPOGRAFIA-20261207.md).

![Preferências com título, rótulo e descrição em pesos distintos](evidencias/tipografia-20261207/configuracoes-claro.jpg)

![Agente no tema escuro com Markdown e foco no cartão de ferramenta](evidencias/tipografia-20261207/agente-escuro.jpg)

![A aba ativa do Servidor fica visível mesmo sem foco](evidencias/tipografia-20261207/servidor-claro.jpg)

## Revisão da reorganização — 06/12/2026

**Ajuste posterior à captura do dono:** o fundo da busca deixava o cabeçalho do app claro, porque o diálogo está no iframe. A sombra/desfoque agora alcança o cabeçalho, os controles Chat/Agente e o painel externo; eles ficam bloqueados até fechar o diálogo. Conferido no Tauri/WebView2 em demonstração, inclusive a restauração após Escape. A correção anterior não incluía este caso.

![Busca com o cabeçalho também sombreado](evidencias/ux-20261206/nativa-busca-sombra-corrigida.jpg)

Conferidos navegador com CSP e Tauri/WebView2 em demonstração, ligados ao `mock-llm`, nos temas claro/escuro. [Cobertura funcional, medições, testes e limites](../../docs/historico/RESULTADOS-UX-20261206.md).

- Preferências → Ctrl + Enter passa a valer também no Llama Chat, sem desmontar o editor. A opção interna duplicada sai. Conferido no Windows: Enter mantém o rascunho; Ctrl + Enter envia.
- Abrir o painel completo fecha a lateral e foca o título. A gaveta estreita usa o fundo forte do tema, para o texto da conversa não atravessar os dados.
- Busca, tempos relativos, recusa de anexos e Parar em português; dicas de modificador com Ctrl no Windows.
- Mesmas posições dos controles em 960, 1280 e 1600 px; sem redesenho nem mudança nos tokens. Redução de movimento preservada.

![Busca nativa com português e atalhos Windows](evidencias/ux-20261206/nativa-busca-corrigida.jpg)

![Painel completo sem a lateral sobreposta](evidencias/ux-20261206/nativa-servidor-completo.jpg)

![Modo Agente no tema escuro](evidencias/ux-20261206/nativa-agente-escuro.jpg)

## Referência aprovada

Prévia visual isolada do IA_SH_2, preparada em 28/11/2026. A abertura usa fundo neutro, sem imagens ou partículas, com o compositor flutuante no centro da tela (desde 29/11/2026; antes ficava junto à base). O botão lateral é “Novo”, sem contorno. Não há seletor de personagem, cartões de sugestões nem painel de boas-vindas.

Os temas claro e escuro usam destaques em branco, preto e cinzas, sem rosa ou violeta na paleta da interface. Imagens mantêm suas cores naturais. Seleções, ações e menus abertos têm contraste definido; o vidro continua presente, com reflexos discretos.

Na área de conversa não há avatares nem cabeçalho de perfil/modelo. Apenas as mensagens do usuário têm balão, alinhado à direita. As respostas do assistente aparecem diretamente no fundo, com ação de copiar abaixo. Esta revisão foi aprovada pelo dono para versionamento em 28/11/2026.

A área de conversa está versionada em `1b30a6b`. Os ajustes seguintes retiram as cápsulas de modo, motor e modelo, inclusive com menu aberto e no hover, e deixam apenas o nome do chat no cabeçalho. O dono aprovou esse ponto de design para versionamento local em 28/11/2026.

Variação atual: barra de aproximadamente 54px, com + antes do texto e envio à direita; modo, motor e modelo abaixo, com seletores e menus de mesmo estilo. O motor ficava imediatamente antes do modelo; desde 29/11/2026 ele é o submenu "Motor" do menu de modelos (veja o refino abaixo). Ambiente local saiu do cabeçalho. Avisos reunidos em uma linha no rodapé e conjunto mais próximo da base. O painel de recursos mantém a largura da caixa. Os refinamentos posteriores à base `1edabe0` foram aprovados pelo dono para versionamento em 28/11/2026.

Perfil, configurações e tema estão juntos no rodapé compacto da sidebar, com ícones menores. O tema não fica mais no cabeçalho.

O usuário abre um menu contextual com perfil, configurações, aparência, memória e Sobre. A sidebar segue de Novo diretamente para Projetos, Fixados e Recentes, sem os três atalhos anteriores. Conversas e fixação são exemplos da prévia.

A sidebar tem itens uniformes de 40px com texto de 14px e destaque sem degradê ou faixa lateral. Não tem animações nem transições. No topo aparece somente o apelido do perfil, sem logo ou frase.

- Branch: `codex/ahri-ui-preview-20261128`.
- Worktree: uma cópia isolada do repositório, ao lado do principal.
- Interface: [abrir prévia](http://127.0.0.1:4328/apps/desktop/ui/painel.html).
- Análise e limites: [PORTABILIDADE.md](PORTABILIDADE.md).

Para servir novamente, a partir da raiz desta worktree:

```powershell
python -I -m http.server 4328 --bind 127.0.0.1 --directory .
```

Abra `http://127.0.0.1:4328/apps/desktop/ui/painel.html`. O HTML também pode ser aberto diretamente; armazenamento local e recursos do navegador podem variar nesse caso.

A interface usa dados de demonstração fora do Tauri. Enviar uma mensagem não chama o servidor de IA. O botão de lua/sol alterna o tema. Em Usuário → Todas as configurações fica a redução de movimento.

## Refino: perfis por modelo (29/11/2026)

Sem mudar a identidade visual, o menu do modelo ganhou dois submenus no mesmo padrão do antigo "Esforço", e as configurações ganharam duas seções.
- **Contexto:** "Automático (até X)" mais os degraus do modelo. O degrau experimental (1M) leva uma etiqueta discreta e, em hover ou foco, a linha "Lento; pode perder detalhes.". Degraus que só cabem no modo dedicado ficam desativados. Perfil fixo mostra uma linha só, desativada.
- **Esforço:** só os níveis liberados para o modo (os experimentais aparecem com a etiqueta quando "Liberar esforço experimental" está ligado), o padrão marcado e, quando o modelo permite, "Raciocínio: ligado/desligado". Sem raciocínio qualificado, o submenu mostra "Raciocínio indisponível neste modelo".
- **Configurações, Modelos e agentes:** o interruptor de esforço experimental e "Ajustes por modelo" (modelo, Chat/Agente, contexto, raciocínio, esforço, amostragem e saída máxima; campo vazio = padrão, mostrado como placeholder; Salvar e Restaurar padrões).
- **Aviso:** "Ampliando o contexto para <degrau>…" aparece na pílula de status, ao lado da do servidor, e some quando a resposta começa ou termina. Sem animação.

![Menu de esforço com níveis experimentais](evidencias/perfis-menu-esforco.jpg)

![Ajustes por modelo nas configurações](evidencias/perfis-ajustes-modelo.jpg)

![Raciocínio indisponível, tema escuro](evidencias/perfis-raciocinio-indisponivel-escuro.jpg)

## Refino: painel do servidor, contexto e motor no menu de modelos (29/11/2026)

Pedido e aprovado pelo dono. A identidade visual não muda: o painel novo usa o mesmo vidro, a mesma paleta monocromática e a mesma ausência de animação da barra lateral.
- **Painel "Servidor" à direita:** abre e fecha pelo ícone no canto direito do cabeçalho (o espelho do ícone da barra lateral) e lembra o estado. Em telas largas é uma terceira coluna; abaixo de 1100 px vira gaveta por cima, com fundo que fecha. Segue a lógica do monitor do servidor (`feat/monitor-ux`):
  - **Estado:** Ocioso, Na fila, Carregando (com quanto já está na placa), Lendo o prompt, Gerando (tok/s e saída), Ocupado, Em manutenção ou Servidor desligado.
  - **Recursos:** barras de VRAM, RAM física, commit, GPU e CPU para um modelo por vez (a "lente": o que carrega, o escolhido no painel, o do compositor, o carregado, o público). Para um modelo que não está carregado, o hachurado mostra o que ele somaria ("Com o modelo: 14,9 de 15,9 GiB"). O veredicto usa as regras do monitor: "Cabe agora · margem 5,5 GiB de RAM", "Faltam 0,6 GiB de RAM física", "Não cabe na VRAM declarada".
  - **Sensores, Avisos e Modelos:** velocidade, contexto da conversa, temperatura, energia, memória compartilhada, disco e fila; os avisos do monitor; cada modelo com Carregado, Cabe ou Não cabe e o motivo. Clicar num modelo muda a lente.
  - Sem o monitor, o painel mostra só o que o edge publica e diz isso no rodapé.
- **Velocidade e anel de contexto:** depois do seletor de modelo, nos dois compositores. A velocidade aparece ao vivo e, no fim, a medida pelos tokens. O anel só mostra o contexto: sem fundo nem contorno, nem com o painel aberto, e não abre nada. No hover ou no foco, um balão de três linhas: "Janela de contexto:", "58% cheia" (ou "menos de 1% cheia") e "273k / 475k tokens usados".
- **Motor no menu de modelos:** o seletor de motor saiu da barra nos dois modos. Agora é o submenu "Motor" no topo do menu de modelos, no mesmo padrão de Contexto e Esforço; no modo chat ele avisa "Usado no modo agente".

![Painel do servidor com a lente num modelo que não cabe e o balão do anel](evidencias/painel-servidor-claro.jpg)

![Painel do servidor, tema escuro](evidencias/painel-servidor-escuro.jpg)

![Submenu Motor dentro do menu de modelos](evidencias/menu-modelo-motor.jpg)

As capturas são da prévia no navegador, com dados de demonstração.

## Refino: painel completo do servidor (29/11/2026)

Pedido pelo dono: a UX nova do monitor do servidor (`feat/monitor-ux`: Monitor, Modelos, Rodada e Conexão) redesenhada no padrão do app, aberta pelo menu do usuário.
- **Acesso:** "Painel do servidor", no menu do usuário, logo depois de Memória. O painel lateral ganhou, no rodapé, o atalho "Abrir o painel completo".
- **Forma:** a mesma da página de memória. Um vidro com o título e uma frase; abas no estilo `mem-tab` (Visão geral, Modelos, Requisições, Conexão); cartões em `--canvas-raised`; linhas como os itens da memória; estados vazios tracejados. Monocromático, sem animação.
- **Visão geral:**
  - o estado com as cinco fases do monitor em pílulas (a atual preenchida), o título grande e a frase;
  - os recursos da lente em quatro cartões (número grande, barra com a projeção hachurada, nota) e o veredicto;
  - sete sensores com o traço da última hora;
  - avisos, outras ferramentas com modelo (LM Studio, Ollama…), as seis últimas requisições e a linha do tempo.
- **Modelos:**
  - a lista com o veredicto de cada modelo e, ao lado, o modelo escolhido: contexto, degraus, saída, cache K/V, pesos, raciocínio, compactação, runtime, checkpoints, o que requer e o papel no app;
  - as **habilidades** declaradas no manifesto (Chat, Streaming, Ferramentas, JSON estruturado, Raciocínio, Responses), as não liberadas riscadas;
  - abaixo, "Esta máquina": os processos na GPU e quem ocupa a RAM; e os modelos de outras ferramentas.
- **Requisições:** totais do período, filtros (Todas, IA Local, Externas, Falhas), a tabela e todos os eventos. A exportação da Rodada fica no monitor.
- **Conexão:** os endereços OpenAI, Anthropic, de controle e do monitor, com botão de copiar; a implantação, os runtimes e as regras de segurança.
- A página só lê: carregar, trocar e descarregar modelos continuam no monitor, com a confirmação do Windows.

![Menu do usuário com o Painel do servidor](evidencias/menu-usuario-painel.jpg)

![Painel completo: visão geral](evidencias/painel-completo-visao-geral.jpg)

![Painel completo: modelos e habilidades](evidencias/painel-completo-modelos.jpg)

![Painel completo, tema escuro](evidencias/painel-completo-escuro.jpg)

## Refino: profundidade e movimento (29/11/2026)

Pedido pelo dono. A identidade não muda: o movimento é curto e calmo, e a barra lateral e o painel do servidor continuam estáticos.
- **Início centralizado:** sem conversa aberta, o compositor fica no centro da tela, um pouco acima do meio (o centro óptico).
  - Ao mandar a primeira mensagem, ele desliza até a base enquanto a conversa aparece, numa transição de visualização de 420 ms. Na volta para "Novo", o caminho é o inverso.
  - A entrada com subida do compositor ficou só para a primeira abertura do app.
- **Profundidade em três níveis** (`--elev-1`, `--elev-2`, `--elev-3` em `ahri.css`, mais fundos no tema escuro):
  - cartões (ferramentas, pedidos, itens da memória, cartões do painel completo e das configurações) no nível 1;
  - flutuantes (compositor, menus, avisos, balão do anel e formulários da memória) no nível 2;
  - o diálogo de configurações no nível 3.
  - O foco no compositor ganhou um halo neutro de 4 px. O aviso deixou a borda escura e ganhou a borda do vidro.
- **Movimento:**
  - os menus sobem 4 px e aparecem em 140 ms (ao fechar, só somem);
  - o diálogo de configurações entra com um esmaecimento e o fundo também;
  - os avisos sobem 8 px;
  - o anel de contexto enche suavemente;
  - as abas do painel completo esmaecem ao trocar;
  - nas outras trocas de tela, o conteúdo esmaece e a barra lateral troca na hora;
  - a troca de tema esmaece a tela inteira em 280 ms.
- **Resposta aguardando:** até chegar o primeiro texto, raciocínio ou ferramenta, três pontos pulsam no lugar da resposta.
- **Redução de movimento:** o interruptor do app ou a preferência do sistema desligam tudo isso. Os três pontos ficam parados, e as transições de visualização nem começam.

![Início com o compositor no centro](evidencias/inicio-centralizado-claro.jpg)

![Início no tema escuro, com o halo de foco](evidencias/inicio-centralizado-escuro.jpg)

![Resposta aguardando: três pontos](evidencias/resposta-aguardando.jpg)

## Refino: barra do Windows, barras animadas, Memória e Projetos (29/11/2026)

Pedido pelo dono, depois de ver o app com o backend real.
- **Barra de título do Windows:** continua nativa (arrastar, encaixe do Windows 11, botões e teclado do sistema), mas nas cores do app, pelo DWM:
  - fundo igual à área da conversa (`#f5f5f5` no claro, `#161616` no escuro);
  - texto na tinta do tema e borda neutra;
  - glifos dos botões no modo do tema.
  - A interface avisa o app a cada troca de tema (comando `window_theme`). No Windows 10, a barra fica como o sistema desenha.
  - Sem o nome do app na barra (ajuste do dono, 29/11): ficam o ícone e os botões. O título da janela continua "IA_SH_2" na barra de tarefas e no Alt+Tab.
- **Barras laterais animadas:** a esquerda e o painel do servidor abrem e fecham deslizando em 300 ms (a coluna da grade anima, e o conteúdo é recortado, sem se espremer). Nas telas estreitas, as duas viram gavetas que deslizam, com um fundo que esmaece. Os itens da barra ganharam a transição do hover. A redução de movimento corta tudo.
- **Menu do usuário:** só Perfil, Painel do servidor e Todas as configurações. O tema fica no botão da lua da barra lateral.
- **Memória só nas configurações** (ajuste do dono no mesmo dia): sem item na barra lateral e sem página própria, como no ChatGPT e no Claude. O rótulo "Projetos" da barra lateral abre a página de projetos.
  - **Configurações → Memória:** o acesso dos agentes, as memórias salvas e o histórico de acesso.
  - **Acesso dos agentes:** o que a próxima conversa pode ler. Num pedido de um agente, as configurações abrem em Memória, e o cartão ganha a borda escura em volta e o halo de foco (sem faixa lateral), com "Permitir leitura" e "Negar". Fechar as configurações sem responder conta como negar.
  - **Configurações → Personalização → Sobre você,** como as instruções personalizadas: "Como os modelos devem te chamar?", "O que você faz?", "Como você prefere as respostas?", mais "Outros fatos" (assunto e fato). Tudo vira fatos do perfil (`nome`, `trabalho`, `preferencias`…).
  - **Memórias salvas,** como no Gemini e no ChatGPT: busca, "Nova memória" num campo rápido (a primeira linha vira o título; projeto e etiquetas opcionais) e cartões com as ações no hover e no foco, além de apagar com confirmação no próprio cartão.
  - **Histórico de acesso:** recolhido, só de leitura.
- **Projetos (novos):**
  - a página "Projetos", com busca, "Novo projeto" e cartões (nome, descrição, quantas memórias, quando mudou);
  - a página de cada projeto, como no Claude: as memórias do projeto à esquerda (com o mesmo campo rápido) e, à direita, "Sobre o projeto" (nome e descrição, que é o que um agente lê) e "Apagar projeto", em que as memórias ficam sem projeto.
- **Configurações → Personalização:** o campo de demonstração deu lugar a "Sobre você".

![Configurações → Memória: acesso dos agentes e memórias salvas](evidencias/configuracoes-memoria.jpg)

![Configurações → Personalização: Sobre você](evidencias/configuracoes-personalizacao.jpg)

![Projetos em cartões](evidencias/projetos-lista.jpg)

![Página de um projeto](evidencias/projeto-pagina.jpg)

## Revisão de ponta a ponta (29/11/2026)

Pedida pelo dono para achar inconsistências. Percorri na prévia todas as telas, os dois temas e as larguras de 1280, 1000, 700 e 375 px, com a CSP do app injetada. Os bugs estão no card A21 do backlog. Refinos:
- **Topo alinhado:** o cabeçalho tem 64 px, e o título fica na mesma linha (centro a 32 px) que o nome na barra lateral e "Servidor". Os botões do cabeçalho têm o tamanho dos das barras (32 px, raio 8), e o de abrir o painel não pula quando ele abre.
- **Bordas alinhadas:** mensagens, cartões do agente e compositor têm as mesmas bordas.
  - A rolagem reserva a calha da barra dos dois lados, e o compositor recua o mesmo tanto (medido em `painel.js`). A conversa não pula 5 px quando a barra aparece.
  - O modo agente usa a largura de leitura (800 px), como o chat. Antes, os cartões tinham 900 px.
  - O ícone de copiar alinha com a borda do texto da resposta.
- **Menu de modelos acima da caixa de texto:** abrindo para cima, ele fica acima do compositor, sem cobri-lo com o botão de enviar aparecendo ao lado. Sem espaço acima, fica junto do seletor.
- **Sem faixas laterais** (como no acesso à memória):
  - o pedido de permissão, enquanto espera, ganha borda escura em volta e o halo;
  - os avisos do painel do servidor viram uma lista com ponto.
- **Painel do servidor completo sem moldura,** como Projetos: os cartões ficam direto no fundo, sem cartão dentro de cartão. O título e a frase seguem os de Projetos.
- **Detalhes:**
  - numa conversa, o seletor de modo (travado) perde a seta;
  - o submenu Motor mostra só os nomes, e a nota aparece só no motor indisponível;
  - um sensor sem leitura mostra só "–", sem a unidade.

![Conversa: título, mensagens e compositor alinhados, com o menu acima da caixa de texto](evidencias/revisao-conversa-menu-alinhados.jpg)

![Agente: pedido de permissão na largura de leitura, sem faixa lateral](evidencias/revisao-agente-permissao.jpg)

![Painel do servidor completo, sem moldura](evidencias/revisao-pagina-servidor-aberta.jpg)

![Celular: a conversa ocupa a largura toda](evidencias/revisao-celular-conversa.jpg)

## Fora do roadmap: placeholders removidos (29/11/2026)

Decisão do dono, depois de comparar cada aba e menu com o roadmap (`docs/ARQUITETURA.md`, R1–R8, e o backlog). Tudo isto veio do protótipo Pergaminho na Fase 2 e não estava em nenhum requisito nem card:
- **Configurações:** saíram Notificações, Conectores e Plugins e Skills (só "Em breve"), Uso e desempenho (repetia o painel do servidor e o compositor) e Sobre (o dono pediu em seguida). Ficaram Conta, Preferências, Personalização e Memória (grupo Conta) e Modelos e agentes (grupo Ambiente).
- **Ícone de Modelos e agentes:** um chip no lugar da engrenagem, que era um polígono torto. Mesmo traço dos vizinhos. Os sete ícones que ficaram sem uso saíram do sprite.
- **Conta:** só o apelido, o nome deste espaço na barra lateral e no menu do usuário. Saíram a foto (não era gravada, e o design é sem avatares) e o nome completo (gravado, mas nada o usava; o backend mantém o valor que já existir). O que os modelos sabem de você continua em Personalização → Sobre você.
- **Compositor sem o +:** o menu tinha seis itens "Em breve" (arquivos da nuvem, plugin, projeto, pesquisa aprofundada, conselho de modelos, skills) e o anexo, que só aparecia na tela e não ia para o modelo. O texto começa alinhado com o seletor de modo embaixo. O anexo volta quando houver backend para ele. (Voltou em 05/12, só com fotos e vídeos; veja o refino daquele dia.)

![Compositor sem o +](evidencias/compositor-sem-mais.jpg)

![Configurações enxutas: Conta só com o apelido](evidencias/configuracoes-enxutas.jpg)

![Cinco abas, com o chip em Modelos e agentes](evidencias/configuracoes-modelos-chip.jpg)

## Bandeja do Windows (29/11/2026)

Pedido do dono: a bandeja do servidor (`cia-tray`) redesenhada no jeito do app, mais completa e dinâmica, e dentro do IA_SH_2. A barra lateral "Servidor" da janela principal continua como estava, só de leitura.
- **Onde fica:** um ícone do IA_SH_2 na área de notificação. O clique esquerdo abre uma janela de 360 × 600 junto do ícone, acima da barra de tarefas (ou abaixo, com a barra em cima), dentro da área útil do monitor. Ela fecha ao perder o foco e com Esc, como os painéis do Windows. O clique direito abre um menu: Abrir o IA_SH_2, Painel do servidor e Sair.
- **O que mostra**, nos tons da Ahri (sem as cores da bandeja do servidor):
  - **Cabeçalho:** a marca, o ambiente (CANARY) e a pílula do estado. O ponto é cheio quando há trabalho ou modelo pronto, e o fundo fica cheio no que pede atenção (desligado, sem espaço, degradado).
  - **Estado:** as frases da bandeja do servidor (pronto, em uso, na fila, "O modelo não cabe agora" com o motivo, degradado, desligado, iniciando). Durante uma ação, o que está sendo feito, o modelo e os segundos, com a barra de progresso (medida pelo monitor, ou correndo).
  - **Modelos:** um rádio, como na bandeja do servidor, com o veredicto do monitor ("Cabe na troca · margem 7,6 GiB de RAM", "Não cabe · faltam 0,8 GiB"). Embaixo, Carregar, Trocar para este e Descarregar, cada um com o motivo quando não pode (fila ocupada, não cabe, ação em andamento).
  - **Máquina:** VRAM, RAM e commit, com o que o modelo escolhido somaria (as barras deslizam até o valor novo), e GPU, temperatura, energia e velocidade.
  - **Claude Desktop:** Claude oficial e Claude Local, pela própria bandeja do servidor.
  - **Rodapé fixo:** Abrir o app, Painel (abre a página completa na janela principal) e Encerrar, com confirmação que diz quantos pedidos para. Desligado, o estado oferece "Iniciar o servidor".
- **Uma ação por vez**, e as que tiram o modelo de alguém esperam a fila esvaziar e a resposta do app terminar (o backend confere de novo). O aviso no fim diz quanto levou ("Gemma 12B QAT carregado em 3 s").
- O tema é o da janela principal e acompanha a troca feita lá.

![Bandeja: trocando de modelo, com o tempo e a barra de progresso](evidencias/bandeja-trocando.jpg)

![Bandeja: máquina, sensores e Claude Desktop](evidencias/bandeja-maquina-claude.jpg)

![Bandeja no tema escuro](evidencias/bandeja-escuro.jpg)

## Refino: conversas nos projetos e fechar para a bandeja (03/12/2026)

Decisões do dono em 03/12.
- **Conversas nos projetos:** a página do projeto ganhou a seção "Conversas", acima das memórias, com as conversas dele em linhas no jeito da barra lateral (o ícone de agente só nas de agente, e o "hoje", "ontem" ou a data à direita).
  - **Nova conversa** no projeto abre o início com o título "Nova conversa em <projeto>", e a conversa nasce nele. "Novo" (e Ctrl+K) continua sendo uma conversa sem projeto.
  - **Mover para projeto**, no menu da conversa na barra lateral, troca a linha por uma escolha de projeto (ou "Sem projeto"), com Cancelar e Mover, como o renomear e o apagar. Sem projetos, o item some.
  - **Apagar o projeto** deixa as conversas dele sem projeto, como as memórias. "Recentes" continua com todas as conversas.
  - **O projeto não entra no prompt:** um agente só lê a memória (inclusive a descrição do projeto) com a concessão do dono.
- **Fechar a janela** pelo X ou Alt+F4 só a esconde: o app fica na bandeja, com as conversas e as sessões de agente. "Sair", no clique direito do ícone, encerra. Abrir o app de novo traz a janela de volta, em vez de criar uma segunda instância.

![Página do projeto com as conversas dele](evidencias/projetos-conversas.jpg)

![Mover uma conversa para um projeto, na própria linha](evidencias/conversa-mover-projeto.png)

## Refino: linha de estado na resposta e pasta de trabalho do projeto (04/12/2026)

Decisões do dono em 04/12.
- **Linha de estado na resposta:** no lugar dos três pontos, uma linha discreta diz o que o servidor faz com o pedido enquanto a resposta não mostra nada novo:
  - "Carregando o modelo · 40%", quando o monitor mede a carga;
  - "Lendo o contexto · 1 min 20 s";
  - "Pensando · 312 tokens", quando o modelo gera sem texto visível, como o Claude, cujo raciocínio não chega ao app;
  - "Na fila: o servidor atende o Claude Local", quando outro programa ocupa a vaga.

  Um ponto pulsa antes do texto (parado com a redução de movimento). Depois de 30 s aparece "Esc interrompe". A linha some quando a resposta começa a aparecer e volta se ela ficar parada de novo, por exemplo no agente, entre uma chamada e outra. Ela lê o mesmo retrato do painel do servidor, uma vez por segundo, só enquanto a rodada dura.
  - **Limite:** o servidor ainda não diz quantos tokens do prompt já leu, por isso a leitura mostra o tempo, e não "120 mil de 470 mil".
- **Pasta de trabalho do projeto:** a página do projeto ganhou o cartão "Pasta de trabalho", na coluna lateral, entre "Sobre o projeto" e "Apagar projeto".
  - "Escolher…" abre o seletor de pastas do Windows.
  - "Usar a padrão" volta à pasta das configurações. O rótulo é curto para os dois botões caberem numa linha.
  - O agente das conversas do projeto trabalha nessa pasta: as que nascem nele e as que são movidas para ele.
  - A pasta fica no `conversas.db`, e não na memória que os agentes leem. Apagar o projeto a esquece.
- Conferido na prévia com a CSP do app injetada: nenhuma violação.

![Linha de estado: carregando o modelo](evidencias/conversa-linha-de-estado.jpg)

![Pasta de trabalho na página do projeto](evidencias/projeto-pasta-de-trabalho.jpg)

## Refino: projetos nas configurações, botão da pasta, diagnóstico e "Não cabe agora" (04/12/2026)

Decisões do dono em 04/12, aprovadas numa prévia antes de entrar no app. Elas substituem a página de projeto do refino de 03/12 e o cartão de pasta do refino anterior.
- **Projetos na barra lateral:** cada projeto abre e fecha a lista das conversas dele (o app lembra quais estavam abertas) e mostra um + ao passar o mouse, que começa uma conversa nele. A conversa aberta deixa o projeto dela aberto. "Recentes" fica com as conversas sem projeto, para nenhuma aparecer duas vezes.
- **A página do projeto foi para as configurações** (Ambiente → Projetos):
  - a lista tem busca e "Novo projeto";
  - a página de um projeto tem Sobre o projeto, Pasta de trabalho, Conversas (com "Nova conversa"), Memórias do projeto e Apagar projeto;
  - o rótulo "Projetos" da barra lateral e o chip de projeto de uma memória abrem essa página;
  - a página de projetos da área principal saiu.
- **Um projeto é uma pasta do computador:** "Novo projeto" abre o seletor de pastas do Windows ("Pasta do novo projeto"), o projeto leva o nome da pasta e a página dele abre com o cursor na descrição. Uma pasta que já é de um projeto abre esse projeto.
- **Botão da pasta no compositor, só no modo agente:** à direita do seletor de modo, mostra o projeto, ou a pasta padrão, onde o agente trabalha. O menu dele, no jeito dos outros harnesses, tem:
  - a busca "Pesquisar projetos";
  - os projetos, cada um com o caminho embaixo;
  - "Sem projeto", que usa a pasta padrão;
  - "Novo projeto" e "Gerenciar projetos".

  No início, escolher um projeto marca a próxima conversa ("Nova conversa em IA_SH_2"). Numa conversa, move a conversa, e o agente reabre na pasta nova na mensagem seguinte.
- **Diagnóstico** (Modelos e agentes, no topo): nove itens com "Pronto" ou "Falta", e o conserto quando há um:
  - os itens são o servidor, as tarefas do Windows, o monitor, as chaves, o Node, o OpenCode, os adaptadores, a ponte de memória e a pasta padrão;
  - os consertos são "Copiar comando" (o script dos adaptadores, o `npm` do OpenCode) e "Escolher…" (a pasta padrão);
  - o resumo diz se falta algo para o app inteiro ou só para o modo agente;
  - na abertura, se algo faltar, uma linha discreta embaixo do compositor do início leva até ele.
- **Ao ligar o computador** (Preferências):
  - "Abrir o IA_SH_2 com o Windows" põe o app na chave `Run` do usuário, que abre direto na bandeja (`--bandeja`), e desabilita a bandeja antiga do servidor como o Gerenciador de Tarefas faria. Desligar desfaz só o que o app gravou.
  - "Iniciar o servidor junto", ligado por padrão, sobe o servidor ao abrir o app, sem carregar modelo.
- **"Não cabe agora."** na própria resposta, quando o servidor recusa por falta de memória:
  - o texto do edge, como veio;
  - "Tentar com 512k", o maior degrau que cabe agora, segundo o status do edge. Ele repete a mensagem só nesta rodada, sem gravá-la de novo;
  - "Abrir o painel do servidor".
- Conferido na prévia com a CSP do app injetada, nos temas claro e escuro: nenhuma violação nem erro no console.

![Menu da pasta no modo agente](evidencias/compositor-menu-da-pasta.jpg)

![Projetos na barra lateral, com as conversas](evidencias/barra-lateral-projetos.jpg)

![Conversa do agente no projeto, tema escuro](evidencias/compositor-pasta-tema-escuro.jpg)

![Projetos nas configurações](evidencias/configuracoes-projetos.jpg)

![Projeto novo a partir da pasta](evidencias/projeto-novo-da-pasta.jpg)

![Diagnóstico em Modelos e agentes](evidencias/diagnostico.jpg)

![Ao ligar o computador, em Preferências](evidencias/preferencias-ao-ligar-o-computador.jpg)

!["Não cabe agora" na resposta](evidencias/nao-cabe-agora.jpg)

## Refino: o Qwen 4 nos menus e no anel (04/12/2026)

- **Contexto:** o automático diz até onde sobe ("Automático (até 512k)"), e o 1M aparece como experimental. Os rótulos de mil k viram "M" no menu, no anel, na bandeja e no botão da recusa ("Tentar com 1M").
- **Anel de contexto:** segue o degrau escolhido. Com o 1M escolhido, a janela é de 1M, e não mais o teto automático. Uma escolha nova descarta a janela medida na rodada anterior.
- **Esforço com o raciocínio desligado:** o menu mostra "Desligado", sem nível marcado. Escolher um nível liga o raciocínio de novo.
- Conferido na prévia, sem erro no console.

![Degraus do Qwen 4 no menu de contexto](evidencias/qwen4-degraus-de-contexto.jpg)

## Refino: menos texto (04/12/2026)

Pedido do dono: tirar os textos que só repetem o que a tela já mostra.
- **Saíram:**
  - a linha de baixo de cada modelo no menu;
  - o rodapé fixo "Sua memória só entra na conversa quando você permite." (na prévia do navegador, o rodapé fica só com o selo de demonstração);
  - o cabeçalho "Agente · motor · modelo" da conversa do agente e a nota "O agente pede sua permissão antes de agir.";
  - em Conta, a prévia do apelido, "Seu espaço" e "Privacidade" (fica só o apelido);
  - "Perfil local" no menu do usuário;
  - o rodapé das configurações;
  - a nota técnica de Modelos e agentes;
  - a frase de abertura de Memórias salvas;
  - a introdução do Painel do servidor.
- **Ficaram mais curtos:** Projetos, "Abrir o IA_SH_2 com o Windows", "Iniciar o servidor junto" e o esforço experimental.
- **Corrigidos:**
  - a pasta padrão não é mais "obrigatória no modo agente": vale para as conversas sem projeto ou de projeto sem pasta;
  - na página do servidor, carregar e trocar modelos fica na bandeja do app.
- Conferido na prévia, sem erro no console. O CSS das peças que saíram foi junto.

![Menu de modelos só com os nomes](evidencias/menu-de-modelos-enxuto.jpg)

![Conta só com o apelido](evidencias/conta-so-apelido.jpg)

![Conversa do agente sem cabeçalho nem nota](evidencias/conversa-do-agente-enxuta.jpg)

## Refino: sem o raio, com pontos na conversa que responde (04/12/2026)

- O ícone de raio das conversas do agente saiu da barra lateral e da página do projeto: todas as conversas aparecem do mesmo jeito.
- A conversa que está respondendo, chat ou agente, mostra os mesmos três pontos animados da resposta à direita do nome, no lugar do botão de ações. Passar o mouse (ou o foco do teclado) troca os pontos pelo botão. Com a redução de movimento, os pontos ficam parados.
- Conferido na prévia: os pontos aparecem com a rodada e somem quando ela termina, inclusive quando o agente espera uma permissão.

![A conversa que responde, com os três pontos](evidencias/barra-lateral-respondendo.png)

## Refino: a permissão presa ao compositor e as permissões do agente (04/12/2026)

Pedidos do dono no QA de 04/12.
- **O pedido de permissão saiu da conversa e foi para o compositor:**
  - ele aparece logo acima da caixa de texto, na mesma largura e com o mesmo contorno, e a caixa perde os cantos de cima enquanto ele está aberto;
  - traz o título, o motor e o projeto, o comando, a descrição e três botões numa linha: "Negar", "Permitir nesta sessão" (o alcance da regra vai no título do botão) e "Permitir uma vez";
  - responder fecha o painel e mostra um aviso curto;
  - o painel também fecha quando a rodada termina;
  - o estado "Aguardando você" e as "Opções de autorização" saíram.
- **Permissões do agente, à direita da pasta** (só no modo agente):
  - quatro modos: Perguntar (o padrão), Aceitar edições, Planejar e Controle total;
  - a escolha fica nas configurações e vale para as próximas mensagens;
  - no Controle total, o seletor fica em destaque e um aviso confirma a troca.

  Cada motor traduz o modo para o dele:

  | Modo | Claude | Codex | OpenCode |
  |---|---|---|---|
  | Perguntar | `default` (Manual) | `read-only` | edit e bash perguntam, webfetch negado |
  | Aceitar edições | `acceptEdits` | `workspace-write` | edit liberado, bash pergunta |
  | Planejar | `plan` | `read-only`, com as edições negadas pelo app | edit negado, bash pergunta |
  | Controle total | `bypassPermissions` | `agent-full-access` (sem sandbox, com internet) | tudo liberado |

  O "Auto review" do Codex e o "Auto" do Claude, em que o próprio motor aprova, não entram. As concessões de memória continuam pedidas em qualquer modo.

  Limites que os testes mostraram:
  - **Mudar o modo troca a sessão.** A próxima mensagem leva o histórico reinjetado.
  - **Planejar:** o app nega sozinho os pedidos de edição, de apagar e de mover, e avisa.
  - **Codex no Windows:** ele escreve por comandos do PowerShell, e não por edição. Por isso:
    - em "Aceitar edições" ele ainda pergunta, porque a sandbox do Windows não está ligada na casa isolada;
    - em "Planejar", esses comandos vão para o dono decidir.
  - **OpenCode:** ele não tem modo de sessão; tudo vem da config.
  - **Controle total não contém o agente:** nos três motores, o agente pode abrir o arquivo da memória direto, sem a concessão da ponte. O texto do modo diz isso.
- Conferido na prévia nos temas claro e escuro, sem erro no console.

![Permissões do agente](evidencias/permissoes-do-agente-menu.jpg)

![O pedido de permissão preso ao compositor](evidencias/permissao-no-compositor.jpg)

![O pedido no tema escuro](evidencias/permissao-no-compositor-escuro.jpg)

## Refino: o menu de permissões enxuto e sem o selo da prévia (05/12/2026)

- O menu de permissões ficou só com os quatro nomes, sob o título "Permissões". A descrição de cada modo aparece ao passar o mouse.
- Ao escolher o Controle total, o aviso diz que o agente pode ler a memória sem pedir.
- O selo "Prévia Ahri · conteúdo de demonstração" saiu da prévia do navegador. O compositor da conversa ganhou uma margem até a borda da janela, alinhada com o rodapé da barra lateral.

![Menu de permissões só com os nomes](evidencias/permissoes-enxuto.jpg)

## Refino: fotos e vídeos pelo + do compositor, sem + nos projetos (05/12/2026)

- **Decisão do dono:** o + sai da barra lateral e volta ao compositor, para anexar fotos e vídeos. Isso revê o "Compositor sem o +" de 29/11: agora o anexo tem backend e vai para o modelo.
- **O +:**
  - fica à esquerda do texto, do tamanho do botão de enviar e sem fundo;
  - só aparece no modo chat;
  - com um modelo que não lê imagens, fica apagado, e o aviso diz o motivo.
- **Os anexos antes do envio:** uma fileira de miniaturas acima do texto, dentro do mesmo vidro. O vídeo leva um selo de play, e o × aparece ao passar o mouse. Colar uma imagem na caixa de texto também anexa.
- **Na conversa:** as miniaturas ficam no balão, acima do texto. Só as imagens têm cor.
- **Na barra lateral:** o projeto fica só com o nome e a seta. A conversa nasce no projeto pelo botão da pasta, no modo agente, ou por "Nova conversa", na página dele.

![O + e os anexos no compositor](evidencias/anexos-compositor.jpg)

![Os anexos no balão da mensagem](evidencias/anexos-conversa.jpg)

![Os anexos no tema escuro](evidencias/anexos-conversa-escuro.jpg)

## Refino: Chat | Agente no cabeçalho, com o Llama Chat no chat (05/12/2026)

- **Decisão do dono:** o chat passa a ser o **Llama Chat**, a interface do llama.cpp, e o agente fica como está. Um seletor no cabeçalho separa as duas interfaces, como o do Claude Desktop. A interface própria do chat fica como reserva, a "Interface personalizada" (Preferências → Chat).
- **O seletor:** dois ícones à esquerda do título (balão e `</>`), numa cápsula discreta; o aceso tem o fundo da superfície. Ele substitui o seletor de modo do compositor, que sai: a conversa nova fica no modo do seletor.
- **No Chat:**
  - o Llama Chat ocupa a área da conversa, num quadro de borda fina;
  - **cada interface tem a sua barra lateral** (pedido do dono, 05/12): no Chat, só a do Llama Chat, com o botão dela; a do app some, com o botão de abrir. No Agente, só a do app, que volta como estava;
  - o cabeçalho mostra o modelo, que abre o menu de modelos do app (contexto e esforço, sem o motor);
  - a logo do llama sai do botão da barra lateral dele; no lugar, o ícone de barra lateral do app;
  - o tema segue o do app, na hora, até depois de recarregar.
- **As conversas do Llama Chat** são copiadas para o `conversas.db`, mas ficam só na barra lateral dele: os Recentes do app mostram só as conversas do app.
- **Fora do app:** a interface do Llama Chat não muda (os arquivos são os do `b12973`); o que o app acrescenta fica em `apps/desktop/llama-chat/ia-sh`.

![O Llama Chat no lado Chat, com uma conversa](evidencias/chat-llama-conversa.jpg)

![O Llama Chat no tema escuro](evidencias/chat-llama-escuro.jpg)

![No Chat, só a barra lateral do Llama Chat](evidencias/chat-llama-barra-propria.jpg)

![O lado Agente: a interface do app, sem o seletor de modo no compositor](evidencias/seletor-agente.jpg)

## Refino: o chat sem a sensação de app embutido (05/12/2026)

- **Pedido do dono:** o Llama Chat não pode parecer "incorporado". As cinco fases do plano entraram juntas.
- **Sem moldura e com o mesmo layout:**
  - o Llama Chat ocupa a janela toda, sem borda, cantos nem margem;
  - a barra lateral dele vira a coluna do app (260 px, altura toda, o fundo e a linha da direita), sem a alça de arrastar;
  - o cabeçalho do app fica por cima dele e começa onde a conversa dele começa. O seletor Chat | Agente fica no mesmo lugar dos dois lados (medido: x = 290 com as duas barras abertas);
  - as páginas dele começam abaixo do cabeçalho, sem rolar à toa.
- **A identidade do Ahri dentro dele:** as variáveis de tema do Llama Chat apontam para as do Ahri, no claro e no escuro, com a fonte do app. O compositor tem o vidro do Ahri, e o balão do usuário é o do app. As cores saem do próprio `ahri.css` (o build tira os dois blocos de variáveis, com o prefixo `--ahri-`).
- **Português:** a tela inicial ("Olá"), o compositor, a barra lateral, o raciocínio, as ações das mensagens, os menus, o progresso e as seções dos ajustes. As descrições dentro dos ajustes avançados ficam em inglês.
- **Uma coisa de cada:**
  - o modelo e o esforço ficam só no menu de modelos do app: o seletor e o esforço do Llama Chat saem;
  - o botão de configurações da barra lateral dele sai. A pesquisa na web e os ajustes dele ficam nas configurações do app (veja o refino seguinte);
  - nos ajustes avançados, o tema e a chave saem (são do app).
- **Comportamento de app:** a troca Chat | Agente tem a transição das telas, o cursor vai para a caixa de texto, o Ctrl+K começa uma conversa nova dentro do chat, o Llama Chat carrega escondido na abertura, e a recusa por memória chega como "Não cabe agora."

![O chat no claro, com a barra do Llama Chat recolhida](evidencias/chat-integrado-conversa.jpg)

![O chat com a barra do Llama Chat aberta](evidencias/chat-integrado-barra-aberta.jpg)

![O lado Agente, com o seletor no mesmo lugar](evidencias/chat-integrado-agente.jpg)

![O chat no escuro](evidencias/chat-integrado-escuro.jpg)

![Os ajustes avançados do chat](evidencias/chat-integrado-ajustes.jpg)

## Refino: o seletor na barra lateral e os ajustes do chat no balão (05/12/2026)

- **Pedido do dono:** o seletor Chat | Agente fica na barra lateral, e os ajustes do chat seguem o padrão das configurações do app, num balão que reúne tudo.
- **O seletor:**
  - com a barra aberta, ele fica no alto dela, no lugar do apelido (o apelido já está no rodapé), com o botão de recolher à direita;
  - no Chat, a janela do app o põe por cima da barra do Llama Chat, no mesmo lugar (12 px da borda), e o botão dela passa para a direita, sem o fundo de pastilha. Os dois lados ficam iguais;
  - com a barra recolhida, ele vai para o cabeçalho, logo depois do botão que a abre.
- **Os ajustes:**
  - as configurações ganharam o item **Chat** (no grupo Ambiente), com "Interface" (a interface do chat e a pesquisa na web) e "Conversa";
  - em "Conversa", as partes dos ajustes do Llama Chat viram abas em pílula, como as do painel do servidor, e as opções aparecem dentro do cartão do app, com a altura do conteúdo;
  - Preferências volta a ter só o que tinha.
- **O Ctrl+K:** dentro do chat, é o "Buscar" do Llama Chat, como a dica dele mostra.
- **A troca Chat | Agente refeita (pedido do dono):** a janela inteira se dissolve no lugar, em 180 ms, sem nada deslizar, e o seletor fica parado (está no mesmo lugar dos dois lados). Antes, a tela trocava de uma vez e só o compositor do app deslizava sozinho, e a ida ao início pelo endereço disparava uma segunda transição por cima.
- **Configurações no Chat (pedido do dono):** o botão "Configurações" da barra do Llama Chat volta, no rodapé dela, e abre o balão do app já em Chat. O atalho dele faz o mesmo. Como no Agente, o botão fica na barra aberta.

![O seletor no alto da barra, no Chat](evidencias/seletor-barra-chat.jpg)

![O seletor no alto da barra, no Agente](evidencias/seletor-barra-agente.jpg)

![Configurações → Chat](evidencias/configuracoes-chat.jpg)

![Configurações → Chat no escuro](evidencias/configuracoes-chat-escuro.jpg)

## Evidências

Versão atual:

- [Seletores sem cápsula](evidencias/seletores-sem-capsula-claro.jpg).

- [Conversa sem avatares: claro](evidencias/chat-resposta-livre-claro.jpg) e [escuro](evidencias/chat-resposta-livre-escuro.jpg).

- [Tema claro com imagens coloridas](evidencias/tema-neutro-imagens-coloridas-claro.jpg) e [escuro com menu aberto](evidencias/tema-neutro-imagens-coloridas-escuro.jpg).

- [Tema monocromático claro](evidencias/tema-monocromatico-claro.jpg) e [escuro](evidencias/tema-monocromatico-escuro.jpg).

- [Sidebar uniforme clara](evidencias/sidebar-uniforme.jpg) e [escura](evidencias/sidebar-uniforme-escura.jpg).

- [Menu do usuário](evidencias/menu-usuario.jpg).
- [Projetos, Fixados e Recentes](evidencias/sidebar-projetos-fixados.jpg).

![Rodapé compacto da sidebar](evidencias/sidebar-rodape.jpg)

![Rodapé no tema escuro](evidencias/sidebar-rodape-escuro.jpg)

Detalhe da barra de mensagem:

![Seletor de motor antes do modelo](evidencias/seletor-motor-detalhe.jpg)

Comparação anterior, com a barra compacta:

![Barra compacta e avisos em uma linha](evidencias/barra-compacta-detalhe.jpg)

Comparação anterior, com o novo seletor de modo:

![Seletor de modo com o mesmo estilo do modelo](evidencias/seletor-modo.jpg)

Versão aprovada em `1edabe0`:

![Painel de recursos alinhado à caixa mais fina](evidencias/recursos-alinhados.jpg)

Comparação anterior, com seletores abaixo:

![Seletores abaixo da caixa de mensagem](evidencias/barra-abaixo.jpg)

Comparação anterior, com seletores internos:

![Seletores dentro da caixa de mensagem](evidencias/barra-interna.jpg)

Versão anterior, salva em `51fb164`:

![Abertura com fundo neutro e botão Novo sem contorno](evidencias/inicio-neutro.jpg)

Capturas históricas da primeira adaptação, anteriores à remoção de fundos e partículas:

![Abertura clara](evidencias/inicio-claro-1280.jpg)

![Abertura escura](evidencias/inicio-escuro-1280.jpg)

![Conversa escura](evidencias/conversa-escuro-1280.jpg)

![Layout estreito](evidencias/mobile-390.jpg)

## Refino: sidebar e ajustes do Llama Chat após QA (05/12/2026)

- O hover da sidebar não conta mais como abertura fixada. O botão só vai para a direita quando a barra está aberta (`is-expanded`), sem fugir do clique nem ficar atrás do seletor Chat | Agente. O cabeçalho acompanha esse mesmo estado.
- Salvar ajustes relê os stores sem recarregar a conversa: o rascunho e a resposta em andamento não são desmontados. O salvamento de um formulário antigo também preserva a pesquisa na web alterada pelo app.
- Os ajustes perdem o botão móvel de sidebar e o fundo interno opaco; os rótulos e descrições principais estão em português. Controles do roteador e do seletor de modelos interno ficam escondidos.
- A aba acionada mantém o foco e a rolagem. Reduzir movimento alcança o chat e a cópia dos ajustes.
- Conferidos no navegador com a CSP do app e na janela **Tauri/WebView2 em demonstração**, com o mock: sidebar, envio, streaming e cópia do texto ao banco. [Resultado e limites do QA](../../docs/historico/RESULTADOS-LLAMA-CHAT-20261205.md).

![Conversa no Tauri em demonstração com a sidebar corrigida](evidencias/llama-qa-tauri-sidebar-20261205.png)

## Refino: controles estáveis, movimento e efeitos (05/12/2026)

Pedido pelo dono após avaliar a integração. Substitui o posicionamento variável e a dissolução de toda a janela registrados acima; a nova animação fica disponível para avaliação visual do dono.

- Um grupo permanente no canto superior esquerdo: abrir/recolher, depois Chat | Agente. Os controles não mudam de pai, ordem ou posição quando a barra recolhe ou o modo muda. Uma única preferência de abertura é compartilhada e lembrada nos dois modos e na interface personalizada.
- A primeira ação das duas barras também alinha: y=72 px, alvo de 40 px, abaixo do cabeçalho de 64 px.
- O indicador do seletor desliza entre novos SVGs de conversa e terminal, ambos de 18 px, com traço de 1,75. Sem sombra no botão selecionado.
- Na troca de modo, a coluna e os controles ficam parados. Só a lista entra 6 px em 200 ms, e a conversa 4 px em 180 ms. Abrir/recolher a coluna usa 220 ms, com o mesmo ritmo para a posição do título. Tudo respeita a redução de movimento.
- Os compositores passam a usar a mesma sombra discreta, desfoque de 25 px e raio de 20 px; o foco realça a borda sem um segundo halo. As colunas fixas não projetam sombra larga sobre a conversa. Menus, gaveta sobreposta e diálogos mantêm a elevação necessária.
- Trocas rápidas a partir do tema e da página Servidor foram corrigidas; o modo escolhido prevalece sobre uma navegação ainda animando. Conferidos tema claro/escuro, janela mínima, teclado, rascunho e resposta do mock. [Relatório](../../docs/historico/RESULTADOS-LLAMA-CHAT-20261205.md#segundo-refino-controles-movimento-e-efeitos).

![Chat aberto no Tauri em demonstração](evidencias/sidebar-refino-chat-aberta-20261205.png)

![Chat recolhido com os controles na mesma posição](evidencias/sidebar-refino-chat-recolhida-20261205.png)

![Agente com os mesmos controles e coluna](evidencias/sidebar-refino-agente-aberta-20261205.png)

## Refino: a linha de estado sobre o Llama Chat e o que não funciona fora da vista (05/12/2026)

Pedido do dono depois da [análise de 05/12](../../docs/historico/ANALISE-LLAMA-CHAT-20261205.md) (itens 1, 3, 5 e 6).

- **Linha de estado no cabeçalho:** durante um pedido do Llama Chat, uma pílula discreta, à esquerda do botão do painel do servidor, diz o que ele espera: "Na fila: posição 2", "Carregando o modelo · 42% · 7 s", "Lendo o contexto", "Pensando". É o mesmo texto da linha do chat do app (decisão do dono, 04/12) e some no fim da resposta. Só aparece por cima do Llama Chat.
- **Pesquisa na web:** em Configurações → Chat, o interruptor avisa quando o modelo de chat não usa ferramentas ("Indisponível com o Qwen 4 35B: ele não usa ferramentas. Funciona com: Gemma 12B QAT."). O aviso fica em tinta cheia, sem cor. Na conversa, um aviso único diz quando a pesquisa ficou de fora de uma resposta.
- **Fora da vista:** "Pular o raciocínio" (o edge ainda não tem a rota), a parte Voz dos ajustes, "Mostrar o microfone" e os ajustes das @-menções a arquivos. O aviso do @ passa a dizer, em português, que o chat não busca arquivos e que o modo Agente faz isso.
- Conferido na prévia com o mock (o modelo "carregando" simulado): a página consulta `/ia-sh/estado` durante o pedido, o botão fica com `display: none` enquanto o modelo raciocina, e a nota e as abas aparecem como abaixo.

![A linha de estado sobre o Llama Chat](evidencias/llama-linha-de-estado-20261205.jpg)

![Configurações → Chat com a pesquisa indisponível para o modelo e sem a aba Voz](evidencias/configuracoes-chat-pesquisa-indisponivel-20261205.jpg)

- **Sem o "Compartilhar" (decisão do dono, 05/12):** ele publicava a conversa num dataset do Hugging Face. Saem o botão das ações da resposta, o item do menu dela e o do menu da conversa na barra lateral; o diálogo não abre por nenhum caminho. O módulo é ajustado ao ser servido (`MODULE_PATCHES` em `chat_ui.rs`). Conferido na prévia com o mock: as ações ficam Copiar, Editar, Gerar de novo, Ramificar e Apagar, e o menu da conversa não tem mais o item.

![As ações da resposta e o menu da conversa sem o Compartilhar](evidencias/llama-sem-compartilhar-20261205.jpg)

- **Amostragem com uma fonte só (decisão do dono, 05/12):** a aba Amostragem do Llama Chat perde Temperatura, Top K, Top P, Min P e as penalidades de repetição e de presença, que o app manda por cima (`apply=override`) e o edge descartava do corpo. No lugar delas, uma linha na cor das ajudas dos ajustes diz que ficam em Modelos e agentes, nos ajustes de cada modelo. O resto da aba (temperatura dinâmica, XTC, Typical P, máximo de tokens, samplers, DRY, frequência, Repeat last N) continua e chega ao servidor. Conferido no balão de Configurações → Chat da prévia: a linha aparece uma vez e não fica nas outras abas.

![A aba Amostragem sem os campos que o app manda](evidencias/configuracoes-chat-amostragem-do-app-20261205.jpg)

- **Menus da barra lateral em português (pedido do dono, 06/12):** o menu da conversa fica Fixar/Desafixar, Renomear (era "Editar", mas o item renomeia), Mover para um grupo, Tirar do grupo, Exportar, Selecionar e Apagar. Também em português: o submenu de grupos (Buscar grupos, Novo grupo), a janela de grupo, a de renomear, a de apagar, a seção Fixadas, as dicas dos botões (Mais ações, Ações do grupo, Ações de Recentes, Nova conversa no grupo) e o modo de seleção (Marcar todas, Exportar as selecionadas, Apagar as selecionadas, Sair da seleção). O contador da seleção ficou "1 de 2", porque "selecionadas" não cabia na barra. A confirmação de apagar concorda em número ("Apagar 1 conversa", "Apagar 2 conversas").

![O menu da conversa e o submenu de grupos em português](evidencias/llama-menu-conversa-pt-20261206.jpg)

- **Janelas, importar e exportar e erros em português (pedido do dono, 06/12):**
  - as janelas de apagar, ramificar e editar uma mensagem, inclusive a de descartar as mudanças ("Isto apaga 4 mensagens: 2 suas e 2 respostas do modelo.");
  - a parte Importar e exportar dos ajustes, a janela de escolher as conversas, a prévia do que vai ser importado e a confirmação de apagar tudo. Nessa parte, as opções dizem "Ajustes", não "Configurações";
  - os avisos de exportar, importar, apagar, ramificar, fixar, copiar e ler PDFs, a janela de erro do servidor, as falhas de conexão e as janelas de anexos que o modelo não aceita.
  - Ficam em inglês só os textos de recursos que este app não usa: baixar e carregar modelos, voz, MCP, login no Hugging Face e a chave de API.

![A janela de exportar em português](evidencias/llama-exportar-pt-20261206.jpg)

## Refino: o que faltava no Llama Chat (06/12/2026)

Pedido do dono: resolver todas as pendências do chat de uma vez. O trabalho foi dividido entre quatro subagentes e integrado depois.

- **Tentar com <degrau>:** quando o servidor recusa por memória, a janela "Erro do servidor" ganha o botão "Tentar com 32k", como no chat próprio (decisão do dono, 04/12). O botão repete a resposta só com esse degrau e não grava a escolha.
- **Pular o raciocínio:** volta à vista só quando o servidor diz que o modelo de chat aceita (`capabilities.reasoning_control`). Com o edge instalado em 05/12, continua escondido.
- **Ampliando o contexto:** quando o servidor sobe o degrau do modelo de chat, a pílula do cabeçalho diz "Ampliando o contexto para 128k…". A ordem de prioridade é fila, depois ampliar, depois a linha de estado.
- **Monocromático também no Llama Chat:** o âmbar da janela de erro e o vermelho do "destrutivo" (Apagar) passam a usar a tinta do app, como o `--danger` do `ahri.css`. As misturas viram cinzas, com contraste nos dois temas.
- **Em português:** a conversa, as ferramentas, o compositor, os comandos, o balão de contexto, as estatísticas, a tela de conexão, os blocos de código e diagramas, a busca, os anexos e os erros (mais 219 trechos), e os avisos de importação e de versão nova (mais 13 trechos).
- Conferido na prévia com o mock, nos temas claro e escuro: a janela de recusa, o clique em "Tentar com 32k" (a resposta volta como 2/2) e a confirmação de apagar, que foi cancelada.

![A recusa por memória com "Tentar com 32k"](evidencias/llama-tentar-com-20261206.jpg)

![A mesma janela no tema escuro](evidencias/llama-tentar-com-escuro-20261206.jpg)

## Refino: o ícone do app (07/12/2026)

Pedido do dono: trocar o ícone do app pela imagem que ele escolheu, para a versão 1.0.0 publicada no GitHub.

- A imagem fica em `apps/desktop/icons/origem.png` (340 × 340, com fundo transparente). O `gen_icon.py` gera dela o `icon.png` (256) e o `icon.ico` (16, 20, 24, 32, 40, 48, 64, 96, 128 e 256), cada tamanho direto da origem.
- O mesmo ícone vale para o executável, o instalador, a barra de título e a bandeja (`tray.rs` usa o ícone padrão da janela).
- O ícone tem cor, como as imagens; a interface continua monocromática.
- O ícone não entra na licença Apache-2.0 do repositório (`NOTICE`).

![O ícone novo em todos os tamanhos do icon.ico, nos fundos claro e escuro](evidencias/icone-20261207.png)

## Refino: ejetar o modelo no painel e o tema no Llama Chat (10/12/2026, 1.1.2)

Pedidos do dono depois do primeiro uso do app instalado:

- **No painel lateral do servidor, um botão para tirar o modelo da memória, só com o ícone.**
  - O ícone de ejetar (`#i-eject`) fica no cabeçalho, ao lado do fechar.
  - Ele aparece com um modelo carregado e chama a mesma ação da bandeja.
  - Com um pedido em andamento, fica desligado e diz por quê.
  - O painel deixa de ser só de leitura; a página completa continua só lendo.
- **Na barra lateral do Llama Chat, o botão de tema do app:** a lua no claro e o sol no escuro, ao lado de "Configurações", o mesmo do rodapé da barra do app. O tema vale para o app inteiro e fica gravado.

Junto, as correções do Llama Chat da 1.1.2:
- a página rola, com a barra lateral presa no topo;
- "Abrindo o chat…" enquanto ele não desenha;
- os selos de estatística sem a cópia no clique.

![O painel do servidor com o botão de ejetar e a barra do Llama Chat com o botão de tema, no tema claro](evidencias/descarregar-e-tema-claro-20261210.jpg)

![O mesmo no tema escuro](evidencias/descarregar-e-tema-escuro-20261210.jpg)

## Refino: o ícone nítido nos tamanhos pequenos (07/12/2026, 1.0.1)

Pedido do dono: conferir se o ícone ficava pixelizado no app. Conferido no app em demonstração, numa tela em 125%: não havia serrilhado, mas o ícone ficava borrado e o rosto sumia.

- **A causa:** o Tauri monta o ícone da janela e da bandeja com o primeiro quadro do `.ico`, o de 16 px, e o Windows o ampliava para 20 px. Agora a janela pede ao Windows o quadro do tamanho dela (o recurso 32512 do executável, de novo quando muda de monitor), e a bandeja recebe o quadro do `.ico` do tamanho dela (`src/icons.rs`).
- **O recorte (escolha do dono entre quatro opções):** de 16 a 48 px, só a cabeça, sem a lâmpada; de 64 a 256 px, a imagem inteira. O `gen_icon.py` tira a lâmpada e os raios porque são formas soltas da personagem, sem cortar nada dela.
- **Cache do Windows:** a barra de tarefas guarda o ícone pelo caminho do executável. Por cima da 1.0.0, o ícone antigo pode aparecer até o Windows renovar o cache. A captura da barra de tarefas "depois" veio de uma cópia do executável num caminho novo (o vermelho é o botão piscando, porque o app abriu em segundo plano).

![Os quadros do icon.ico: a cabeça de 16 a 48 px e a imagem inteira de 64 a 256 px](evidencias/icone-tamanhos-20261207.png)

![Antes e depois, no app: a barra de título em 20 px e a barra de tarefas em 30 px](evidencias/icone-antes-depois-20261207.png)

## Refino: os ícones de anexar e descarregar (11/12/2026, 1.2.0)

- O menu do Llama Chat mostra “Anexar arquivos” com o ícone de documento. O selo de óculos que acompanhava a opção em modelos com visão foi removido.
- “Descarregar” usa uma seta de ejeção acima de uma base arredondada. O desenho é o mesmo nos três lugares que tiram o modelo da memória: a bandeja, o botão de ejetar do painel do servidor (`#i-eject`, de 10/12) e o seletor de modelos embutido do Llama Chat. Na bandeja, ele acompanha a ação principal do modelo ativo e a ação secundária ao selecionar outro modelo.
- Feito pelo Codex no checkout antigo (`IA_SH_2`) e portado para cá; o painel entrou no porte, para o desenho ser um só.

![Antes e depois de Anexar arquivos e Descarregar, nas prévias com modelos simulados](evidencias/icones-anexar-descarregar-20261211.png)
