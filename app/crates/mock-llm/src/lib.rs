//! Servidor de LLM falso, com roteiro fixo, para testar motores de agente sem GPU.
//!
//! Fala três formatos:
//! - OpenAI Chat Completions: `POST /v1/chat/completions` (OpenCode);
//! - Anthropic Messages: `POST /v1/messages` e `/v1/messages/count_tokens` (Claude Agent);
//! - OpenAI Responses: `POST /v1/responses` (Codex).
//!
//! O roteiro é o mesmo nos três ([`decide`]):
//! - requisição sem ferramentas (título, resumo): texto curto;
//! - a última entrada é resultado de ferramenta: o texto final;
//! - cenário `Text`: responde `TEXT_REPLY`;
//! - cenário `WriteFile`: chama a ferramenta de escrita do motor para criar `ola.txt` no
//!   workspace (`write`, `Write`, `write_file`; no Codex, `apply_patch` ou `exec_command`).
//!
//! Com [`MockServer::set_tool_call`], o roteiro troca por "chamar a ferramenta oferecida cujo
//! nome contém X, com estes argumentos, e depois responder `FINAL_REPLY`" (serve para os
//! servidores MCP, que cada motor nomeia de um jeito). O texto que o motor devolve à ferramenta
//! fica em [`MockServer::tool_results`].
//!
//! Toda requisição fica gravada em [`MockServer::requests`]; as rotas desconhecidas também,
//! e respondem 404.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

pub const MODEL_ID: &str = "mock-agent";
pub const TEXT_REPLY: &str = "OLA_DO_MOCK";
pub const FINAL_REPLY: &str = "Pronto: o arquivo foi criado.";
pub const TITLE_REPLY: &str = "Teste do motor";
pub const FILE_NAME: &str = "ola.txt";
pub const FILE_CONTENT: &str = "olá do IA_SH_2\n";
/// Início da resposta quando o roteiro de chamada não acha a ferramenta pedida.
/// Ferramenta do Claude Code que carrega os esquemas das ferramentas adiadas (MCP).
pub const TOOL_SEARCH: &str = "ToolSearch";
pub const NO_TOOL_PREFIX: &str = "sem ferramenta com o nome";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    Text,
    WriteFile,
}

#[derive(Clone, Debug)]
pub struct MockConfig {
    pub workspace: PathBuf,
    pub scenario: Scenario,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wire {
    Chat,
    Anthropic,
    Responses,
}

/// Uma ferramenta oferecida pelo motor: nome, tipo (`function` ou `custom`) e o esquema
/// JSON dos parâmetros (vazio para ferramentas `custom`).
#[derive(Clone, Debug, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub kind: String,
    pub schema: Value,
    /// Espaço de nomes da ferramenta (o Codex agrupa as ferramentas MCP em `mcp__<servidor>`;
    /// a chamada leva `namespace` e o nome curto).
    pub namespace: Option<String>,
}

impl ToolSpec {
    /// Nome completo (`<namespace>__<nome>` quando há espaço de nomes).
    pub fn qualified_name(&self) -> String {
        match &self.namespace {
            Some(ns) => format!("{ns}__{}", self.name),
            None => self.name.clone(),
        }
    }
}

/// O que o roteiro decidiu responder.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Text(String),
    /// Chamada de ferramenta com argumentos JSON.
    ToolCall {
        name: String,
        arguments: Value,
    },
    /// Chamada de ferramenta dentro de um espaço de nomes (formato Responses do Codex).
    NamespacedToolCall {
        namespace: String,
        name: String,
        arguments: Value,
    },
    /// Chamada de ferramenta `custom` (texto livre), usada pelo `apply_patch` do Codex.
    CustomToolCall {
        name: String,
        input: String,
    },
}

impl Reply {
    /// Para os formatos sem espaço de nomes: junta tudo no nome completo.
    fn flattened(&self) -> Reply {
        match self {
            Reply::NamespacedToolCall {
                namespace,
                name,
                arguments,
            } => Reply::ToolCall {
                name: format!("{namespace}__{name}"),
                arguments: arguments.clone(),
            },
            other => other.clone(),
        }
    }
}

/// Uma requisição recebida.
#[derive(Clone, Debug)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    pub wire: Option<Wire>,
    pub body: Value,
    /// Cabeçalhos da requisição, com nomes em minúsculas (ex.: `authorization`, `x-api-key`).
    pub headers: Vec<(String, String)>,
}

struct Shared {
    config: MockConfig,
    requests: Arc<Mutex<Vec<Recorded>>>,
    control: Arc<Control>,
}

pub struct MockServer {
    pub addr: SocketAddr,
    pub requests: Arc<Mutex<Vec<Recorded>>>,
    control: Arc<Control>,
    task: tokio::task::JoinHandle<()>,
}

impl MockServer {
    /// URL base terminada em `/v1` (OpenAI, Codex).
    pub fn base_url(&self) -> String {
        format!("http://{}/v1", self.addr)
    }

    /// URL base sem `/v1` (o SDK Anthropic acrescenta `/v1/messages`).
    pub fn root_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn recorded(&self) -> Vec<Recorded> {
        self.requests.lock().expect("requests lock").clone()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Sobe o servidor numa porta livre de 127.0.0.1.
pub async fn start(config: MockConfig) -> anyhow::Result<MockServer> {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let control = Arc::new(Control::default());
    let shared = Arc::new(Shared {
        config,
        requests: requests.clone(),
        control: control.clone(),
    });
    let app = Router::new()
        .route("/v1/models", get(models))
        .route("/v1/chat/completions", post(chat))
        .route("/v1/chat/completions/control", post(chat_control))
        .route("/v1/models/{id}/props", get(model_props))
        .route("/v1/messages", post(anthropic))
        .route("/v1/messages/count_tokens", post(count_tokens))
        .route("/v1/responses", post(responses))
        .route("/api/v1/status", get(edge_status))
        .route("/api/v1/inference", get(edge_inference))
        .route("/api/snapshot", get(monitor_snapshot))
        .fallback(unknown)
        // O padrão do axum (2 MiB) recusa um prompt de contexto longo: 1M tokens passam de 3 MiB.
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024))
        .with_state(shared);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(MockServer {
        addr,
        requests,
        control,
        task,
    })
}

fn header_pairs(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_lowercase(),
                v.to_str().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

fn record(shared: &Shared, headers: &HeaderMap, path: &str, wire: Option<Wire>, body: &Value) {
    shared
        .requests
        .lock()
        .expect("requests lock")
        .push(Recorded {
            method: "POST".into(),
            path: path.into(),
            wire,
            body: body.clone(),
            headers: header_pairs(headers),
        });
}

async fn unknown(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    method: Method,
    uri: Uri,
) -> Response {
    shared
        .requests
        .lock()
        .expect("requests lock")
        .push(Recorded {
            method: method.to_string(),
            path: uri.path().to_string(),
            wire: None,
            body: Value::Null,
            headers: header_pairs(&headers),
        });
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": { "type": "not_found", "message": "rota sem roteiro no mock" } })),
    )
        .into_response()
}

