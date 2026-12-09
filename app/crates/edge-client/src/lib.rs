//! Cliente do servidor local de IA (edge): modelos, chat em streaming e status.
//!
//! O edge fala OpenAI Chat Completions em `base_url` (por padrão `http://127.0.0.1:18090`)
//! e publica o status no plano de controle, sem credencial (porta seguinte, `18091`).
//! O monitor do servidor (`cia-monitor`) fica 5 portas acima do edge (`18095`).

mod credential;
mod error;
mod profile;
mod sse;
mod status;
mod telemetry;
#[cfg(windows)]
mod windows_credential;

use std::collections::VecDeque;
use std::time::Duration;

use futures::stream::{self, Stream, StreamExt};
use reqwest::{Client, Response, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use credential::{CredentialSource, ENV_VAR, EnvCredential};
pub use error::{EdgeError, Result, parse_context_overflow};
pub use profile::{
    CiaContext, CiaModes, CiaProfile, CiaReasoning, ContextTier, ModeEffort, ModeProfile,
    SamplingSet, tier_name,
};
pub use sse::SseParser;
pub use status::{EdgeStatus, GateStatus, ModelStatus, Reloading};
pub use telemetry::{FinishedRequest, Inference, LiveRequest, MonitorClient};
#[cfg(windows)]
pub use windows_credential::{CLAUDE_GATEWAY_TARGET, INFERENCE_TARGET, WindowsCredential};

/// Rótulo enviado em `X-CIA-Client`: o servidor o usa para dizer quem segura a vaga.
pub const CLIENT_LABEL: &str = "ia-sh";

/// Um modelo de `GET /v1/models`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ModelInfo {
    pub id: String,
    /// Janela de contexto, quando o servidor informa.
    #[serde(default)]
    pub context_length: Option<u32>,
    #[serde(default)]
    pub owned_by: Option<String>,
    /// Nome para exibir, quando o servidor informa.
    #[serde(default)]
    pub display_name: Option<String>,
    /// O que o perfil do modelo sabe fazer (ausente em servidores antigos: tudo `false`).
    #[serde(default)]
    pub capabilities: ModelCapabilities,
    /// Perfil do modelo (degraus de contexto e padrões por modo). Ausente em servidores
    /// antigos: use [`fixed_tier`](Self::fixed_tier).
    #[serde(default)]
    pub cia: Option<CiaProfile>,
}

impl ModelInfo {
    /// Degrau único para um modelo sem bloco `cia`, a partir de `context_length`.
    ///
    /// A saída máxima é metade da janela, limitada a 8192, e a compactação começa em 80% dela.
    /// Devolve `None` quando o servidor não informa a janela.
    pub fn fixed_tier(&self) -> Option<ContextTier> {
        let tokens = self.context_length.filter(|n| *n > 0)?;
        Some(ContextTier {
            name: tier_name(tokens),
            tokens,
            max_output_tokens: (tokens / 2).min(8192),
            compact_threshold_tokens: (u64::from(tokens) * 4 / 5) as u32,
            experimental: false,
            admissible: true,
        })
    }

    /// Os degraus do modelo: os do bloco `cia` ou, sem ele, o degrau fixo.
    pub fn context_tiers(&self) -> Vec<ContextTier> {
        match &self.cia {
            Some(cia) if !cia.context.tiers.is_empty() => cia.context.tiers.clone(),
            _ => self.fixed_tier().into_iter().collect(),
        }
    }
}

/// Capacidades qualificadas de um modelo (`capabilities` de `/v1/models`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ModelCapabilities {
    pub function_calling: bool,
    pub reasoning: bool,
    pub streaming: bool,
    pub structured_output: bool,
    /// O modelo lê imagens (o servidor carrega o projetor de visão dele).
    pub vision: bool,
    /// O servidor sabe encerrar o raciocínio de uma resposta em andamento
    /// (`POST /v1/chat/completions/control`). Ausente em servidores antigos: `false`.
    pub reasoning_control: bool,
}

