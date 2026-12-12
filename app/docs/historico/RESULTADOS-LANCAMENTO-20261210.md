# A verificação de lançamento — 10/12/2026

## O pedido

Depois das rodadas de correção da build (A34 e A35), o dono pediu duas coisas:
- reavaliar essas rodadas com o rigor do início: nota de 0 a 10 por ponto e aceite só com 8 ou mais. Elas tinham sido feitas sem nota e sem subagentes;
- passar o app inteiro a limpo para o lançamento, porque "ele está em um estado bom agora".

Os resultados anteriores estão em:
- [`RESULTADOS-CONFIGURACOES-20261210.md`](RESULTADOS-CONFIGURACOES-20261210.md);
- [`RESULTADOS-CHAT-AGENTE-20261210.md`](RESULTADOS-CHAT-AGENTE-20261210.md);
- [`RESULTADOS-RESTO-20261210.md`](RESULTADOS-RESTO-20261210.md).

## A reavaliação de A34 e A35

| Ponto | Nota | Por quê |
|---|---|---|
| A imagem cobrada como texto, no servidor | 6, depois 9 | A correção tirou o "1,4 milhão de tokens", mas cobrava 4.096 tokens por imagem de qualquer modelo. O Gemma gasta 292 por foto e cerca de 160 por quadro. Um vídeo (8 quadros) custava 32.768 tokens só de imagens e forçava a troca de degrau e a recarga do modelo, o mesmo sintoma que o dono via. Corrigido nesta rodada (L1). |
| As fotos reduzidas no Llama Chat | 8 | Lado maior até 1536 px, o que ficar menor entre JPEG e PNG, com a original guardada na conversa. |
| Os ajustes do Llama Chat gravam sozinhos | 8 | Conferido na prévia. Depois de instalar, o dono seguiu só com problemas visuais. |
| A rolagem sobre os ajustes do Llama Chat | 8 | Conferida na prévia. |
| O título pelo modelo | 7 | A instrução em português e a migração da antiga estão certas, mas o título só foi visto com o servidor de teste (`mock-llm`). Falta vê-lo com um modelo de verdade. |
| A contagem de tokens sem o ícone | 9 | |
| O halo dos botões, o menu da conversa e a opção marcada | 8 | Conferidos na prévia. O dono não voltou a eles depois de instalar. |
| Os nomes curtos no menu de modelos | 8 | A primeira conferência (A33) usou os modelos da demonstração, que já têm nome curto. A A34c corrigiu no app real. |
| O Gemma 4 12B Uncensored no agente | 7 | O manifesto liga as ferramentas antes do teste através do servidor, ao contrário do que a política pede, porque esse teste não roda com elas desligadas. Fecha com o teste depois do deploy. |
| Os modelos sem ferramentas desativados no agente | 8 | O motivo aparece na opção. Faltava o caso de nenhum modelo ter ferramentas (L7). |
| A sonda de ferramentas do Uncensored | 9 | PASS 9/9 com o `edge_contract.py` direto, a 32k. |

**O processo:** as rodadas A34 e A35 foram feitas sem nota e sem subagentes. O rigor agora fica registrado para todas as rodadas, inclusive as de correção.

## Como foi auditado

**Três auditorias só de leitura, em paralelo:**
- o backend em Rust (Sonnet): 8/10;
- a interface (Sonnet): 7/10;
- o pacote, as versões e os guias (Haiku): 6/10.

**Uma passada como usuário, na prévia com a CSP do app:**
- o app como alguém que acabou de instalar, com o armazenamento limpo;
- o início nos dois modos, o menu de modelos, o submenu Motor e as permissões;
- as seis páginas das configurações;
- o painel do servidor, o menu do usuário e a bandeja.

As correções foram de três subagentes, com listas fechadas de arquivos:
- a interface (Sonnet);
- o backend (Sonnet);
- o pacote e os guias (Haiku).

A do servidor (L1) foi de um quarto subagente (Sonnet), no branch do servidor. Cada diff foi revisado antes de entrar.

## O que mudou e as notas