async fn models(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Json<Value> {
    shared
        .requests
        .lock()
        .expect("requests lock")
        .push(Recorded {
            method: "GET".into(),
            path: "/v1/models".into(),
            wire: None,
            body: Value::Null,
            headers: header_pairs(&headers),
        });
    let (configured, cias, capabilities) = {
        let st = shared.control.state();
        (
            st.models.clone(),
            st.model_cia.clone(),
            st.model_capabilities.clone(),
        )
    };
    if let Some(models) = configured {
        let data: Vec<Value> = models
            .iter()
            .map(|m| {
                let mut entry = json!({ "id": m.id, "object": "model", "created": 0,
                                        "owned_by": "mock", "type": "model" });
                if let Some(n) = m.context_length {
                    entry["context_length"] = json!(n);
                }
                if let Some(cia) = cias.get(&m.id) {
                    entry["cia"] = cia.clone();
                }
                if let Some(c) = capabilities.get(&m.id) {
                    entry["capabilities"] = c.clone();
                }
                entry
            })
            .collect();
        return Json(json!({ "object": "list", "data": data }));
    }
    let mut entry = json!({ "id": MODEL_ID, "object": "model", "created": 0, "owned_by": "mock",
                            "type": "model", "display_name": "Mock Agent" });
    if let Some(cia) = cias.get(MODEL_ID) {
        entry["cia"] = cia.clone();
    }
    if let Some(c) = capabilities.get(MODEL_ID) {
        entry["capabilities"] = c.clone();
    }
    Json(json!({ "object": "list", "data": [entry] }))
}

/// `POST /v1/chat/completions/control`: a resposta é a de `set_reasoning_control`.
async fn chat_control(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    record(
        &shared,
        &headers,
        "/v1/chat/completions/control",
        None,
        &body,
    );
    match shared.control.state().reasoning_control {
        Some(ReasoningControl::Done) => Json(json!({ "success": true })).into_response(),
        Some(ReasoningControl::NotRunning) => (
            StatusCode::CONFLICT,
            Json(
                json!({ "error": { "message": "o modelo não está rodando", "type": "conflict" } }),
            ),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `GET /v1/models/{id}/props`: a resposta é a de `set_model_props`.
async fn model_props(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    shared
        .requests
        .lock()
        .expect("requests lock")
        .push(Recorded {
            method: "GET".into(),
            path: format!("/v1/models/{id}/props"),
            wire: None,
            body: Value::Null,
            headers: header_pairs(&headers),
        });
    let answer = shared.control.state().model_props.get(&id).cloned();
    match answer {
        Some(PropsAnswer::Props(props)) => Json(props).into_response(),
        Some(PropsAnswer::NotLoaded) => (
            StatusCode::CONFLICT,
            Json(json!({ "error": { "message": "o modelo não está carregado", "type": "conflict" } })),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn count_tokens(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    record(
        &shared,
        &headers,
        "/v1/messages/count_tokens",
        Some(Wire::Anthropic),
        &body,
    );
    Json(json!({ "input_tokens": weigh(Wire::Anthropic, &body).approx_tokens().max(1) }))
}

// ---------------------------------------------------------------- ganchos de teste

/// Um modelo anunciado em `GET /v1/models`.
#[derive(Clone, Debug)]
pub struct MockModel {
    pub id: String,
    /// Quando `None`, o campo `context_length` não aparece (servidor antigo).
    pub context_length: Option<u32>,
}

/// Roteiro de uma resposta de chat em streaming: raciocínio, texto e uso.
#[derive(Clone, Debug)]
pub struct ChatScript {
    /// Pedaços enviados como `reasoning_content`.
    pub reasoning: Vec<String>,
    /// Pedaços enviados como `content`.
    pub content: Vec<String>,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
}

/// Recusa fixa das rotas de chat (por exemplo 429 com `Retry-After`).
#[derive(Clone, Copy, Debug)]
pub struct Rejection {
    pub status: u16,
    pub retry_after_s: Option<u32>,
}

/// Simula uma recusa por memória com `insufficient_capacity`. O status publica
/// `fits` na janela de carga. Também aceita as janelas marcadas como disponíveis
/// em `set_capacity_tier_reasons`.
#[derive(Clone, Debug)]
pub struct CapacityRefusal {
    pub model: String,
    pub message: String,
    pub fits: Option<String>,
}

/// Estado "ocupado" mostrado em `GET /api/v1/status`.
#[derive(Clone, Debug)]
pub struct MockBusy {
    pub active_client: String,
    pub active_model: String,
    pub waiting: u32,
    pub oldest_wait_seconds: f64,
}

#[derive(Default)]
struct ControlState {
    models: Option<Vec<MockModel>>,
    script: Option<ChatScript>,
    token_delay: std::time::Duration,
    rejection: Option<Rejection>,
    capacity_refusal: Option<CapacityRefusal>,
    /// A recusa por memória vale também nas rotas Responses e Anthropic (os motores do agente).
    capacity_refusal_all_routes: bool,
    /// Com a recusa ligada e `fits` vazio, o status diz que o modelo cabe, sem nomear o degrau.
    capacity_ceiling_fits: bool,
    capacity_tier_reasons: std::collections::BTreeMap<String, String>,
    /// Bloco `capabilities` por id de modelo (aparece em `/v1/models`).
    model_capabilities: std::collections::HashMap<String, Value>,
    busy: Option<MockBusy>,
    /// Bloco `cia` por id de modelo (aparece em `/v1/models`).
    model_cia: std::collections::HashMap<String, Value>,
    context_limit: Option<ContextLimit>,
    context_headers: Option<ContextHeaders>,
    /// `models[i].loaded_tier` do status, por id de modelo.
    loaded_tiers: std::collections::BTreeMap<String, Option<String>>,
    reloading: Option<MockReloading>,
    tool_call: Option<ToolCallScript>,
    /// Ids de chamada cujo resultado o roteiro já respondeu (histórico de turnos anteriores).
    answered_calls: std::collections::HashSet<String>,
    /// Ids das chamadas de `ToolSearch` que o roteiro fez (o resultado leva à chamada de fato).
    search_calls: std::collections::HashSet<String>,
    /// Corpo de `GET /api/v1/inference` (`None` = 404, como um edge antigo).
    inference: Option<Value>,
    /// Corpo de `GET /api/snapshot`, a rota do monitor do servidor (`None` = 404).
    monitor_snapshot: Option<Value>,
    /// O `exec_command` do Codex no roteiro de escrita vai sem pedir escalonamento do sandbox.
    plain_exec: bool,
    /// Como `POST /v1/chat/completions/control` responde (`None` = 404, como um edge antigo).
    reasoning_control: Option<ReasoningControl>,
    /// O que `GET /v1/models/{id}/props` responde por modelo (sem entrada = 404).
    model_props: std::collections::HashMap<String, PropsAnswer>,
}

/// Como o edge responde ao `POST /v1/chat/completions/control` (veja
/// [`MockServer::set_reasoning_control`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReasoningControl {
    /// 200 `{"success":true}`.
    Done,
    /// 409: o modelo não está rodando.
    NotRunning,
}

/// O que `GET /v1/models/{id}/props` responde (veja [`MockServer::set_model_props`]).
#[derive(Clone, Debug, PartialEq)]
pub enum PropsAnswer {
    /// 200 com o `/props` do llama-server.
    Props(Value),
    /// 409: o modelo não está carregado.
    NotLoaded,
}

/// Janela simulada: um prompt estimado maior que `n_ctx` recebe o 400 de estouro do contrato.
#[derive(Clone, Debug)]
pub struct ContextLimit {
    pub n_ctx: u32,
    /// Degrau que atendeu; entra no corpo OpenAI (o formato Anthropic não o traz).
    pub tier: Option<String>,
}

/// Cabeçalhos `X-CIA-Context-*` enviados nas respostas de inferência.
#[derive(Clone, Debug)]
pub struct ContextHeaders {
    pub tier: String,
    pub window: u32,
    /// `none`, `cold`, `switch`, `grow` ou `retry-grow`.
    pub event: String,
}

/// `gate.reloading` do status.
#[derive(Clone, Debug)]
pub struct MockReloading {
    pub model: String,
    pub tier: String,
    pub reason: String,
    pub since_ms: u64,
}

/// Roteiro "chame a ferramenta cujo nome contém `name_contains`".
#[derive(Clone, Debug)]
pub struct ToolCallScript {
    /// Trecho do nome da ferramenta (os motores prefixam as ferramentas MCP de formas
    /// diferentes: `mcp__<servidor>__<ferramenta>`, `<servidor>_<ferramenta>`...).
    pub name_contains: String,
    /// Argumentos JSON da chamada.
    pub arguments: Value,
}

#[derive(Default)]
struct Control {
    state: Mutex<ControlState>,
    disconnects: std::sync::atomic::AtomicUsize,
}

impl Control {
    fn state(&self) -> std::sync::MutexGuard<'_, ControlState> {
        self.state.lock().expect("control lock")
    }
}

impl MockServer {
    /// Troca a lista de `/v1/models`.
    pub fn set_models(&self, models: Vec<MockModel>) {
        self.control.state().models = Some(models);
    }

    /// Define o roteiro de streaming do chat (só vale para respostas de texto).
    pub fn set_chat_script(&self, script: ChatScript) {
        self.control.state().script = Some(script);
    }

    /// O `exec_command` do roteiro de escrita do Codex deixa de pedir `require_escalated`: o
    /// comando vale pelo sandbox e pela política de aprovação da sessão (padrão: pede).
    pub fn set_plain_exec(&self, plain: bool) {
        self.control.state().plain_exec = plain;
    }

    /// Espera entre os pedaços do streaming do chat (padrão: nenhuma).
    pub fn set_token_delay(&self, delay: std::time::Duration) {
        self.control.state().token_delay = delay;
    }

    /// Faz o chat recusar toda requisição (`None` volta ao normal).
    pub fn set_chat_rejection(&self, rejection: Option<Rejection>) {
        self.control.state().rejection = rejection;
    }

    /// Liga a recusa por memória das rotas de chat (`None` = desliga).
    pub fn set_capacity_refusal(&self, refusal: Option<CapacityRefusal>) {
        let mut st = self.control.state();
        st.capacity_refusal = refusal;
        st.capacity_tier_reasons.clear();
    }

    /// Define quais janelas aceitam o pedido ao simular uma recusa.
    /// Chame depois de definir a recusa. Uma nova recusa limpa o mapa.
    pub fn set_capacity_tier_reasons(&self, reasons: &[(&str, &str)]) {
        self.control.state().capacity_tier_reasons = reasons
            .iter()
            .map(|&(name, reason)| (name.to_owned(), reason.to_owned()))
            .collect();
    }

    /// Estende a recusa por memória de [`set_capacity_refusal`](Self::set_capacity_refusal) às
    /// rotas dos motores do agente, como o edge faz: `/v1/responses` responde o mesmo 503
    /// `insufficient_capacity` e `/v1/messages` um 400 `invalid_request_error` sem `code` (o
    /// Claude mostra o 400 na hora; um 5xx ele repetiria dez vezes). Desligado por padrão: a
    /// recusa continua só em `/v1/chat/completions`.
    pub fn set_capacity_refusal_all_routes(&self, on: bool) {
        self.control.state().capacity_refusal_all_routes = on;
    }

    /// Com a recusa de [`set_capacity_refusal`](Self::set_capacity_refusal) sem `fits`, o status
    /// mostra o modelo disponível e sem `capacity.tier`. É o que o edge faz quando o degrau pedido
    /// (o experimental de 1024k, por exemplo) não cabe, mas o teto não experimental cabe: o
    /// veredito é do modelo inteiro (`statusCapacity`, `internal/edge/capacity.go`; noite de 07/12).
    /// Desligado por padrão: sem `fits`, o modelo aparece indisponível.
    pub fn set_capacity_ceiling_fits(&self, on: bool) {
        self.control.state().capacity_ceiling_fits = on;
    }

    /// Define o bloco `capabilities` de um modelo em `/v1/models` (`None` remove).
    pub fn set_model_capabilities(&self, model_id: &str, capabilities: Option<Value>) {
        let mut st = self.control.state();
        match capabilities {
            Some(c) => st.model_capabilities.insert(model_id.to_owned(), c),
            None => st.model_capabilities.remove(model_id),
        };
    }

    /// Define o estado ocupado do `/api/v1/status` (`None` = livre).
    pub fn set_busy(&self, busy: Option<MockBusy>) {
        self.control.state().busy = busy;
    }

    /// Define o bloco `cia` de um modelo em `/v1/models` (JSON como no contrato; veja
    /// [`example_cia`]). Vale para os modelos de [`set_models`](Self::set_models) e para o
    /// padrão `mock-agent`. `None` remove o bloco.
    pub fn set_model_cia(&self, model_id: &str, cia: Option<Value>) {
        let mut st = self.control.state();
        match cia {
            Some(c) => st.model_cia.insert(model_id.to_owned(), c),
            None => st.model_cia.remove(model_id),
        };
    }

    /// Simula uma janela pequena: se o prompt estimado ([`estimate_prompt_tokens`]) passar de
    /// `n_ctx`, as rotas de inferência respondem o 400 de estouro, antes de qualquer SSE.
    /// `None` desliga.
    pub fn set_context_limit(&self, limit: Option<ContextLimit>) {
        self.control.state().context_limit = limit;
    }

    /// Faz as respostas de inferência levarem `X-CIA-Context-*` (`None` = sem cabeçalhos).
    pub fn set_context_headers(&self, headers: Option<ContextHeaders>) {
        self.control.state().context_headers = headers;
    }

    /// Define `models[i].loaded_tier` do status para `model_id` (`None` vira `null`).
    pub fn set_loaded_tier(&self, model_id: &str, tier: Option<&str>) {
        self.control
            .state()
            .loaded_tiers
            .insert(model_id.to_owned(), tier.map(str::to_owned));
    }

    /// Define `gate.reloading` do status (`None` = sem recarga).
    pub fn set_reloading(&self, reloading: Option<MockReloading>) {
        self.control.state().reloading = reloading;
    }

    /// Define o corpo de `GET /api/v1/inference` (telemetria do edge). `None` devolve 404.
    /// As leituras desta rota não entram em [`recorded`](Self::recorded).
    pub fn set_inference(&self, body: Option<Value>) {
        self.control.state().inference = body;
    }

    /// Define o corpo de `GET /api/snapshot` (o monitor do servidor). `None` devolve 404.
    /// As leituras desta rota não entram em [`recorded`](Self::recorded).
    pub fn set_monitor_snapshot(&self, body: Option<Value>) {
        self.control.state().monitor_snapshot = body;
    }

    /// Troca o roteiro: na primeira requisição com ferramentas de cada turno, chama a
    /// ferramenta oferecida cujo nome contém `script.name_contains` e, depois do resultado,
    /// responde `FINAL_REPLY`. `None` volta ao roteiro do cenário.
    pub fn set_tool_call(&self, script: Option<ToolCallScript>) {
        self.control.state().tool_call = script;
    }

    /// Textos de resultado de ferramenta que os motores devolveram ao modelo (da última
    /// requisição que traz algum, que carrega o histórico inteiro).
    pub fn tool_results(&self) -> Vec<String> {
        self.recorded()
            .iter()
            .rev()
            .filter_map(|r| Some(tool_result_texts(r.wire?, &r.body)))
            .find(|t| !t.is_empty())
            .unwrap_or_default()
    }

    /// Como o edge responde ao `POST /v1/chat/completions/control` (`None` = 404, um edge
    /// antigo). O corpo recebido fica em [`recorded`](Self::recorded).
    pub fn set_reasoning_control(&self, control: Option<ReasoningControl>) {
        self.control.state().reasoning_control = control;
    }

    /// O que `GET /v1/models/{id}/props` responde para `model_id` (`None` = 404, um edge
    /// antigo). Cada leitura fica em [`recorded`](Self::recorded).
    pub fn set_model_props(&self, model_id: &str, answer: Option<PropsAnswer>) {
        let mut st = self.control.state();
        match answer {
            Some(a) => st.model_props.insert(model_id.to_owned(), a),
            None => st.model_props.remove(model_id),
        };
    }

    /// Quantos streamings de chat foram abandonados pelo cliente antes do fim.
    pub fn stream_disconnects(&self) -> usize {
        self.control
            .disconnects
            .load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// O 503 da recusa por memória, no formato de erro do edge, salvo quando o pedido já veio no
/// degrau que cabe.
fn capacity_check(shared: &Shared, headers: &HeaderMap, wire: Wire) -> Option<Response> {
    let asked = headers.get("x-cia-context").and_then(|v| v.to_str().ok());
    let (refusal, all_routes) = {
        let st = shared.control.state();
        if asked
            .and_then(|tier| st.capacity_tier_reasons.get(tier))
            .is_some_and(|reason| reason == "available")
        {
            return None;
        }
        (st.capacity_refusal.clone()?, st.capacity_refusal_all_routes)
    };
    if wire != Wire::Chat && !all_routes {
        return None;
    }
    if refusal.fits.is_some() && refusal.fits.as_deref() == asked {
        return None;
    }
    Some(match wire {
        // O Claude repete um 5xx dez vezes e mostra só "Solicitação falhou": o edge responde 400.
        Wire::Anthropic => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "type": "error", "error": {
                "type": "invalid_request_error", "message": refusal.message } })),
        )
            .into_response(),
        Wire::Chat | Wire::Responses => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(
                json!({ "error": { "message": refusal.message, "type": "invalid_request_error",
                                    "param": "model", "code": "insufficient_capacity" } }),
            ),
        )
            .into_response(),
    })
}

fn rejection_response(r: Rejection) -> Response {
    let status = StatusCode::from_u16(r.status).unwrap_or(StatusCode::TOO_MANY_REQUESTS);
    let mut resp = (
        status,
        Json(json!({ "error": { "message": "servidor ocupado (mock)",
                                "type": "rate_limit", "code": "queue_full" } })),
    )
        .into_response();
    if let Some(s) = r.retry_after_s {
        resp.headers_mut()
            .insert("retry-after", s.to_string().parse().expect("header"));
    }
    resp
}

fn scripted_chat_stream(script: &ChatScript, include_usage: bool) -> Vec<String> {
    let mut out = vec![chat_chunk(
        json!({ "role": "assistant", "content": "" }),
        None,
    )];
    for r in &script.reasoning {
        out.push(chat_chunk(json!({ "reasoning_content": r }), None));
    }
    for c in &script.content {
        out.push(chat_chunk(json!({ "content": c }), None));
    }
    out.push(chat_chunk(json!({}), Some("stop")));
    if include_usage {
        out.push(
            json!({ "id": "chatcmpl-mock", "object": "chat.completion.chunk", "created": 0,
                    "model": MODEL_ID, "choices": [],
                    "usage": { "prompt_tokens": script.prompt_tokens,
                               "completion_tokens": script.completion_tokens,
                               "total_tokens": script.prompt_tokens + script.completion_tokens } })
            .to_string(),
        );
    }
    out.push("[DONE]".into());
    out
}

/// Conta como desconexão se o corpo for descartado antes de o último pedaço sair.
struct DisconnectGuard {
    control: Arc<Control>,
    finished: bool,
}

impl DisconnectGuard {
    fn finish(&mut self) {
        self.finished = true;
    }
}

impl Drop for DisconnectGuard {
    fn drop(&mut self) {
        if !self.finished {
            self.control
                .disconnects
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

fn paced_sse(events: Vec<Event>, delay: std::time::Duration, control: Arc<Control>) -> Response {
    let guard = DisconnectGuard {
        control,
        finished: false,
    };
    let stream = futures::stream::unfold(
        (guard, events.into_iter(), true),
        move |(mut guard, mut it, first)| async move {
            if !first && !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            match it.next() {
                Some(event) => Some((Ok::<Event, Infallible>(event), (guard, it, false))),
                None => {
                    guard.finish();
                    None
                }
            }
        },
    );
    Sse::new(stream).into_response()
}

/// `GET /api/v1/status` com a forma do edge (campos de fila só quando ocupado).
/// Telemetria do edge: o corpo definido em `set_inference`, sem gravar a leitura.
async fn edge_inference(State(shared): State<Arc<Shared>>) -> Response {
    match shared.control.state().inference.clone() {
        Some(body) => Json(body).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Snapshot do monitor: o corpo definido em `set_monitor_snapshot`, sem gravar a leitura.
async fn monitor_snapshot(State(shared): State<Arc<Shared>>) -> Response {
    match shared.control.state().monitor_snapshot.clone() {
        Some(body) => Json(body).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn edge_status(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Json<Value> {
    shared
        .requests
        .lock()
        .expect("requests lock")
        .push(Recorded {
            method: "GET".into(),
            path: "/api/v1/status".into(),
            wire: None,
            body: Value::Null,
            headers: header_pairs(&headers),
        });
    let (busy, loaded, reloading, refusal, ceiling_fits, reasons) = {
        let st = shared.control.state();
        (
            st.busy.clone(),
            st.loaded_tiers.clone(),
            st.reloading.clone(),
            st.capacity_refusal.clone(),
            st.capacity_ceiling_fits,
            st.capacity_tier_reasons.clone(),
        )
    };
    let mut gate = json!({ "active": 0, "queued": 0, "max_active": 1, "max_queue": 8,
                           "wait_timeout_seconds": 120, "rejected_total": 0, "timed_out_total": 0 });
    let mut active_model = String::new();
    if let Some(b) = busy {
        gate["active"] = json!(1);
        gate["queued"] = json!(b.waiting);
        gate["active_client"] = json!(b.active_client);
        gate["active_model"] = json!(b.active_model);
        gate["oldest_wait_seconds"] = json!(b.oldest_wait_seconds);
        active_model = b.active_model;
    }
    if let Some(r) = reloading {
        gate["reloading"] = json!({ "model": r.model, "tier": r.tier,
                                    "reason": r.reason, "since_ms": r.since_ms });
    }
    let mut status = json!({
        "service": "cia-edge", "version": "mock", "ready": true, "uptime_seconds": 1,
        "upstream": { "url": "http://127.0.0.1:0", "reachable": true },
        "active_model": active_model,
        "gate": gate,
        "maintenance": { "state": "running", "draining": false, "drained": false,
                         "active": 0, "queued": 0, "rejected_total": 0 },
        "model_statuses": [{ "id": MODEL_ID, "available": true, "context_tokens": 4096 }],
    });
    if !loaded.is_empty() {
        status["models"] = loaded
            .iter()
            .map(|(id, tier)| json!({ "id": id, "loaded_tier": tier }))
            .collect();
    }
    if let Some(refusal) = refusal
        && let Some(list) = status["model_statuses"].as_array_mut()
    {
        let available = refusal.fits.is_some() || ceiling_fits;
        let mut capacity = json!({ "model": refusal.model, "tier": refusal.fits,
                                   "available": available });
        if !reasons.is_empty() {
            capacity["tier_reasons"] = json!(reasons);
        }
        match list.iter_mut().find(|m| m["id"] == refusal.model.as_str()) {
            Some(entry) => {
                entry["available"] = json!(available);
                entry["capacity"] = capacity;
            }
            None => list
                .push(json!({ "id": refusal.model, "available": available, "capacity": capacity })),
        }
    }
    Json(status)
}

/// Bloco `cia` do exemplo do contrato (`docs/CONTRATO-PERFIS.md`), com os degraus dados em
/// `(nome, tokens)`; `auto_ceiling` é o último.
pub fn example_cia(tiers: &[(&str, u32)]) -> Value {
    let list: Vec<Value> = tiers
        .iter()
        .map(|(name, tokens)| {
            json!({ "name": name, "tokens": tokens, "max_output_tokens": 8192,
                    "compact_threshold_tokens": tokens / 4 * 3,
                    "experimental": false, "admissible": true })
        })
        .collect();
    let ceiling = tiers.last().map(|(n, _)| *n).unwrap_or("auto");
    let mode = json!({
        "thinking": "on",
        "effort": { "default": "medium", "selectable": ["medium"], "experimental": ["xhigh"] },
        "set": "thinking",
        "sampling": { "temperature": 1.0, "top_p": 0.95, "top_k": 20, "min_p": 0.0,
                      "presence_penalty": 0.0, "repeat_penalty": 1.0 },
        "set_when_thinking_off": "instruct",
        "sampling_when_thinking_off": { "temperature": 0.7, "top_p": 0.8, "top_k": 20,
                                        "min_p": 0.0, "presence_penalty": 1.5,
                                        "repeat_penalty": 1.0 },
        "max_tokens": 8192
    });
    json!({
        "v": 1, "weight_class": "heavy",
        "context": { "default": "auto", "auto_ceiling": ceiling, "tiers": list },
        "reasoning": { "qualified": true, "thinking_toggle": true,
                       "effort_levels": ["low", "medium", "xhigh"] },
        "modes": { "chat": mode, "agent": mode }
    })
}

/// Id do Qwen 4 35B-A3B (IQ3_XXS) no manifesto do roster de 04/12.
pub const QWEN4_ID: &str = "qwen4-35b-a3b-iq3xxs-512k";

/// Janela do degrau de 512k e do experimental de 1024k, do Qwen 4.
pub const QWEN4_CEILING_TOKENS: u32 = 524_288;
pub const QWEN4_EXPERIMENTAL_TOKENS: u32 = 1_048_576;

/// O bloco `cia` que o edge do roster de 04/12 publica para o Qwen 4 (`qwen4-35b-a3b-*`),
/// derivado do manifesto (`config/models.yaml`, perfil de amostragem `qwen4`):
/// - degraus `32k`, `128k`, `256k`, `512k` e `1024k` (o último experimental e, como ainda não foi
///   medido, não admissível), com saída máxima de 16384 e a compactação de cada `placement`;
/// - o teto automático é o `512k`, o maior degrau não experimental;
/// - esforço `low`, `high` e `xhigh` (experimental), com `high` por padrão no agente e `low` no chat;
/// - raciocínio e esforço no topo da requisição, moldados pelo edge.
///
/// `qualified` é `capabilities.reasoning` do manifesto: enquanto o Qwen 4 não passa nos contratos
/// de raciocínio ele vale `false`, e o edge publica o raciocínio como desligado e sem níveis.
pub fn qwen4_cia(qualified: bool) -> Value {
    let tiers = [
        ("32k", 32_768u32, 15_360u32, false),
        ("128k", 131_072, 90_112, false),
        ("256k", 262_144, 221_184, false),
        ("512k", 524_288, 450_560, false),
        ("1024k", 1_048_576, 917_504, true),
    ];
    let list: Vec<Value> = tiers
        .iter()
        .map(|(name, tokens, compact, experimental)| {
            // um degrau experimental só é admissível depois de medido, e este ainda é estimado
            json!({ "name": name, "tokens": tokens, "max_output_tokens": 16384,
                    "compact_threshold_tokens": compact,
                    "experimental": experimental, "admissible": !experimental })
        })
        .collect();
    let mode = |default: &str| {
        json!({
            "thinking": if qualified { "on" } else { "off" },
            "effort": { "default": default, "selectable": ["low", "high"],
                        "experimental": ["xhigh"] },
            "set": "thinking",
            "sampling": { "temperature": 1.0, "top_p": 0.95, "top_k": 20, "min_p": 0.0,
                          "presence_penalty": 0.0, "repeat_penalty": 1.0 },
            "set_when_thinking_off": "instruct",
            "sampling_when_thinking_off": { "temperature": 0.7, "top_p": 0.8, "top_k": 20,
                                            "min_p": 0.0, "presence_penalty": 1.5,
                                            "repeat_penalty": 1.0 },
            "max_tokens": 16384
        })
    };
    json!({
        "v": 1, "weight_class": "light",
        "context": { "default": "auto", "auto_ceiling": "512k", "tiers": list },
        "reasoning": {
            "qualified": qualified, "thinking_toggle": qualified,
            "effort_levels": if qualified { json!(["low", "high", "xhigh"]) } else { json!([]) }
        },
        "modes": { "chat": mode("low"), "agent": mode("high") }
    })
}

/// O `capabilities` do Qwen 4 em `/v1/models`: no manifesto de 04/12 só o chat e o streaming
/// estão ligados; `reasoning` vira `true` quando o raciocínio passa nos contratos.
pub fn qwen4_capabilities(reasoning: bool) -> Value {
    json!({ "responses": false, "chat_completions": true, "streaming": true,
            "function_calling": false, "structured_output": false, "reasoning": reasoning })
}

/// Estimativa de tokens do prompt: caracteres de `messages`, `system`, `instructions`, `input`
/// e `tools` (serializados) divididos por 3. Só para simular o estouro.
pub fn estimate_prompt_tokens(body: &Value) -> u64 {
    let chars: usize = ["messages", "system", "instructions", "input", "tools"]
        .iter()
        .filter_map(|k| body.get(k))
        .map(|v| v.to_string().chars().count())
        .sum();
    (chars / 3) as u64
}

/// O 400 de estouro de contexto, no formato da rota (contrato).
fn overflow_response(wire: Wire, limit: &ContextLimit, n_prompt: u64) -> Response {
    let n_ctx = u64::from(limit.n_ctx);
    let body = match wire {
        Wire::Anthropic => json!({ "type": "error", "error": {
            "type": "invalid_request_error",
            "message": format!("prompt is too long: {n_prompt} tokens > {n_ctx} maximum") } }),
        Wire::Chat | Wire::Responses => {
            let which = limit
                .tier
                .as_deref()
                .map_or("a janela".to_owned(), |t| format!("o degrau {t}"));
            json!({ "error": {
                "type": "invalid_request_error", "code": "context_length_exceeded",
                "message": format!("O prompt tem {n_prompt} tokens; {which} aceita {n_ctx}."),
                "n_prompt_tokens": n_prompt, "n_ctx": n_ctx, "tier": limit.tier } })
        }
    };
    (StatusCode::BAD_REQUEST, Json(body)).into_response()
}

/// Estouro simulado, se configurado e se o prompt não couber.
fn overflow_check(shared: &Shared, wire: Wire, body: &Value) -> Option<Response> {
    let limit = shared.control.state().context_limit.clone()?;
    let n_prompt = estimate_prompt_tokens(body);
    (n_prompt > u64::from(limit.n_ctx)).then(|| overflow_response(wire, &limit, n_prompt))
}

/// Acrescenta os cabeçalhos `X-CIA-Context-*` configurados.
fn with_context_headers(shared: &Shared, mut resp: Response) -> Response {
    if let Some(h) = shared.control.state().context_headers.clone() {
        let map = resp.headers_mut();
        for (name, value) in [
            ("x-cia-context-tier", h.tier),
            ("x-cia-context-window", h.window.to_string()),
            ("x-cia-context-event", h.event),
        ] {
            if let Ok(v) = value.parse() {
                map.insert(name, v);
            }
        }
    }
    resp
}

fn wants_stream(body: &Value) -> bool {
    body.get("stream").and_then(Value::as_bool).unwrap_or(false)
}

/// Lê as ferramentas oferecidas, conforme o formato.
pub fn tools_of(wire: Wire, body: &Value) -> Vec<ToolSpec> {
    let list = body
        .get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    list.iter()
        .flat_map(|t| {
            // Responses: `{"type":"namespace","name":"mcp__x","tools":[{"type":"function",...}]}`
            if wire == Wire::Responses && t.get("type").and_then(Value::as_str) == Some("namespace")
            {
                let ns = t.get("name").and_then(Value::as_str).unwrap_or_default();
                let inner = t
                    .get("tools")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                return inner
                    .iter()
                    .filter_map(|i| {
                        Some(ToolSpec {
                            name: i.get("name")?.as_str()?.into(),
                            kind: i
                                .get("type")
                                .and_then(Value::as_str)
                                .unwrap_or("function")
                                .into(),
                            schema: i.get("parameters").cloned().unwrap_or(Value::Null),
                            namespace: Some(ns.to_string()),
                        })
                    })
                    .collect::<Vec<_>>();
            }
            tool_spec(wire, t).into_iter().collect()
        })
        .collect()
}

fn tool_spec(wire: Wire, t: &Value) -> Option<ToolSpec> {
    {
        match wire {
            Wire::Chat => Some(ToolSpec {
                name: t.pointer("/function/name")?.as_str()?.into(),
                kind: "function".into(),
                schema: t
                    .pointer("/function/parameters")
                    .cloned()
                    .unwrap_or(Value::Null),
                namespace: None,
            }),
            Wire::Anthropic => Some(ToolSpec {
                name: t.get("name")?.as_str()?.into(),
                kind: "function".into(),
                schema: t.get("input_schema").cloned().unwrap_or(Value::Null),
                namespace: None,
            }),
            Wire::Responses => Some(ToolSpec {
                name: t.get("name")?.as_str()?.into(),
                kind: t
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("function")
                    .into(),
                schema: t.get("parameters").cloned().unwrap_or(Value::Null),
                namespace: None,
            }),
        }
    }
}

/// A última entrada da conversa é resultado de ferramenta?
pub fn after_tool_result(wire: Wire, body: &Value) -> bool {
    match wire {
        Wire::Chat => {
            body.get("messages")
                .and_then(Value::as_array)
                .and_then(|m| m.last())
                .and_then(|m| m.get("role"))
                .and_then(Value::as_str)
                == Some("tool")
        }
        Wire::Anthropic => body
            .get("messages")
            .and_then(Value::as_array)
            .and_then(|m| m.last())
            .and_then(|m| m.get("content"))
            .and_then(Value::as_array)
            .is_some_and(|blocks| {
                blocks
                    .iter()
                    .any(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
            }),
        Wire::Responses => body
            .get("input")
            .and_then(Value::as_array)
            .and_then(|items| items.last())
            .and_then(|i| i.get("type"))
            .and_then(Value::as_str)
            .is_some_and(|t| t.ends_with("_call_output")),
    }
}

/// Preenche os argumentos de uma ferramenta de escrita a partir do esquema: o que parece
/// caminho recebe o caminho absoluto de `ola.txt`; o que parece conteúdo recebe o texto.
pub fn fill_write_args(schema: &Value, file_path: &str) -> Value {
    let mut args = serde_json::Map::new();
    if let Some(props) = schema.get("properties").and_then(Value::as_object) {
        for name in props.keys() {
            let lower = name.to_lowercase();
            if lower.contains("path") || lower == "file" || lower.contains("filename") {
                args.insert(name.clone(), json!(file_path));
            } else if lower.contains("content") || lower == "text" || lower == "data" {
                args.insert(name.clone(), json!(FILE_CONTENT));
            }
        }
    }
    Value::Object(args)
}

/// Patch do Codex que cria `ola.txt` (caminho relativo ao workspace).
pub fn codex_patch() -> String {
    let body: String = FILE_CONTENT.lines().map(|l| format!("+{l}\n")).collect();
    format!("*** Begin Patch\n*** Add File: {FILE_NAME}\n{body}*** End Patch\n")
}

/// Ferramenta de escrita de arquivo: `write`/`Write` (OpenCode, Claude), `write_file`
/// (Hermes) ou algo com `write_file` no nome. Nunca `write_stdin` nem `TodoWrite`.
fn write_tool(tools: &[ToolSpec]) -> Option<&ToolSpec> {
    let exact = ["write", "write_file"];
    tools
        .iter()
        .find(|t| exact.contains(&t.name.to_lowercase().as_str()))
        .or_else(|| {
            tools
                .iter()
                .find(|t| t.name.to_lowercase().contains("write_file"))
        })
}

/// Comando PowerShell que cria `ola.txt` em UTF-8 sem BOM (para o `exec_command` do Codex).
pub fn powershell_write_command(file_path: &str) -> String {
    let content = FILE_CONTENT.trim_end_matches('\n');
    format!("[System.IO.File]::WriteAllText('{file_path}', \"{content}`n\")")
}

/// Aplica o roteiro. É pura, para poder ser testada sem rede.
pub fn decide(config: &MockConfig, tools: &[ToolSpec], after_tool: bool) -> Reply {
    decide_with(config, tools, after_tool, None)
}

/// Como [`decide`], com o roteiro opcional de "chamar a ferramenta cujo nome contém X".
pub fn decide_with(
    config: &MockConfig,
    tools: &[ToolSpec],
    after_tool: bool,
    script: Option<&ToolCallScript>,
) -> Reply {
    if tools.is_empty() {
        return Reply::Text(TITLE_REPLY.into());
    }
    if after_tool {
        return Reply::Text(FINAL_REPLY.into());
    }
    if let Some(script) = script {
        if let Some(tool) = tools
            .iter()
            .find(|t| t.qualified_name().contains(&script.name_contains))
        {
            return match &tool.namespace {
                Some(ns) => Reply::NamespacedToolCall {
                    namespace: ns.clone(),
                    name: tool.name.clone(),
                    arguments: script.arguments.clone(),
                },
                None => Reply::ToolCall {
                    name: tool.name.clone(),
                    arguments: script.arguments.clone(),
                },
            };
        }
        // Claude Code adia as ferramentas MCP: primeiro busca o esquema com `ToolSearch`.
        if let Some(search) = tools.iter().find(|t| t.name == TOOL_SEARCH) {
            return Reply::ToolCall {
                name: search.name.clone(),
                arguments: json!({ "query": script.name_contains, "max_results": 5 }),
            };
        }
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        return Reply::Text(format!(
            "{NO_TOOL_PREFIX} {:?}; ferramentas: {}",
            script.name_contains,
            names.join(",")
        ));
    }
    match config.scenario {
        Scenario::Text => Reply::Text(TEXT_REPLY.into()),
        Scenario::WriteFile => {
            let path = config.workspace.join(FILE_NAME);
            let path = path.to_string_lossy();
            if let Some(tool) = write_tool(tools) {
                return Reply::ToolCall {
                    name: tool.name.clone(),
                    arguments: fill_write_args(&tool.schema, &path),
                };
            }
            if let Some(tool) = tools.iter().find(|t| t.name == "apply_patch") {
                return if tool.kind == "custom" {
                    Reply::CustomToolCall {
                        name: tool.name.clone(),
                        input: codex_patch(),
                    }
                } else {
                    Reply::ToolCall {
                        name: tool.name.clone(),
                        arguments: json!({ "input": codex_patch() }),
                    }
                };
            }
            if let Some(tool) = tools.iter().find(|t| t.name == "exec_command") {
                return Reply::ToolCall {
                    name: tool.name.clone(),
                    arguments: json!({
                        "cmd": powershell_write_command(&path),
                        "sandbox_permissions": "require_escalated",
                        "justification": "Posso criar o arquivo ola.txt no diretório de trabalho?",
                    }),
                };
            }
            let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
            Reply::Text(format!(
                "sem ferramenta de escrita; ferramentas: {}",
                names.join(",")
            ))
        }
    }
}

/// Identificador de chamada de ferramenta que os roteiros escrevem (e que o servidor troca por
/// um único por resposta: motores como o Claude Code ignoram `tool_use` com id repetido).
const CALL_ID: &str = "call_mock_1";
const TOOLU_ID: &str = "toolu_mock_1";

static CALL_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Número novo para cada resposta (a primeira usa `1`, como antes).
fn next_call_n() -> usize {
    CALL_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
}

/// Troca os ids fixos de chamada de ferramenta por um id novo em todo o valor.
fn renumbered(mut value: Value, n: usize) -> Value {
    fn walk(v: &mut Value, id: &str, toolu: &str) {
        match v {
            Value::String(s) if s == CALL_ID => *s = id.to_string(),
            Value::String(s) if s == TOOLU_ID => *s = toolu.to_string(),
            Value::Array(items) => items.iter_mut().for_each(|i| walk(i, id, toolu)),
            Value::Object(map) => map.values_mut().for_each(|i| walk(i, id, toolu)),
            _ => {}
        }
    }
    walk(
        &mut value,
        &format!("call_mock_{n}"),
        &format!("toolu_mock_{n}"),
    );
    value
}

fn reply_for(shared: &Shared, wire: Wire, body: &Value, n: usize) -> Reply {
    let tools = tools_of(wire, body);
    let ids = tool_result_ids(wire, body);
    let mut state = shared.control.state();
    // Num segundo turno o histórico ainda traz o resultado do primeiro (e o Claude Code cola o
    // texto novo na mesma mensagem). Só conta como "depois da ferramenta" um resultado cujo id
    // ainda não foi respondido; sem ids, vale a regra simples de [`after_tool_result`].
    let fresh: Vec<String> = ids
        .iter()
        .filter(|id| !state.answered_calls.contains(*id))
        .cloned()
        .collect();
    let mut after_tool = if ids.is_empty() {
        after_tool_result(wire, body)
    } else {
        !fresh.is_empty()
    };
    let script = state.tool_call.clone();
    if after_tool && !tools.is_empty() {
        state.answered_calls.extend(ids);
        // O resultado do `ToolSearch` carrega a ferramenta pedida: agora é hora de chamá-la.
        if let Some(script) = &script
            && fresh.iter().any(|id| state.search_calls.contains(id))
            && tools
                .iter()
                .any(|t| t.qualified_name().contains(&script.name_contains))
        {
            after_tool = false;
        }
    }
    let mut reply = decide_with(&shared.config, &tools, after_tool, script.as_ref());
    if state.plain_exec
        && let Reply::ToolCall { name, arguments } = &mut reply
        && name == "exec_command"
        && let Some(args) = arguments.as_object_mut()
    {
        args.remove("sandbox_permissions");
        args.remove("justification");
    }
    if let Reply::ToolCall { name, .. } = &reply
        && name == TOOL_SEARCH
        && script.is_some()
    {
        state.search_calls.insert(format!("call_mock_{n}"));
        state.search_calls.insert(format!("toolu_mock_{n}"));
    }
    reply
}

/// Ids de chamada de ferramenta cujos resultados a requisição traz (o histórico inteiro).
pub fn tool_result_ids(wire: Wire, body: &Value) -> Vec<String> {
    let list = |key: &str| {
        body.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let id = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
    match wire {
        Wire::Chat => list("messages")
            .iter()
            .filter(|m| m.get("role").and_then(Value::as_str) == Some("tool"))
            .filter_map(|m| id(m, "tool_call_id"))
            .collect(),
        Wire::Anthropic => list("messages")
            .iter()
            .filter_map(|m| m.get("content").and_then(Value::as_array).cloned())
            .flatten()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
            .filter_map(|b| id(&b, "tool_use_id"))
            .collect(),
        Wire::Responses => list("input")
            .iter()
            .filter(|i| {
                i.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.ends_with("_call_output"))
            })
            .filter_map(|i| id(i, "call_id"))
            .collect(),
    }
}

/// Textos dos resultados de ferramenta presentes na requisição (o histórico inteiro).
pub fn tool_result_texts(wire: Wire, body: &Value) -> Vec<String> {
    fn text_of(v: Option<&Value>) -> String {
        match v {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(parts)) => parts
                .iter()
                .map(|p| match p.get("text").and_then(Value::as_str) {
                    Some(t) => t.to_string(),
                    None => p.to_string(),
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        }
    }
    let list = |key: &str| {
        body.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    match wire {
        Wire::Chat => list("messages")
            .iter()
            .filter(|m| m.get("role").and_then(Value::as_str) == Some("tool"))
            .map(|m| text_of(m.get("content")))
            .collect(),
        Wire::Anthropic => list("messages")
            .iter()
            .filter_map(|m| m.get("content").and_then(Value::as_array).cloned())
            .flatten()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
            .map(|b| text_of(b.get("content")))
            .collect(),
        Wire::Responses => list("input")
            .iter()
            .filter(|i| {
                i.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.ends_with("_call_output"))
            })
            .map(|i| text_of(i.get("output")))
            .collect(),
    }
}

// ---------------------------------------------------------------- OpenAI Chat Completions

async fn chat(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    record(
        &shared,
        &headers,
        "/v1/chat/completions",
        Some(Wire::Chat),
        &body,
    );
    let (rejection, script, delay) = {
        let st = shared.control.state();
        (st.rejection, st.script.clone(), st.token_delay)
    };
    if let Some(r) = rejection {
        return rejection_response(r);
    }
    if let Some(resp) = capacity_check(&shared, &headers, Wire::Chat) {
        return resp;
    }
    if let Some(resp) = overflow_check(&shared, Wire::Chat, &body) {
        return resp;
    }
    let n = next_call_n();
    let reply = reply_for(&shared, Wire::Chat, &body, n);
    let id = format!("call_mock_{n}");
    let resp = if wants_stream(&body) {
        let include_usage = body
            .pointer("/stream_options/include_usage")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let chunks = match (&reply, script) {
            (Reply::Text(_), Some(script)) => scripted_chat_stream(&script, include_usage),
            _ => chat_stream(&reply, include_usage),
        };
        paced_sse(
            chunks
                .into_iter()
                .map(|c| Event::default().data(c.replace(CALL_ID, &id)))
                .collect(),
            delay,
            shared.control.clone(),
        )
    } else {
        Json(renumbered(chat_full(&reply), n)).into_response()
    };
    with_context_headers(&shared, resp)
}

fn chat_chunk(delta: Value, finish: Option<&str>) -> String {
    json!({
        "id": "chatcmpl-mock", "object": "chat.completion.chunk", "created": 0, "model": MODEL_ID,
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }]
    })
    .to_string()
}

fn chat_tool_call(name: &str, arguments: &str) -> Value {
    json!({ "index": 0, "id": "call_mock_1", "type": "function",
            "function": { "name": name, "arguments": arguments } })
}

pub fn chat_stream(reply: &Reply, include_usage: bool) -> Vec<String> {
    let reply = &reply.flattened();
    let mut out = vec![chat_chunk(
        json!({ "role": "assistant", "content": "" }),
        None,
    )];
    match reply {
        Reply::NamespacedToolCall { .. } => unreachable!("já achatado"),
        Reply::Text(text) => {
            out.push(chat_chunk(json!({ "content": text }), None));
            out.push(chat_chunk(json!({}), Some("stop")));
        }
        Reply::ToolCall { name, arguments } => {
            out.push(chat_chunk(
                json!({ "tool_calls": [chat_tool_call(name, &arguments.to_string())] }),
                None,
            ));
            out.push(chat_chunk(json!({}), Some("tool_calls")));
        }
        Reply::CustomToolCall { name, input } => {
            out.push(chat_chunk(
                json!({ "tool_calls": [chat_tool_call(name, &json!({ "input": input }).to_string())] }),
                None,
            ));
            out.push(chat_chunk(json!({}), Some("tool_calls")));
        }
    }
    if include_usage {
        out.push(
            json!({ "id": "chatcmpl-mock", "object": "chat.completion.chunk", "created": 0,
                    "model": MODEL_ID, "choices": [], "usage": usage_openai() })
            .to_string(),
        );
    }
    out.push("[DONE]".into());
    out
}

fn usage_openai() -> Value {
    json!({ "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 })
}

fn chat_full(reply: &Reply) -> Value {
    let reply = &reply.flattened();
    let (message, finish) = match reply {
        Reply::NamespacedToolCall { .. } => unreachable!("já achatado"),
        Reply::Text(text) => (json!({ "role": "assistant", "content": text }), "stop"),
        Reply::ToolCall { name, arguments } => (
            json!({ "role": "assistant", "content": null,
                    "tool_calls": [chat_tool_call(name, &arguments.to_string())] }),
            "tool_calls",
        ),
        Reply::CustomToolCall { name, input } => (
            json!({ "role": "assistant", "content": null,
                    "tool_calls": [chat_tool_call(name, &json!({ "input": input }).to_string())] }),
            "tool_calls",
        ),
    };
    json!({
        "id": "chatcmpl-mock", "object": "chat.completion", "created": 0, "model": MODEL_ID,
        "choices": [{ "index": 0, "message": message, "finish_reason": finish }],
        "usage": usage_openai()
    })
}

// ---------------------------------------------------------------- Anthropic Messages

async fn anthropic(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    record(
        &shared,
        &headers,
        "/v1/messages",
        Some(Wire::Anthropic),
        &body,
    );
    if let Some(resp) = capacity_check(&shared, &headers, Wire::Anthropic) {
        return resp;
    }
    if let Some(resp) = overflow_check(&shared, Wire::Anthropic, &body) {
        return resp;
    }
    let n = next_call_n();
    let reply = reply_for(&shared, Wire::Anthropic, &body, n);
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or(MODEL_ID)
        .to_string();
    let resp = if wants_stream(&body) {
        let delay = shared.control.state().token_delay;
        paced_sse(
            anthropic_stream(&reply, &model)
                .into_iter()
                .map(|(name, data)| {
                    Event::default()
                        .event(name)
                        .data(renumbered(data, n).to_string())
                })
                .collect(),
            delay,
            shared.control.clone(),
        )
    } else {
        Json(renumbered(anthropic_full(&reply, &model), n)).into_response()
    };
    with_context_headers(&shared, resp)
}

fn anthropic_block(reply: &Reply) -> (Value, &'static str) {
    let reply = &reply.flattened();
    match reply {
        Reply::NamespacedToolCall { .. } => unreachable!("já achatado"),
        Reply::Text(text) => (json!({ "type": "text", "text": text }), "end_turn"),
        Reply::ToolCall { name, arguments } => (
            json!({ "type": "tool_use", "id": "toolu_mock_1", "name": name, "input": arguments }),
            "tool_use",
        ),
        Reply::CustomToolCall { name, input } => (
            json!({ "type": "tool_use", "id": "toolu_mock_1", "name": name,
                    "input": { "input": input } }),
            "tool_use",
        ),
    }
}

pub fn anthropic_stream(reply: &Reply, model: &str) -> Vec<(&'static str, Value)> {
    let (block, stop) = anthropic_block(reply);
    let mut out = vec![(
        "message_start",
        json!({ "type": "message_start", "message": {
            "id": "msg_mock", "type": "message", "role": "assistant", "model": model,
            "content": [], "stop_reason": null, "stop_sequence": null,
            "usage": { "input_tokens": 1, "output_tokens": 1 } } }),
    )];
    if block["type"] == "text" {
        out.push((
            "content_block_start",
            json!({ "type": "content_block_start", "index": 0,
                    "content_block": { "type": "text", "text": "" } }),
        ));
        out.push((
            "content_block_delta",
            json!({ "type": "content_block_delta", "index": 0,
                    "delta": { "type": "text_delta", "text": block["text"] } }),
        ));
    } else {
        out.push((
            "content_block_start",
            json!({ "type": "content_block_start", "index": 0, "content_block": {
                "type": "tool_use", "id": block["id"], "name": block["name"], "input": {} } }),
        ));
        out.push((
            "content_block_delta",
            json!({ "type": "content_block_delta", "index": 0,
                    "delta": { "type": "input_json_delta", "partial_json": block["input"].to_string() } }),
        ));
    }
    out.push((
        "content_block_stop",
        json!({ "type": "content_block_stop", "index": 0 }),
    ));
    out.push((
        "message_delta",
        json!({ "type": "message_delta",
                "delta": { "stop_reason": stop, "stop_sequence": null },
                "usage": { "output_tokens": 1 } }),
    ));
    out.push(("message_stop", json!({ "type": "message_stop" })));
    out
}

fn anthropic_full(reply: &Reply, model: &str) -> Value {
    let (block, stop) = anthropic_block(reply);
    json!({
        "id": "msg_mock", "type": "message", "role": "assistant", "model": model,
        "content": [block], "stop_reason": stop, "stop_sequence": null,
        "usage": { "input_tokens": 1, "output_tokens": 1 }
    })
}

// ---------------------------------------------------------------- OpenAI Responses

async fn responses(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    record(
        &shared,
        &headers,
        "/v1/responses",
        Some(Wire::Responses),
        &body,
    );
    if let Some(resp) = capacity_check(&shared, &headers, Wire::Responses) {
        return resp;
    }
    if let Some(resp) = overflow_check(&shared, Wire::Responses, &body) {
        return resp;
    }
    let n = next_call_n();
    let reply = reply_for(&shared, Wire::Responses, &body, n);
    let resp = if wants_stream(&body) {
        let delay = shared.control.state().token_delay;
        paced_sse(
            responses_stream(&reply)
                .into_iter()
                .map(|data| {
                    let name = data["type"].as_str().unwrap_or("message").to_string();
                    Event::default()
                        .event(name)
                        .data(renumbered(data, n).to_string())
                })
                .collect(),
            delay,
            shared.control.clone(),
        )
    } else {
        Json(renumbered(responses_object(&reply, "completed"), n)).into_response()
    };
    with_context_headers(&shared, resp)
}

fn responses_item(reply: &Reply) -> Value {
    match reply {
        Reply::Text(text) => json!({
            "id": "msg_mock", "type": "message", "role": "assistant", "status": "completed",
            "content": [{ "type": "output_text", "text": text, "annotations": [] }]
        }),
        Reply::ToolCall { name, arguments } => json!({
            "id": "fc_mock", "type": "function_call", "status": "completed",
            "call_id": "call_mock_1", "name": name, "arguments": arguments.to_string()
        }),
        Reply::NamespacedToolCall {
            namespace,
            name,
            arguments,
        } => json!({
            "id": "fc_mock", "type": "function_call", "status": "completed",
            "call_id": "call_mock_1", "namespace": namespace, "name": name,
            "arguments": arguments.to_string()
        }),
        Reply::CustomToolCall { name, input } => json!({
            "id": "ctc_mock", "type": "custom_tool_call", "status": "completed",
            "call_id": "call_mock_1", "name": name, "input": input
        }),
    }
}

fn responses_object(reply: &Reply, status: &str) -> Value {
    let output = if status == "completed" {
        vec![responses_item(reply)]
    } else {
        vec![]
    };
    json!({
        "id": "resp_mock", "object": "response", "created_at": 0, "status": status,
        "model": MODEL_ID, "output": output,
        "usage": { "input_tokens": 1, "input_tokens_details": { "cached_tokens": 0 },
                   "output_tokens": 1, "output_tokens_details": { "reasoning_tokens": 0 },
                   "total_tokens": 2 }
    })
}

pub fn responses_stream(reply: &Reply) -> Vec<Value> {
    let item = responses_item(reply);
    let mut added = item.clone();
    let mut out = vec![json!({ "type": "response.created", "sequence_number": 0,
                                "response": responses_object(reply, "in_progress") })];
    match reply {
        Reply::Text(text) => {
            added["status"] = json!("in_progress");
            added["content"] = json!([]);
            out.push(
                json!({ "type": "response.output_item.added", "output_index": 0, "item": added }),
            );
            out.push(
                json!({ "type": "response.output_text.delta", "item_id": "msg_mock",
                             "output_index": 0, "content_index": 0, "delta": text }),
            );
        }
        Reply::ToolCall { arguments, .. } | Reply::NamespacedToolCall { arguments, .. } => {
            added["status"] = json!("in_progress");
            added["arguments"] = json!("");
            out.push(
                json!({ "type": "response.output_item.added", "output_index": 0, "item": added }),
            );
            out.push(
                json!({ "type": "response.function_call_arguments.delta", "item_id": "fc_mock",
                             "output_index": 0, "delta": arguments.to_string() }),
            );
        }
        Reply::CustomToolCall { input, .. } => {
            added["status"] = json!("in_progress");
            added["input"] = json!("");
            out.push(
                json!({ "type": "response.output_item.added", "output_index": 0, "item": added }),
            );
            out.push(
                json!({ "type": "response.custom_tool_call_input.delta", "item_id": "ctc_mock",
                             "output_index": 0, "delta": input }),
            );
        }
    }
    out.push(json!({ "type": "response.output_item.done", "output_index": 0, "item": item }));
    out.push(
        json!({ "type": "response.completed", "response": responses_object(reply, "completed") }),
    );
    for (i, event) in out.iter_mut().enumerate() {
        event["sequence_number"] = json!(i);
    }
    out
}

// ---------------------------------------------------------------- peso das requisições

/// Tamanho do que o motor mandou: caracteres das instruções de sistema, número de
/// ferramentas e caracteres dos esquemas. Tokens ≈ caracteres / 4, só para comparar motores.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RequestWeight {
    pub system_chars: usize,
    pub tool_count: usize,
    pub tool_schema_chars: usize,
    pub message_count: usize,
}

impl RequestWeight {
    pub fn approx_tokens(&self) -> usize {
        (self.system_chars + self.tool_schema_chars) / 4
    }
}

fn text_len(v: Option<&Value>) -> usize {
    match v {
        Some(Value::String(s)) => s.chars().count(),
        Some(Value::Array(parts)) => parts
            .iter()
            .map(|p| match p.get("text") {
                Some(Value::String(s)) => s.chars().count(),
                _ => p.to_string().chars().count(),
            })
            .sum(),
        Some(other) => other.to_string().chars().count(),
        None => 0,
    }
}

pub fn weigh(wire: Wire, body: &Value) -> RequestWeight {
    let tools = body
        .get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let tool_schema_chars = tools.iter().map(|t| t.to_string().chars().count()).sum();
    let (system_chars, message_count) = match wire {
        Wire::Chat => {
            let messages = body
                .get("messages")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let sys = messages
                .iter()
                .filter(|m| m.get("role").and_then(Value::as_str) == Some("system"))
                .map(|m| text_len(m.get("content")))
                .sum();
            (sys, messages.len())
        }
        Wire::Anthropic => (
            text_len(body.get("system")),
            body.get("messages")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
        ),
        Wire::Responses => {
            let input = body
                .get("input")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let developer: usize = input
                .iter()
                .filter(|i| {
                    matches!(
                        i.get("role").and_then(Value::as_str),
                        Some("system") | Some("developer")
                    )
                })
                .map(|i| text_len(i.get("content")))
                .sum();
            (text_len(body.get("instructions")) + developer, input.len())
        }
    };
    RequestWeight {
        system_chars,
        tool_count: tools.len(),
        tool_schema_chars,
        message_count,
    }
}

/// Peso da primeira requisição com ferramentas (a que abre a sessão de agente).
pub fn first_agent_weight(recorded: &[Recorded]) -> Option<RequestWeight> {
    recorded.iter().find_map(|r| {
        let wire = r.wire?;
        if r.path.ends_with("count_tokens") || tools_of(wire, &r.body).is_empty() {
            return None;
        }
        Some(weigh(wire, &r.body))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(scenario: Scenario) -> MockConfig {
        MockConfig {
            workspace: PathBuf::from("C:/ws"),
            scenario,
        }
    }

    fn tool(name: &str, props: &[&str]) -> ToolSpec {
        let properties: serde_json::Map<String, Value> = props
            .iter()
            .map(|p| (p.to_string(), json!({ "type": "string" })))
            .collect();
        ToolSpec {
            name: name.into(),
            kind: "function".into(),
            schema: json!({ "type": "object", "properties": properties }),
            namespace: None,
        }
    }

    #[test]
    fn sem_ferramentas_responde_titulo() {
        assert_eq!(
            decide(&cfg(Scenario::WriteFile), &[], false),
            Reply::Text(TITLE_REPLY.into())
        );
    }

    #[test]
    fn escolhe_a_ferramenta_de_escrita_de_cada_motor() {
        let c = cfg(Scenario::WriteFile);
        for (name, path_prop, content_prop) in [
            ("write", "filePath", "content"),
            ("Write", "file_path", "content"),
            ("write_file", "path", "content"),
        ] {
            let tools = [
                tool("TodoWrite", &["todos"]),
                tool(name, &[path_prop, content_prop]),
            ];
            match decide(&c, &tools, false) {
                Reply::ToolCall {
                    name: chosen,
                    arguments,
                } => {
                    assert_eq!(chosen, name);
                    assert!(arguments[path_prop].as_str().unwrap().ends_with(FILE_NAME));
                    assert_eq!(arguments[content_prop], FILE_CONTENT);
                }
                other => panic!("{name}: esperava ToolCall, veio {other:?}"),
            }
        }
    }

    #[test]
    fn chama_a_ferramenta_cujo_nome_contem_o_trecho() {
        let script = ToolCallScript {
            name_contains: "memoria_buscar".into(),
            arguments: json!({ "consulta": "x" }),
        };
        let c = cfg(Scenario::Text);
        for name in ["mcp__central__memoria_buscar", "central_memoria_buscar"] {
            let tools = [tool("read", &["path"]), tool(name, &["consulta"])];
            assert_eq!(
                decide_with(&c, &tools, false, Some(&script)),
                Reply::ToolCall {
                    name: name.into(),
                    arguments: json!({ "consulta": "x" })
                }
            );
            assert_eq!(
                decide_with(&c, &tools, true, Some(&script)),
                Reply::Text(FINAL_REPLY.into())
            );
        }
        match decide_with(&c, &[tool("read", &[])], false, Some(&script)) {
            Reply::Text(t) => assert!(t.starts_with(NO_TOOL_PREFIX)),
            other => panic!("esperava texto, veio {other:?}"),
        }
    }

    #[test]
    fn extrai_resultados_de_ferramenta_dos_tres_formatos() {
        let chat = json!({ "messages": [{ "role": "tool", "content": "a" }] });
        let anthropic = json!({ "messages": [{ "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "t",
              "content": [{ "type": "text", "text": "b" }] }] }] });
        let responses = json!({ "input": [{ "type": "function_call_output", "output": "c" }] });
        assert_eq!(tool_result_texts(Wire::Chat, &chat), ["a"]);
        assert_eq!(tool_result_texts(Wire::Anthropic, &anthropic), ["b"]);
        assert_eq!(tool_result_texts(Wire::Responses, &responses), ["c"]);
    }

    #[test]
    fn ferramentas_em_namespace_e_busca_adiada() {
        let responses = json!({ "tools": [
            { "type": "function", "name": "exec_command", "parameters": {} },
            { "type": "namespace", "name": "mcp__central", "tools": [
                { "type": "function", "name": "memoria_buscar", "parameters": {} }] }] });
        let tools = tools_of(Wire::Responses, &responses);
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[1].qualified_name(), "mcp__central__memoria_buscar");
        let script = ToolCallScript {
            name_contains: "memoria_buscar".into(),
            arguments: json!({ "consulta": "x" }),
        };
        let c = cfg(Scenario::Text);
        assert_eq!(
            decide_with(&c, &tools, false, Some(&script)),
            Reply::NamespacedToolCall {
                namespace: "mcp__central".into(),
                name: "memoria_buscar".into(),
                arguments: json!({ "consulta": "x" })
            }
        );
        let item = responses_item(&decide_with(&c, &tools, false, Some(&script)));
        assert_eq!(item["namespace"], "mcp__central");
        assert_eq!(item["name"], "memoria_buscar");
        // Sem a ferramenta, mas com `ToolSearch`: busca primeiro.
        let deferred = [tool("ToolSearch", &["query", "max_results"])];
        match decide_with(&c, &deferred, false, Some(&script)) {
            Reply::ToolCall { name, arguments } => {
                assert_eq!(name, "ToolSearch");
                assert_eq!(arguments["query"], "memoria_buscar");
            }
            other => panic!("esperava ToolSearch, veio {other:?}"),
        }
    }

    #[test]
    fn ids_de_resultado_nos_tres_formatos() {
        let chat = json!({ "messages": [{ "role": "tool", "tool_call_id": "a", "content": "x" }] });
        let anthropic = json!({ "messages": [{ "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "b", "content": "x" },
            { "type": "text", "text": "novo turno" }] }] });
        let responses = json!({ "input": [{ "type": "function_call_output", "call_id": "c" }] });
        assert_eq!(tool_result_ids(Wire::Chat, &chat), ["a"]);
        assert_eq!(tool_result_ids(Wire::Anthropic, &anthropic), ["b"]);
        assert_eq!(tool_result_ids(Wire::Responses, &responses), ["c"]);
    }

    #[test]
    fn codex_usa_apply_patch_custom() {
        let tools = [ToolSpec {
            name: "apply_patch".into(),
            kind: "custom".into(),
            schema: Value::Null,
            namespace: None,
        }];
        match decide(&cfg(Scenario::WriteFile), &tools, false) {
            Reply::CustomToolCall { input, .. } => {
                assert!(input.contains("*** Add File: ola.txt"));
                assert!(input.contains("+olá do IA_SH_2"));
            }
            other => panic!("esperava CustomToolCall, veio {other:?}"),
        }
    }

    #[test]
    fn codex_sem_patch_usa_exec_command_com_escalonamento() {
        let tools = [
            tool("write_stdin", &["session_id", "chars"]),
            tool(
                "exec_command",
                &["cmd", "sandbox_permissions", "justification"],
            ),
        ];
        match decide(&cfg(Scenario::WriteFile), &tools, false) {
            Reply::ToolCall { name, arguments } => {
                assert_eq!(name, "exec_command");
                assert_eq!(arguments["sandbox_permissions"], "require_escalated");
                let cmd = arguments["cmd"].as_str().unwrap();
                assert!(cmd.contains("WriteAllText") && cmd.contains(FILE_NAME));
            }
            other => panic!("esperava exec_command, veio {other:?}"),
        }
    }

    #[test]
    fn depois_do_resultado_conclui() {
        assert_eq!(
            decide(
                &cfg(Scenario::WriteFile),
                &[tool("write", &["filePath"])],
                true
            ),
            Reply::Text(FINAL_REPLY.into())
        );
    }

    #[test]
    fn detecta_resultado_de_ferramenta_nos_tres_formatos() {
        let chat = json!({ "messages": [{ "role": "tool", "content": "ok" }] });
        let anthropic = json!({ "messages": [{ "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "t", "content": "ok" }] }] });
        let responses = json!({ "input": [{ "type": "function_call_output", "call_id": "c", "output": "ok" }] });
        assert!(after_tool_result(Wire::Chat, &chat));
        assert!(after_tool_result(Wire::Anthropic, &anthropic));
        assert!(after_tool_result(Wire::Responses, &responses));
        assert!(!after_tool_result(
            Wire::Responses,
            &json!({ "input": [{ "type": "message" }] })
        ));
    }

    #[test]
    fn le_ferramentas_dos_tres_formatos() {
        let chat = json!({ "tools": [{ "type": "function", "function": { "name": "a", "parameters": {} } }] });
        let anthropic = json!({ "tools": [{ "name": "b", "input_schema": {} }] });
        let responses = json!({ "tools": [{ "type": "custom", "name": "c" }] });
        assert_eq!(tools_of(Wire::Chat, &chat)[0].name, "a");
        assert_eq!(tools_of(Wire::Anthropic, &anthropic)[0].name, "b");
        assert_eq!(tools_of(Wire::Responses, &responses)[0].kind, "custom");
    }

    #[test]
    fn streams_terminam_corretamente() {
        let chat = chat_stream(&Reply::Text("oi".into()), true);
        assert_eq!(chat.last().unwrap(), "[DONE]");
        let anth = anthropic_stream(
            &Reply::ToolCall {
                name: "Write".into(),
                arguments: json!({"a": 1}),
            },
            "m",
        );
        assert_eq!(anth.last().unwrap().0, "message_stop");
        assert!(
            anth.iter()
                .any(|(_, d)| d["delta"]["stop_reason"] == "tool_use")
        );
        let resp = responses_stream(&Reply::CustomToolCall {
            name: "apply_patch".into(),
            input: "x".into(),
        });
        assert_eq!(resp.last().unwrap()["type"], "response.completed");
        assert_eq!(
            resp.last().unwrap()["response"]["output"][0]["type"],
            "custom_tool_call"
        );
    }

    #[test]
    fn peso_por_formato() {
        let anth = json!({ "system": [{ "type": "text", "text": "abcd" }], "messages": [{}], "tools": [{ "name": "x" }] });
        let w = weigh(Wire::Anthropic, &anth);
        assert_eq!((w.system_chars, w.tool_count, w.message_count), (4, 1, 1));
        let resp = json!({ "instructions": "abcdefgh", "input": [{}, {}], "tools": [] });
        let w = weigh(Wire::Responses, &resp);
        assert_eq!((w.system_chars, w.tool_count, w.message_count), (8, 0, 2));
    }

    #[tokio::test]
    async fn rota_desconhecida_e_gravada() {
        let server = start(cfg(Scenario::Text)).await.unwrap();
        let addr = server.addr;
        tokio::task::spawn_blocking(move || {
            use std::io::{Read, Write};
            let mut s = std::net::TcpStream::connect(addr).unwrap();
            write!(
                s,
                "GET /api/oauth/profile HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            assert!(out.starts_with("HTTP/1.1 404"));
        })
        .await
        .unwrap();
        let rec = server.recorded();
        assert_eq!(rec.len(), 1);
        assert_eq!(rec[0].path, "/api/oauth/profile");
    }
}
