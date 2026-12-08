# Contrato: perfis de modelo, contexto adaptável e amostragem (v1, 29/11/2026)

Este é o acordo entre o servidor (`server/`, edge em Go) e o app Local AI (`app/`), que inclui os motores que o app lança. As duas trilhas implementam exatamente isto. Se algo precisar mudar, mude aqui primeiro.

## Vocabulário
- **Modo:** `chat` | `agent`.
- **Degrau** (tier): nome = `context_tokens / 1024` seguido de `k`. Os degraus usados são `32k`, `64k`, `128k`, `256k` e `1024k`. A UI mostra o `1024k` como "1M".
- **Contexto pedido:** `auto` ou o nome de um degrau.
- **Raciocínio** (thinking): `on` | `off`.
- **Esforço:** `low` | `medium` | `high` | `xhigh` | `max`, do menor para o maior. A UI mostra "baixo", "médio", "alto", "muito alto" e "máximo". Cada modelo declara quais níveis suporta.
- **Classe de peso:** `light` | `heavy`. É informativa: a regra de esforço vem nas listas por modo.
- **Campos de amostragem:** `temperature`, `top_p`, `top_k`, `min_p`, `presence_penalty`, `repeat_penalty`. Mais `max_tokens`.

## Faixas válidas
| Campo | Faixa |
|---|---|
| temperature | 0 a 2 |
| top_p | maior que 0, até 1 |
| top_k | 0 a 200 (inteiro) |
| min_p | 0 a 1 |
| presence_penalty | −2 a 2 |
| repeat_penalty | 0,5 a 2 |
| max_tokens | 1 até a saída máxima do degrau |

Um valor fora da faixa é descartado: vale como se não tivesse sido enviado, e o servidor conta o descarte. Ele nunca causa um 400.

## Cabeçalhos da requisição
### `X-CIA-Context`
- Pode ser `auto` ou um nome de degrau. Se faltar, vale `auto`.
- Com um degrau, o pedido quer dizer **"pelo menos este degrau"**:
  - se um degrau maior do mesmo modelo já estiver carregado, ele é usado sem recarga;
  - se o carregado for menor, o pedido carrega o degrau pedido.
- Um degrau `experimental` só é usado quando pedido pelo nome. O modo `auto` nunca o escolhe.
- Um degrau desconhecido ou acima do maior do modelo é tratado como `auto`, e o servidor registra no status.

### `X-CIA-Sampling`
Uma linha de pares `chave=valor` separados por vírgula, com espaços opcionais, de no máximo 512 bytes. As chaves são:

| Chave | Valores | Obrigatória |
|---|---|---|
| `v` | `1` | sim (sem `v=1`, o cabeçalho inteiro é ignorado) |
| `mode` | `chat` \| `agent` | não |
| `apply` | `fill` \| `override` \| `none` | não (padrão `fill`) |
| campos de amostragem | número | não |
| `thinking` | `on` \| `off` | não |
| `effort` | um nível | não |
| `max_tokens` | inteiro | não |

- Chaves desconhecidas são ignoradas, e o valor do cabeçalho nunca entra em log.
- O app gera a linha numa ordem estável: `v`, `mode` e `apply`, seguidas dos campos em ordem alfabética.
- Exemplo: `v=1, mode=agent, apply=override, effort=medium, temperature=0.6, top_k=20`.

### `X-CIA-Mode`
- Recebe `chat` | `agent`, para clientes que não usam `X-CIA-Sampling`.
- **Ordem de decisão do modo:**
  1. o `mode` dentro de `X-CIA-Sampling`;
  2. o `X-CIA-Mode`;
  3. ferramentas presentes ou a rota Responses: `agent`;
  4. senão, `chat`.

### `X-CIA-Client`
Continua como está (rótulo de fila, ADR 0026). O app e os motores que ele lança passam a enviar `ia-sh`, o rótulo que o servidor já conhece (`clientCentralApp`), em vez de `ia-sh-2`. Quem faz a troca é o app (A1 e A4); o servidor não muda.

