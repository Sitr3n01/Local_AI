# Llama Chat: QA de usabilidade em 05/12/2026

Continuação da integração A28, após o trabalho do Claude. Conferência por controles de interface no navegador e no Tauri/WebView2, usando somente o `mock-llm`. Não houve acesso ao servidor de inferência, ao monitor real ou à GPU. Sem commit, push ou instalação de uma nova versão pública.

## Problemas reproduzidos e corrigidos

1. **A sidebar ficava invisível e seu botão era encoberto.** O estilo de abertura também se aplicava ao hover: o próprio botão mudava de lugar durante o clique. O cabeçalho media esse botão e confundia a prévia com a abertura fixada. Agora o estado vem de `aside.is-expanded`, observado explicitamente; o botão só troca de lado na abertura fixada. A imagem enviada pelo dono confirmou o problema na janela Tauri. Após a correção, ciclos de abrir, recolher e reabrir passaram no navegador e na janela nativa.
2. **Salvar um ajuste apagava o rascunho.** Reproduzido escrevendo sem enviar, salvando uma opção e fechando o balão: o iframe recarregava e perdia o texto. A ponte `estado.js` agora relê os stores da versão b12973 sem desmontar o editor. O mesmo rascunho foi preservado e enviado depois da correção.
3. **Salvar outro ajuste religava a pesquisa na web.** O formulário tinha uma cópia antiga de toda a configuração. Agora ele relê o estado compartilhado e aplica somente os campos editados. Desligar e ligar a pesquisa, editar outra opção e salvar preservaram a escolha nos dois sentidos.
4. **Um botão de sidebar aparecia sobre os campos dos ajustes.** Era o controle móvel do Llama Chat, porque o iframe dos ajustes tem largura menor que a janela. Ele fica escondido somente na cópia `?ajustes=1`.
5. **Os ajustes pareciam outro aplicativo.** Removido o fundo opaco interno, traduzidos 167 trechos de rótulos/descrições e escondidos controles do roteador e do seletor de modelos interno que não se aplicam aqui. Os prompts padrão do fornecedor foram preservados.
6. **A troca de abas deslocava a rolagem e substituía o botão focado.** As abas existentes são reaproveitadas; a rolagem é preservada durante o ajuste de altura do iframe. O foco permaneceu em Exibição, com a aba visível, na janela mínima de 960 × 640.
7. **Reduzir movimento não chegava ao iframe.** A preferência do aplicativo e a do sistema são repassadas aos dois documentos, que desativam transições e animações.
8. **Uma porta sem serviço deixava a janela vazia.** Sem o aperto de mão inicial em 10 segundos, o app mostra a interface personalizada com um aviso. O estado da conexão é separado da atualização de um ajuste, para esta não disparar a recuperação por engano.

## Fluxos conferidos

| Fluxo | Resultado e ambiente |
|---|---|
| Abrir, recolher e reabrir a sidebar repetidamente | Passou no navegador e no Tauri |
| Botão visível após recolher; seletor e modelo alinhados | Passou nos dois ambientes |
| Chat → Agente → Chat | Passou no navegador, com uma sidebar por interface |
| Temas claro e escuro | Inspeção visual no navegador; tema claro também no Tauri |
| Janela mínima de 960 × 640 | Sem rolagem horizontal; configurações e abas acessíveis |
| Abrir Configurações pela sidebar do Llama Chat | Abriu o balão do app em Chat |
| Salvar ajuste e fechar com um rascunho | Texto preservado; depois enviado com sucesso |
| Pesquisa desligada + outra edição + salvar | Permaneceu desligada ao reabrir |
| Pesquisa ligada + outra edição + salvar | Permaneceu ligada ao reabrir |
| Alternar Geral/Exibição/Amostragem/Avançado | Rótulos, foco e rolagem conferidos; sem sidebar interna |
| Reduzir movimento | `data-reduce-motion=true` confirmado dentro do chat |
| Painel do servidor ao lado do chat | Aberto/fechado na prévia; dados demonstrativos |
| Porta sem serviço | Recuperação para a interface personalizada, com aviso |
| Envio → raciocínio → resposta em streaming | Passou no navegador e na janela Tauri com o mock |
| Cópia da conversa nativa ao SQLite | Conferida em modo somente leitura no banco temporário |
| Console da prévia com a CSP do app | Somente o erro conhecido de registro do service worker; nenhuma violação de CSP observada |

