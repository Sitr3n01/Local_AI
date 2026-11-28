# Prévia da interface Ahri

Prévia visual isolada do IA_SH_2, preparada em 28/11/2026. A abertura usa fundo neutro, sem imagens ou partículas, com o compositor flutuante junto à base. O botão lateral é “Novo”, sem contorno. Não há seletor de aparência, cartões de sugestões nem painel de boas-vindas.

Variação atual: caixa mais fina; texto, + e envio dentro dela; Chat/Agente e modelo abaixo, fora do vidro. O painel de recursos tem a mesma largura da caixa e abre sem sobrepor o texto. A base anterior está salva no commit `51fb164`; esta disposição está na worktree para revisão.

- Branch: `codex/ahri-ui-preview-20261128`.
- Worktree: `C:\Users\Sitr3n\Documents\Github\IA_SH_2-ahri-ui`.
- Interface: [abrir prévia](http://127.0.0.1:4328/apps/desktop/ui/painel.html).
- Análise e limites: [PORTABILIDADE.md](PORTABILIDADE.md).

Para servir novamente, a partir da raiz desta worktree:

```powershell
python -I -m http.server 4328 --bind 127.0.0.1 --directory .
```

Abra `http://127.0.0.1:4328/apps/desktop/ui/painel.html`. O HTML também pode ser aberto diretamente; armazenamento local e recursos do navegador podem variar nesse caso.

A interface usa dados de demonstração fora do Tauri. Enviar uma mensagem não chama o servidor de IA. O botão de lua/sol alterna o tema. Em Usuário → Preferências fica a redução de movimento.

## Evidências

Versão atual:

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
