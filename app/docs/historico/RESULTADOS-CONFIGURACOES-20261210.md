# Configurações sem redundância — 10/12/2026

## O pedido e o diagnóstico

O dono pediu, pela terceira vez, que conta, personalização e memória deixassem de ser redundantes e confusas. Deu liberdade total, com uma regra de aceite: uma nota de 0 a 10 por ponto, e só passa com 8 ou mais.

As revisões de 29/11, 03/12 e 06/12 conferiram se cada tela funcionava. Nenhuma perguntou onde cada dado mora e onde ele vale. Por isso as telas funcionavam e, ao mesmo tempo, se repetiam:

| Problema | Onde estava |
|---|---|
| Dois nomes | Conta → Apelido e Personalização → "Como os modelos devem te chamar?" |
| Uma página com um campo só | Conta, num app local, que não tem conta |
| Personalização que não personalizava o chat | "Sobre você" só chegava a um agente, com permissão; o chat nunca o recebia |
| Interruptores que eram uma ação de um clique | Memória → "Acesso dos agentes": três interruptores e "Liberar para a próxima conversa", uma pré-liberação em memória que se perdia ao fechar o app |
| Pedido de permissão num modal | O pedido de memória de um agente abria as configurações inteiras por cima da conversa |
| Pedido vencido na tela | O corretor negava em 120 s e a tela continuava perguntando; "Permitir" depois disso dizia "Leitura permitida" |
| Nomes vizinhos | "Preferências" e "Personalização", com "Como você prefere as respostas?" na segunda |
| Seletores repetidos | Modelos e agentes repetia o Modelo e o Motor do compositor; o "Modelo" mudava de lista conforme o modo da tela de trás |
| Tema prometido e ausente | O tema ficava só no botão da barra lateral, sem "seguir o Windows" |
| Motor no chat | O submenu Motor aparecia no modo Chat, onde não faz nada |
| Recentes vazios | O filtro das cópias do Llama Chat vinha depois do limite de 100 |

## A referência

ChatGPT, Claude, Open WebUI, LibreChat, Jan e LM Studio convergem para o mesmo desenho:

- Geral, depois Personalização (quem você é e como quer as respostas, num lugar só), depois Memória (lista editável e histórico), depois modelos e dados.
- Cada dado tem um editor só.
- O perfil escrito pelo usuário fica separado da memória.
- Interruptor é para estado guardado; ação é botão.
- Cada tela diz onde o dado vale.
- O pedido aparece onde a ação acontece.

Os anti-padrões que eles evitam e que o app tinha: dois campos de nome, a mesma coisa editável em duas páginas, interruptor de efeito obscuro e memória que não diz onde é usada.

## O que mudou e as notas

Os critérios da nota são cinco: clareza, ausência de redundância, previsibilidade, consistência e capacidade de crescer sem complexidade sem uso. "Antes" é a nota da tela que existia; "Depois" é a nota conferida na prévia com a CSP do app e nos testes.

