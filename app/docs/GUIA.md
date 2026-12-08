# Guia do IA_SH_2

Um guia curto de uso e de solução de problemas. A instalação está em [`INSTALACAO.md`](INSTALACAO.md).

## Uso

### Chat
Fale direto com o servidor local. Escolha o modelo no menu de modelos, na parte de baixo do compositor; depois do modelo ficam a velocidade e o anel de contexto (o anel só mostra, não abre nada). Enquanto a resposta não mostra nada novo, uma linha diz o que o servidor faz: carregando o modelo, lendo o contexto, pensando ou na fila. **Esc** cancela.

### Agente
No menu de modelos, o submenu **Motor** troca entre OpenCode, Claude Agent e Codex. O agente trabalha numa pasta e pergunta antes de agir: ele sempre abre no modo que pede permissão, e nada é aprovado sozinho.

Chat e agente nunca rodam juntos: dividem uma vaga só no servidor, numa fila em ordem de chegada.

### Projetos e pasta de trabalho
- Um projeto é uma pasta. **Novo projeto** (Configurações → Projetos) abre o seletor do Windows.
- Na barra lateral, cada projeto abre as conversas dele; o **+** cria uma conversa dentro dele. Uma conversa solta vai para um projeto pelo menu dela (**Mover para projeto**).
- O cartão **Pasta de trabalho** do projeto diz onde o agente das conversas dele trabalha. Sem pasta no projeto, vale a das configurações (Modelos e agentes → Pasta de trabalho do agente).
- No modo agente, o botão da pasta, ao lado do seletor de modo, escolhe o projeto.
- O projeto não entra no prompt: o modelo não vê a descrição dele.

### Memória
Fica só nas configurações: **Personalização → Sobre você** e **Memória** (acesso, memórias salvas e histórico). Fica num SQLite local. Um agente só lê com a sua concessão, **pedida a cada leitura**; erro, tempo esgotado ou resposta errada contam como "negar".

### Painel do servidor e bandeja
- O **painel do servidor** abre e fecha pelo lado direito da janela. O menu do usuário leva à página completa (**Painel do servidor**). Os dois só leem.
- O app fica na **bandeja do Windows**. Um clique abre a janela pequena com a central do servidor: carregar, trocar e descarregar modelos, iniciar e encerrar o servidor e abrir o Claude Desktop. Clique direito: abrir o app, o painel do servidor e **Sair**.
- Fechar a janela principal só a esconde. Para encerrar de verdade, use **Sair** no menu do ícone.

## Problemas

### O diagnóstico
Configurações → **Modelos e agentes**, no topo, em **Diagnóstico** (botão **Conferir de novo**). Ele confere o servidor, as tarefas do Windows, o monitor, as chaves, o Node.js, o OpenCode, os adaptadores do Claude e do Codex, a ponte de memória e a pasta de trabalho. Cada item com problema traz o conserto: um comando para copiar ou um botão. Na abertura, uma linha leva até ele se faltar algo.

### "Não cabe agora"
O servidor recusou carregar o modelo porque a VRAM livre, a RAM ou o commit não bastam naquele momento. A mensagem vem do servidor, com os números e o que fechar (jogos, outro modelo, outro programa pesado). Feche e envie de novo. Se o chat oferece **Tentar com 512k** (ou outro degrau), ele repete a rodada num contexto menor só desta vez. No modo agente não há esse botão: a recusa chega como o erro do motor.

### Servidor parado
O chat avisa e a bandeja mostra **Iniciar o servidor**. Para o app subir o servidor sozinho, ligue **Iniciar o servidor junto** em Preferências. O servidor sobe sem modelo; o modelo carrega na primeira mensagem. Se não sobe, veja o item "Servidor de IA" e o das "Tarefas do Windows" no diagnóstico (o servidor precisa estar instalado em `C:\IA\local-ai-v2`).

### Fila
"Na fila" quer dizer que outro cliente (o Claude Desktop, o Codex, uma rodada de agente) ocupa a vaga. O app mostra quem e a posição, e a rodada começa sozinha quando a vaga libera. Esc tira você da fila. Uma leitura de contexto muito longo (512k a 1M) pode levar de 15 minutos a uma hora: a linha de estado mostra "Lendo o contexto" e o tempo.

### Pasta que sumiu
Se a pasta do projeto ou a do agente foi apagada ou renomeada, o agente não abre e avisa "A pasta de trabalho … não existe mais". Escolha outra: na página do projeto (cartão **Pasta de trabalho**) ou em Modelos e agentes. O item "Pasta de trabalho do agente" do diagnóstico também leva ao seletor. As conversas do projeto continuam; só a pasta muda.

### O Claude ou o Codex não abrem
Veja o diagnóstico: "Node.js" (precisa do 22 ou mais novo) e "Adaptadores do Claude e do Codex" (`%APPDATA%\app.local-ai.desktop\tools`). O comando de conserto instala as versões presas.