| # | Ponto | Antes | Depois | O que mudou |
|---|---|---|---|---|
| L1 | O custo de imagem no servidor | 6 | 9 | O perfil do modelo ganha o campo opcional `image_tokens`, com o pior caso medido: 320 no Gemma 4 12B QAT e 1.792 nos Qwen 4 35B (1.755 medidos a 1536 px). Sem ele, valem 2.048. Com 16 quadros, o Gemma fica no degrau de 32k já carregado, e há testes para isso. Uma estimativa baixa se corrige sozinha, porque o servidor tenta de novo com a conta real; uma alta recarregava o modelo à toa. Só vale depois do deploy. |
| L2 | A versão e as notas de lançamento | 3 | 9 | O código dizia 1.1.2, que já está publicada, e o fluxo de lançamento recusa uma tag que não bate com o código. Agora é a 1.2.0, com o CHANGELOG numa seção só, por rodada, mais as notas em `docs/releases/app-v1.2.0.md` e a linha nos dois READMEs. |
| L3 | As licenças no instalador | 4 | 9 | O executável embute o Llama Chat (MIT) e o Marked, mas a licença só estava no repositório. Agora o instalador leva as duas na pasta `licencas`, e o `NOTICE` diz onde elas ficam. |
| L4 | Os guias com uma página que saiu | 5 | 9 | "Configurações → Preferências" virou "Geral" no guia de instalação, no de problemas e na instalação do app, nos dois idiomas. |
| L5 | Os dados do instalador | 6 | 9 | Editor, copyright e descrição curta. Antes o Windows mostrava um editor derivado do identificador. |
| L6 | O menu de modelos sem modelos | 5 | 9 | Com o servidor desligado ou a lista vazia, o menu abria vazio, e as setas do teclado quebravam. Agora ele mostra a mesma frase do botão ("Servidor desligado", "Sem modelos disponíveis"). |
| L7 | O agente sem modelo com ferramentas | 5 | 9 | O app escolhia um modelo desativado, e o erro só aparecia depois do envio. Agora o botão diz "Nenhum modelo com ferramentas", e o envio recusa antes, com o motivo. |
| L8 | Os motores que faltam | 6 | 9 | O estado "Indisponível" do submenu Motor nunca era ligado. Agora o diagnóstico manda a lista dos motores que não rodam (`missing`), e o submenu os mostra desativados, com "não instalado · veja Modelos e agentes". Um motor só em outra versão continua usável. |
| L9 | Os pedidos com a janela na bandeja | 4 | 9 | Fechar a janela só a esconde. Um pedido de permissão ou de memória ficava invisível até vencer o prazo (120 s) e ser negado. Agora a janela aparece sem tirar o foco de outro programa (`SW_SHOWNOACTIVATE`) e pisca na barra de tarefas; aberta em segundo plano, só pisca. |
| L10 | A saída e a segunda abertura | 6 | 8 | As sessões de agente fecham juntas, em 10 s no máximo; antes, uma por vez, com até 30 s cada. O backend nasce depois da checagem de instância única, então uma segunda abertura não abre mais os bancos da primeira. Os netos dos motores no Windows ficam registrados (abaixo). |
| L11 | Os avisos repetidos e as consultas escondidas | 6 | 9 | Uma lista de modelos que falha avisa uma vez, não a cada 3 s. Com a janela escondida, o app para de consultar o servidor e o árbitro, e consulta de novo quando ela aparece. |
| L12 | Os textos e os códigos crus | 6 | 9 | Os erros de rede viraram frases curtas em português, sem o texto da biblioteca. Um motivo que o app não conhece aparece como "motivo desconhecido", com o código na dica, no painel, na página e na bandeja. A bandeja diz "teste" ou "estável". Um projeto sem conversas não cita mais o "+" que saiu em 05/12. "Nenhum modelo disponível" diz como iniciar o servidor. |
| L13 | O ajuste de contexto por modelo | 6 | 9 | "Padrão (automático)" e "Automático (até 256k)" faziam a mesma coisa. Fica uma opção só, "Automático (até 256k)". |
| L14 | A bandeja | 6 | 9 | A bandeja segue o "Reduzir movimento" do app, não só o do Windows. Ociosa, diz "Nenhum modelo carregado", como o painel (antes, "Nenhum modelo na memória"). |
| L15 | A pesquisa na web com a interface personalizada | 6 | 9 | O interruptor ficava desligado, sem motivo. Agora a linha some, porque a pesquisa é do Llama Chat. |
| L16 | As falhas fatais caladas | 5 | 8 | Sem a pasta do usuário ou sem o WebView2, o app fechava sem dizer nada, porque o Windows esconde o pânico. Agora mostra uma caixa com a mensagem. |
| L17 | A inicial do nome | 7 | 9 | Um nome que começa com emoji não quebra mais a inicial do avatar. |
| L18 | O Enter no Llama Chat numa instalação nova | 3 | 9 | Achado na passada como usuário, com o armazenamento limpo: o Enter pulava linha em vez de enviar, e o Ctrl+Enter enviava. Sem a preferência gravada, o b12973 desliga o envio com Enter quando inicia numa página estreita, como o Llama Chat carregado escondido na abertura. O aviso do app ("Enviar mensagem com: Enter") só gravava quando o valor mudava e chegava antes disso. Agora o app grava a escolha sempre. O problema vinha de antes desta versão. |