## Cabeçalhos da resposta (rotas de inferência)
| Cabeçalho | Valor |
|---|---|
| `X-CIA-Context-Tier` | o degrau que atendeu |
| `X-CIA-Context-Window` | os tokens desse degrau |
| `X-CIA-Context-Event` | `none` \| `cold` (carregou do zero) \| `switch` (trocou de modelo) \| `grow` (subiu de degrau) \| `retry-grow` (subiu depois de um estouro) |
| `X-CIA-Sampling-Applied` | `mode=<m>, set=<conjunto>, header=<campos>, body=<campos>, preset=<campos>`: só os nomes dos campos, nunca os valores |

## Precedência
| Campo | `apply=fill` (padrão: Eigent, MCP e terceiros) | `apply=override` (o app e os motores dele) | `apply=none` (benchmarks e qualificação) |
|---|---|---|---|
| amostragem | cabeçalho > corpo > padrão do modo > padrão do runtime | cabeçalho > padrão do modo > corpo > runtime | cabeçalho > corpo > runtime |
| thinking | cabeçalho > corpo > padrão do modo | igual | cabeçalho > corpo |
| effort | cabeçalho > corpo > padrão do modo, traduzido pelo `reasoning_control` do modelo | igual | cabeçalho > corpo |
| max_tokens | o menor entre cabeçalho, corpo ou padrão | igual | o menor entre cabeçalho e corpo |

Limites que valem sempre:
- **Saída:** `max_tokens` nunca passa da saída máxima do degrau.
- **Modelos sem `capabilities.reasoning`:**
  - `thinking` só aceita `off`;
  - o padrão nunca injeta raciocínio nem esforço;
  - um corpo com esforço diferente de `none` continua recebendo 400, a menos que o cabeçalho mande `thinking=off`.
- **Pedidos Anthropic sem intenção de raciocínio** (sem `thinking` e sem `output_config` no corpo): o `thinking=on` do cabeçalho não liga o raciocínio. Isso evita que chamadas pequenas, como títulos, raciocinem no esforço máximo.
- **Esforço experimental:** o servidor não barra nenhum nível. Quem aplica a regra de níveis livres e experimentais é o app.

## Bloco `cia` em `GET /v1/models` (só no catálogo OpenAI)
- O campo `context_length` passa a ser o teto do modo automático: o maior degrau não experimental que a admissão aceita agora.
- O bloco abaixo vem dentro de cada modelo. Um servidor antigo não o envia, e o app então trata o modelo como fixo: um degrau com `context_length`, sem padrões de amostragem.

```json
"cia": {
  "v": 1,
  "weight_class": "heavy",
  "context": {
    "default": "auto",
    "auto_ceiling": "128k",
    "tiers": [
      {"name": "32k",  "tokens": 32768,  "max_output_tokens": 8192, "compact_threshold_tokens": 24576,  "experimental": false, "admissible": true},
      {"name": "64k",  "tokens": 65536,  "max_output_tokens": 8192, "compact_threshold_tokens": 53248,  "experimental": false, "admissible": true},
      {"name": "128k", "tokens": 131072, "max_output_tokens": 8192, "compact_threshold_tokens": 114688, "experimental": false, "admissible": true}
    ]
  },
  "reasoning": {
    "qualified": true,
    "thinking_toggle": true,
    "effort_levels": ["low", "medium", "xhigh"]
  },
  "modes": {
    "chat": {
      "thinking": "on",
      "effort": {"default": "low", "selectable": ["low"], "experimental": ["medium", "xhigh"]},
      "set": "thinking",
      "sampling": {"temperature": 1.0, "top_p": 0.95, "top_k": 20, "min_p": 0.0, "presence_penalty": 0.0, "repeat_penalty": 1.0},
      "set_when_thinking_off": "instruct",
      "sampling_when_thinking_off": {"temperature": 0.7, "top_p": 0.8, "top_k": 20, "min_p": 0.0, "presence_penalty": 1.5, "repeat_penalty": 1.0},
      "max_tokens": 8192
    },
    "agent": {
      "thinking": "on",
      "effort": {"default": "medium", "selectable": ["medium"], "experimental": ["xhigh"]},
      "set": "thinking",
      "sampling": {"temperature": 1.0, "top_p": 0.95, "top_k": 20, "min_p": 0.0, "presence_penalty": 0.0, "repeat_penalty": 1.0},
      "set_when_thinking_off": "instruct",
      "sampling_when_thinking_off": {"temperature": 0.7, "top_p": 0.8, "top_k": 20, "min_p": 0.0, "presence_penalty": 1.5, "repeat_penalty": 1.0},
      "max_tokens": 8192
    }
  }
}
```

