# Acompanhamento da prévia Ahri

Este arquivo acompanha somente a worktree `codex/ahri-ui-preview-20261128`. O backlog geral continua na pasta principal do IA_SH_2 e não foi editado.

## UI-AHRI-02 — Simplificar fundo e botão de criação

- **Estado:** feito em 28/11/2026 na prévia; aprovado pelo dono para versionamento.
- **Pedido:** retirar partículas e imagens de fundo por enquanto; trocar “Nova conversa” por “Novo”, sem contorno.
- **Arquivos:** `apps/desktop/ui/{painel.html,ahri.css,ahri.js}`, documentação da prévia e captura em `design/ahri/`.
- **Validação:** inspeção visual e DOM no navegador, clique em Novo, console, sintaxe JavaScript e verificação do diff.
- **O que ficou:** eventual integração no app; versão salva no commit local `51fb164`, sem compilação Tauri, push ou merge.
- **Resultados:** [RESULTADOS-INTERFACE-AHRI.md](RESULTADOS-INTERFACE-AHRI.md).

## UI-AHRI-03 — Seletores na faixa inferior da caixa de mensagem

- **Estado:** comparação realizada em 28/11/2026; substituída pela variação UI-AHRI-04.
- **Pedido:** Chat/Agente e modelo dentro da caixa de mensagem, na parte inferior, conforme a referência fornecida.
- **Arquivos:** `apps/desktop/ui/{painel.html,ahri.css}`, documentação e capturas em `design/ahri/evidencias/`.
- **Resultado:** texto na área superior; adicionar recursos, modo, modelo e envio na faixa inferior interna. Mesma estrutura na abertura e nas conversas.
- **Validação:** troca de modo, troca de modelo, envio demonstrativo em streaming e ausência de overflow horizontal em 390px. Controles contidos nos limites da caixa; console sem erros.
- **O que ficou:** variação ainda sem commit para avaliação; a base anterior está versionada em `51fb164`. Backend e pasta principal preservados.

## UI-AHRI-04 — Seletores abaixo da caixa de mensagem

- **Estado:** feito em 28/11/2026 na prévia; aguardando revisão visual do dono.
- **Pedido:** experimentar Chat/Agente e modelo abaixo da input bar.
- **Resultado:** seletores abaixo e fora do vidro; +, parar e enviar permanecem dentro. Aplicado na abertura e nas conversas.
- **Arquivos:** `apps/desktop/ui/{painel.html,ahri.css}`, documentação e capturas em `design/ahri/evidencias/`.
- **Validação:** troca de modo, abertura e fechamento do menu de modelo, posição externa confirmada no DOM; largura de 390px sem overflow; console sem erros; diff sem erros.
- **O que ficou:** revisão visual; sem novo commit, push, merge ou alteração de backend.

## UI-AHRI-05 — Painel de recursos alinhado e caixa mais fina

- **Estado:** feito em 28/11/2026 na prévia; aprovado pelo dono para versionamento.
- **Pedido:** painel de recursos com a mesma largura horizontal da input bar e caixa de mensagem mais fina.
- **Arquivos:** `apps/desktop/ui/{painel.html,painel.js,ahri.css}`, documentação e capturas da prévia.
- **Resultado:** painel alinhado às bordas da caixa, acima ou abaixo conforme o espaço disponível, sem sobreposição. Duas colunas em largura ampla e uma em largura estreita. Caixa inicial reduzida de aproximadamente 134 para 110px; seletores continuam abaixo.
- **Validação:** abertura e conversa com caixa e painel de 800px; bordas alinhadas e sem sobreposição. Em viewport de 390px, ambos com aproximadamente 362px, dentro da tela. Abertura durante a animação e fechamento por Escape conferidos; console, sintaxe JavaScript e diff sem erros.
- **O que ficou:** integração no aplicativo; commit local solicitado pelo dono, sem push, merge, backend real ou build Tauri.