**Fica registrado:**
- **Os netos dos motores no Windows (B-02):** a biblioteca do ACP (`agent-client-protocol` 5.6.1) cria o processo do adaptador por dentro, e no Windows só encerra o filho direto. Se o adaptador não sair sozinho, ou se o app for morto pelo Gerenciador de Tarefas, o CLI que ele abriu pode sobrar. Corrigir pede criar o processo no `crates/engines` e passá-lo à biblioteca, com uma tarefa (Job Object) que encerra a árvore. O caso precisa de um teste com os motores de verdade.
- **O "Sobre você" no chat de quem atualiza:** quem vem da 1.1 passa a mandar o perfil ao chat, porque "Usar no chat" vem ligado. Foi decisão do dono na A31, e a Personalização mostra o interruptor e o tamanho.
- **O caminho do servidor** (`C:\IA\local-ai-v2`) é fixo no app, como diz o guia de instalação.
- **O título pelo modelo e o Uncensored no agente** pedem o app real com o servidor: o primeiro com uma conversa, o segundo depois do deploy.

## A rodada de estabilização

Depois da verificação de lançamento, o dono trouxe uma auditoria externa de oito pontos e pediu a rodada de estabilização: corrigir o que fosse defeito, validar o app nativo, e nada de commit nem de lançamento. A auditoria tinha lido o que estava publicado nos PRs #48 e #49, sem as correções desta rodada.

| # | Ponto da auditoria | Antes | Depois | Causa, correção e evidência |
|---|---|---|---|---|
| E1 | A permissão confirmada antes da resposta | 6 | 9 | **Causa:** o backend descartava o `false` do `Pending::resolve` (o pedido já tinha vencido) e respondia "ok", e a interface dizia "Permitido" no clique. **Correção:** o backend devolve "Esse pedido já tinha vencido…", e a interface só avisa depois da resposta; o cartão some no clique, e um segundo clique não manda outra resposta. **Teste:** `the_backend_refuses_answers_to_unknown_or_expired_requests` (pedido desconhecido, vencido, aceito e repetido, nos dois tipos). A demonstração sempre aceita, então o caminho vencido só tem o teste. |
| E2 | O "desenhado" antes do "pronto" | 7 | 9 | **Causa:** o "desenhado" desligava o relógio de espera mesmo sem o "pronto", e um "pronto" perdido deixava o chat sem tema, sem modelo e sem a saída. **Correção:** o "desenhado" só tira o "Abrindo o chat…" depois do "pronto"; se veio antes, o "pronto" o mostra na hora. **Na tela:** a carga normal e a do "Tentar de novo" terminam em "pronto". A falta do "pronto" depois do "desenhado" não foi reproduzida, porque pede uma página que o segure. |
| E3 | A fragilidade da integração com o llama.cpp | 8 | 8 | **Já controlado:** a interface é uma cópia fixa da b12973, e os 31 trechos traduzidos ou corrigidos têm o teste `every_translation_finds_its_text`, que falha se algum sumir. O `ORIGEM.md` lista o que conferir na troca de versão. O que sobra (os seletores do `llama.js`) pede o teste de navegador (E7). A validação nativa achou um caminho que faltava interceptar (N1). |
| E4 | Os 4.096 tokens por imagem | 6 | 9 | Corrigido em L1, com o custo por modelo medido. Falta medir pelo servidor depois do deploy. |
| E5 | O Uncensored pelo servidor | 7 | — | **Pendente:** o teste direto passou 9/9, mas o ciclo pelo servidor (permissão, execução e retorno) pede o deploy e a GPU, com o "start" do dono. |
| E6 | Os tokens do Ahri e do Pergaminho | — | — | **Não é defeito:** 34 das 55 variáveis do `ahri.css` sobrepõem as do `tokens.css`, pela arquitetura aprovada (o Ahri por cima do Pergaminho). Consolidar sem uma comparação visual automática arrisca a identidade, então fica para depois do E7. |
| E7 | Playwright e regressão visual na CI | — | — | **Lacuna real:** a CI roda os testes em Rust e a sintaxe do JS, e nenhum teste abre a interface num navegador. Fica para o próximo PR, depois do merge da 1.2.0, e pede o OK do dono para baixar o Playwright e o Chromium. |
| E8 | A validação no Tauri e no WebView2 de verdade | — | 9 | Feita no app de demonstração (abaixo). Achou quatro defeitos (N1 a N4), corrigidos e conferidos de novo no app. |