- Um modo que o modelo não atende (pelo papel no app ou porque não tem ferramentas) pode vir ausente.
- Um campo de amostragem ausente em `sampling` quer dizer "padrão do runtime".
- `admissible` diz se o degrau cabe agora, pela admissão estática. Um degrau experimental só aparece como admissível depois de medido.

## Estouro de contexto
**Rotas OpenAI** (`/v1/chat/completions`, `/v1/completions`, `/v1/responses`): HTTP 400, antes de qualquer byte de SSE.
```json
{"error": {"type": "invalid_request_error", "code": "context_length_exceeded",
  "message": "O prompt tem 70210 tokens; o degrau 64k aceita 65536.",
  "n_prompt_tokens": 70210, "n_ctx": 65536, "tier": "64k"}}
```

**Rota Anthropic** (`/v1/messages`): HTTP 400.
```json
{"type": "error", "error": {"type": "invalid_request_error",
  "message": "prompt is too long: 70210 tokens > 65536 maximum"}}
```

No `auto`, o servidor sobe de degrau e tenta de novo **uma vez** antes de devolver esse erro. No manual, o erro volta direto. Quem recebe o erro apara o histórico (chat) ou compacta (motores).

## Status (`GET :18091/api/v1/status`, aditivo)
- `models[i].loaded_tier`: o nome do degrau, ou `null`.
- `gate.reloading`: `{model, tier, reason: "cold"|"switch"|"grow"|"retry-grow", since_ms}` ou `null`. O app usa isso para mostrar "ampliando o contexto".

## App: preferências do usuário (`%APPDATA%\app.local-ai.desktop\model-prefs.toml`)
Só guarda as sobrescritas. Os padrões sempre vêm do bloco `cia`.
```toml
version = 1

[model."qwen36-35b-a3b-huge-256k".chat]
context = "auto"
thinking = "off"
temperature = 0.7

[model."qwen36-35b-a3b-huge-256k".agent]
context = "128k"
effort = "high"
max_tokens = 16384
```
- **Campo inválido:** um tipo errado, um valor fora da faixa ou um nível desconhecido cai sozinho, com um aviso. Um arquivo que não é TOML vira `.bak`, como o `settings.toml`.
- **Interruptor:** `experimental_effort: bool` fica no `settings.toml`, com padrão `false`. Com ele desligado, um nível que só existe em `experimental` cai para o padrão do modo, com um aviso.
- **Migração:** o `effort` global de hoje vira, uma vez, o esforço do modelo de chat e do modelo de agente atuais, se for um nível livre deles.

## Motores: como os cabeçalhos chegam

| Motor | Cabeçalhos | Janela de contexto |
|---|---|---|
| OpenCode | `options.headers` do provider | `limit.context` e `limit.output` |
| Claude | `ANTHROPIC_CUSTOM_HEADERS`, uma linha `Nome: valor` por cabeçalho | `CLAUDE_CODE_MAX_CONTEXT_TOKENS`, `CLAUDE_CODE_AUTO_COMPACT_WINDOW` e `CLAUDE_CODE_MAX_OUTPUT_TOKENS`; o raciocínio vai em `MAX_THINKING_TOKENS` (`0` desliga) |
| Codex | `http_headers` no provider do `config.toml` | `model_context_window` e `model_auto_compact_token_limit` |

- **Janela informada ao motor:** no `auto`, é o teto (`auto_ceiling`); no manual, é o degrau escolhido.
- **Compactação:** usa o `compact_threshold_tokens` desse degrau.