| # | Ponto | Antes | Depois | O que mudou |
|---|---|---|---|---|
| P1 | Navegação das configurações | 4 | 9 | Seis itens numa lista só: Geral, Personalização, Memória, Projetos, Chat, Modelos e agentes. Os endereços antigos (`conta`, `preferencias`) abrem a página nova. A busca casa no começo das palavras. |
| P2 | Personalização | 3 | 9 | Um formulário com um Salvar só. "Seu nome" grava o apelido e o fato `nome` juntos. "Onde isso vale" mostra o interruptor do chat, o tamanho em tokens (ou o aviso de limite) e diz que os agentes só leem com permissão. |
| P3 | Sobre você no chat | 2 | 9 | O backend põe o texto no começo da mensagem de sistema, no Llama Chat e na interface personalizada. O limite é de 4.000 caracteres, e o histórico paga o espaço que ele ocupa. A configuração é `personalize_chat`, ligada por padrão. Há testes de formato, limite, mescla com a mensagem de sistema e desligamento. |
| P4 | Página Memória | 4 | 9 | Ficam a explicação de como funciona, as memórias salvas e o histórico. Saiu a pré-liberação. |
| P5 | Pedido de memória | 3 | 9 | O pedido fica preso ao compositor, igual ao de ferramenta: o título pelo assunto, o motivo, "Ver o que está salvo", "Negar" e "Permitir nesta sessão". Vários pedidos fazem fila. |
| P6 | Prazo dos pedidos | 4 | 9 | Os eventos levam `timeoutSecs`. Quando o prazo vence, o pedido sai da tela com "Sem resposta a tempo: o pedido foi negado.", e nenhuma resposta é mandada depois. |
| P7 | Geral | 6 | 9 | Tema Claro, Escuro ou Automático. O Automático segue o Windows ao vivo, também na bandeja e no Llama Chat. A lua/sol da barra lateral continua trocando direto. |
| P8 | Modelos e agentes | 5 | 9 | Ficam Diagnóstico, Agentes (pasta padrão, skills do Claude e uma linha dizendo que motor, modelo e permissões ficam no compositor) e Modelos (esforço experimental e ajustes por modelo). |
| P9 | Menu de modelos | 6 | 9 | O submenu Motor só aparece no modo Agente. |
| P10 | Chat | 6 | 8 | Nos ajustes do Llama Chat, uma linha acima da mensagem de sistema diz que o "Sobre você" entra antes dela. |
| P11 | Menu do usuário e atalhos | 5 | 9 | O nome abre Personalização. "Configurações" e o ícone da barra lateral abrem Geral. |
| P12 | Recentes | 5 | 9 | O backend tira as cópias `llama-*` antes do limite. Há teste. |
| P13 | Vocabulário | 5 | 8 | "Permissão" e "permitir" nos textos sobre memória. "Liberar esforço experimental" ficou, porque não trata de memória. |
| P14 | Projetos | 7 | 8 | Os textos seguem o mesmo vocabulário. |
| P15 | Código morto | 5 | 9 | Saíram a pré-liberação do backend (`request_id` obrigatório), o submenu Aparência antigo, os handlers `[data-model]` e o CSS do cartão de acesso. Os seletores de Modelo e Motor viraram estado escondido, com comentário. |

**O que ficou como estava, de propósito:**
- **Recentes separados por interface** (opção B do debug de 10/12): cada interface tem a sua barra lateral, por decisão de 05/12.
- **A página do projeto nas configurações** (decisão de 04/12).
- **O visual Ahri:** nenhuma cor, avatar ou cápsula nova. O pedido de memória reusa o `permission-dock`.

## Verificação

**Prévia da interface com a CSP do app** (`default-src 'self'; script-src 'self'; style-src 'self'; …` numa `<meta>`, mais um registro de `securitypolicyviolation`):
- Testado em 1280 × 800 e 960 × 640, nos temas claro e escuro.
- **Nenhuma violação.**

Conferido na prévia:
- o endereço `?configuracoes=conta` abre Personalização;
- a busca: "tema" acha Geral, "nome" acha Personalização, "histórico" acha Memória, "temperatura" acha Modelos e agentes;
- Personalização: digitar o nome liga o Salvar e mostra o tamanho; salvar atualiza a barra lateral e o menu do usuário;
- o tema Escuro, o Automático e a troca do esquema do sistema ao vivo;
- o menu de modelos sem Motor no Chat e com Motor no Agente;
- o pedido de memória no compositor, numa rodada do agente:
  - "Ver o que está salvo" abre Personalização e mantém o pedido;
  - "Permitir nesta sessão" responde, avisa e devolve o foco à caixa de texto;
  - dois pedidos fazem fila, e cada um sai da tela no próprio prazo com o aviso;
- o Llama Chat ligado ao `mock-llm` (`chat_ui_preview`): a linha nova aparece acima da mensagem de sistema, nos ajustes do balão.

Testes:
- `cargo fmt --all --check` e `cargo clippy --workspace --all-targets -- -D warnings`: passaram.
- `cargo test --workspace`: 586 aprovados, 0 falhas e 2 ignorados (o teste ao vivo com GPU e a prévia manual do Llama Chat). Nenhum teste foi pulado por falta de motor ou da ponte.
- `node --check` em todos os scripts da interface. Um script conferiu ids duplicados, referências de `for`, `aria-*`, `popovertarget` e `<use>`, e os ids usados pelo JS.

**Não coberto:**
- o app nativo (Tauri/WebView2) em demonstração;
- o servidor real e a GPU;
- um modelo real lendo o "Sobre você".

O efeito do texto no modelo depende do modelo. O formato está fixado nos testes.
