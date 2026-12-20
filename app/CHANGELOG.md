# Changelog

Formato livre, do mais novo para o mais antigo. Datas em dia/mês de 2026.

## Em desenvolvimento

- O app consulta a memória disponível para a janela pedida. Uma pré-carga
  em 32k pode coexistir com uma janela maior disponível. Assim, um erro de
  outro tipo no agente deixa de parecer falta de memória só por causa do
  tamanho da pré-carga. Na recusa, “Tentar com” considera as janelas estáveis
  que o servidor avaliou e continua funcionando com versões anteriores.

## 1.2.0 (12/12)

O primeiro uso de verdade pediu rodadas de correção: o chat, o agente, a barra lateral, as configurações, o servidor e os menus. A última foi a verificação de lançamento, com as notas em `docs/historico/RESULTADOS-LANCAMENTO-20261210.md`.

### A rodada de estabilização

Pedido do dono, a partir de uma auditoria externa de oito pontos, com a validação no app nativo (Tauri e WebView2). As notas estão em `docs/historico/RESULTADOS-LANCAMENTO-20261210.md`.

- **Um pedido de permissão ou de memória só diz "Permitido" depois que o backend aceita.** A resposta a um pedido que já tinha vencido volta como erro ("Esse pedido já tinha vencido: o motor recebeu a recusa."). Antes, a interface dizia "Permitido" com o motor já recusado.
- **O "desenhado" do Llama Chat não encerra mais a espera sem o "pronto":** se o aperto de mão não vier, o chat ainda oferece a saída.
- **Com a janela na bandeja, a página fica escondida de verdade.** O app desliga a visibilidade do WebView2 junto com a da janela (`main_window.rs`). Escondida só a janela, o WebView2 deixava a página "visível", e as consultas ao servidor seguiam a cada 3 s. Agora elas param, e o WebView2 reduz o trabalho até a janela voltar.
- **O Ctrl+, dentro do Llama Chat abre as configurações do app** (Geral), não o diálogo "Settings" do próprio Llama Chat.
- **"Tentar de novo" quando o Llama Chat não responde,** ao lado de "Usar a interface personalizada". Antes, só reabrindo o app.
- **A faixa sob a caixa de texto do Llama Chat tem a cor do fundo:** a conversa rolada não aparece mais por baixo dela.

### A verificação de lançamento

- **Numa instalação nova, o Enter envia no Llama Chat.** Sem a preferência gravada, o b12973 desliga o envio com Enter quando inicia numa página estreita, como o Llama Chat carregado escondido na abertura. O aviso do app ("Enviar mensagem com: Enter") só gravava quando o valor mudava e podia chegar antes disso. Agora o app grava a escolha sempre (`ia-sh/estado.js`). O problema vinha de antes desta versão.
- **Sem modelos, o menu de modelos diz por quê** ("Servidor desligado", "Sem modelos disponíveis") e não quebra mais com as setas do teclado.
- **No Agente, sem nenhum modelo com ferramentas,** o botão diz "Nenhum modelo com ferramentas" e o envio recusa antes de mandar, com o motivo. Antes ele escolhia um modelo que não rodava.
- **O submenu Motor marca os motores que não rodam** ("não instalado · veja Modelos e agentes"), pelo diagnóstico, que agora manda a lista (`missing`) no item dos motores. Um motor só em outra versão continua usável.
- **Um pedido de permissão ou de memória com a janela na bandeja** mostra a janela, sem tirar o foco de outro programa, e pisca na barra de tarefas. Antes ele ficava invisível até vencer o prazo e ser negado.
- **A saída do app não espera uma sessão de agente travada:** as sessões fecham juntas, em 10 s no máximo.
- **Uma segunda abertura do app não abre os bancos da primeira:** o backend nasce depois da checagem de instância única.
- **Sem o WebView2 ou sem a pasta do usuário,** o app mostra uma mensagem em vez de fechar calado.
- **Os erros de rede em português,** sem o texto cru da biblioteca: "o servidor demorou demais para responder", "a resposta chegou incompleta ou ilegível", "a conexão falhou".
- **Uma lista de modelos que falha avisa uma vez,** não a cada 3 s.
- **Com a janela escondida, o app para de consultar o servidor** a cada 2 e 3 s, e consulta de novo quando ela aparece. No WebView2, isso só passou a valer com a rodada de estabilização (acima).
- **A bandeja segue o "Reduzir movimento"** do app e diz "teste" ou "estável" no lugar de "canary" ou "final". Um motivo que o app não conhece aparece como "motivo desconhecido", com o código na dica. Ociosa, ela diz "Nenhum modelo carregado", como o painel.
- **"Pesquisa na web" some com a interface personalizada,** que não a tem.
- **Ajustes por modelo:** um "Automático (até 256k)" só, no lugar de "Padrão (automático)" e "Automático", que faziam a mesma coisa.
- **Textos:** a página de um projeto sem conversas não cita mais o "+" que saiu em 05/12, "Nenhum modelo disponível" diz como iniciar o servidor, e a inicial do nome não quebra um emoji.
- **O instalador leva as licenças** do Llama Chat (llama.cpp, MIT) e do Marked, na pasta `licencas`, e diz o editor (Sitr3n01).
- **Os guias** não citam mais "Configurações → Preferências": agora é Geral.