Na conferência do SQLite, a conversa `llama-d0673aba-f897-4b83-8e00-0604edc5fbb6` continha a mensagem sintética **“Teste end to end no Tauri com o mock.”** e a resposta **“Resposta do mock-llm, pelo Llama Chat do app.”**. O banco era o temporário do harness, não o do dono.

![Envio e sidebar na janela Tauri com o mock](../../design/ahri/evidencias/llama-qa-tauri-sidebar-20261205.png)

## Verificação do código

Com `CARGO_TARGET_DIR=target/codex-llama-qa` e `CARGO_BUILD_JOBS=3`:

- `cargo build -p desktop`: passou.
- `cargo test -p desktop chat_ui -- --test-threads=3`: 14 aprovados, 1 ignorado (a prévia manual).
- `cargo test -p app-core -p edge-client`: 84 + 26 + 22 aprovados, nenhuma falha.
- `cargo clippy -p desktop --all-targets -- -D warnings`: passou.
- `cargo fmt -p desktop -p app-core -p edge-client --check`: passou.
- `node --check` dos scripts de integração: passou.
- A tabela de tradução também cobra os trechos de integração na versão embutida.

Total das suítes selecionadas: **146 testes aprovados**. Não foram selecionados testes de motores ACP nem a suíte ao vivo.

## Como repetir sem GPU

Sirva `apps/desktop/ui` com a CSP de `tauri.conf.json`. Rode `chat_ui_preview` apontando `IA_SH_CHAT_PREVIEW_PORT` para uma porta isolada, por exemplo 18218, e abra `painel.html?chatui=http://127.0.0.1:18218` na prévia. Copie o executável de testes antes de mantê-lo rodando, para não travar o linker do Windows.

Para a janela nativa, o build de desenvolvimento aceita **`IA_SH_DEMO=1` junto de `IA_SH_DEMO_CHAT_PORT=18218`**. O backend do aplicativo continua sendo o falso; apenas o iframe usa a prévia do mock. Esse acesso não existe no build release. Use `WEBVIEW2_USER_DATA_FOLDER` numa pasta temporária para isolar os dados do navegador. Não abra o executável sem `IA_SH_DEMO=1`.

## Limites e trabalho restante

- O teste nativo usou o backend de demonstração e um servidor de chat de teste separado. O modelo do cabeçalho demonstrativo e `mock-agent` não são modelos reais; a seleção/credencial/serialização do backend real são cobertas pelos testes Rust contra o mock.
- Nenhuma inferência real ou pesquisa Exa com ferramentas qualificadas foi validada. Elas continuam dependendo do OK do dono e do servidor real.
- Diálogos auxiliares de MCP/importação, gravação de voz, anexos e todos os parâmetros de amostragem não tiveram uma campanha completa de usabilidade. Os anexos do Llama Chat continuam fora da cópia para `conversas.db`.
- A tentativa de registro do service worker ainda produz o 404 conhecido. O app continua sem servi-lo para evitar uma interface presa em cache.
- `estado.js`, `MODULE_PATCHES` e as traduções são presos ao b12973. Na atualização do fornecedor, conferir os trechos, exports e os fluxos de salvar ajustes/rascunho novamente.

## Segundo refino: controles, movimento e efeitos

Pedido pelo dono após a primeira revisão. A regra de mover o botão para a direita da barra aberta, descrita no primeiro item deste relatório, foi substituída: o grupo agora fica fixo no canto superior esquerdo, com abrir/recolher antes de Chat | Agente. Os elementos não são recriados nem mudam de pai. `ia.sidebarExpanded` é a única preferência de abertura; o app a passa ao store de navegação `mt` do Llama Chat e a preserva entre modos, navegação e recarga.

### Posições e estado da sidebar

Na prévia com a CSP do Tauri, as coordenadas horizontais em CSS px permaneceram constantes: **botão x=12, seletor x=52**. O título usa x=290 com a coluna aberta e x=156 recolhida, com a mesma duração de deslizamento da coluna.

Havia ainda um recuo diferente na primeira ação de cada barra. A conferência final mediu **y=72 e altura=40** tanto em “Novo” (Agente) como em “Nova conversa” (Chat).