/// O que o edge respondeu a um pedido de controle de uma resposta em andamento (veja
/// [`EdgeClient::end_reasoning`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlOutcome {
    /// O servidor encerrou o raciocínio.
    Done,
    /// O modelo não está rodando (409) ou o servidor disse que não deu: a mensagem dele.
    NotRunning(String),
    /// O servidor não tem a rota (404 ou 405: um edge antigo; 501: o runtime não a tem).
    Unsupported,
}

/// Uma mensagem da conversa (`role`: `system`, `user` ou `assistant`).
///
/// Sem `parts`, o corpo leva `content` como texto. Com `parts`, `content` vira a lista do
/// formato OpenAI: as partes na ordem, e o texto por último.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    /// Partes que vão antes do texto (imagens e as legendas delas).
    pub parts: Vec<ContentPart>,
}

impl ChatMessage {
    /// Mensagem só de texto.
    pub fn text(role: &str, content: impl Into<String>) -> Self {
        Self {
            role: role.to_owned(),
            content: content.into(),
            parts: Vec::new(),
        }
    }
}

/// Uma parte de mensagem com imagem.
#[derive(Clone, Debug, PartialEq)]
pub enum ContentPart {
    /// Texto (por exemplo, a legenda dos quadros de um vídeo).
    Text(String),
    /// Imagem como data URL (`data:image/jpeg;base64,...`).
    Image(String),
}

impl Serialize for ContentPart {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Self::Text(text) => serde_json::json!({ "type": "text", "text": text }),
            Self::Image(url) => {
                serde_json::json!({ "type": "image_url", "image_url": { "url": url } })
            }
        }
        .serialize(serializer)
    }
}

impl Serialize for ChatMessage {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut out = serializer.serialize_struct("ChatMessage", 2)?;
        out.serialize_field("role", &self.role)?;
        if self.parts.is_empty() {
            out.serialize_field("content", &self.content)?;
        } else {
            let mut parts = self.parts.clone();
            if !self.content.is_empty() {
                parts.push(ContentPart::Text(self.content.clone()));
            }
            out.serialize_field("content", &parts)?;
        }
        out.end()
    }
}

/// Pedido de chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub reasoning_effort: Option<String>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
    /// Contexto pedido (`auto` ou o nome de um degrau), enviado em `X-CIA-Context`.
    pub context: Option<String>,
    /// Linha pronta de `X-CIA-Sampling`, enviada como está. Nunca vai para log.
    pub sampling_header: Option<String>,
}

/// Evento do streaming de chat.
#[derive(Clone, Debug, PartialEq)]
pub enum ChatEvent {
    /// Trecho da resposta.
    Content(String),
    /// Trecho do raciocínio (`reasoning_content` do llama.cpp).
    Reasoning(String),
    /// Contexto que atendeu o pedido (`X-CIA-Context-*`). É o primeiro evento do stream e só
    /// sai quando o servidor manda algum dos cabeçalhos.
    Context {
        /// Degrau que atendeu (`64k`).
        tier: Option<String>,
        /// Tokens desse degrau.
        window: Option<u32>,
        /// `none`, `cold`, `switch`, `grow` ou `retry-grow`.
        event: Option<String>,
    },
    /// Contagem de tokens, enviada perto do fim.
    Usage {
        prompt_tokens: u32,
        completion_tokens: u32,
    },
    /// Fim da resposta, com o motivo informado pelo servidor.
    Done { finish_reason: Option<String> },
}

/// O contexto que atendeu um pedido, lido dos cabeçalhos `X-CIA-Context-*` da resposta.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServedContext {
    /// Degrau que atendeu (`64k`).
    pub tier: Option<String>,
    /// Tokens desse degrau.
    pub window: Option<u32>,
    /// `none`, `cold`, `switch`, `grow` ou `retry-grow`.
    pub event: Option<String>,
}

impl ServedContext {
    /// O servidor subiu o degrau de contexto para atender este pedido (`grow` ou `retry-grow`).
    pub fn grew(&self) -> bool {
        matches!(self.event.as_deref(), Some("grow" | "retry-grow"))
    }
}

