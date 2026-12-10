//! Erros do cliente do edge, com mensagens em português.

/// Falha ao falar com o servidor local.
#[derive(Debug, thiserror::Error)]
pub enum EdgeError {
    /// Conexão recusada ou fora do ar.
    #[error("O servidor local não está rodando.")]
    NotRunning,
    /// 401 ou 403: a chave falta ou não vale.
    #[error("O servidor local recusou a credencial (chave ausente ou inválida).")]
    Credential,
    /// O Gerenciador de Credenciais do Windows falhou (o código é o do Windows; nunca o segredo).
    #[error("Não foi possível ler a credencial do Windows (erro {code}).")]
    CredentialStore { code: u32 },
    /// 429: a fila está cheia; `retry_after_s` vem do cabeçalho `Retry-After`.
    #[error("{}", busy_text(*.retry_after_s))]
    Busy { retry_after_s: Option<u64> },
    /// 503 com `insufficient_capacity`: o modelo não cabe agora. `message` é o texto do edge, que
    /// já diz quanto falta e o que fechar.
    #[error("{message}")]
    Capacity { message: String },
    /// 5xx, com um trecho curto do corpo.
    #[error("Erro do servidor local ({status}): {body}")]
    Server { status: u16, body: String },
    /// Outro 4xx: o pedido foi recusado.
    #[error("O servidor local recusou o pedido ({status}): {body}")]
    Rejected { status: u16, body: String },
    /// 400: o prompt não cabe no contexto. Quem recebe apara o histórico (chat) ou compacta (motores).
    #[error("{}", overflow_text(*.n_prompt, *.n_ctx, .tier.as_deref()))]
    ContextOverflow {
        /// Tokens do prompt, como o servidor contou.
        n_prompt: u64,
        /// Janela que atendeu o pedido.
        n_ctx: u64,
        /// Degrau que atendeu (ausente no formato Anthropic).
        tier: Option<String>,
    },
    /// Resposta que não segue o formato esperado.
    #[error("Resposta inesperada do servidor local: {0}")]
    Protocol(String),
    /// Qualquer outra falha de rede; o texto é uma frase curta em português (veja
    /// [`network_reason`]), nunca a mensagem crua do `reqwest`.
    #[error("Falha de rede ao falar com o servidor local: {0}")]
    Network(String),
}

/// Atalho para resultados do cliente.
pub type Result<T> = std::result::Result<T, EdgeError>;

fn busy_text(retry_after_s: Option<u64>) -> String {
    match retry_after_s {
        Some(s) => format!("O servidor local está ocupado. Tente de novo em {s} s."),
        None => "O servidor local está ocupado. Tente de novo em instantes.".into(),
    }
}

fn overflow_text(n_prompt: u64, n_ctx: u64, tier: Option<&str>) -> String {
    let window = match tier {
        Some(t) => format!("o degrau {t} aceita {n_ctx}"),
        None => format!("a janela aceita {n_ctx}"),
    };
    format!(
        "O prompt tem {n_prompt} tokens, mas {window}. Apare o histórico ou escolha um contexto maior."
    )
}

/// Reconhece a recusa por memória (`error.code = insufficient_capacity`) e devolve o texto do edge.
pub(crate) fn parse_capacity(body: &str) -> Option<String> {
    let v = serde_json::from_str::<serde_json::Value>(body).ok()?;
    let err = v.get("error")?;
    if err.get("code").and_then(|c| c.as_str()) != Some("insufficient_capacity") {
        return None;
    }
    let message = err
        .get("message")
        .and_then(|m| m.as_str())
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .unwrap_or("O modelo não cabe com as margens de segurança atuais.");
    Some(message.to_owned())
}

