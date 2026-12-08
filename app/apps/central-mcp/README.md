# central-mcp

Ponte MCP (stdio) que dá aos motores de agente acesso de **leitura** à memória pessoal. Cada chamada
de ferramenta pede antes a licença do app, por pipe nomeado. Sem licença, nada do banco é lido.

Quem lança o motor (o app) anexa este servidor em `session/new`, em `mcpServers`, como servidor stdio.

## Variáveis de ambiente (todas obrigatórias)

| Variável | O que é |
|---|---|
| `IA_SH_MEMORY_DB` | Arquivo `memoria.db` (aberto só para leitura) |
| `IA_SH_PIPE` | Caminho completo do pipe do app, como `\\.\pipe\ia-sh-memoria` |
| `IA_SH_TOKEN` | Segredo da sessão, gerado pelo app (`SessionRegistry::register`) |
| `IA_SH_SESSION` | Identificador da sessão |
| `IA_SH_SUBJECT` | Quem usa, como `opencode/qwen` (aparece no aviso e na auditoria) |

Se faltar alguma, o programa não inicia: escreve no stderr quais faltam (nunca os valores) e sai com código 2.
O mesmo vale se o banco não abrir.

## Ferramentas

| Ferramenta | Escopo | Parâmetros |
|---|---|---|
| `perfil_ler` | perfil | nenhum |
| `projetos_listar` | projetos | nenhum |
| `memoria_buscar` | memórias | `consulta`, `limite` (opcional, 1 a 20) |
| `memoria_ler` | memórias | `id` |

Se o usuário negar, o app não responder a tempo ou o pipe não existir, a ferramenta devolve um erro
MCP com o texto `Acesso negado pelo usuário.` e nenhum dado.

O stdout carrega só quadros MCP; avisos e erros vão para o stderr.

## Auditoria do que foi entregue

Cada pedido de licença leva `notify_delivery: true`. Se o app permitir, ele devolve o `audit_id` da
linha da auditoria e a ponte, depois de ler o banco e antes de responder ao agente, manda pela
**mesma conexão** o aviso `delivered` com os ids entregues (ids de memórias e de projetos; chaves do
perfil). O app grava os ids na linha daquela permissão (`result_ids`). Detalhes do protocolo estão
no topo de `crates/memory/src/broker.rs`.

- O aviso nunca é uma permissão: não pergunta nada ao usuário, só preenche `result_ids` da linha
  de uma permissão dada naquela conexão, uma vez.
- Se o aviso falhar (pipe caiu, demora de mais de 2 s, app recusou), a leitura já aconteceu e o
  agente recebe o resultado do mesmo jeito. A ponte escreve uma linha no stderr, e o app, ao fechar
  a conexão, grava na auditoria uma linha `delivery_unconfirmed` com a mesma sessão, ferramenta e
  consulta: a leitura foi permitida, mas não se sabe o que foi entregue.
- Um app antigo, que não conhece o aviso, não devolve `audit_id`, e a ponte não manda nada.