### A validação nativa

**Como:**
- o app de desenvolvimento em demonstração, com `LOCALAPPDATA`, `APPDATA` e o perfil do WebView2 em pastas temporárias, sem tocar no servidor real nem nas pastas do app instalado (conferido pelas datas de modificação);
- o Llama Chat embutido contra o `mock-llm` (`IA_SH_DEMO_CHAT_PORT`);
- a tela pelo controle do computador e a página pelo protocolo de depuração do WebView2, só em `127.0.0.1`;
- a escala da tela em 125%.

**Passou:**
- **Respostas em fluxo:** no Llama Chat e na interface personalizada, com os tokens/s.
- **Enter:** num perfil novo do WebView2, o Enter envia (L18).
- **Rolagem:** a roda sobe pela conversa, a caixa de texto fica presa embaixo, e a seta "ir para o fim" aparece.
- **Tamanho da janela:** arrastando a borda, ela para na largura mínima de 960 px, e tudo cabe.
- **Tema escuro:** vale para a barra de título nativa, o app e o Llama Chat.
- **Teclado:** o Esc fecha; o Ctrl+K começa uma conversa nova, com o cursor na caixa de texto.
- **Janela:** uma segunda abertura do app traz a janela de volta, e a segunda instância sai sozinha.
- **Recuperação:** com o Llama Chat fora do ar, aparecem "O Llama Chat não respondeu." e as duas saídas.
- **Percurso pelas telas** (as seis configurações, os menus, o painel do servidor e os dois modos): nenhuma violação da CSP real e nenhum erro de JavaScript.
- **Pedido com a janela na bandeja (B-01, L9):**
  - a rodada começa à vista, e a janela vai para a bandeja no meio dela;
  - no pedido de permissão, a janela volta, e o primeiro plano continua com o outro programa (o Terminal);
  - a página volta "visível", e a rodada segue.

**Os defeitos que a validação achou:**

| # | Defeito | Antes | Depois | Causa e correção |
|---|---|---|---|---|
| N1 | O Ctrl+, dentro do Llama Chat abria o diálogo "Settings" dele, em inglês | 5 | 9 | O `llama.js` interceptava o botão e a rota `#/settings`, mas não o atalho. Agora o atalho também vai para as configurações do app (Geral). Conferido: nenhum diálogo do Llama Chat, e o balão abre em Geral. |
| N2 | Com a janela na bandeja, a página seguia "visível" | 4 | 9 | O WebView2 não esconde a página quando só a janela some, e as consultas a cada 3 s seguiam; a U-06 da verificação de lançamento só valia no navegador. Agora o app liga e desliga a visibilidade do WebView2 junto com a da janela (`main_window.rs`: mostrar, mostrar sem foco e esconder). Conferido: escondida, a página diz `hidden: true`, com nenhuma consulta em 10 s; de volta, `visible`. |
| N3 | Sem "Tentar de novo" quando o Llama Chat falha | 6 | 9 | A única saída era a interface personalizada ou reabrir o app. Agora há "Tentar de novo" ao lado. Conferido: com o Llama Chat de volta, o botão carrega o chat sem reabrir o app. |
| N4 | A conversa aparecia sob a caixa de texto do Llama Chat | 7 | 9 | O b12973 deixa uma faixa de 16 px sem pintar sob a caixa flutuante. Agora ela tem a cor do fundo, nos dois temas. Conferido numa conversa longa rolada. |

