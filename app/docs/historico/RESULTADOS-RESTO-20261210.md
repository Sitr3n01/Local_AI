# O resto do app: servidor, bandeja, conversa e menus — 10/12/2026

## O pedido

Depois das configurações e do chat e agente, o dono pediu para sondar todo o resto do app com o mesmo rigor: sem redundância, previsível, coeso, com uma nota de 0 a 10 por ponto e aceite só com 8 ou mais. Os resultados anteriores estão em:
- [`RESULTADOS-CONFIGURACOES-20261210.md`](RESULTADOS-CONFIGURACOES-20261210.md);
- [`RESULTADOS-CHAT-AGENTE-20261210.md`](RESULTADOS-CHAT-AGENTE-20261210.md).

## Como foi auditado

**Passada visual, na prévia com a CSP do app:**
- o painel lateral e a página completa do servidor, com as quatro abas;
- a bandeja em 400 × 640, carregando um modelo;
- uma rodada do Agente com pedido de permissão;
- a recusa "Não cabe agora";
- o menu e a confirmação de apagar conversa.

**Auditoria do código** (Sonnet, só leitura): o servidor, a bandeja, a conversa do agente, a interface própria do chat, os menus, o diagnóstico e os temas transversais. Foram cerca de 60 achados com arquivo e linha, agrupados em 14 pontos.

## O que mudou e as notas

| # | Ponto | Antes | Depois | O que mudou |
|---|---|---|---|---|
| R1 | Um nome por modelo | 3 | 9 | O backend dá a todas as telas do servidor o nome curto do app ("Qwen 4 35B IQ3"), e o do manifesto fica de reserva. Dois modelos com o mesmo nome ganham o sufixo da quantização. A quantização e o contexto vão para o detalhe, em português. Há testes do nome e do desempate. **Correção (10/12, A34):** no app real, o servidor manda o nome inteiro ("Gemma 4 12B QAT \| UD-Q4_K_XL \| 256k context") e ele vencia o corte: o menu e as telas mostravam o nome inteiro. A conferência tinha sido feita com os modelos da demonstração, que já têm nome curto. Agora o nome curto sai de uma função só (`server_view::short_names`), no menu e nas telas. |
| R2 | Português sem jargão | 5 | 9 | Sem "context", "Runtime", "Checkpoints", "Streaming", "Tok/s", "commit" nem "edge" nos textos: entram "contexto", "Execução", "Pontos de retomada", "Resposta em fluxo", "tokens/s", "memória virtual" e "servidor". "Lendo o contexto" vale em toda parte. Ocioso, o painel diz "O Qwen 4 35B carrega no primeiro pedido", com o modelo escolhido, e não mais o padrão do servidor. |
| R3 | Código único do servidor | 4 | 9 | O `servidor-comum.js` tem uma cópia só de veredicto, motivos, recursos, fases, nomes e formatos, usada pelo painel, pela página e pela bandeja. A fase "ocupado" agora tem um nome só: "Em uso". As contagens usam milhares (1.100, 12 mil), e as janelas de contexto, 64k e 1M. |
| R4 | Estados de erro, vazio e desatualizado | 5 | 9 | A página mostra "Carregando…" e, sem leitura, "Sem resposta do servidor há N s: os números podem estar desatualizados.". A bandeja deixou de ficar presa em "Conectando": mostra "O servidor não respondeu." com "Tentar de novo" e "Iniciar o servidor". O resultado de uma ação feita com a janela escondida aparece ao abrir. |
| R5 | Redundância visual | 6 | 9 | A lente do painel não corta mais: o motivo foi para a dica. O selo "Cabe" já não repete a palavra no texto, que agora diz "margem de 6,0 GiB de RAM agora". As habilidades ausentes não aparecem mais riscadas: viram "Não tem: …". A bandeja mostra um estado só, e o selo "canary" tem explicação. O cabeçalho diz "Servidor", e o título da página, "Painel do servidor". |
| R6 | Teclado e atalhos | 5 | 9 | O Esc faz uma coisa só: com a gaveta do servidor aberta, fecha a gaveta e não interrompe a resposta. O Ctrl+, abre as configurações. Configurações → Geral ganhou a seção "Atalhos". |
| R7 | Erros na conversa | 6 | 9 | Um erro depois de uma resposta parcial vira uma linha dentro da mensagem ("A resposta parou: …"), e o mesmo erro não aparece também num aviso. "Na fila" sai por um caminho só. O seletor diz "Servidor desligado" só quando o servidor está desligado. |
| R8 | Ferramentas e Markdown | 5 | 8 | O cartão de ferramenta sem detalhe não tem mais a seta. Os links aparecem como texto, "texto (endereço)", sem navegar para fora do app, e as citações têm estilo próprio. |
| R9 | Interface própria do chat | 4 | 8 | As respostas usam o mesmo Markdown do agente. Nos anexos entraram um limite de tamanho, um aviso só para os arquivos recusados, o arrastar e soltar (o arrastar nativo do Tauri foi desligado na janela principal) e "Vídeos viram até 8 quadros". O botão de copiar mostra um sinal de feito. |
| R10 | Permissões | 6 | 9 | Os dois pedidos usam o mesmo texto ("Permitir nesta sessão") e a mesma explicação, que também vai para o leitor de tela. O Controle total agora pede confirmação, com "Cancelar" focado, e o Esc mantém o modo anterior. |
| R11 | Menus | 7 | 9 | Renomear salva quando o campo perde o foco. As aspas são tipográficas, e o aviso de mover ficou curto ("Conversa movida para X."). |
| R12 | Avisos | 5 | 8 | Uma fila de até três avisos, sem repetidos, com a duração pelo tamanho do texto. "Clique" substituiu "toque". O aviso de abrir com o Windows ficou curto. |
| R13 | Código morto | 5 | 9 | Saíram o seletor de modo do compositor (escondido desde 05/12) e o código ligado a ele, as regras `[hidden]` locais (o `bundle.css` já cobre todas), a cópia dos motivos na bandeja e o `nameOfView`. Fechar um menu sem quem o abriu não quebra mais. |
| R14 | Diagnóstico | 6 | 9 | Uma instalação que falha mantém o erro na linha, mostra "Instalando…" enquanto roda, e o guia dos agentes não cita mais a linha de pendências do início. |

