# Chat, agente, barra lateral e modelos — 10/12/2026

## O pedido

Logo depois das configurações (A31), o dono pediu o mesmo tratamento para:
- a escolha de modelo nos dois modos;
- a barra lateral;
- a geração de mensagens no Llama Chat e a integração com ele;
- os cortes de design;
- as telas de chat e de agente.

Os objetivos são os mesmos: sem redundância, previsível e coeso, com nota de 0 a 10 por ponto e aceite só com 8 ou mais. O resultado das configurações está em [`RESULTADOS-CONFIGURACOES-20261210.md`](RESULTADOS-CONFIGURACOES-20261210.md).

## Como foi auditado

A interface rodou na prévia com a CSP do app numa `<meta>`, mais um registro de `securitypolicyviolation`. O Llama Chat foi servido pelo backend de verdade contra o `mock-llm` (`chat_ui_preview`) e embutido como no app. As medidas foram 1280 × 800, 1280 × 640 e 960 × 640, nos temas claro e escuro.

A referência foi o Claude (Code e claude.ai), o Open WebUI 0.11, o LM Studio, o Jan e o próprio llama.cpp. Desde 2026, eles põem o seletor de modelo no compositor, com o esforço dentro dele, e usam uma fonte de verdade só para o modelo ativo.

## O que mudou e as notas

Os critérios são os mesmos do A31: clareza, ausência de redundância, previsibilidade, consistência e capacidade de crescer sem complexidade sem uso.

| # | Ponto | Antes | Depois | O que mudou |
|---|---|---|---|---|
| Q1 | Lugar do seletor de modelo | 4 | 9 | No Chat, o botão do modelo fica na barra do compositor do Llama Chat, no mesmo canto do Agente. Ele abre o mesmo menu do app, ancorado nele (`openMenuAt`). Saiu o botão do cabeçalho. |
| Q2 | Conteúdo do menu de modelos | 5 | 9 | Cada modelo tem uma linha tirada dos dados: "Lê imagens · até 256k". O selo "Carregado" vai no modelo que está na memória. |
| Q3 | Nome do modelo na resposta | 4 | 9 | O selo embaixo da resposta mostra o nome do menu, e o id fica na dica. |
| Q4 | Cabeçalho | 5 | 9 | O título da conversa aparece nos dois modos; no Chat, é o Llama Chat que o informa. Trocar de modo devolve o título de cada um. |
| Q5 | Barras laterais iguais | 4 | 9 | As duas têm "Nova conversa" com o mesmo ícone e "Ctrl K", e "Buscar". No Agente, "Buscar" filtra as conversas sem distinguir acento nem maiúscula. O rodapé é o mesmo: o nome, que abre o menu do usuário, o botão de Configurações, que abre Geral, e o tema. |
| Q6 | Nomes cortados | 6 | 9 | A dica mostra o nome inteiro nas duas barras. |
| Q7 | Início do Agente | 5 | 9 | Tem a mesma saudação do Chat, com a mesma fonte e na mesma altura. Medido em 1280 × 800 e 1280 × 640, o "Olá" e a caixa de texto ficam no mesmo pixel nos dois modos. |
| Q8 | Abertura do chat | 5 | 9 | A barra do app não aparece enquanto o Llama Chat não desenha, nem no primeiro quadro, antes de o app escolher a interface. |
| Q9 | Corte sob o cabeçalho | 6 | 8 | Um esmaecimento de 20 px embaixo do cabeçalho, nos dois modos e nos dois temas. |
| Q10 | Posição dos menus | 6 | 9 | O menu abre alinhado ao botão que o chamou, de qualquer lado da janela e também a partir do iframe, numa função só de posicionamento. |
| Q11 | Textos do painel do servidor | 6 | 9 | "para o Gemma 12B QAT, o modelo escolhido" no lugar de "(no compositor)". |
| Q12 | Aba "Agente" dos ajustes do Llama Chat | 6 | 8 | Virou "Ciclo de ferramentas", pela tabela de tradução, e não colide mais com o modo Agente. |
| Q13 | Tema do Llama Chat ao aparecer | 5 | 9 | Achado na verificação: com o Llama Chat carregado escondido, trocar o tema e logo abrir o Chat deixava o Llama Chat no tema antigo. Agora o app reenvia o tema quando o Llama Chat aparece, e o Llama Chat volta ao tema do app se a classe mudar sozinha. |
| Q14 | Largura e altura do compositor | 6 | 9 | Achado na verificação: a coluna do app tinha 800 px, e a do Llama Chat, 768. Agora as duas têm 768 px e começam na mesma altura. |

**Fica como está:**
- **Cada interface com a sua barra lateral** (decisão de 05/12). As duas passaram a ter a mesma forma.
- **Os Recentes separados** (opção B).
- **O visual Ahri:** nenhuma cor nem cápsula nova. O botão do modelo no Llama Chat copia o chip do compositor do app, e o rodapé copia o do app.

## Verificação

**Na prévia, com a CSP do app:** nenhuma violação nos fluxos abaixo.
- **Modelo:** o menu abre pelo botão do compositor do Llama Chat, com as linhas de cada modelo. Trocar de modelo muda o botão. O selo da resposta passa ao nome do menu quando o mapa traz o id. Na prévia, o servidor falso responde com `mock-agent`, que não está na lista de demonstração, então o mapa foi mandado à mão para conferir a troca.
- **Título:** aparece depois da primeira mensagem, ao abrir uma conversa e no Ctrl+K, que abre "Nova conversa". Voltar ao Agente devolve o título dele.
- **Rodapé do Llama Chat:** o nome abre o menu do usuário, acima do rodapé, e Configurações abre Geral.
- **Busca no Agente:** filtra; sem resultado, mostra só "Nenhuma conversa encontrada."; Esc limpa.
- **Abertura:** a barra do app fica escondida do primeiro quadro até o Llama Chat desenhar.
- **Tema:**
  - claro, escuro e automático, trocados no Agente e depois no Chat, com 0, 50, 150 e 300 ms entre a troca e a mudança de modo;
  - a falha da primeira carga foi reproduzida e corrigida no Llama Chat.

**Testes:** `cargo fmt --all --check` e `cargo clippy --workspace --all-targets -- -D warnings` passaram; `cargo test --workspace` teve 586 aprovados, 0 falhas e 2 ignorados (o teste ao vivo com GPU e a prévia manual); `node --check` passou em todos os scripts da interface e do Llama Chat.

**Não coberto:**
- O selo "Carregado": a demonstração não tem modelo na memória.
- O app nativo e o servidor real.
- Um id real de modelo no selo da resposta. A troca é por texto exato. Se o bundle dividir o id em várias partes, ela falha, e a dica mantém o id.