/// Reconhece o estouro de contexto num corpo de erro, nos dois formatos do contrato:
/// OpenAI (`error.code = context_length_exceeded`, com os números) e Anthropic
/// (`prompt is too long: N tokens > M maximum`).
pub fn parse_context_overflow(body: &str) -> Option<EdgeError> {
    let v = serde_json::from_str::<serde_json::Value>(body).ok()?;
    context_overflow_in(&v)
}

/// Como [`parse_context_overflow`], sobre um JSON já lido (`{"error": {...}}`).
pub(crate) fn context_overflow_in(v: &serde_json::Value) -> Option<EdgeError> {
    let err = v.get("error")?;
    let message = err.get("message").and_then(|m| m.as_str()).unwrap_or("");
    let is_openai = err.get("code").and_then(|c| c.as_str()) == Some("context_length_exceeded");
    if is_openai {
        let n = |k: &str| err.get(k).and_then(|x| x.as_u64());
        if let (Some(n_prompt), Some(n_ctx)) = (n("n_prompt_tokens"), n("n_ctx")) {
            return Some(EdgeError::ContextOverflow {
                n_prompt,
                n_ctx,
                tier: err.get("tier").and_then(|t| t.as_str()).map(str::to_owned),
            });
        }
    }
    let rest = message.strip_prefix("prompt is too long:")?;
    let (n_prompt, rest) = rest.trim_start().split_once(" tokens >")?;
    let n_ctx = rest.split_whitespace().next()?;
    Some(EdgeError::ContextOverflow {
        n_prompt: n_prompt.trim().parse().ok()?,
        n_ctx: n_ctx.parse().ok()?,
        tier: None,
    })
}

impl From<reqwest::Error> for EdgeError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() {
            EdgeError::NotRunning
        } else {
            EdgeError::Network(network_reason(&e).to_owned())
        }
    }
}

/// A causa de uma falha de rede em poucas palavras, em português.
fn network_reason(e: &reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "o servidor demorou demais para responder."
    } else if e.is_decode() || e.is_body() {
        "a resposta chegou incompleta ou ilegível."
    } else if e.is_request() || e.is_builder() {
        "não foi possível enviar o pedido."
    } else {
        "a conexão falhou."
    }
}

/// Trecho curto e legível do corpo de um erro (usa `error.message` quando houver).
pub(crate) fn excerpt(body: &str) -> String {
    let text = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(|m| m.as_str().map(str::to_owned))
        })
        .unwrap_or_else(|| body.trim().to_owned());
    let mut short: String = text.chars().take(200).collect();
    if text.chars().count() > 200 {
        short.push('…');
    }
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn network_errors_are_short_portuguese_phrases() {
        // Corpo que promete mais bytes do que entrega: o erro é de leitura do corpo.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0u8; 1024]).await;
            let _ = socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\nabc")
                .await;
        });
        let response = reqwest::get(format!("http://127.0.0.1:{port}/"))
            .await
            .unwrap();
        let err: EdgeError = response.bytes().await.unwrap_err().into();
        let text = err.to_string();
        assert!(text.contains("incompleta ou ilegível"), "{text}");
        assert!(!text.contains("error decoding"), "{text}");
    }

    #[test]
    fn a_capacity_refusal_keeps_the_edge_text() {
        let body = r#"{"error":{"message":"Não há VRAM livre para o modelo q agora. Faltam 3,3 GiB.","type":"invalid_request_error","param":"model","code":"insufficient_capacity"}}"#;
        assert_eq!(
            parse_capacity(body).as_deref(),
            Some("Não há VRAM livre para o modelo q agora. Faltam 3,3 GiB.")
        );
        let empty = r#"{"error":{"message":" ","code":"insufficient_capacity"}}"#;
        assert_eq!(
            parse_capacity(empty).as_deref(),
            Some("O modelo não cabe com as margens de segurança atuais.")
        );
        assert_eq!(
            parse_capacity(r#"{"error":{"message":"x","code":"inference_busy"}}"#),
            None
        );
        assert_eq!(parse_capacity("não é json"), None);
    }
}