/// Resposta do edge repassada como veio (veja [`EdgeClient::forward_chat`]).
pub struct Forwarded {
    /// Código HTTP do edge.
    pub status: u16,
    /// `Content-Type` do edge (`text/event-stream` no streaming).
    pub content_type: Option<String>,
    /// `Retry-After` do edge, em segundos (o servidor ocupado).
    pub retry_after_s: Option<u64>,
    /// O contexto que atendeu (`X-CIA-Context-*`), quando o servidor diz.
    pub context: Option<ServedContext>,
    /// O corpo em pedaços, na ordem em que chegam.
    pub body: stream::BoxStream<'static, Result<bytes::Bytes>>,
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

#[derive(Serialize)]
struct WireRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    stream: bool,
    stream_options: StreamOptions,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
}

/// Cliente HTTP do edge.
#[derive(Clone, Debug)]
pub struct EdgeClient {
    http: Client,
    base_url: Url,
    status_url: Url,
    api_key: Option<String>,
}

const SHORT_TIMEOUT: Duration = Duration::from_secs(10);
/// O `/props` de um modelo carregado responde na hora; sem resposta logo, o chamador segue sem ele.
const PROPS_TIMEOUT: Duration = Duration::from_secs(3);

impl EdgeClient {
    /// Cria o cliente. `base_url` é a raiz do edge (ex.: `http://127.0.0.1:18090`).
    ///
    /// Em endereços de loopback o proxy do sistema é ignorado. O status é lido na
    /// porta seguinte à da API; use [`with_status_url`](Self::with_status_url) para mudar.
    pub fn new(base_url: &str, api_key: Option<String>) -> Result<Self> {
        let base_url = loopback_url(base_url)?;
        let mut status_url = base_url.clone();
        if let Some(port) = base_url.port_or_known_default() {
            let _ = status_url.set_port(Some(port.saturating_add(1)));
        }
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            "x-cia-client",
            reqwest::header::HeaderValue::from_static(CLIENT_LABEL),
        );
        // só loopback (veja `loopback_url`): nada de proxy entre o app e o servidor
        let builder = Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .default_headers(headers)
            .no_proxy();
        Ok(Self {
            http: builder.build()?,
            base_url,
            status_url,
            api_key: api_key.filter(|k| !k.is_empty()),
        })
    }

    /// Raiz do plano de controle (status e telemetria), sem a barra final.
    pub fn control_url(&self) -> String {
        self.status_url.as_str().trim_end_matches('/').to_owned()
    }

    /// Raiz da API (rotas OpenAI e Anthropic), sem a barra final.
    pub fn api_url(&self) -> String {
        self.base_url.as_str().trim_end_matches('/').to_owned()
    }

    /// Define a raiz do plano de controle, de onde sai `/api/v1/status`.
    pub fn with_status_url(mut self, status_url: &str) -> Result<Self> {
        self.status_url = loopback_url(status_url)?;
        Ok(self)
    }

    fn authed(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.api_key {
            Some(key) => req.bearer_auth(key),
            None => req,
        }
    }

    /// Lista os modelos (`GET /v1/models`).
    pub async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        #[derive(Deserialize)]
        struct List {
            data: Vec<ModelInfo>,
        }
        let resp = self
            .authed(self.http.get(join(&self.base_url, "/v1/models")))
            .timeout(SHORT_TIMEOUT)
            .send()
            .await?;
        let list: List = check(resp)
            .await?
            .json()
            .await
            .map_err(|e| EdgeError::Protocol(format!("lista de modelos ilegível: {e}")))?;
        Ok(list.data)
    }

    /// Lê o estado do edge (`GET /api/v1/status`).
    pub async fn status(&self) -> Result<EdgeStatus> {
        let resp = self
            .http
            .get(join(&self.status_url, "/api/v1/status"))
            .timeout(SHORT_TIMEOUT)
            .send()
            .await?;
        let raw: Value = check(resp)
            .await?
            .json()
            .await
            .map_err(|e| EdgeError::Protocol(format!("status ilegível: {e}")))?;
        EdgeStatus::from_json(raw).map_err(|e| EdgeError::Protocol(format!("status ilegível: {e}")))
    }

    /// Lê a telemetria das requisições (`GET /api/v1/inference`): as que seguram a vaga agora
    /// e as últimas terminadas. Fica no plano de controle, sem credencial.
    pub async fn inference(&self) -> Result<Inference> {
        let resp = self
            .http
            .get(join(&self.status_url, "/api/v1/inference"))
            .timeout(SHORT_TIMEOUT)
            .send()
            .await?;
        let raw: Value = check(resp)
            .await?
            .json()
            .await
            .map_err(|e| EdgeError::Protocol(format!("telemetria ilegível: {e}")))?;
        Ok(Inference::from_json(&raw))
    }

    /// Conversa em streaming (`POST /v1/chat/completions`, `stream: true`).
    ///
    /// A requisição só sai no primeiro `poll`. Soltar o stream cancela a conexão
    /// (o servidor repassa o cancelamento ao modelo).
    pub fn chat_stream(
        &self,
        request: ChatRequest,
    ) -> stream::BoxStream<'static, Result<ChatEvent>> {
        let client = self.clone();
        let send = async move {
            let body = WireRequest {
                model: &request.model,
                messages: &request.messages,
                stream: true,
                stream_options: StreamOptions {
                    include_usage: true,
                },
                reasoning_effort: request.reasoning_effort.as_deref(),
                max_tokens: request.max_tokens,
                temperature: request.temperature,
            };
            let url = join(&client.base_url, "/v1/chat/completions");
            let mut req = client.authed(client.http.post(url)).json(&body);
            if let Some(context) = request.context.as_deref() {
                req = req.header("x-cia-context", header_value(context, "X-CIA-Context")?);
            }
            if let Some(line) = request.sampling_header.as_deref() {
                req = req.header("x-cia-sampling", header_value(line, "X-CIA-Sampling")?);
            }
            let resp = req.send().await?;
            check(resp).await
        };
        stream::once(send)
            .flat_map(|first| match first {
                Ok(resp) => events(resp).left_stream(),
                Err(e) => stream::once(std::future::ready(Err(e))).right_stream(),
            })
            .boxed()
    }

    /// Repassa um corpo de `POST /v1/chat/completions` já montado por outra interface (o Llama
    /// Chat) e devolve a resposta como veio, inclusive os erros: quem chama a entrega ao cliente.
    /// Vai com a chave e com os cabeçalhos `X-CIA-Context` e `X-CIA-Sampling`, se dados.
    ///
    /// Só falha quando o edge não responde. Soltar o corpo cancela a requisição.
    pub async fn forward_chat(
        &self,
        body: Vec<u8>,
        context: Option<&str>,
        sampling_header: Option<&str>,
    ) -> Result<Forwarded> {
        let url = join(&self.base_url, "/v1/chat/completions");
        let mut req = self
            .authed(self.http.post(url))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body);
        if let Some(context) = context {
            req = req.header("x-cia-context", header_value(context, "X-CIA-Context")?);
        }
        if let Some(line) = sampling_header {
            req = req.header("x-cia-sampling", header_value(line, "X-CIA-Sampling")?);
        }
        let resp = req.send().await?;
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        Ok(Forwarded {
            status: resp.status().as_u16(),
            content_type,
            retry_after_s: retry_after_of(&resp),
            context: served_context(&resp),
            body: resp.bytes_stream().map(|c| c.map_err(Into::into)).boxed(),
        })
    }

    /// Pede ao servidor que encerre o raciocínio da resposta `id` do modelo `model`
    /// (`POST /v1/chat/completions/control`, ação `reasoning_end`): o modelo passa a responder.
    ///
    /// Um edge antigo não tem a rota (404 ou 405) e um runtime sem ela dá 501:
    /// [`ControlOutcome::Unsupported`], sem erro. O
    /// modelo parado (409) volta como [`ControlOutcome::NotRunning`], com o texto do servidor.
    pub async fn end_reasoning(&self, id: &str, model: &str) -> Result<ControlOutcome> {
        let url = join(&self.base_url, "/v1/chat/completions/control");
        let resp = self
            .authed(self.http.post(url))
            .timeout(SHORT_TIMEOUT)
            .json(&serde_json::json!({ "action": "reasoning_end", "id": id, "model": model }))
            .send()
            .await?;
        let status = resp.status();
        if matches!(
            status,
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED
        ) {
            return Ok(ControlOutcome::Unsupported);
        }
        let retry_after = retry_after_of(&resp);
        let text = resp.text().await.unwrap_or_default();
        let said = || {
            serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.pointer("/error/message")?.as_str().map(str::to_owned))
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| error::excerpt(&text))
        };
        if status == StatusCode::CONFLICT {
            return Ok(ControlOutcome::NotRunning(said()));
        }
        if !status.is_success() {
            return Err(error_from_response(status.as_u16(), retry_after, &text));
        }
        let done = serde_json::from_str::<Value>(&text)
            .ok()
            .is_some_and(|v| v.get("success").and_then(Value::as_bool) == Some(true));
        Ok(if done {
            ControlOutcome::Done
        } else {
            ControlOutcome::NotRunning(said())
        })
    }

    /// O `/props` do llama-server de `id` (`GET /v1/models/{id}/props`), quando o modelo está
    /// carregado. O edge nunca carrega o modelo por causa desta consulta: modelo parado (409),
    /// desconhecido ou edge antigo (404 ou 405) dão `None`, sem erro.
    pub async fn model_props(&self, id: &str) -> Result<Option<Value>> {
        let mut url = self.base_url.clone();
        url.path_segments_mut()
            .map_err(|()| EdgeError::Protocol("endereço sem caminho".into()))?
            .pop_if_empty()
            .extend(["v1", "models", id, "props"]);
        let resp = self
            .authed(self.http.get(url))
            .timeout(PROPS_TIMEOUT)
            .send()
            .await?;
        if matches!(
            resp.status(),
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED | StatusCode::CONFLICT
        ) {
            return Ok(None);
        }
        let props: Value = check(resp)
            .await?
            .json()
            .await
            .map_err(|e| EdgeError::Protocol(format!("props ilegível: {e}")))?;
        Ok(props.is_object().then_some(props))
    }
}