**Decisões, também registradas no código:**
- Só "Encerrar o servidor" e o Controle total confirmam. Descarregar e trocar de modelo são baratos e reversíveis, por isso não confirmam.
- Os links do Markdown não navegam, porque o WebView tiraria o usuário do app.

**Fica registrado:**
- **O raciocínio não volta ao reabrir uma conversa da interface própria** (C-02). Corrigir pede mudar o esquema do banco, e é a interface de reserva.
- **Os nomes do menu de modelos não recebem o sufixo de desempate.** Hoje os nomes do app não colidem. Se um dia colidirem, só as telas do servidor mostram o sufixo.
- **O tamanho da instalação dos motores** continua "cerca de 1 GB". O backend ainda não manda o número.

## Verificação

**Na prévia, com a CSP do app:** nenhuma violação.
- **Painel lateral:**
  - a frase com o modelo escolhido;
  - a lente sem corte;
  - "Memória virtual";
  - o "Cabe" com "margem de 6,0 GiB de RAM agora".
- **Página completa:**
  - o cabeçalho "Servidor";
  - os nomes iguais aos do menu e da bandeja;
  - o detalhe em português;
  - "Não tem: Ferramentas, JSON estruturado, Raciocínio, Respostas (API)".
- **Bandeja:**
  - um estado só e "canary" em minúsculas;
  - com a leitura forçada a falhar: "O servidor não respondeu." com "Tentar de novo" e "Iniciar o servidor".
- **Teclado:**
  - Ctrl+, abre Geral, com a seção Atalhos;
  - em 960 × 640, com a gaveta do servidor aberta numa rodada do Agente, o Esc fechou só a gaveta e a resposta continuou.
- **Controle total:** a confirmação aparece com "Cancelar" focado; o Esc manteve "Perguntar".
- **Avisos:** quatro chamadas seguidas, uma repetida, mostraram três avisos em ordem.
- **Markdown:**
  - a lista, a citação e o código são desenhados;
  - o link sai como "a documentação (https://exemplo.org)", sem âncora.

**Não coberto:**
- O aviso de dados velhos na página e o desenho do texto durante o fluxo do chat. Os dois dependem de a janela estar visível (o relógio da página e o `requestAnimationFrame`), e o painel do navegador estava escondido. A lógica foi lida e os pedaços testados à parte.
- O arrastar e soltar real no WebView2.
- O app nativo e o servidor real.

**Testes:** `cargo fmt --all --check` e `cargo clippy --workspace --all-targets -- -D warnings` passaram; `cargo test --workspace` teve 588 aprovados (dois novos, sobre o nome dos modelos), 0 falhas e 2 ignorados (o teste ao vivo com GPU e a prévia manual); `node --check` passou em todos os scripts.