| Sequência conferida | Resultado |
|---|---|
| Chat aberto → Agente → Chat | Permanece aberto, controles parados |
| Recolher no Agente → Chat → Agente | Permanece recolhido |
| Recolher no Chat → Agente → Chat | Permanece recolhido |
| Expandir em um modo → trocar | Permanece aberto |
| Recarregar com a barra recolhida | Preferência preservada |
| Interface personalizada → Agente → Llama Chat | Estado compartilhado preservado |
| Página completa Servidor → Chat/Agente | Volta à interface escolhida; navegação anterior não a sobrescreve |
| Tema → clique imediato em Chat | Escolha aplicada no primeiro clique |
| Abrir/recolher com Space | Estado e `aria-expanded` acompanham |
| Janela 960 × 640 + painel Servidor | Sem rolagem horizontal; painel sobreposto |
| Rascunho → recolher → Agente → Chat | Texto preservado |
| Enviar após as alternâncias | Mensagem, raciocínio e resposta do mock visíveis |
| Tauri/WebView2 em demonstração | Ciclo Chat aberto → Agente → recolher → Chat → expandir passou |

### Animação, SVGs e efeitos

Sai a dissolução da janela inteira: a lista entra 6 px em 200 ms e a conversa 4 px em 180 ms; coluna, fundo e controles ficam estáveis na troca de modo. O indicador do seletor desliza entre novos SVGs de conversa e terminal de 18 px. Abrir/recolher usa 220 ms. A avaliação subjetiva da nova animação fica com o dono; as capturas registram estados finais.

Os dois compositores usam os mesmos tokens de sombra e brilho interno, desfoque de 25 px e raio de 20 px. Os valores calculados de sombra, desfoque e raio foram comparados e coincidiram nos temas claro e escuro após a transição. O foco altera a borda, sem um segundo halo. Retiradas a sombra larga e o desfoque das colunas fixas; menus e diálogos mantêm elevação própria. Os efeitos coloridos junto ao ponteiro nas capturas nativas pertencem ao cursor do Windows.

“Reduzir movimento” foi acionado pela interface: o indicador ficou com transição de 0 s; a sidebar do app e a do iframe ficaram com animação/transição de 0 s, com `data-reduce-motion=true` nos dois documentos. A preferência do sistema também é respeitada pelo CSS e pela guarda de animação.

![Chat aberto](../../design/ahri/evidencias/sidebar-refino-chat-aberta-20261205.png)

![Chat recolhido](../../design/ahri/evidencias/sidebar-refino-chat-recolhida-20261205.png)

![Agente aberto](../../design/ahri/evidencias/sidebar-refino-agente-aberta-20261205.png)

### Regressão do segundo refino

Reexecutados: build do desktop; **14 testes do chat aprovados, 1 prévia manual ignorada**; clippy do desktop com todos os alvos e warnings negados; fmt dos pacotes envolvidos; sintaxe dos scripts alterados; `git diff --check`. Os 132 testes de app-core/edge-client acima pertencem à primeira campanha e não foram repetidos para este refino de interface. Nenhum motor ou servidor real foi acionado. A demonstração nativa atualizada usa backend falso, perfil WebView2 temporário e o mock em 18218.

## Terceiro refino: linha de estado e o que não funciona fora da vista

Pedido do dono depois da [análise de 05/12](ANALISE-LLAMA-CHAT-20261205.md) (itens 1, 3, 5 e 6 da seção 7).

### O que mudou
- **Backend (`chat_ui.rs`):** cada pedido de chat fica num registro até a resposta acabar, falhar ou a página desistir. Enquanto espera a vaga única, guarda a posição na fila. Com a vaga, roda o mesmo `status::Watch` do chat do app, e cada pedaço da resposta conta como sinal de vida. `GET /ia-sh/estado` devolve `{ ativo, fila, linha }`, com a `linha` no formato do `ChatEvent::Status`. O `Watch` agora se encerra sozinho quando é solto (`Drop`), porque o pedido do Llama Chat acaba dentro do stream.
- **Ferramentas:** quando o modelo não usa `function_calling` e o pedido trazia ferramentas, a resposta leva `x-ia-sh-sem-ferramentas: 1`. As informações de modelo da interface ganharam `tools`.
- **Página (`llama.js`):** embrulha o `fetch` para notar os `POST /v1/chat/completions`, pergunta `/ia-sh/estado` a cada segundo enquanto há pedido e conta à janela (mensagem `estado`). Avisa uma vez por modelo quando a pesquisa na web saiu do pedido. Esconde "Mostrar o microfone" e os ajustes das @-menções; a parte Voz não vira aba.
- **Página (`llama.css`):** esconde o "Pular o raciocínio", que chamaria `/v1/chat/completions/control` (405 no app; o edge não tem a rota).
- **Janela (`superficie.js`, `painel.html`):** a pílula `#llama-status` no cabeçalho e a nota `#chat-search-note` no interruptor da pesquisa.