fn parse_url(raw: &str) -> Result<Url> {
    Url::parse(raw.trim_end_matches('/'))
        .map_err(|e| EdgeError::Protocol(format!("endereço inválido: {e}")))
}

fn join(root: &Url, path: &str) -> String {
    format!("{}{}", root.as_str().trim_end_matches('/'), path)
}

/// Valor de cabeçalho validado; o erro nunca repete o valor (o de amostragem não vai a log).
fn header_value(value: &str, name: &str) -> Result<reqwest::header::HeaderValue> {
    reqwest::header::HeaderValue::from_str(value)
        .map_err(|_| EdgeError::Protocol(format!("valor inválido para o cabeçalho {name}")))
}

/// Lê os cabeçalhos `X-CIA-Context-*` da resposta.
fn served_context(resp: &Response) -> Option<ServedContext> {
    let text = |name: &str| {
        resp.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    let context = ServedContext {
        tier: text("x-cia-context-tier"),
        window: text("x-cia-context-window").and_then(|w| w.parse::<u32>().ok()),
        event: text("x-cia-context-event"),
    };
    (context != ServedContext::default()).then_some(context)
}

fn context_event(resp: &Response) -> Option<ChatEvent> {
    served_context(resp).map(|c| ChatEvent::Context {
        tier: c.tier,
        window: c.window,
        event: c.event,
    })
}

/// Um endereço do servidor local: o app só fala com o edge e o monitor no loopback
/// (127.0.0.0/8, `::1` ou `localhost`). Qualquer outro host é recusado antes de abrir conexão,
/// para a chave do edge nunca sair da máquina.
fn loopback_url(raw: &str) -> Result<Url> {
    let url = parse_url(raw)?;
    if !is_loopback(&url) {
        return Err(EdgeError::Protocol(
            "o servidor local só é aceito no loopback (127.0.0.1, ::1 ou localhost)".into(),
        ));
    }
    Ok(url)
}

fn is_loopback(url: &Url) -> bool {
    match url.host_str() {
        Some("localhost") => true,
        Some(h) => h
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        None => false,
    }
}

/// Converte respostas de erro em [`EdgeError`]; passa as de sucesso.
async fn check(resp: Response) -> Result<Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let retry_after = retry_after_of(&resp);
    let text = resp.text().await.unwrap_or_default();
    Err(error_from_response(status.as_u16(), retry_after, &text))
}