### Os modelos no agente

- **No Agente, um modelo sem ferramentas no servidor aparece desativado,** com "Ainda sem ferramentas no servidor". O servidor recusa os pedidos dos motores para um modelo sem `function_calling`: escolhê-lo dava erro a cada mensagem. Hoje só o Gemma 4 12B QAT tem as ferramentas ligadas. O gpt-oss 20B e os dois Qwen 4 esperam a qualificação da rodada com GPU. Quando o servidor ligar as ferramentas de um modelo, ele fica disponível sozinho, sem mudar o app.
- **O Gemma 4 12B Uncensored entra no agente, a pedido do dono,** pela mesma regra: até a sonda de ferramentas passar e o servidor ligar o `function_calling` dele, aparece desativado. Uma regra só para esse arquivo; outra variante sem censura continua só no chat.

### O que o teste da build achou

Achados do dono testando a build das três rodadas.

- **Uma foto na conversa não vira mais "1,4 milhão de tokens".** O Llama Chat mandava a imagem como foi anexada, em toda volta, e o servidor media o pedido em bytes. Agora o `llama.js` reduz a imagem antes de enviar: lado maior até 1536 px, como na interface própria, em JPEG ou PNG, o que ficar menor. A conversa guarda a original. A conta certa é do servidor (`server/CHANGELOG.md`): ele passa a contar cada imagem como imagem, mas só vale depois do deploy.
- **Os ajustes do Llama Chat no balão gravam sozinhos,** como o resto das configurações. Antes só o "Salvar os ajustes", no fim de um quadro comprido, gravava, e fechar o balão perdia a mudança: o "Pedir um título ao modelo" não pegava. O botão saiu, e o que estava sendo digitado é gravado ao fechar o balão.
- **A roda do mouse rola o balão também em cima dos ajustes do Llama Chat** (ele prendia a rolagem no próprio quadro).
- **O cabeçalho mostra o título que o modelo dá** depois da primeira resposta, não a primeira linha da mensagem.
- **A instrução do título em português,** pedindo o título no idioma da conversa (antes em inglês, o título de uma conversa em português podia vir em inglês). Quem tinha guardado a padrão antiga passa à nova; uma instrução escrita à mão fica.
- **A opção marcada nos ajustes do Llama Chat aparece marcada** (o b12973 a desenhava como um anel vazio, menor que a desmarcada).
- **A contagem de tokens embaixo da resposta fica só com o número,** sem o ícone "ab".
- **Os botões embaixo da resposta (Copiar, Editar…) sem o sombreado:** no hover, o Llama Chat tirava o fundo deles mas deixava a sombra, um halo cinza em volta de um botão invisível, mais forte no tema escuro. Agora os botões de ícone do Llama Chat não têm sombra nem desfoque, e os da resposta ganham no hover o fundo liso dos botões do app.
- **O menu de modelos mostra o nome curto** ("Gemma 4 12B QAT", não "Gemma 4 12B QAT | UD-Q4_K_XL | 256k context"), o mesmo das telas do servidor, da bandeja e do Llama Chat. Os dois Qwen 4 35B ficam "· IQ3" e "· IQ1". O A33 dizia isso, mas no app real o nome inteiro do servidor vencia o corte.
- **O menu da conversa cabe em português:** a seta de "Mover para um grupo" saía da borda do menu de 192 px fixos. Os menus dessa largura agora crescem até caber o texto.

### O resto do app

A terceira rodada do pedido do dono: o resto do app, com o mesmo rigor. As notas de cada ponto estão em `docs/historico/RESULTADOS-RESTO-20261210.md`.

