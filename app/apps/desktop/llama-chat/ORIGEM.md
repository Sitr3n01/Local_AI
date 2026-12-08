# Llama Chat no Local AI

A interface de chat do app é o **Llama Chat**, a interface web do `llama-server` (projeto
[llama.cpp](https://github.com/ggml-org/llama.cpp), licença MIT, veja `LICENSE`). O dono decidiu
usá-la como o modo chat em 05/12; a interface própria do app ficou como "Interface personalizada".

## De onde veio
- **Versão:** a do runtime oficial `b12973` (`C:\IA\runtimes\llama.cpp\b12973-rocm-10.0`,
  `build_info` `b12973-59b716523`, `_app/version.json` `1796340525191`).
- **Como:** copiada em 05/12 do `llama-server.exe` desse runtime, que serve a interface embutida.
  O script seguiu as referências a partir do `index.html` (módulos, CSS, fontes e ícones). Ficaram
  de fora só as imagens de abertura do iPhone (`apple-splash-*`), que uma janela embutida não usa.
- **Arquivos:** `b12973/`, sem nenhuma mudança no disco. O que o app acrescenta fica em `ia-sh/`
  e entra pelo `index.html` servido: a logo trocada, a moldura e as cores do app (`llama.css`), o
  tema, a borda da barra lateral, os ajustes e a cópia das conversas (`llama.js`). O tema Ahri
  (`/ia-sh/ahri-tema.css`) sai do `ui/ahri.css` no build. Os textos em português entram na hora
  de servir os módulos (a tabela `TRANSLATIONS` em `src/real/chat_ui.rs`).

## Como o app usa
O backend sobe um servidor local em `127.0.0.1:18120` (`IA_SH_CHAT_PORT` muda a porta) que:
- serve estes arquivos, com `ia-sh/llama.css` e `ia-sh/llama.js` no `index.html`;
- responde o `/props` com o modelo de chat escolhido no app: `default_generation_settings.params`
  leva os padrões de amostragem do perfil dele (os do modo chat, ou os do raciocínio desligado, com o
  que o dono escolheu por cima) e `max_tokens`; com o `/v1/models/{id}/props` do edge (modelo
  carregado), os campos reais do llama-server (template, `chat_template_caps`, `bos_token`...) vêm por
  baixo e o que é do app vale por cima (janela do degrau, os seis campos de amostragem, os
  `endpoint_*`, o caminho do modelo nunca aparece). Uma consulta ao edge por vez, guardada por 10 s
  (cada leitura de um modelo rodando renova o TTL dele no llama-swap); 404, 409 ou erro: segue sem
  esses campos. O campo `ia_sh.pularRaciocinio` diz se o modelo aceita o "Pular o raciocínio";
- repassa o `/v1/chat/completions` ao edge com a chave do Gerenciador de Credenciais, na vaga única
  da GPU (o árbitro), com o contexto e a amostragem das preferências do modelo;
- grava a cópia das conversas no `conversas.db` (`POST /ia-sh/conversas`). Elas ficam na barra lateral do Llama Chat; os Recentes do app não as mostram;
- diz o que o pedido em andamento espera (`GET /ia-sh/estado`: a fila do app, a linha de estado do
  servidor, no formato do `ChatEvent::Status`, `contexto` com o degrau que o servidor sobe para o
  pedido (`gate.reloading` com `grow` ou `retry-grow`, ou o cabeçalho `X-CIA-Context-Event` da
  resposta, até o texto chegar) e `pularRaciocinio`). O `llama.js` observa os `POST /v1/chat/completions`
  da página (embrulha o `fetch`), pergunta a cada segundo enquanto há pedido e conta à janela do
  app, que mostra no cabeçalho;
- avisa, no cabeçalho `x-ia-sh-sem-ferramentas` da resposta, que as ferramentas saíram do pedido
  (o modelo não usa `function_calling`); o `llama.js` avisa o dono uma vez por modelo se a
  pesquisa na web estiver ligada.

- roteia `POST /v1/chat/completions/control` ao edge (o "Pular o raciocínio", `{"action":"reasoning_end"}`),
  com o modelo de chat do app, sem pedir a vaga e só enquanto há uma resposta do Llama Chat em
  andamento (senão 409). Só vale para um modelo com `capabilities.reasoning_control` (senão 404, sem
  chamar o edge). O botão fica escondido (`llama.css`) até o `llama.js` marcar
  `html[data-ia-sh-pular-raciocinio]`, o que ele faz pelo `ia_sh.pularRaciocinio` do `/props` e pelo
  `pularRaciocinio` do `/ia-sh/estado`: com o edge antigo, nunca aparece. O pedido de chat do Llama
  Chat leva `reasoning_control: true` no corpo e o app o repassa como veio;
- numa recusa por memória, devolve o 503 com "Não cabe agora." e o texto do edge e, quando algum
  degrau cabe, o cabeçalho `x-ia-sh-tentar-com: <degrau>`. O `llama.js` põe o botão "Tentar com
  <degrau>" no diálogo de erro do Llama Chat: o clique fecha o diálogo e aciona o "Gerar de novo"
  dele, e só esse pedido leva `x-ia-sh-degrau: <degrau>` (o `chat_ui.rs` o aplica por cima do degrau
  guardado e não grava nada; só vale um nome de degrau, como `32k`).

O que não funciona aqui fica fora da vista (05/12, `docs/ANALISE-LLAMA-CHAT-20261205.md`): a parte Voz dos
ajustes e o microfone (sem áudio no servidor) e os ajustes das @-menções a arquivos (sem
`--tools`; o aviso do @ foi traduzido). O "Compartilhar", que publica a conversa num dataset do
Hugging Face, saiu por decisão do dono: o `MODULE_PATCHES` tira o botão e os itens de menu e faz o
diálogo nunca abrir. Na aba Amostragem, os seis campos que o app manda por cima (`apply=override`:
temperatura, Top K, Top P, Min P, repetição e presença) também saem, com uma linha que aponta para
Modelos e agentes (decisão do dono, 05/12).

Uma segunda cópia, com `?ajustes=1`, fica dentro de Configurações → Chat: só as opções de uma parte dos ajustes por vez (as partes viram abas do app).

O `ia-sh/estado.js` importa os stores da versão b12973 para reler ajustes e modelo sem recarregar a conversa: isso preserva rascunhos e respostas em andamento. As descrições dos ajustes vêm de `ia-sh/traducoes.json`, aplicadas pelo servidor a trechos completos dos módulos. O `MODULE_PATCHES` em `chat_ui.rs` também ajusta o salvamento do formulário: relê o estado atual e aplica só o que o usuário editou, para não desfazer a pesquisa alterada pela janela do app.

A janela do app também controla a abertura da barra lateral, pelo store de navegação: o endereço inicial leva `barra=aberta|recolhida`, e a mensagem `barra-definir` mantém a preferência única de Chat e Agente. O botão e o seletor são elementos persistentes da janela, sem mudar de pai ou posição. A barra nativa do Llama Chat não abre pelo hover nem impõe o estado ao redimensionar/navegar. A mensagem `apresentar` anima só a lista e a conversa, respeitando a redução de movimento.

A porta é fixa porque o Llama Chat guarda as conversas no navegador (IndexedDB), e o navegador
separa os dados por endereço: outra porta seria outro Llama Chat, sem as conversas.

## Para atualizar
1. Suba um `llama-server` da versão nova (com o OK do dono, porque usa a GPU).
2. Copie a interface com o script da passagem de 05/12 (segue as referências do `index.html`;
   as fontes vêm de `url(...)` no CSS e pedem `Accept-Encoding: gzip`).
3. Troque a pasta `b12973/` pela nova e rode `cargo test -p desktop chat_ui`. O teste
   `every_translation_finds_its_text` diz quais textos da tabela sumiram (os nomes dos módulos
   mudam a cada versão), incluindo as traduções dos ajustes e os trechos de `MODULE_PATCHES`.
   Confira os exports usados por `estado.js` (`Vt`: ajustes; `Wt`: propriedades do servidor; `mt`: navegação/barra lateral),
   o salvamento concorrente de ajustes e o rascunho. Confira também a logo (o SVG `viewBox="0 0 600 600"`), as classes que o
   `llama.css` usa (`sidebar-surface`, `chat-form-surface`, `chat-message-user-bubble`,
   `pt-(--page-top)`), o `title` do botão "Pular o raciocínio" (o `llama.css` o esconde pelo título), o diálogo de erro (`[role="alertdialog"]`, `p.font-medium`, `[data-slot="alert-dialog-footer"]` e o `aria-label` "Gerar de novo", que o `llama.js` usa no "Tentar com"), o `completionId`/`model` que ele manda no controle, o `reasoning_control: true` no corpo do chat, os ids dos ajustes que o `llama.js`
   esconde (inclusive `SAMPLING_FROM_APP`, que segue o `sampling_header` do app) e as rotas que o app responde (`/props`, `/v1/streams/lookup`, `/tools`,
   `/ia-sh/estado`, `/v1/chat/completions/control`). Confira também se a página ainda chama `./v1/chat/completions` pelo `fetch`.