### Verificação
- `cargo test -p desktop`: **228 aprovados**, 2 ignorados (a prévia manual e o teste ao vivo). Novos: `the_status_line_says_the_queue_and_the_model_loading_then_goes_away` (a fila do app, depois "loading" a 42%, e o registro vazio no fim) e `only_a_request_that_offered_tools_reports_them_dropped`; o teste do repasse confere o cabeçalho.
- `cargo clippy -p desktop --all-targets -- -D warnings` e `cargo fmt -p desktop --check` limpos; `node --check` nos três scripts alterados.
- Prévia (`IA_SH_CHAT_PREVIEW_CARGA=1`, nova, simula o modelo carregando): o Llama Chat aberto direto consultou `/ia-sh/estado` e recebeu `phase: loading, progress: 0.42`; durante o "Raciocinando...", o botão "Pular o raciocínio" ficou com `display: none`; o compositor ficou sem microfone; um pedido com ferramentas voltou com o cabeçalho. Na janela da prévia, a pílula mostrou "Na fila: posição 2", "Carregando o modelo · 42% · 7 s" e "Lendo o contexto · 4 s" e sumiu com `ativo: false`. A nota da pesquisa apareceu com o Qwen 4 35B (sem ferramentas na demonstração), e as abas vieram sem Voz.
- **Limite:** a automação do navegador não digita no iframe de outra origem. Por isso, a mensagem `estado` foi conferida em duas metades: a página real recebendo o estado do servidor local e a janela recebendo a mensagem com a mesma origem e o mesmo `source` do iframe. Falta ver as duas juntas no app Tauri.

### Sem o "Compartilhar" (decisão do dono, 05/12)
- **O que mudou:** três entradas novas no `MODULE_PATCHES` do módulo principal: as ações da resposta recebem `share: void 0` (somem o botão e o item do menu dela), o item do menu da conversa sai da lista e `openConversationShare` não faz nada, para o diálogo não abrir por outro caminho. A tradução "Compartilhar" continua na tabela, sem uso.
- **Verificação:** novo `sharing_to_hugging_face_is_gone` confere o módulo servido; os 17 testes do chat passam (1 ignorado, a prévia). Na prévia com o mock, depois de uma resposta, nenhum botão tem "Compartilhar" ou "Share" (ações: Copiar, Editar, Gerar de novo, Ramificar a conversa, Apagar), e o menu da conversa na barra lateral fica com Pin, Editar, Move to group, Export, Select e Apagar.

### Amostragem com uma fonte só (decisão do dono, 05/12)
- **O que mudou:** o `llama.js` esconde `temperature`, `top_k`, `top_p`, `min_p`, `repeat_penalty` e `presence_penalty` (a lista `SAMPLING_FROM_APP`, os campos que o `sampling_header` do app manda com `apply=override`). Antes do primeiro deles, uma linha (`data-ia-sh-nota`, com as classes das ajudas do Llama Chat) diz que ficam em Modelos e agentes. O `max_tokens` fica, porque o do corpo ainda entra como teto. O Llama Chat continua mandando esses campos no corpo, e o edge segue descartando-os.
- **Verificação:** na cópia dos ajustes (`?ajustes=1`), a aba tem a linha e os seis campos com `display: none`, e os outros 14 seguem visíveis; trocar para Geral e Avançado e voltar deixa uma linha só, e ela não aparece nas outras abas. No balão de Configurações → Chat da prévia, a aba aparece como na captura do design. `node --check` no `llama.js`.