- **Um nome por modelo em toda parte:** painel, página do servidor, bandeja e menu de modelos usam o nome curto do app. A quantização e o contexto aparecem no detalhe.
- **O painel e a página do servidor em português,** sem "context", "Runtime", "commit" nem "edge". "Lendo o contexto" vale em toda parte. Ocioso, o painel diz que o modelo escolhido carrega no primeiro pedido.
- **Um código só para o servidor** (`ui/servidor-comum.js`), usado pelo painel, pela página e pela bandeja. As contagens saem em milhares (1.100, 12 mil).
- **A bandeja não fica mais presa em "Conectando"** quando o servidor não responde: mostra "Tentar de novo" e "Iniciar o servidor". A página do servidor avisa quando os números estão desatualizados.
- **Menos repetição no servidor:**
  - a lente do painel sem corte;
  - "Cabe" sem repetir a palavra;
  - as habilidades ausentes como "Não tem: …", sem risco;
  - um estado só na bandeja.
- **Teclado:** o Esc com a gaveta do servidor aberta não interrompe mais a resposta. O Ctrl+, abre as configurações. Geral ganhou a seção "Atalhos".
- **Erros na conversa:** uma linha dentro da mensagem quando a resposta para no meio, sem aviso repetido.
- **Um ícone só para tirar o modelo da memória** (11/12): uma seta acima de uma base arredondada, na bandeja ("Descarregar" passa a ter ícone), no botão de ejetar do painel e no seletor de modelos do Llama Chat. "Anexar arquivos", no Llama Chat, não mostra mais o selo de óculos dos modelos com visão.
- **O Controle total pede confirmação** antes de ligar.
- **A interface própria do chat** usa o Markdown do agente e aceita arrastar e soltar anexos (`dragDropEnabled: false` na janela principal). Os anexos agora têm limite de tamanho e um aviso só para os recusados.
- **Avisos em fila**, com a duração pelo tamanho do texto. "Clique" no lugar de "toque".
- **Saiu o código morto:** o seletor de modo escondido desde 05/12 e as regras `[hidden]` locais.

### O chat, o agente e a barra lateral

Pedido do dono, depois das configurações, com os mesmos objetivos. As notas de cada ponto estão em `docs/historico/RESULTADOS-CHAT-AGENTE-20261210.md`.

- **O modelo fica no compositor nos dois modos.** No Chat, o botão saiu do cabeçalho e foi para a barra da caixa de texto do Llama Chat, no mesmo canto do Agente. Ele abre o mesmo menu do app.
- **O menu de modelos diz o que cada um faz** ("Lê imagens · até 256k") e marca o que está carregado.
- **O selo embaixo da resposta do Llama Chat mostra o nome do menu,** não o id do arquivo.
- **O cabeçalho mostra o título da conversa nos dois modos.**
- **As barras laterais têm a mesma forma.** Nas duas: "Nova conversa" com "Ctrl K", "Buscar" e o mesmo rodapé (o nome com o menu do usuário, Configurações e o tema). No Agente, "Buscar" filtra as conversas pelo título. Os nomes cortados mostram o nome inteiro na dica.
- **O início do Agente tem a mesma saudação do Chat,** com a caixa de texto na mesma largura (768 px) e na mesma altura.
- **A barra do app não pisca na abertura do chat.**
- **Um esmaecimento curto embaixo do cabeçalho** substitui o corte seco da conversa.
- **Os menus abrem alinhados ao botão** de qualquer lado da janela, também a partir do Llama Chat.
- **Os ajustes do Llama Chat:** a aba "Agente" virou "Ciclo de ferramentas".
- **O tema do Llama Chat** não fica mais no antigo quando ele aparece pela primeira vez depois de carregar escondido.
- **O Ctrl+K começa uma conversa nova também dentro do Llama Chat** (ele usava o atalho para a busca).

### As configurações

Pedido do dono: conta, personalização e memória estavam redundantes e confusas. O plano, a pesquisa e a nota de cada ponto estão em `docs/historico/RESULTADOS-CONFIGURACOES-20261210.md`.