fn retry_after_of(resp: &Response) -> Option<u64> {
    resp.headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
}

/// O erro de uma resposta do edge que não deu certo (`status` fora de 2xx), a partir do código,
/// do `Retry-After` e do corpo: o estouro de contexto, a recusa por memória ("não cabe"), a
/// credencial, o servidor ocupado e o resto.
pub fn error_from_response(status: u16, retry_after_s: Option<u64>, body: &str) -> EdgeError {
    let code = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
    if code == StatusCode::BAD_REQUEST
        && let Some(overflow) = error::parse_context_overflow(body)
    {
        return overflow;
    }
    if code == StatusCode::SERVICE_UNAVAILABLE
        && let Some(message) = error::parse_capacity(body)
    {
        return EdgeError::Capacity { message };
    }
    let body = error::excerpt(body);
    match code {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => EdgeError::Credential,
        StatusCode::TOO_MANY_REQUESTS => EdgeError::Busy { retry_after_s },
        s if s.is_server_error() => EdgeError::Server { status, body },
        _ => EdgeError::Rejected { status, body },
    }
}

struct Decoder {
    body: stream::BoxStream<'static, reqwest::Result<bytes::Bytes>>,
    parser: SseParser,
    pending: VecDeque<Result<ChatEvent>>,
    finish_reason: Option<String>,
    ended: bool,
}

