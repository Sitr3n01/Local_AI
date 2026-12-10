# Usar o Local AI

*[English](USE.md)*

## Chat e Agente

O seletor no canto superior esquerdo troca entre **Chat** e **Agente**. Os dois nunca rodam juntos: o servidor tem uma GPU e uma vaga de inferência, então um pedido espera numa fila por ordem de chegada enquanto outro roda, e a linha de estado embaixo da resposta avisa (**Na fila**).

### Chat

O chat é o Llama Chat, a interface web do `llama-server`, dentro do app. Escolha o modelo no menu ao lado da caixa de texto; o padrão é o Gemma 4 12B QAT.

- **Fotos e vídeos:** o **+** à esquerda da caixa anexa, para um modelo que lê imagens (o Gemma 4 12B QAT e os dois arquivos do Qwen 4). O app reduz a foto e tira até oito quadros do vídeo.
- **Esforço do raciocínio:** no menu de modelos, para os modelos que pensam.
- **Pesquisa na web:** passa pelo Exa. Fica desligada até você ligar em **Configurações → Chat**, e só funciona com um modelo que usa ferramentas.
- **Personalização:** o que você escreve em **Configurações → Personalização** (seu nome, o que você faz, como prefere as respostas e outros fatos) entra no começo de cada conversa do chat, antes da mensagem de sistema do Llama Chat, e vai só para o modelo local. O interruptor **Usar no chat**, na mesma página, desliga.
- **Tema:** em **Configurações → Geral**: claro, escuro ou automático (segue o Windows). O botão da lua ou do sol, embaixo da barra lateral, troca direto entre claro e escuro.

### Agente

Um agente trabalha numa pasta do seu computador com um de três motores: **OpenCode**, **Claude Agent** ou **Codex**, escolhido no menu de modelos, em **Motor**. Eles se instalam em **Configurações → Modelos e agentes** (veja [Instalar](INSTALL.pt-BR.md#o-app)).

- **Onde trabalha:** o primeiro botão embaixo da caixa de texto. Uma conversa dentro de um projeto trabalha na pasta do projeto; fora de um projeto, na pasta padrão. Na primeira vez sem nenhuma, o app pergunta.
- **O que pode fazer:** o botão seguinte define as permissões da conversa:
  - **Perguntar** (o padrão): pede antes de editar um arquivo ou rodar um comando;
  - **Aceitar edições:** edita os arquivos da pasta sem perguntar, e os comandos ainda perguntam;
  - **Planejar:** só lê e propõe;
  - **Controle total:** edita e roda comandos sem perguntar, também fora da pasta e com internet, e pode ler a sua memória sem pedir. Use só numa pasta que qualquer um poderia mudar.

  Se o motor não conseguir cumprir o modo escolhido, a rodada falha em vez de seguir com mais liberdade.
- **Pedidos de permissão:** aparecem acima da caixa de texto: **Permitir uma vez**, **Permitir nesta sessão** ou **Negar**.
- **Pedidos de memória:** quando o agente quer ler o seu perfil, os seus projetos ou as suas memórias, o pedido aparece no mesmo lugar, com o motivo: **Permitir nesta sessão** ou **Negar**, e **Ver o que está salvo** para conferir antes. Sem resposta em 2 minutos, o pedido é negado e sai da tela.

## Memória e projetos

- **Personalização e memória:** o que você conta sobre você (**Configurações → Personalização**), as memórias salvas (**Configurações → Memória**) e a descrição dos projetos ficam num banco local.
  - **No chat:** entra só a Personalização, se **Usar no chat** estiver ligado.
  - **No agente:** nada entra sozinho. O agente pede cada leitura na conversa e só lê com a sua permissão (menos no **Controle total**). Toda leitura fica no **Histórico de acesso**, em **Configurações → Memória**. Tempo esgotado, erro ou token errado contam como recusa.
- **Projetos:** um projeto é uma pasta do seu computador (**Novo projeto** abre o seletor de pastas). As conversas que nascem num projeto aparecem embaixo dele na barra lateral; **Recentes** tem as que não têm projeto. **Buscar**, no alto da barra, filtra as conversas pelo título.

## Modelos e contexto

| Modelo | Para quê |
|---|---|
| **Gemma 4 12B QAT** (o padrão) | Chat e agente; imagens; até 256k de contexto, e 512k como degrau experimental |
| **Qwen 4 35B-A3B UD-IQ3_XXS** | Contexto longo com mais qualidade, até 512k; imagens |
| **Qwen 4 35B-A3B UD-IQ1_M** | Contexto longo, mais rápido; o único degrau de 1M (experimental) |
| **gpt-oss 20B** | Uma alternativa com raciocínio, até 256k (experimental) |

O servidor escolhe o menor **degrau de contexto** que cabe na conversa e sobe conforme ela cresce; o anel ao lado do modelo mostra o quanto a janela está cheia. Uma leitura longa leva tempo: centenas de milhares de tokens podem levar muitos minutos, e a linha de estado mostra **Lendo o contexto** com o tempo. Esc cancela.

Se um degrau não cabe na memória livre agora, o servidor recusa em vez de deixar o computador inteiro lento: a resposta mostra **Não cabe agora**, os números do servidor e um botão para tentar de novo num degrau que cabe.

## A bandeja e o painel do servidor

- **O ícone na bandeja** abre uma janela pequena com o servidor: o modelo carregado, o uso de memória, carregar, trocar ou descarregar um modelo, iniciar ou encerrar o servidor. Fechar a janela principal deixa o app na bandeja; **Sair**, no menu do ícone, fecha.
- **O painel do servidor** (o botão no canto superior direito) mostra o modelo, a velocidade, o contexto, a GPU, a VRAM, a RAM, a temperatura e a potência, com uma página completa para os detalhes. O botão de ejetar, no alto do painel, tira da memória o modelo carregado; com um pedido em andamento, ele espera.

## Outros clientes

O servidor fala as APIs da OpenAI e da Anthropic em `http://127.0.0.1:18090`, então o Codex, o OpenCode, o Claude Desktop e outros harnesses podem usá-lo direto, com as próprias chaves. O [README do servidor](../../server/README.md) e o [Claude Desktop](../../server/docs/CLAUDE_DESKTOP.md) (em inglês) explicam como.

Se algo der errado: [Problemas comuns](TROUBLESHOOTING.pt-BR.md).
