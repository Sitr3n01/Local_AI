# Prévia da interface Ahri

Prévia visual isolada do IA_SH_2, preparada em 28/11/2026. A abertura usa fundo neutro, sem imagens ou partículas, com o compositor flutuante junto à base. O botão lateral é “Novo”, sem contorno. Não há seletor de personagem, cartões de sugestões nem painel de boas-vindas.

Os temas claro e escuro usam destaques em branco, preto e cinzas, sem rosa ou violeta na paleta da interface. Imagens mantêm suas cores naturais. Seleções, ações e menus abertos têm contraste definido; o vidro continua presente, com reflexos discretos.

Na área de conversa não há avatares nem cabeçalho de perfil/modelo. Apenas as mensagens do usuário têm balão, alinhado à direita. As respostas do assistente aparecem diretamente no fundo, com ação de copiar abaixo. Esta revisão foi aprovada pelo dono para versionamento em 28/11/2026.

A área de conversa está versionada em `1b30a6b`. Os ajustes seguintes retiram as cápsulas de modo, motor e modelo, inclusive com menu aberto e no hover, e deixam apenas o nome do chat no cabeçalho. O dono aprovou esse ponto de design para versionamento local em 28/11/2026.

Variação atual: barra de aproximadamente 54px, com + antes do texto e envio à direita; modo, motor e modelo abaixo, com seletores e menus de mesmo estilo. O motor fica imediatamente antes do modelo e mostra o nome escolhido. Ambiente local saiu do cabeçalho. Avisos reunidos em uma linha no rodapé e conjunto mais próximo da base. O painel de recursos mantém a largura da caixa. Os refinamentos posteriores à base `1edabe0` foram aprovados pelo dono para versionamento em 28/11/2026.

Perfil, configurações e tema estão juntos no rodapé compacto da sidebar, com ícones menores. O tema não fica mais no cabeçalho.

O usuário abre um menu contextual com perfil, configurações, aparência, memória e Sobre. A sidebar segue de Novo diretamente para Projetos, Fixados e Recentes, sem os três atalhos anteriores. Conversas e fixação são exemplos da prévia.

A sidebar tem itens uniformes de 40px com texto de 14px e destaque sem degradê ou faixa lateral. Não tem animações nem transições. No topo aparece somente o apelido do perfil, sem logo ou frase.

- Branch: `codex/ahri-ui-preview-20261128`.
- Worktree: `C:\Users\Sitr3n\Documents\Github\IA_SH_2-ahri-ui`.
- Interface: [abrir prévia](http://127.0.0.1:4328/apps/desktop/ui/painel.html).
- Análise e limites: [PORTABILIDADE.md](PORTABILIDADE.md).

Para servir novamente, a partir da raiz desta worktree:

```powershell
python -I -m http.server 4328 --bind 127.0.0.1 --directory .
```

Abra `http://127.0.0.1:4328/apps/desktop/ui/painel.html`. O HTML também pode ser aberto diretamente; armazenamento local e recursos do navegador podem variar nesse caso.

A interface usa dados de demonstração fora do Tauri. Enviar uma mensagem não chama o servidor de IA. O botão de lua/sol alterna o tema. Em Usuário → Todas as configurações fica a redução de movimento.

## Evidências

Versão atual:

- [Seletores sem cápsula](evidencias/seletores-sem-capsula-claro.jpg).

- [Conversa sem avatares: claro](evidencias/chat-resposta-livre-claro.jpg) e [escuro](evidencias/chat-resposta-livre-escuro.jpg).

- [Tema claro com imagens coloridas](evidencias/tema-neutro-imagens-coloridas-claro.jpg) e [escuro com menu aberto](evidencias/tema-neutro-imagens-coloridas-escuro.jpg).

- [Tema monocromático claro](evidencias/tema-monocromatico-claro.jpg) e [escuro](evidencias/tema-monocromatico-escuro.jpg).

- [Sidebar uniforme clara](evidencias/sidebar-uniforme.jpg) e [escura](evidencias/sidebar-uniforme-escura.jpg).

- [Menu do usuário](evidencias/menu-usuario.jpg).
- [Projetos, Fixados e Recentes](evidencias/sidebar-projetos-fixados.jpg).

![Rodapé compacto da sidebar](evidencias/sidebar-rodape.jpg)

![Rodapé no tema escuro](evidencias/sidebar-rodape-escuro.jpg)

Detalhe da barra de mensagem:

![Seletor de motor antes do modelo](evidencias/seletor-motor-detalhe.jpg)

Comparação anterior, com a barra compacta:

![Barra compacta e avisos em uma linha](evidencias/barra-compacta-detalhe.jpg)

Comparação anterior, com o novo seletor de modo:

![Seletor de modo com o mesmo estilo do modelo](evidencias/seletor-modo.jpg)

Versão aprovada em `1edabe0`:

![Painel de recursos alinhado à caixa mais fina](evidencias/recursos-alinhados.jpg)

Comparação anterior, com seletores abaixo:

![Seletores abaixo da caixa de mensagem](evidencias/barra-abaixo.jpg)

Comparação anterior, com seletores internos:

![Seletores dentro da caixa de mensagem](evidencias/barra-interna.jpg)

Versão anterior, salva em `51fb164`:

![Abertura com fundo neutro e botão Novo sem contorno](evidencias/inicio-neutro.jpg)

Capturas históricas da primeira adaptação, anteriores à remoção de fundos e partículas:

![Abertura clara](evidencias/inicio-claro-1280.jpg)

![Abertura escura](evidencias/inicio-escuro-1280.jpg)

![Conversa escura](evidencias/conversa-escuro-1280.jpg)

![Layout estreito](evidencias/mobile-390.jpg)