impl Decoder {
    /// Trata um evento SSE; devolve `true` ao ver `[DONE]`.
    fn event(&mut self, data: &str) -> bool {
        let data = data.trim();
        if data == "[DONE]" {
            self.finish();
            return true;
        }
        match serde_json::from_str::<Value>(data) {
            Ok(v) => self.chunk(&v),
            Err(e) => self
                .pending
                .push_back(Err(EdgeError::Protocol(format!("pedaço ilegível: {e}")))),
        }
        false
    }

    fn chunk(&mut self, v: &Value) {
        if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
            if let Some(overflow) = error::context_overflow_in(v) {
                self.pending.push_back(Err(overflow));
                return;
            }
            let msg = err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("erro sem mensagem");
            self.pending.push_back(Err(EdgeError::Server {
                status: 200,
                body: error::excerpt(msg),
            }));
            return;
        }
        if let Some(choice) = v.pointer("/choices/0") {
            let text = |key: &str| {
                choice
                    .pointer(&format!("/delta/{key}"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            };
            if let Some(r) = text("reasoning_content") {
                self.pending.push_back(Ok(ChatEvent::Reasoning(r)));
            }
            if let Some(c) = text("content") {
                self.pending.push_back(Ok(ChatEvent::Content(c)));
            }
            if let Some(f) = choice.get("finish_reason").and_then(Value::as_str) {
                self.finish_reason = Some(f.to_owned());
            }
        }
        if let Some(u) = v.get("usage").filter(|u| u.is_object()) {
            let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
            self.pending.push_back(Ok(ChatEvent::Usage {
                prompt_tokens: n("prompt_tokens"),
                completion_tokens: n("completion_tokens"),
            }));
        }
    }

    fn finish(&mut self) {
        self.ended = true;
        self.pending.push_back(Ok(ChatEvent::Done {
            finish_reason: self.finish_reason.take(),
        }));
    }
}

fn events(resp: Response) -> impl Stream<Item = Result<ChatEvent>> {
    let state = Decoder {
        pending: context_event(&resp).into_iter().map(Ok).collect(),
        body: resp.bytes_stream().boxed(),
        parser: SseParser::new(),
        finish_reason: None,
        ended: false,
    };
    stream::unfold(state, |mut d| async move {
        loop {
            if let Some(item) = d.pending.pop_front() {
                return Some((item, d));
            }
            if d.ended {
                return None;
            }
            match d.body.next().await {
                Some(Ok(bytes)) => {
                    for data in d.parser.push(&bytes) {
                        if d.event(&data) {
                            break;
                        }
                    }
                }
                Some(Err(e)) => {
                    d.ended = true;
                    d.pending.push_back(Err(e.into()));
                }
                None => {
                    if let Some(data) = d.parser.finish() {
                        d.event(&data);
                    }
                    if !d.ended {
                        if d.finish_reason.is_some() {
                            d.finish();
                        } else {
                            d.ended = true;
                            d.pending.push_back(Err(EdgeError::Protocol(
                                "a conexão terminou antes do fim da resposta".into(),
                            )));
                        }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_o_loopback_e_aceito_como_servidor_local() {
        for ok in [
            "http://127.0.0.1:18090",
            "http://127.0.0.2:18090/",
            "http://localhost:18090",
            "http://[::1]:18090",
        ] {
            assert!(EdgeClient::new(ok, Some("k".into())).is_ok(), "{ok}");
            assert!(telemetry::MonitorClient::new(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://192.168.0.10:18090",
            "https://example.com",
            "http://10.0.0.1:18090",
            "http://0.0.0.0:18090",
        ] {
            let err = EdgeClient::new(bad, Some("k".into()))
                .err()
                .map(|e| e.to_string());
            assert!(
                err.as_deref().is_some_and(|e| e.contains("loopback")),
                "{bad}: {err:?}"
            );
            assert!(telemetry::MonitorClient::new(bad).is_err(), "{bad}");
            let client = EdgeClient::new("http://127.0.0.1:18090", None).unwrap();
            assert!(client.with_status_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn modelo_do_servidor_novo_traz_nome_contexto_e_capacidades() {
        let m: ModelInfo = serde_json::from_value(serde_json::json!({
            "id": "qwen", "object": "model", "owned_by": "cia", "display_name": "Qwen 3.8",
            "context_length": 65536,
            "capabilities": { "function_calling": true, "streaming": true }
        }))
        .unwrap();
        assert_eq!(m.display_name.as_deref(), Some("Qwen 3.8"));
        assert_eq!(m.context_length, Some(65536));
        assert!(m.capabilities.function_calling && !m.capabilities.reasoning);
        assert!(
            !m.capabilities.vision,
            "sem o campo, o modelo não lê imagens"
        );
        assert_eq!(m.cia, None);
    }

    #[test]
    fn uma_mensagem_com_imagens_vira_a_lista_de_partes_com_o_texto_por_ultimo() {
        let plain = serde_json::to_value(ChatMessage::text("user", "oi")).unwrap();
        assert_eq!(
            plain,
            serde_json::json!({ "role": "user", "content": "oi" })
        );

        let mut message = ChatMessage::text("user", "o que tem aqui?");
        message.parts = vec![
            ContentPart::Text("Vídeo praia.mp4: 2 quadros.".into()),
            ContentPart::Image("data:image/jpeg;base64,AAAA".into()),
        ];
        assert_eq!(
            serde_json::to_value(&message).unwrap(),
            serde_json::json!({ "role": "user", "content": [
                { "type": "text", "text": "Vídeo praia.mp4: 2 quadros." },
                { "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,AAAA" } },
                { "type": "text", "text": "o que tem aqui?" }
            ] })
        );
        // só a imagem, sem texto: nenhuma parte de texto vazia
        message.content.clear();
        message.parts.remove(0);
        assert_eq!(
            serde_json::to_value(&message).unwrap()["content"]
                .as_array()
                .unwrap()
                .len(),
            1
        );

        let m: ModelInfo = serde_json::from_value(serde_json::json!({
            "id": "qwen4", "capabilities": { "vision": true }
        }))
        .unwrap();
        assert!(m.capabilities.vision);
    }
}