### Menus da barra lateral em português (pedido do dono, 06/12)
- **O que mudou:** cerca de 45 entradas novas na `TRANSLATIONS`, antes das genéricas, com contexto suficiente para não pegar outros lugares: o "Edit" do menu da conversa vira "Renomear", e o "Editar" das mensagens fica. O contador da seleção virou "1 de 2", porque "1 de 2 selecionadas" passava dos cerca de 65 px da barra e era cortado. Os plurais da confirmação de apagar seguem o número.
- **Verificação:** os 17 testes do chat passam; `the_main_module_is_served_in_portuguese` confere o menu e o título da confirmação. Na prévia com o mock: o menu (Fixar, Renomear, Mover para um grupo, Exportar, Selecionar, Apagar), o submenu (Buscar grupos, Novo grupo), a janela Novo grupo (descrição, Nome, "Por exemplo, Pesquisa", Cancelar, Criar o grupo), a janela de renomear ("Título da conversa"), a barra de seleção ("1 de 2" sem corte, Marcar todas, Exportar as selecionadas, Apagar as selecionadas, Sair da seleção) e as confirmações "Apagar 1 conversa" e "Apagar 2 conversas", canceladas sem apagar nada. O "Fixadas" só foi conferido no módulo servido.

### Janelas, importar e exportar e erros em português (pedido do dono, 06/12)
- **O que mudou:** mais cerca de 80 entradas na `TRANSLATIONS`, conferidas contra o módulo original (todas existem; nenhuma se sobrepõe às chaves do `traducoes.json`). Cobrem:
  - as janelas de apagar, ramificar e editar uma mensagem e a de descartar as mudanças, com o plural da contagem;
  - Importar e exportar: a parte dos ajustes, a janela de escolher as conversas, a prévia da importação, a lista das importadas e a confirmação de apagar tudo. Aqui as opções dizem "Ajustes", não "Configurações";
  - os avisos (`Xw`) de exportar, importar, apagar, ramificar, fixar, copiar e PDF;
  - a janela de erro do servidor ("Sem resposta" / "Erro do servidor"), as falhas de rede e HTTP e as quedas da resposta;
  - as janelas de anexos não aceitos e de arquivos vazios e o "Fechar" escondido dos botões X.
- **Ficaram em inglês:** os textos de recursos que o app não usa: modelos do roteador (baixar, carregar, descarregar), voz, MCP, login e compartilhamento no Hugging Face e a tela da chave de API.
- **Verificação:** os 17 testes do chat passam; `the_main_module_is_served_in_portuguese` confere dez textos que saíram e dois que entraram. `node --check` no módulo servido (as traduções têm templates aninhados). Na prévia com o mock: a parte Importar e exportar (também com "Ajustes" marcado, que mostra a opção das chaves de API), a janela de exportar ("2 de 2 marcadas", "Exportar (2)"), a confirmação de apagar tudo, a de apagar uma mensagem ("Apagar 4 mensagens"), a de ramificar, a edição ("Atualizar sem reenviar", "Cancelar") e a de descartar. Tudo foi cancelado ou descartado, sem apagar nem exportar nada.
- **Não visto na prévia:** a prévia da importação (pede um arquivo), a janela de erro do servidor e os avisos; esses só foram conferidos no módulo servido.

## Quarto refino: as pendências (06/12)

Pedido do dono: resolver de uma vez todas as pendências, dividindo o trabalho entre subagentes Sonnet. Foram quatro, cada um com os seus arquivos: o servidor, o backend do chat no app, as traduções e o teste travado. Eu fiz a integração e a verificação.

### O que mudou
- **Pular o raciocínio:**
  - o `edge-client` lê `capabilities.reasoning_control` e ganhou `end_reasoning`, que trata 404, 405 e 501 como "não suportado";
  - o `chat_ui.rs` repassa `POST /v1/chat/completions/control` ao edge com o modelo de chat do app, sem pedir a vaga e só com uma resposta do Llama Chat em andamento (senão 409, sem chamar o edge);
  - o botão aparece só com `html[data-ia-sh-pular-raciocinio]`, que o `llama.js` marca pelo `ia_sh.pularRaciocinio` do `/props` e pelo `/ia-sh/estado`;
  - o `reasoning_control: true` que o Llama Chat manda no corpo chega ao edge.
- **`/props`:**
  - `default_generation_settings.params` leva os padrões do perfil do modelo (temperatura, top_p, top_k, min_p, penalidades, `max_tokens`, `n_predict`);
  - com o `GET /v1/models/{id}/props` do edge (modelo carregado), os campos reais do llama-server vêm por baixo, e os do app valem por cima: amostragem, janela do degrau, `endpoint_*` e o caminho do modelo, que nunca aparece;
  - uma consulta por montagem, com cache de 10 s, porque cada leitura renova o TTL no llama-swap.