**Limites:**
- **Escala:** só 125%. Mudar a escala é configuração do sistema.
- **Telas estreitas:** a largura mínima de 960 px lógicos impede o layout de celular do Llama Chat, que quebra abaixo de 768 px. Uma tela com menos de 960 px lógicos o mostraria.
- **O cartão de permissão:** a demonstração encerra a rodada logo depois de pedir, então o cartão some. O pedido em si, e a janela que volta, foram conferidos.
- **O fluxo com um modelo de verdade** é do dono.

## Verificação

**O app** (`C:\IA\Local_AI\app`):
- `cargo fmt --all --check` e `cargo clippy --workspace --all-targets -- -D warnings`: limpos;
- `cargo test --workspace`: 591 passaram, nenhum falhou, 2 ignorados (o teste ao vivo e a prévia do Llama Chat); depois da correção do Enter, os 28 testes do Llama Chat passaram de novo; no fim da rodada de estabilização, 592 passaram (mais o das permissões vencidas), nenhum falhou;
- `node --check` em todos os `ui/*.js`, no `llama.js` e no `estado.js`: sem erro;
- os dois `tauri*.json` são JSON válido;
- links dos Markdown: os únicos "quebrados" são os quatro arquivos novos desta rodada, que existem no disco e ainda não estão no git (o verificador lê o `git ls-files`).

**O servidor** (o branch do PR #49):
- `gofmt`, `go vet` e `go test ./...`: limpos;
- `Test-V2Manifest` com o validador do schema recém-compilado: `"valid": true` (20 modelos, 102 testes semânticos);
- `Test-V2ConfigGeneration` e `Test-V2HarnessConfig`, no PowerShell 5.1: sem erro;
- `test_responses_contract.py` e `test_edge_overhead.py`: OK.

**Na prévia, com a CSP do app:** nenhuma violação, com o armazenamento limpo, como numa instalação nova.
- **O início:** tema claro e permissões em Perguntar.
- **O submenu Motor:**
  - Claude Agent e Codex aparecem desativados, com "não instalado · veja Modelos e agentes";
  - depois de "Instalar" no diagnóstico, os três motores voltam a ficar ativos, sem recarregar.
- **O menu de modelos:**
  - sem modelos, mostra "Sem modelos disponíveis", e as setas não quebram;
  - sem modelo com ferramentas, o botão diz "Nenhum modelo com ferramentas".
- **Ajustes por modelo:** um "Automático (até 256k)" só.
- **A bandeja:** diz "teste" e lê o "Reduzir movimento".
- **O Llama Chat embutido, contra o `mock-llm`:**
  - a mensagem vai e a resposta chega;
  - o título vai para o cabeçalho e a conversa, para os Recentes;
  - numa instalação nova, o Enter envia;
  - com "Ctrl + Enter" escolhido, o Enter pula linha e o Ctrl+Enter envia.

**O instalador de teste, gerado no PC** (`Local AI_1.2.0_x64-setup.exe`; o do lançamento sai do fluxo da tag; SHA-256 `5f05f9737b87f20b71351d8ab7f18f9e634f9fbe95821d4653c14cb9422a15ae`):
- versão 1.2.0 e editor Sitr3n01;
- as duas licenças vão para `licencas`, e o desinstalador as remove.

**Não verificado aqui** (pede o app real, a janela de verdade ou o servidor; o roteiro desse teste do dono está em [`TESTE-ANTES-DO-LANCAMENTO.md`](../TESTE-ANTES-DO-LANCAMENTO.md)):
- a janela que aparece sem tirar o foco num pedido com o app na bandeja;
- a instalação por cima da 1.1.x, que guarda os dados: os ganchos do instalador não mudaram;
- o título pelo modelo de verdade e o Uncensored pelo servidor, depois do deploy.
