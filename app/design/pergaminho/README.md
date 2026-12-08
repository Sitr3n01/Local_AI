# Pergaminho

Interface do IA_SH_2 baseada na referência fornecida: papel quente, tinta escura, bordas finas e um único acento Deep Teal. Esta revisão substitui as decisões visuais da primeira versão.

## Abrir a prévia

Na raiz do repositório:

```powershell
python -I -m http.server 8765 --bind 127.0.0.1 --directory design/pergaminho
```

A mesma prévia está em `.claude/launch.json` como `pergaminho-preview`.

- Interface: [http://127.0.0.1:8765/preview/painel.html](http://127.0.0.1:8765/preview/painel.html)
- Componentes: [http://127.0.0.1:8765/preview/componentes.html](http://127.0.0.1:8765/preview/componentes.html)

Também é possível abrir os HTML diretamente. Não há dependências de rede, bibliotecas ou build de frontend.

## Referência visual

| Papel | Token | Valor |
|---|---|---|
| Canvas | `color-parchment` | `#faf8f5` |
| Cartões | `color-soft-paper` | `#fdfbfa` |
| Bordas de 1px | `color-warm-mist` | `#d1d1cd` |
| Desativado / decorativo | `color-ash` | `#92918b` |
| Texto secundário | `color-graphite` | `#72706b` |
| Texto principal / ações | `color-ink` | `#27251e` |
| Contraste máximo | `color-pure-black` | `#000000` |
| Seleção / selo NOVO | `color-deep-teal` | `#016a71` |

O valor incompleto `#27251` da referência foi normalizado para Ink, `#27251e`. Os nomes canônicos de cor, fonte, escala, espaçamento, raios e superfícies estão disponíveis no CSS. Aliases como `canvas`, `ink` e `accent` mantêm a compatibilidade dos componentes.

- Fonte da prévia: Segoe UI local, explicitamente definida em `font-interface`, com fallback de sistema. Não há carregamento de fontes pela rede.
- Escala: 11, 12, 14 e 16px, entrelinha 1,43, pesos 400 e 500, espaçamento entre letras zero.
- Hierarquia: títulos em 16px/500, respostas em 16px/400; controles e navegação em 14px/400; títulos de sugestões em 14px/500; informações secundárias em 12px; selos e atalhos em 11px.
- Controles: altura de 40px para botões, botões de ícone, chips, seletores e trilho Chat/Agente. Ícones de interface de 16px; a marca e os avatares mantêm suas escalas próprias. Os aliases `control-height`, `control-inner-height`, `icon-size` e `avatar-size` centralizam essas medidas.
- Grade: 4, 8, 12, 16 e 32px. 16px dentro de cartões e 32px entre seções.
- Layout: barra lateral de 260px, blocos de ferramentas até 900px, leitura e compositores até 640px, com um eixo comum de alinhamento.
- Raios: botões 6px; campos, compositor e seleção da navegação 12px; cartões 16px; chips e selos 9999px.
- Bordas: 1px Warm Mist. Foco visível de 2px em Deep Teal sólido, com afastamento de 2px, inclusive no compositor.
- Sombra: somente `rgba(0,0,0,.08) 0 1px 2px 0`, nas sugestões.
- Superfícies: Parchment e Soft Paper. Sem branco puro, gradientes, blur, imagens decorativas ou outras cores de destaque.
- Teal aparece na navegação selecionada, no slider, no selo NOVO e no foco. Menus de modelo e esforço usam fundo neutro e check para seleção. Graphite é o texto secundário; Ash fica restrito a componentes inativos e decoração.
- Avisos, erros e diffs usam ícones, palavras e sinais +/− na paleta neutra. Os aliases legados `danger` e `warning` não introduzem novas cores.
- O tema desta entrega é claro. A paleta escura anterior foi retirada para manter a referência.

## Fluxos da prévia

- Sidebar: Nova seção sem contorno, seguida de um grupo recolhível de recursos futuros com rótulos placeholder, Projetos e Recentes; perfil e configurações unificados no rodapé, mostrando avatar e apelido.
- Projetos e conversas: o projeto expande suas conversas; cada conversa tem rota e seleção persistente próprias. O cabeçalho distingue Espaço pessoal de Projeto IA_SH_2. Rascunhos e mensagens de demonstração ficam separados por conversa durante a aba.
- Menus e sidebar: grupos separados por espaçamento, sem divisores horizontais, inclusive no layout estreito e junto ao perfil.
- Início: sugestões preenchem o compositor; botão + e slider Chat/Agente à esquerda; modelo à direita, com Esforço (Baixo, Médio e Alto) dentro de seu menu; nova conversa por Ctrl/Cmd K.
- Recursos: o + abre um painel contextual com anexos e prévias de arquivos da nuvem, plugins, projetos, pesquisa aprofundada, conselho de modelos e skills. Recursos futuros aparecem como Em breve e não executam ações.
- Conversa: envio local de mensagem com resposta explicitamente demonstrativa; Shift Enter insere uma linha.
- Compositor compartilhado: home, conversa e agente usam a mesma disposição de +, Chat/Agente, modelo e envio. Os menus de recursos e modelo, incluindo esforço, acompanham o botão que os abriu e devolvem o foco a ele. A troca de modo preserva o rascunho.
- Agente: atividades expansíveis, proposta de diff e pedido de permissão com permitir uma vez, negar e revogar/rever pedido. Opções de autorização explicam comando, projeto, motor e duração até fechar a aba; o comportamento permanece demonstrativo.
- Memória: seleção de Perfil, Projetos e Memórias com resumo explícito do escopo.
- Configurações: painel amplo com busca de categorias, navegação lateral e conteúdo à direita. Conta mantém nome, apelido e foto como rascunho até Salvar alterações. O botão só habilita com mudanças; há descarte explícito, validação junto ao campo e confirmação de salvamento. Fechar e reabrir preserva o rascunho nesta aba; o apelido salvo aparece na sidebar. Preferências inclui atalho de envio e movimento reduzido. Há categorias para personalização, memória, notificações, modelos e agentes, uso, conectores, plugins e informações do app. Recursos futuros ficam como Em breve; Hermes permanece indisponível.
- Anexos: exibição e remoção do nome do arquivo, sem leitura nem transmissão do conteúdo.
- Layout estreito: navegação em painel recolhível; sugestões em uma coluna; formulários e diálogos adaptáveis.

Todos os dados são exemplos. Não há conexão com LLM, execução de comandos, persistência de autorização nem leitura de memória. O rodapé identifica a prévia; ela não comprova funcionamento do backend Rust.

## Arquivos e manutenção

`tokens.json` é a fonte dos tokens; gere `tokens.css` com:

```powershell
python -I design/pergaminho/build_tokens.py
```

`components/bundle.css` contém os componentes compartilhados. Cada `components/*/preview.html` inclui seus estilos e pode ser aberto sozinho. `preview/painel.html`, `painel.css` e `painel.js` compõem a interface interativa; `configuracoes.css` e `configuracoes.js` cuidam do painel de configurações; `preview/componentes.html` reúne a paleta, tipografia e exemplos. Perfil, foto e preferências só duram nesta aba; não há upload nem persistência no servidor.

Mantenha os componentes na escala da referência e os pedidos de permissão explícitos. Uma escolha nesta prévia é somente estado visual e não deve ser reutilizada como autorização na implementação do aplicativo.
