# Interface Ahri — revisão de 28/11/2026

Prévia isolada em `C:\Users\Sitr3n\Documents\Github\IA_SH_2-ahri-ui`.

As partículas e as referências aos fundos ilustrados foram removidas da interface ativa. A abertura usa a cor neutra do tema. O botão lateral agora mostra “Novo”, sem borda nem sombra, mantendo o atalho Ctrl K e o foco visível pelo teclado. O vidro e as animações dos controles, compositor e mensagens continuam ativos.

O controle de modo foco deixou de ser exibido, pois não há fundo ou partículas para alternar. A redução de movimento continua nas Preferências. As imagens originais permanecem nos assets para uma eventual retomada, conforme o pedido de retirar os fundos por enquanto.

No navegador, o clique em Novo abriu a rota inicial. A inspeção confirmou ausência das camadas decorativas, fundo sem imagem, borda zero no botão e vidro preservado no compositor. Console sem erros. `node --check apps/desktop/ui/ahri.js` e `git diff --check` passaram.

Captura atual: [inicio-neutro.jpg](../design/ahri/evidencias/inicio-neutro.jpg). Esta revisão não altera o backend nem comprova o comportamento do executável Tauri.