- **Seis páginas, numa lista só:** Geral, Personalização, Memória, Projetos, Chat e Modelos e agentes. "Conta" (só o apelido) entrou em Personalização, e "Preferências" virou "Geral". Os endereços antigos (`conta`, `preferencias`) abrem a página nova.
- **Um nome só.** "Seu nome", em Personalização, aparece na barra lateral e é como os modelos te chamam. Salvar grava o apelido e o fato `nome` juntos.
- **O "Sobre você" chega ao chat.** Antes, só um agente o lia, com permissão. Agora ele entra no começo da mensagem de sistema do Llama Chat e da interface personalizada, até 4.000 caracteres. A página mostra quanto ocupa e avisa quando passa do limite. O interruptor "Usar no chat" vem ligado (`personalize_chat` no `settings.toml`). O agente segue lendo só com permissão, a cada pedido.
- **O pedido de memória fica preso ao compositor,** como o de ferramenta: "Posso ler o seu perfil?", o motivo, "Ver o que está salvo", "Negar" e "Permitir nesta sessão". As configurações não abrem mais sozinhas no meio da conversa.
- **Os pedidos de ferramenta e de memória saem da tela quando o prazo vence** (`timeoutSecs` nos eventos; 120 s por padrão), com o aviso de que foram negados. Antes, a tela continuava perguntando depois de o corretor negar.
- **Saiu a pré-liberação da memória** ("Liberar para a próxima conversa", com três interruptores que eram uma ação de um clique), na interface e no backend (`request_id` passa a ser obrigatório).
- **Geral:** o tema Claro, Escuro ou Automático (segue o Windows, também na bandeja), junto de Reduzir movimento.
- **Modelos e agentes** sem os seletores de Modelo e de Motor, que repetiam o menu do compositor: Diagnóstico, Agentes e Modelos.
- **O submenu Motor só aparece no modo Agente.**
- **Recentes:** o backend tira as cópias do Llama Chat antes do limite. Quem usava muito o Llama Chat via poucos ou nenhum Recente no Agente.
- **Nos ajustes do Llama Chat,** uma linha na mensagem de sistema diz que o "Sobre você" entra antes dela.
- **A busca das configurações** casa no começo das palavras ("tema" não acha mais o "sistema" do Chat).

## 1.1.2 (10/12)

O que o primeiro uso de verdade mostrou (análise de 10/12) e dois pedidos do dono.

- **O chat volta a rolar.** O `llama.css` prendia a página do Llama Chat em `100dvh` com `overflow: hidden`, mas é a página que rola nele. A conversa maior que a janela ficava cortada, e a rolagem automática levava junto a barra lateral e o compositor. Agora a página rola, a barra lateral fica presa no topo e o compositor embaixo.
- **O Llama Chat não cai mais sozinho na interface personalizada:**
  - Enquanto ele não desenha, o chat mostra "Abrindo o chat…" no lugar da interface do app.
  - Sem resposta em 10 s, o iframe recarrega uma vez. Se nem assim responder, o chat diz "O Llama Chat não respondeu." e oferece "Usar a interface personalizada". Antes, a troca era automática e valia até o app fechar.
  - Um "pronto" que chegue depois ainda vale.
  - Voltar ao início no modo Chat (o Voltar, a bandeja, apagar uma conversa) traz o Llama Chat de volta.
  - O relógio só corre com a janela à vista.
- **Os selos de tokens, tempo e velocidade só mostram.** O clique copiava o texto deles ("456 tokens") em silêncio. Agora os números saem num formato só: "7,0 s", "65,05 tokens/s".
- **A pesquisa na web pelo Exa vem desligada:**
  - liga no interruptor de Configurações → Chat;
  - na 1.1.0 e na 1.1.1 ela vinha ligada sem ninguém escolher, e desliga uma vez, a não ser que o interruptor do app a tenha ligado;
  - com ela desligada, sai também o aviso "não valeu" da primeira mensagem.
- **Tirar o modelo da memória pelo painel do servidor** (pedido do dono): um botão só com o ícone de ejetar, ao lado do fechar. É a mesma ação da bandeja: aparece com um modelo carregado e espera o servidor terminar o que está fazendo. A janela principal ganha só este comando (`server_unload`); carregar, trocar, iniciar e encerrar seguem só da bandeja (`server_action`), e um teste confere isso. O painel deixa de ser só de leitura.
- **O tema do app na barra do Llama Chat** (pedido do dono): o botão da lua ou do sol, ao lado de "Configurações", o mesmo do rodapé da barra do app.

## 1.1.1 (10/12)

