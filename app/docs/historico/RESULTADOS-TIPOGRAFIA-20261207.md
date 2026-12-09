# Hierarquia visual do Ahri e Markdown no Agente

O refino aprovado em 07/12 ajusta a hierarquia da interface do IA_SH_2 e a leitura das respostas do Agente. O Llama Chat serviu de referência para a distinção entre texto corrido e ênfase.

## Interface

| Elemento | Antes | Depois |
| --- | --- | --- |
| Configurações | Títulos de seção em 500 e rótulos em 400 | Títulos em 600, rótulos em 500 e descrições em 400 |
| Conversa atual | Fundo igual ao de passar o ponteiro | Fundo mais evidente e peso 500 no item atual |
| Abas do Servidor | A aba ativa tinha o mesmo fundo das demais | A aba selecionada recebe o preenchimento monocromático e o foco continua separado |
| Modelos na gaveta | Seleção e passagem do ponteiro usavam o mesmo fundo | Modelo selecionado com contorno e peso 600, com foco restaurado quando a lista é atualizada |
| Cartões do Agente | Nome em 400 e avisos em 500 | Nome em 500, avisos em 600 e contorno de foco dentro do cartão |
| Abrir o diagnóstico | Cerca de 17 px de altura clicável | 28 px de altura clicável |
| Etiqueta de projeto na Memória | Algumas etiquetas mediam 19 px | 24 px de altura mínima para a etiqueta que abre o projeto |

[Configurações antes](../../design/ahri/evidencias/tipografia-20261207/configuracoes-antes.jpg) · [Configurações depois](../../design/ahri/evidencias/tipografia-20261207/configuracoes-claro.jpg) · [Servidor no WebView2](../../design/ahri/evidencias/tipografia-20261207/servidor-claro.jpg) · [Bandeja simulada](../../design/ahri/evidencias/tipografia-20261207/bandeja-simulada.jpg)

## Respostas

O mesmo renderizador atende o stream e a reabertura de conversas do Agente. Ele apresenta negrito, itálico, títulos, parágrafos, listas ordenadas e com marcadores, e código em linha ou em bloco. Blocos estáveis permanecem na página enquanto chegam trechos novos. Se o usuário seleciona um trecho que está mudando, a atualização desse trecho espera o fim da seleção.

O botão Copiar usa o Markdown original, incluindo listas, espaços e código. O corpo da resposta usa elementos DOM criados pelo app. Tags HTML recebidas ficam visíveis como texto. O lexer vem do pacote npm do Marked 18.3.0, de licença MIT. A cópia em `apps/desktop/ui/vendor/` carrega como recurso local e teve a referência ao mapa de código removida. [Versão do Marked](https://github.com/markedjs/marked/releases/tag/v18.3.0)

[Resposta do Agente no WebView2](../../design/ahri/evidencias/tipografia-20261207/agente-escuro.jpg)

## Verificação

- Tauri/WebView2 em demonstração com identificador próprio e perfil do WebView isolado. Os dados de resposta do Agente foram simulados na entrada de eventos da interface. O Llama Chat abriu contra o `mock-llm` do teste `chat_ui_preview`.
- Conferidos o delimitador do negrito dividido entre trechos, seleção de texto durante a geração, reabertura pelo histórico, interrupção com marcação incompleta, cópia integral, listas aninhadas, código longo e HTML inerte. Envio e cópia no Chat Personalizado conferidos no mesmo componente.
- Conferidos claro e escuro, áreas de 960 × 640 e 1280 × 820, barra lateral aberta e recolhida, navegação por teclado, foco após atualização dos modelos e opção de redução de movimento. A bandeja foi conferida com dados simulados no navegador a 400 × 640. As capturas comparativas de Configurações usam o navegador com a CSP do app.
- `cargo build -p desktop -p central-mcp`, clippy do desktop com todos os alvos e `-D warnings`, formatação Rust, sintaxe JavaScript e `git diff --check` passaram. A suíte do desktop teve 238 aprovados, 0 falhas e 2 ignorados.

Em uma sequência de ida ao Chat Personalizado e retorno ao Llama Chat com o Ahri escuro, o cabeçalho permaneceu escuro e o conteúdo do Llama Chat apareceu claro. A sequência também reproduziu o descompasso no WebView2 com os arquivos da interface anteriores ao refino.

A cobertura de execução usa a demonstração e os mocks. O ciclo físico da bandeja, o servidor instalado e a inferência com GPU ficam fora dessas verificações.