- **Tentar com <degrau>:**
  - o 503 da recusa traz `x-ia-sh-tentar-com: <degrau>` quando algum cabe;
  - o `llama.js` põe o botão na janela de erro. O clique fecha a janela, aciona o "Gerar de novo" da interface e manda `x-ia-sh-degrau` só nesse pedido;
  - o `chat_ui.rs` aceita só nomes de degrau e não grava nada.
- **Ampliando o contexto:** `/ia-sh/estado` ganhou `contexto`, com o degrau que o servidor sobe. Ele vem do `gate.reloading` com `grow` ou `retry-grow` do modelo de chat, ou do cabeçalho `X-CIA-Context-Event`. A pílula diz "Ampliando o contexto para 128k…".
- **Traduções:** 219 trechos novos no `traducoes.json`, conferidos por um script que simula o servidor:
  - todas as chaves existem;
  - nenhuma se sobrepõe a outra;
  - a ordem não muda o resultado;
  - o módulo final passa no `node --check`.

  Mais 13 trechos do layout (`nodes/0`) na `TRANSLATIONS`: os avisos de importação, a versão nova e a área de avisos.
- **Cores:** o `llama.css` aponta `--fill-danger`, `--fg-danger`, `--fg-on-danger` e o âmbar do Tailwind (`--color-amber-400/500/600`) para a tinta e o contraste do Ahri. A janela de erro e o "Apagar" ficam monocromáticos.
- **Mock e testes:**
  - o `mock-llm` ganhou, só acrescentando, as rotas de controle e de props;
  - o desktop ganhou 9 testes novos (props, controle, recusa com degrau, ampliar) e o `edge-client`, 4.

### Fora do app
- **Servidor (`C:\IA\IA_local_server`, card S16, sem commit):**
  - `POST /v1/chat/completions/control` e `GET /v1/models/{id}/props`. Os dois conferem o `/running` antes, nunca carregam um modelo e não pegam a vaga;
  - `capabilities.reasoning_control`, lido dos bytes do runtime: todos os 10 modelos do manifesto instalado têm a rota.
- **Motores:**
  - o Codex 0.172 sincroniza no início um repositório de plugins usando o `git`;
  - a casa isolada agora leva `[features]` com `plugins`, `remote_plugin`, `plugin_sharing` e `apps` em false, e `check_for_update_on_startup = false`;
  - num teste, um `git init` órfão desse sincronismo segurou a suíte.
- **Teste instável:** `an_idle_agent_session_is_closed_and_the_next_turn_gets_the_history` usava 600 ms de prazo e falhava 1 vez em 3. Com 2 s, passou 5 de 5.

### Verificação
- `cargo test --workspace`: 25 binários, **554 aprovados**, 0 falhas, 3 ignorados (a prévia manual e os testes ao vivo).
- `cargo clippy --workspace --all-targets -- -D warnings` e `cargo fmt --all --check` limpos.
- Ao fim da suíte, nenhum `git` do Codex sobrando.
- Servidor (Go 1.26.11 do cache, sem baixar nada): `go vet`, os testes de `./internal/edge` e o `gofmt` limpos.
- Prévia com o mock (`IA_SH_CHAT_PREVIEW_RECUSA=1`), nos dois temas:
  - a janela "Erro do servidor" com "Não cabe agora." e "Tentar com 32k";
  - o clique fez a resposta voltar (pedido 200, mensagem em 2/2);
  - a confirmação de apagar com o botão em cinza legível, cancelada sem apagar.
- O agente do app conferiu na prévia o "Pular o raciocínio" (`IA_SH_CHAT_PREVIEW_PULAR=1`, rota de controle 200) e a pílula "Ampliando o contexto para 128k…" (`IA_SH_CHAT_PREVIEW_AMPLIAR=1`).

### Não verificado
- **Contra o edge novo de verdade**, que ainda não está instalado. Ficam para o dono, com a GPU:
  - o nome do campo `reasoning_control` no pedido;
  - o `id` que o controle aceita;
  - o formato do `/props`;
  - o estado `ready` do `/running`.
- **No WebView2 do app Tauri real.**