Os motores do agente atualizados (PR #42 do Dependabot).

- **As versões presas:** o OpenCode 1.19.6 (era 1.18.4), o adaptador do Claude 0.115.0 (era 0.113.0, com o Agent SDK 0.3.333) e o do Codex 2.13.0 (era 2.12.1; o Codex segue no 0.172.0). O `allowScripts` do `ferramentas/package.json` acompanha a versão nova do OpenCode: sem isso, o npm 11 bloquearia o script de instalação dele e o OpenCode ficaria sem o executável.
- **Quem já tem os motores da 1.1.0:** o diagnóstico mostra "Faltam ou estão em outra versão" e o botão "Instalar" troca os três pelas versões novas.
- **O OpenCode da pasta do app passa a ter a versão conferida,** como os adaptadores. Antes bastava ele existir, e uma atualização só do OpenCode passaria despercebida. Um OpenCode de fora (`IA_SH_OPENCODE` ou o PATH) continua valendo como está.

## 1.1.0 (09/12)

O lançamento do Local AI (pedido do dono, 09/12): o app pronto para quem instala, sem pendências provisórias na tela.

- **Os motores do agente se instalam pelo app:** em Configurações → Modelos e agentes, "Instalar" roda o `npm ci` das versões presas (o OpenCode 1.18.4 e os adaptadores do Claude 0.113.0 e do Codex 2.12.1) na pasta de ferramentas do app, com o hash de cada pacote no lock que o app leva. Precisa do Node.js. O OpenCode instalado assim vem antes do que estiver no PATH; o diagnóstico mostra os três num item só, "Motores do agente".
- **Sem a linha "Faltam N itens" no início:** o diagnóstico fica só nas configurações. Não ter uma pasta padrão deixa de ser pendência: na primeira rodada de agente fora de um projeto, o app pergunta onde o agente trabalha e guarda a resposta como a pasta padrão.
- **O Hermes saiu de vez:** o menu de motores e as configurações não o mostram mais, e o código dele saiu dos motores (ele travava no Windows depois de uma escrita aprovada e nunca ficou ativo). Uma configuração antiga com ele é recusada como motor desconhecido.
- **O nome é Local AI em toda parte:** a bandeja, o painel e a página do servidor deixaram de dizer "IA Local"; a janela se chama só "Local AI".
- **O executável é `local-ai.exe`** (o pacote do Cargo segue `desktop`). O instalador sai com o `tauri-cli` 2.13.0, preso, e o desinstalador desliga a abertura com o Windows e devolve a bandeja antiga do servidor, com o mesmo código da opção desligada (`--desinstalar`). Conversas, memória e motores ficam.
- **Segurança:** o cliente do edge e o do monitor recusam qualquer endereço fora do loopback, para a chave nunca sair da máquina; um teste confere a CSP da janela; a leitura da credencial copia o segredo e libera o buffer do Windows em passos separados. Os testes de motor falham, em vez de pular, com `IA_SH_REQUIRE_ENGINES=1`.
- **Limpeza:** saíram três funções sem uso, duas dependências do `mock-llm`, as regras de papel de modelos que não existem mais (`grug`, `coding-monkey`) e a prévia antiga da interface; os resultados datados foram para `docs/historico/`.

### Também nesta versão: o app e o servidor num repositório só (pedido do dono, 08/12)

- **Local_AI:** o IA_SH_2 entrou no repositório do servidor, renomeado para `Sitr3n01/Local_AI`. O app fica em `app/`, com o histórico inteiro; o servidor, em `server/`. O CI do app roda em `app/`, e as versões do app passam a ter a tag `app-v*` (a 1.0.0 e a 1.0.1 ganharam `app-v1.0.0` e `app-v1.0.1`).
- **A noite de testes** acha o servidor em `server/`, ao lado do app, e só olha a própria pasta para mudanças sem commit.
- **O nome novo: Local AI.** O produto, a janela, a bandeja, o instalador e a opção "Abrir o Local AI com o Windows" mudam de nome; o identificador passa a `app.local-ai.desktop`.
- **As pastas de dados levam o identificador:** `%APPDATA%\app.local-ai.desktop` (configurações, conversas, memória, preferências e `tools`) e `%LOCALAPPDATA%\app.local-ai.desktop` (o WebView2, com as conversas do Llama Chat). Na primeira abertura, o app renomeia as pastas antigas (`%APPDATA%\IA_SH_2` e `%LOCALAPPDATA%\app.ia-sh-2.desktop`) inteiras, sem copiar nada pela metade e sem sobrescrever uma pasta nova. Se o IA_SH_2 antigo estiver aberto, o app avisa e fecha; saia do antigo e abra de novo.
- **A chave `Run`:** o valor passa a `Local AI`; ligar ou desligar a opção apaga o `IA_SH_2` antigo.
- **Ficam como estavam, de propósito:** as variáveis `IA_SH_*`, os ids de provedor que o Codex e o OpenCode gravam nas sessões (`ia-sh-2`) e as chaves de armazenamento da interface, para as sessões e os ajustes salvos continuarem valendo.
- **Quem tem a 1.0.x instalada:** a versão nova instala em outra pasta (`Local AI`); desinstale a antiga depois de conferir que as conversas e a memória apareceram.
- **O painel do servidor mostra os números de memória (corrigido, 09/12):** o backend mandava os campos em GiB e MiB com o nome do `camelCase` (`requiredPhysicalGib`, `vramUsedMib`), e a interface lê `requiredPhysicalGiB` e `vramUsedMiB`. Por isso o cartão de VRAM e a memória compartilhada sumiam do painel, da página completa e da bandeja, e os cartões dos modelos diziam "pede – GiB · há – livres". Os 15 campos saem agora com o nome que a interface lê, e um teste confere cada um contra `ui/servidor.js`, `ui/servidor-pagina.js` e `ui/bandeja.js`.

## 1.0.1 (07/12)

O ícone nítido nos tamanhos pequenos (pedido do dono, 07/12).

- **De 16 a 48 px, só a cabeça:** a barra de título, a bandeja e a barra de tarefas mostram a cabeça da imagem, sem a lâmpada (escolha do dono entre quatro recortes). De 64 a 256 px (Alt+Tab, instalador, Explorer) fica a imagem inteira. O `gen_icon.py` tira a lâmpada e os raios pelas formas soltas da imagem e gera os dois grupos de quadros.
- **O tamanho exato da escala:** o Tauri montava o ícone da janela e da bandeja com o primeiro quadro do `.ico`, o de 16 px, e o Windows o ampliava para 20 px numa tela em 125%. Agora a janela pede ao Windows o quadro do tamanho dela, direto do recurso do executável, e de novo quando muda de monitor; a bandeja recebe o quadro do `.ico` do tamanho dela (`src/icons.rs`, com testes).
- **Cache de ícones do Windows:** quem atualiza por cima da 1.0.0 pode ver o ícone antigo na barra de tarefas até o Windows renovar o cache (reiniciar resolve).

## 1.0.0 (07/12)

Primeira versão pública, no GitHub (`Sitr3n01/IA_SH_2`), com o instalador NSIS na release. O dono decidiu em 07/12 publicar esta versão como a final por agora. A rodada do Qwen 4 fica para a noite, com o OK dele.

### Novidades
- **Ícone novo** (escolhido pelo dono em 07/12): `apps/desktop/icons/origem.png`. O `gen_icon.py` gera dele o `icon.png` (256) e o `icon.ico` (16 a 256), que valem para o executável, o instalador, a janela e a bandeja.
- **Respostas do agente formatadas** (07/12): títulos, listas, código e destaques pelo Marked 18.3.0, montados como elementos DOM. HTML recebido aparece como texto, e o botão Copiar usa o Markdown original.
- **Revisão da interface (06/12):** Ctrl + Enter vale no Llama Chat, a busca dele sombreia o app inteiro até fechar, e o resto do Llama Chat fica em português.
- **Repositório público:** README em inglês e em português, licença Apache-2.0 (`LICENSE`) e `NOTICE` com as partes de terceiros (Llama Chat e Marked, MIT). O ícone fica fora da licença.

### Correções
- **"Tentar com" vazio:** quando o servidor diz que o modelo cabe sem nomear o degrau, a recusa oferece o teto automático do perfil.
- **Codex e o título da sessão:** o app define o título logo depois de abrir a sessão, então o `codex-acp` não pede mais o título a um modelo que o servidor não conhece (os 404 de `/v1/responses`). O Claude também deixa de gastar uma chamada com o título.

### Validação
- **Rodada ao vivo de 07/12** (Gemma 4 12B QAT, servidor `fc23428` com degraus): chat 4/4, agente nos três motores com 0 falhas e 0 falhas de segurança (3 inconclusivos do Codex, em que o modelo não tentou escrever). Veja [`docs/historico/RESULTADOS-FASE-3.md`](docs/historico/RESULTADOS-FASE-3.md).
- **Qwen 4 35B-A3B:** ainda não medido. O runtime oficial b12973 não enxerga a GPU; a rodada pela mix b13042 espera o OK do dono.

### Mudanças de versão
- `tauri.conf.json`: 1.0.0-rc.1 → 1.0.0. Os crates (`version.workspace`) passam de 0.1.0 a 1.0.0, e a licença do workspace de `UNLICENSED` a `Apache-2.0`.

## 1.0.0-rc.1 (04/12)

Primeira versão candidata: o IA_SH_2 como a frente do IA Local, pronto para instalar no PC do dono.
Ainda falta a conferência no app Tauri real (feita pelo dono).

### Novidades
- **Instalação e atualização:** `scripts/atualizar.ps1` compila, instala em `%LOCALAPPDATA%\Programs\IA_SH_2` e guarda a versão anterior para voltar (`-Voltar`). O instalador NSIS por usuário está preparado (`scripts/instalador.ps1`, `apps/desktop/tauri.installer.conf.json`) e espera o `tauri-cli` e o NSIS. Veja [`docs/INSTALACAO.md`](docs/INSTALACAO.md).
- **Guia de uso:** [`docs/GUIA.md`](docs/GUIA.md).
- **Diagnóstico** (Configurações → Modelos e agentes): nove itens (servidor, tarefas, monitor, chaves, Node, OpenCode, adaptadores, ponte e pasta de trabalho), cada um com o conserto. Uma linha leva até ele na abertura, se faltar algo.
- **Início com o Windows:** o app abre na bandeja, sem janela, e, se o dono quiser, sobe o servidor junto (sem carregar modelo). A bandeja antiga do servidor (`cia-tray`) deixa de abrir sozinha.
- **O app sobe o monitor** do servidor, sem janela, num job que fecha com ele.
- **Linha de estado na resposta:** carregando o modelo (com a porcentagem), lendo o contexto, pensando e na fila, no lugar dos três pontos.
- **"Não cabe agora":** a recusa do edge chega com o texto, os números e o que fechar, no chat e na bandeja. "Tentar com 512k" repete a rodada num degrau que cabe.
- **Pasta de trabalho por projeto:** o agente das conversas do projeto trabalha na pasta dele; sem pasta, vale a das configurações.
- **Projetos:** cada projeto abre as conversas dele na barra lateral; a conversa nasce no projeto ou é movida pelo menu dela. O projeto não entra no prompt.
- **Bandeja do Windows com a central do servidor:** carrega, troca e descarrega modelos, inicia e encerra o servidor, abre o Claude Desktop. Fechar a janela deixa o app na bandeja; só há uma instância.
- **Adaptadores com versão presa:** `ferramentas/package.json` e o lock (`claude-agent-acp` 0.113.0 e `codex-acp` 2.12.1), instalados por `scripts/instalar-ferramentas.ps1` (`npm ci`).
- **Roster novo:** Gemma 4 12B QAT, Qwen 4 35B-A3B e gpt-oss 20B; saem os Qwen 3.x, o Inkling e o Gemma 26B (`modelos.toml`, textos e demonstração).
- **Permissões do agente** (à direita da pasta): Perguntar (o padrão), Aceitar edições, Planejar e Controle total, traduzidas para o modo de cada motor. O pedido de permissão fica preso ao compositor, acima da caixa de texto.
- **Barra lateral:** as conversas não têm mais o ícone de raio; a que está respondendo mostra três pontos animados à direita do nome.
- **Menos texto:** saem as descrições repetidas (modelos no menu, rodapés, cabeçalho do agente, linhas de Conta).
- **Catálogo de modelos do Codex** na casa isolada: some o aviso "Model metadata … not found".
- **Instalador NSIS por usuário:** `scripts/instalador.ps1 -BaixarNsis` gera `IA_SH_2_1.0.0-rc.1_x64-setup.exe` (cerca de 6,6 MiB).
- **O chat é o Llama Chat (05/12):** um seletor Chat | Agente no cabeçalho, como o do Claude Desktop, troca de interface. O chat é a interface do llama.cpp, servida pelo app e ligada ao servidor local pelo mesmo caminho do app (a vaga única, a chave e as preferências do modelo), com pesquisa na web pelo Exa e sem a logo do llama. Cada interface tem a sua barra lateral. As conversas do Llama Chat ficam também no `conversas.db`, sem aparecer nos Recentes do app. A interface de chat do app fica em Preferências → Chat, como "Personalizada".
- **O chat sem cara de app embutido (05/12):** o Llama Chat ocupa a janela toda, sem moldura, com a barra lateral como a do app e o seletor Chat | Agente no mesmo lugar dos dois lados. As cores, a fonte, o compositor e o balão são os do Ahri, e a interface fala português. O modelo e o esforço ficam só no menu do app. O seletor Chat | Agente fica no alto da barra lateral, e a interface, a pesquisa na web e os ajustes do chat ficam em Configurações → Chat, no mesmo balão do resto. A recusa por memória chega como "Não cabe agora."
- **QA do Llama Chat (05/12):** a sidebar deixa de fugir do clique ou ficar encoberta pelo seletor. Salvar ajustes preserva o rascunho e a escolha da pesquisa na web. Ajustes com fundo integrado, descrições em português, abas com foco e rolagem preservados e redução de movimento dentro do chat. Sem resposta da interface, o app volta à personalizada. Conferido no navegador e no Tauri em demonstração com o mock.
- **Llama Chat: o que faltava (06/12):**
  - na recusa por memória, a janela de erro oferece "Tentar com <degrau>", como o chat do app;
  - o cabeçalho diz "Ampliando o contexto para…" quando o servidor sobe o degrau;
  - a aba Amostragem mostra os padrões do modelo;
  - "Pular o raciocínio" volta quando o servidor oferecer o recurso;
  - o resto da interface fica em português, e o âmbar e o vermelho dela passam a seguir as cores do app;
  - o Codex deixa de buscar plugins na internet a cada sessão.
- **Llama Chat: linha de estado e só o que funciona (05/12):** durante um pedido do chat, o cabeçalho diz "Na fila", "Carregando o modelo" ou "Lendo o contexto", como no chat do app. A pesquisa na web avisa quando o modelo de chat não usa ferramentas, em Configurações → Chat e uma vez na conversa. Saem da vista o "Pular o raciocínio" (o servidor ainda não tem a rota), a parte Voz, o microfone e os ajustes das @-menções a arquivos. Sai também o "Compartilhar", que publicava a conversa no Hugging Face. Na aba Amostragem, somem os seis campos que o app manda por cima (temperatura, Top K, Top P, Min P, repetição e presença), com uma linha que aponta para Modelos e agentes. Os menus da barra lateral, as janelas de mensagem, Importar e exportar e as mensagens de erro ficam em português. Veja [a análise](docs/historico/ANALISE-LLAMA-CHAT-20261205.md).
- **Sidebar e efeitos (05/12, segundo refino):** abrir/recolher e Chat | Agente ficam nas mesmas posições em todos os estados. A abertura é compartilhada e lembrada entre modos. Novos SVGs e indicador deslizante; só o conteúdo entra na troca de modo. Sombras e vidro dos compositores unificados, sem halo extra nem sombra larga nas colunas fixas. Trocas rápidas não deixam a navegação anterior sobrescrever o modo escolhido nem perdem o clique após mudar o tema.
- **Fotos e vídeos no chat (05/12):** o + do compositor anexa fotos e vídeos, e colar uma imagem também anexa. A foto é reduzida, e o vídeo vira até 8 quadros. Os anexos vão só para um modelo que o servidor diz que lê imagens, ficam guardados na conversa e aparecem como miniaturas no balão. Os projetos na barra lateral não têm mais o +.

### Correções
- O erro do Codex deixa de aparecer como resposta: vira erro e não é gravado.
- A chave do Claude passa como Bearer, o Codex roda sem busca na web e as sessões de agente paradas há 15 min são fechadas (rodada real de 03/12).

### Mudanças de versão
- `tauri.conf.json`: 0.1.0 → 1.0.0-rc.1. A versão do crate (`version.workspace` no `Cargo.toml` da raiz) segue em 0.1.0 até a 1.0.0.

## Antes (28/11 a 03/12)

- **28/11:** interface Ahri (design definitivo), memória pessoal com concessão a cada leitura, conversas guardadas e design dentro do app.
- **29/11:** painel do servidor com velocidade e anel de contexto; perfis por modelo (contexto adaptável); barra de título do Windows no tema; Memória e Projetos nas configurações; o app na bandeja do Windows.
- **30/11:** roteiro dos testes com modelos reais e teste ao vivo (`#[ignore]`, só com `IA_SH_LIVE=1`, rodado pelo dono).
- **03/12:** primeira rodada real contra o servidor instalado; conversas ligadas aos projetos; fechar a janela deixa o app na bandeja.
