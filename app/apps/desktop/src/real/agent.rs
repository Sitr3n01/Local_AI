//! Modo agente: uma `AgentSession` ACP por conversa, permissões e memória pela interface.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_core::arbiter::Mode;
use app_core::profiles::{ResolvedProfile, Thinking};
use app_core::settings::Settings;
use async_trait::async_trait;
use edge_client::Inference;
use engines::session::{ModeUnavailable, PermissionChoice, PermissionDecider, PermissionPrompt};
use engines::{
    AgentSession, ClaudeUserConfig, EngineEvent, EngineKind, McpStdioServer, ModelEndpoint,
    PermissionMode, SessionConfig,
};
use serde_json::Value;
use tokio::sync::Notify;
use tokio::time::Instant;

use super::pending::Pending;
use super::sink::{ActiveSink, emit, next_id};
use super::{Finish, Inner, RunError, lock};
use crate::backend::{
    ChatEvent, ChatRequest, EventSink, HistoryMessage, HistoryRole, PermissionDecision,
    PermissionRequest, ToolEvent, ToolStatus,
};

/// Teto de sessões de agente abertas ao mesmo tempo (cada uma é um processo).
const MAX_SESSIONS: usize = 3;
/// Sem progresso do motor por este tempo, o turno é cancelado (`Deps::agent_stall_timeout`).
pub const DEFAULT_STALL_TIMEOUT: Duration = Duration::from_secs(90);
/// Uma sessão parada por este tempo é fechada (`Deps::agent_idle_timeout`; decisão do dono,
/// 03/12). A próxima mensagem da conversa abre outra, com o histórico reinjetado.
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const STALLED: &str = "O agente parou de avançar: nem o motor nem o servidor mostraram progresso por 90 s. O contexto da conversa pode ter estourado, ou o servidor recusou as chamadas. Abra uma conversa nova ou escolha um degrau de contexto maior.";
/// Quanto esperar o motor encerrar o turno depois de cancelar.
const CANCEL_GRACE: Duration = Duration::from_secs(10);
/// Janela de contexto assumida quando o servidor não informa.
const DEFAULT_CONTEXT: u32 = 65_536;
const DETAIL_MAX_CHARS: usize = 2000;
/// Tamanho máximo do bloco de contexto reinjetado numa sessão nova (as mensagens mais recentes).
const CONTEXT_MAX_CHARS: usize = 12_000;
/// Tamanho máximo de cada mensagem dentro do bloco de contexto.
const CONTEXT_MESSAGE_MAX_CHARS: usize = 3_000;
/// Intervalo da leitura da telemetria do edge durante um turno (velocidade e contexto).
const METRICS_INTERVAL: Duration = Duration::from_secs(1);
/// Quanto esperar a última leitura da telemetria depois que o turno termina.
const METRICS_LAST_READ: Duration = Duration::from_secs(2);

pub fn engine_label(kind: EngineKind) -> &'static str {
    match kind {
        EngineKind::OpenCode => "OpenCode",
        EngineKind::Claude => "Claude Agent",
        EngineKind::Codex => "Codex",
    }
}

/// O que identifica uma sessão: se mudar, a sessão antiga é trocada por uma nova.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionKey {
    engine: &'static str,
    model: String,
    workdir: PathBuf,
    base_url: String,
    claude_user_config: bool,
    /// Esforço de raciocínio enviado ao motor (`None` = não envia). Fica gravado na
    /// configuração do motor no lançamento, então mudar o esforço troca a sessão.
    effort: Option<String>,
    /// `X-CIA-Context` e `X-CIA-Sampling` entram na configuração do motor no lançamento: mudar
    /// qualquer escolha do perfil troca a sessão.
    context_header: String,
    sampling_header: String,
    /// Janela, limiar de compactação e saída que o motor recebe.
    window: u32,
    compact: Option<u32>,
    output: u32,
    /// Raciocínio desligado pelo perfil (o Claude recebe `MAX_THINKING_TOKENS=0`).
    thinking_off: bool,
    /// O modo de permissão fica na sessão do motor (o modo ACP no Claude e no Codex, a
    /// configuração no OpenCode): mudar o modo troca a sessão, e a próxima mensagem leva o
    /// histórico da conversa de novo.
    permission: PermissionMode,
}

pub struct AgentEntry {
    session: AgentSession,
    key: SessionKey,
    /// Id da sessão no corretor da memória (revogado ao fechar).
    broker_id: String,
}

/// Uma sessão guardada entre rodadas: a conversa dela e desde quando está parada.
struct Stored {
    conversation: String,
    entry: AgentEntry,
    since: Instant,
}

/// Sessões abertas e paradas, da mais antiga para a mais recente. Uma sessão em rodada sai
/// daqui e só volta quando a rodada acaba.
#[derive(Default)]
pub struct AgentStore {
    entries: Vec<Stored>,
}

impl AgentStore {
    fn take(&mut self, conversation: &str) -> Option<AgentEntry> {
        let at = self
            .entries
            .iter()
            .position(|s| s.conversation == conversation)?;
        Some(self.entries.remove(at).entry)
    }

    /// Guarda a sessão; devolve as que passaram do teto, para fechar.
    fn put(&mut self, conversation: String, entry: AgentEntry) -> Vec<AgentEntry> {
        self.entries.push(Stored {
            conversation,
            entry,
            since: Instant::now(),
        });
        let excess = self.entries.len().saturating_sub(MAX_SESSIONS);
        self.entries.drain(..excess).map(|s| s.entry).collect()
    }

    /// Tira as sessões paradas há pelo menos `idle`, para fechar.
    fn take_idle(&mut self, idle: Duration) -> Vec<AgentEntry> {
        let (old, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|s| s.since.elapsed() >= idle);
        self.entries = kept;
        old.into_iter().map(|s| s.entry).collect()
    }

    pub fn drain(&mut self) -> Vec<AgentEntry> {
        self.entries.drain(..).map(|s| s.entry).collect()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Das sessões guardadas: o id da sessão ACP, o modo da chave e o modo que o motor aplicou.
    #[cfg(test)]
    pub fn modes(&self) -> Vec<(String, PermissionMode, Option<String>)> {
        self.entries
            .iter()
            .map(|s| {
                (
                    s.entry.session.session_id().to_owned(),
                    s.entry.key.permission,
                    s.entry.session.info().session_mode_applied.clone(),
                )
            })
            .collect()
    }

    /// Das sessões guardadas: o título que o motor guardou (`session/set_title`), se aceitou um.
    #[cfg(test)]
    pub fn titles(&self) -> Vec<Option<String>> {
        self.entries
            .iter()
            .map(|s| s.entry.session.info().title_applied.clone())
            .collect()
    }
}

impl Inner {
    pub(super) async fn close_entry(&self, entry: AgentEntry) {
        self.registry.revoke(&entry.broker_id);
        let _ = entry.session.close().await;
    }

    /// Fecha a sessão de agente de uma conversa, se ela estiver guardada.
    pub(super) async fn close_conversation_agent(&self, conversation: &str) {
        let entry = self.agents.lock().await.take(conversation);
        if let Some(entry) = entry {
            self.close_entry(entry).await;
        }
    }

    pub(super) async fn close_agents(&self) {
        let entries = self.agents.lock().await.drain();
        // Todas ao mesmo tempo: uma sessão travada não faz as outras esperarem a vez.
        futures::future::join_all(entries.into_iter().map(|entry| self.close_entry(entry))).await;
    }

    /// Daqui a `idle_timeout`, fecha as sessões que continuarem paradas desde então. Chamado a
    /// cada sessão guardada; uma rodada no meio tempo renova a marca e adia o fechamento.
    fn schedule_idle_close(self: &Arc<Self>) {
        let idle = self.idle_timeout;
        let inner = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(idle).await;
            let Some(inner) = inner.upgrade() else {
                return;
            };
            let idle_entries = inner.agents.lock().await.take_idle(idle);
            for entry in idle_entries {
                inner.close_entry(entry).await;
            }
        });
    }
}

// ---- Eventos do motor para a interface -------------------------------------------------------

fn tool_status(raw: &str) -> Option<ToolStatus> {
    match raw {
        "pending" => Some(ToolStatus::Pending),
        "in_progress" => Some(ToolStatus::Running),
        "completed" => Some(ToolStatus::Complete),
        "failed" => Some(ToolStatus::Failed),
        _ => None,
    }
}

fn limit(text: &str) -> String {
    let mut short: String = text.chars().take(DETAIL_MAX_CHARS).collect();
    if text.chars().count() > DETAIL_MAX_CHARS {
        short.push('…');
    }
    short
}

/// Comando, arquivo ou entrada principal de uma ferramenta, em texto curto.
fn input_summary(raw_input: &Value) -> Option<String> {
    for key in [
        "command",
        "cmd",
        "filePath",
        "file_path",
        "path",
        "pattern",
        "url",
    ] {
        match raw_input.get(key) {
            Some(Value::String(s)) if !s.trim().is_empty() => return Some(s.clone()),
            Some(Value::Array(parts)) => {
                let joined: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
                if !joined.is_empty() {
                    return Some(joined.join(" "));
                }
            }
            _ => {}
        }
    }
    None
}

fn diff_text(item: &Value) -> Option<String> {
    let path = item
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("arquivo");
    let new = item.get("newText").and_then(Value::as_str)?;
    let mut out = format!("{path}\n");
    if let Some(old) = item.get("oldText").and_then(Value::as_str) {
        out.extend(old.lines().map(|l| format!("- {l}\n")));
    }
    out.extend(new.lines().map(|l| format!("+ {l}\n")));
    Some(out)
}

/// Texto de detalhe de um `tool_call` / `tool_call_update`: conteúdo, senão a entrada.
fn tool_detail(payload: &Value) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(items) = payload.get("content").and_then(Value::as_array) {
        for item in items {
            match item.get("type").and_then(Value::as_str) {
                Some("diff") => parts.extend(diff_text(item)),
                _ => parts.extend(
                    item.pointer("/content/text")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                ),
            }
        }
    }
    if parts.is_empty() {
        parts.extend(payload.get("rawInput").and_then(input_summary));
    }
    let text = parts.join("\n");
    (!text.trim().is_empty()).then(|| limit(&text))
}

/// Converte um evento do motor no que a interface mostra. O que não interessa vira `None`.
pub fn map_engine_event(event: &EngineEvent) -> Option<ChatEvent> {
    let payload = &event.payload;
    match event.kind.as_str() {
        "agent_message_chunk" => event.text().map(|t| ChatEvent::Delta { text: t.into() }),
        "agent_thought_chunk" => event
            .text()
            .map(|t| ChatEvent::Reasoning { text: t.into() }),
        "tool_call" | "tool_call_update" => {
            let id = payload
                .get("toolCallId")
                .and_then(Value::as_str)?
                .to_owned();
            let text = |key: &str| payload.get(key).and_then(Value::as_str).map(str::to_owned);
            let first = event.kind == "tool_call";
            Some(ChatEvent::Tool(ToolEvent {
                id,
                title: text("title"),
                kind: text("kind"),
                status: text("status")
                    .as_deref()
                    .and_then(tool_status)
                    .or(first.then_some(ToolStatus::Pending)),
                detail: tool_detail(payload),
            }))
        }
        _ => None,
    }
}

/// Conta o evento como progresso do motor (ou o ignora, se é uma repetição).
fn note_progress(active: &ActiveSink, event: &EngineEvent, mapped: &ChatEvent) {
    if let ChatEvent::Tool(tool) = mapped {
        match tool.status {
            Some(ToolStatus::Pending | ToolStatus::Running) => active.tool(&tool.id, true),
            Some(ToolStatus::Complete | ToolStatus::Failed) => active.tool(&tool.id, false),
            None => active.touch(),
        }
        return;
    }
    active.note(&format!(
        "{}|{}",
        event.kind,
        event.text().unwrap_or_default()
    ));
}

// ---- Permissões -----------------------------------------------------------------------------

/// Título, comando e descrição de um pedido de permissão, em português.
pub fn permission_texts(prompt: &PermissionPrompt) -> (String, String, String) {
    let title = match prompt.kind.as_deref() {
        Some("execute") => "Posso executar este comando?",
        Some("edit" | "delete" | "move") => "Posso alterar estes arquivos?",
        Some("read" | "search") => "Posso ler isto?",
        Some("fetch") => "Posso acessar este endereço?",
        _ => "Posso fazer isto?",
    };
    let command = prompt
        .raw_input
        .as_ref()
        .and_then(input_summary)
        .unwrap_or_else(|| prompt.title.clone());
    let description = if prompt.title.trim().is_empty() {
        "O motor pediu autorização para esta ação.".to_owned()
    } else {
        prompt.title.clone()
    };
    (title.into(), limit(&command), limit(&description))
}

/// O aviso de uma edição que o modo Planejar negou sozinho.
pub const PLAN_DENIED: &str = "Modo Planejar: a edição foi negada.";

struct UiPermissionDecider {
    pending: Arc<Pending<PermissionDecision>>,
    active: Arc<ActiveSink>,
    who: String,
    timeout: Duration,
    /// O modo da sessão: no Planejar, um pedido de edição é negado sem perguntar.
    mode: PermissionMode,
}

#[async_trait]
impl PermissionDecider for UiPermissionDecider {
    async fn decide(&self, prompt: PermissionPrompt) -> PermissionChoice {
        // Falha fechada: o motor não deveria pedir uma edição no Planejar (o Claude nem tenta; o
        // Codex em `read-only` pede), e o app nega sem incomodar o dono.
        if self.mode.denies_edits() && engines::is_edit_kind(prompt.kind.as_deref()) {
            self.active.emit(ChatEvent::Notice {
                message: PLAN_DENIED.into(),
            });
            return PermissionChoice::Reject;
        }
        let id = next_id("perm");
        let waiter = self.pending.register(id.clone());
        let _hold = self.active.hold();
        let (title, command, description) = permission_texts(&prompt);
        let shown = self
            .active
            .emit(ChatEvent::PermissionRequest(PermissionRequest {
                id,
                title,
                command,
                description,
                who: self.who.clone(),
                timeout_secs: self.timeout.as_secs(),
            }));
        if !shown {
            return PermissionChoice::Reject;
        }
        match waiter.wait(self.timeout).await {
            Some(PermissionDecision::Once) => PermissionChoice::AllowOnce,
            Some(PermissionDecision::Session) => PermissionChoice::AllowAlways,
            Some(PermissionDecision::Deny) | None => PermissionChoice::Reject,
        }
    }
}

// ---- Sessão ---------------------------------------------------------------------------------

fn project_name(workdir: &Path) -> String {
    workdir.file_name().map_or_else(
        || workdir.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

/// A primeira linha de um erro (o resto costuma ser o stderr do motor).
fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or(text).trim().to_owned()
}

fn session_key(kind: EngineKind, target: &Target<'_>) -> SessionKey {
    let profile = &target.profile;
    SessionKey {
        engine: kind.id(),
        model: target.model.to_owned(),
        workdir: target.workdir.to_path_buf(),
        base_url: target
            .settings
            .edge_base_url
            .trim()
            .trim_end_matches('/')
            .to_owned(),
        claude_user_config: kind == EngineKind::Claude && target.settings.claude_load_user_config,
        effort: target.effort.clone(),
        context_header: profile.context_header().to_owned(),
        sampling_header: profile.sampling_header.clone(),
        window: target.window,
        compact: profile.compact_threshold,
        output: profile
            .max_output
            .unwrap_or_else(|| (target.window / 4).clamp(1024, 8192)),
        // Modelo sem `cia` (servidor antigo): o raciocínio fica como o motor o deixa.
        thinking_off: !profile.fixed && profile.thinking == Thinking::Off,
        permission: target.permission,
    }
}

impl Inner {
    fn model_endpoint(&self, kind: EngineKind, key: &SessionKey) -> Result<ModelEndpoint, String> {
        let (source, target) = if kind == EngineKind::Claude {
            (&self.claude_key, "CIA Local AI/claude-gateway")
        } else {
            (&self.inference_key, "CIA Local AI/inference")
        };
        let api_key = source
            .api_key()
            .map_err(|e| e.to_string())?
            .ok_or_else(|| {
                format!(
                    "A chave do servidor local não foi encontrada no Gerenciador de Credenciais do Windows ({target})."
                )
            })?;
        Ok(ModelEndpoint {
            openai_base_url: format!("{}/v1", key.base_url),
            anthropic_base_url: key.base_url.clone(),
            api_key,
            model_id: key.model.clone(),
            context_tokens: u64::from(key.window),
            output_tokens: u64::from(key.output),
            effort: key.effort.clone(),
            extra_headers: vec![
                ("X-CIA-Context".to_owned(), key.context_header.clone()),
                ("X-CIA-Sampling".to_owned(), key.sampling_header.clone()),
            ],
            compact_tokens: key.compact.map(u64::from),
            thinking_budget: key.thinking_off.then_some(0),
        })
    }

    /// Servidor MCP da memória, se o app consegue servi-la. `Err` traz o aviso ao usuário.
    fn memory_server(&self, broker_id: &str, subject: &str) -> Result<McpStdioServer, String> {
        let binary = self.central_mcp.clone().ok_or(
            "A ponte de memória (central-mcp.exe) não foi encontrada; o agente roda sem acesso à memória.",
        )?;
        if self.memory.is_none() || !self.memory_ready() {
            return Err(
                "A memória pessoal não está disponível; o agente roda sem acesso a ela.".into(),
            );
        }
        let token = self.registry.register(broker_id);
        let env = [
            (
                "IA_SH_MEMORY_DB",
                self.memory_db.to_string_lossy().into_owned(),
            ),
            ("IA_SH_PIPE", self.pipe.clone()),
            ("IA_SH_TOKEN", token),
            ("IA_SH_SESSION", broker_id.to_owned()),
            ("IA_SH_SUBJECT", subject.to_owned()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        Ok(McpStdioServer {
            name: "memoria".into(),
            command: binary,
            args: Vec::new(),
            env,
        })
    }

    async fn start_session(
        &self,
        kind: EngineKind,
        key: SessionKey,
        settings: &Settings,
        title: String,
        sink: &EventSink,
    ) -> Result<AgentEntry, String> {
        let endpoint = self.model_endpoint(kind, &key)?;
        // A pasta de origem vem das dependências: só os testes a trocam por uma falsa.
        let user = (kind == EngineKind::Claude && settings.claude_load_user_config)
            .then(|| self.claude_user_dir.clone())
            .flatten()
            .map(ClaudeUserConfig::new);
        let command = engines::isolated_command_for(
            kind,
            &self.tools_dir,
            &self.engines_home,
            &key.workdir,
            &endpoint,
            user.as_ref(),
            key.permission,
        )
        .map_err(|e| {
            format!(
                "Não foi possível preparar o motor {}: {}",
                engine_label(kind),
                first_line(&e.to_string())
            )
        })?;

        let broker_id = format!("sessao-{}", self.next_session());
        let subject = format!("{}/{}", kind.id(), key.model);
        let mut mcp_servers = Vec::new();
        match self.memory_server(&broker_id, &subject) {
            Ok(server) => {
                mcp_servers.push(server);
            }
            Err(notice) => emit(sink, ChatEvent::Notice { message: notice })?,
        }

        let active = Arc::clone(&self.active);
        let on_event: engines::EventSink = Arc::new(move |event: &EngineEvent| {
            if let Some(mapped) = map_engine_event(event) {
                note_progress(&active, event, &mapped);
                active.emit(mapped);
            }
        });
        let decider = Arc::new(UiPermissionDecider {
            pending: Arc::clone(&self.permissions),
            active: Arc::clone(&self.active),
            who: format!(
                "{} · {} · no projeto {}",
                engine_label(kind),
                key.model,
                project_name(&key.workdir)
            ),
            timeout: self.permission_timeout,
            mode: key.permission,
        });
        let started = AgentSession::start(SessionConfig {
            command,
            cwd: key.workdir.clone(),
            mcp_servers,
            decider,
            on_event,
            title: Some(title),
        })
        .await;
        match started {
            Ok(session) => Ok(AgentEntry {
                session,
                key,
                broker_id,
            }),
            Err(e) => {
                self.registry.revoke(&broker_id);
                if e.downcast_ref::<ModeUnavailable>().is_some() {
                    return Err(mode_unavailable_message(kind, key.permission));
                }
                Err(first_line(&format!(
                    "Não foi possível iniciar o motor {}: {e}",
                    engine_label(kind)
                )))
            }
        }
    }
}

/// Tamanho máximo do título que o app dá à sessão do motor.
const SESSION_TITLE_CHARS: usize = 60;

/// O título que o app dá à sessão do motor (`session/set_title`): a primeira linha da mensagem que
/// abre a sessão, com os espaços juntados e cortada em [`SESSION_TITLE_CHARS`]. O app é quem
/// mostra os títulos; este só existe para o motor não gerar outro com uma chamada ao modelo.
pub(super) fn session_title(text: &str) -> String {
    let first = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    if first.is_empty() {
        return "Conversa do Local AI".into();
    }
    if first.chars().count() <= SESSION_TITLE_CHARS {
        return first;
    }
    let cut: String = first.chars().take(SESSION_TITLE_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

/// O motor não oferece o modo de permissão pedido: a rodada falha em vez de seguir num modo mais
/// permissivo.
pub fn mode_unavailable_message(kind: EngineKind, mode: PermissionMode) -> String {
    format!(
        "O motor {} não oferece o modo \"{}\" nesta instalação. Escolha outro modo de permissão.",
        engine_label(kind),
        mode.label()
    )
}

pub(super) async fn run(
    inner: &Arc<Inner>,
    req: &ChatRequest,
    prior: &[HistoryMessage],
    sink: &EventSink,
    cancel: &Notify,
    reply: &Mutex<String>,
) -> Result<Finish, RunError> {
    let settings = inner.env.settings();
    // a pasta do projeto da conversa, quando ele tem uma; senão, a das configurações
    let workdir = match inner.project_folder_of(req).await {
        Some(folder) => {
            if !folder.is_dir() {
                return Err(format!(
                    "A pasta de trabalho do projeto não existe mais: {}. Escolha outra na página do projeto.",
                    folder.display()
                )
                .into());
            }
            folder
        }
        None => {
            let folder = settings
                .agent_workdir
                .clone()
                .filter(|p| !p.as_os_str().is_empty())
                .ok_or("Escolha a pasta de trabalho do agente em Configurações (Modelos e agentes) antes de usar o modo agente.")?;
            if !folder.is_dir() {
                return Err(format!(
                    "A pasta de trabalho do agente não existe: {}.",
                    folder.display()
                )
                .into());
            }
            folder
        }
    };
    // o modo desta mensagem, senão o das configurações (o padrão é perguntar)
    let permission = req
        .permission_mode
        .unwrap_or(settings.agent_permission_mode);
    let engine_id = req
        .engine
        .clone()
        .unwrap_or_else(|| settings.engine.clone());
    let kind = Settings {
        engine: engine_id,
        ..Settings::default()
    }
    .engine_kind()
    .map_err(|e| e.to_string())?;
    let model = if req.model.trim().is_empty() {
        settings.agent_model.clone().unwrap_or_default()
    } else {
        req.model.clone()
    };
    if model.trim().is_empty() {
        return Err("Escolha um modelo antes de enviar.".into());
    }
    if !inner.roles.role_of(&model).allows_agent() {
        return Err(format!(
            "O modelo \"{model}\" não está liberado para o modo agente; escolha outro."
        )
        .into());
    }
    inner.ensure_online().await?;

    let label = format!("agente {}", req.conversation_id);
    let Some(lease) = inner.lease(Mode::Agent, &label, sink, cancel).await? else {
        return Ok(Finish::Cancelled);
    };
    emit(sink, ChatEvent::Started)?;
    inner.active.set(Arc::clone(sink));
    let profile = inner.resolve_profile(&model, Mode::Agent, req.context.as_deref());
    inner.announce(sink, &model, Mode::Agent, &profile.warnings)?;
    let known = inner.model_info(&model);
    // O esforço só vai ao motor se o modelo declara a capacidade `reasoning`: o servidor
    // responde 400 a esforço para um modelo sem ela. Vem das escolhas guardadas, nunca do pedido.
    let reasons = known.as_ref().is_some_and(|m| m.capabilities.reasoning);
    let effort = if profile.fixed {
        reasons.then(|| inner.legacy_effort(&model, Mode::Agent).to_owned())
    } else {
        profile
            .effort
            .filter(|_| reasons)
            .map(|level| level.id().to_owned())
    };
    let window = if profile.window_tokens > 0 {
        profile.window_tokens
    } else {
        known
            .as_ref()
            .and_then(|m| m.context_length)
            .unwrap_or(DEFAULT_CONTEXT)
    };
    // o degrau que esta rodada pediu: é o que uma recusa por memória diz que não coube
    let asked = profile.tier.clone();
    let target = Target {
        kind,
        model: &model,
        workdir: &workdir,
        settings: &settings,
        effort,
        profile,
        window,
        permission,
    };
    // Os motores ACP não informam tokens: a janela vai agora, e a velocidade e o contexto vêm da
    // telemetria do edge enquanto o turno roda (a vaga é deste app, então as requisições são dele).
    emit(
        sink,
        ChatEvent::Metrics {
            tokens_per_second: None,
            context_tokens: None,
            window: Some(window),
        },
    )?;
    let stop = Arc::new(Notify::new());
    let watcher = tokio::spawn(watch_metrics(
        Arc::clone(inner),
        model.clone(),
        Arc::clone(sink),
        Arc::clone(&stop),
    ));
    let result = turn(inner, req, prior, sink, cancel, &target).await;
    stop.notify_one();
    // a leitura final tem prazo: se o edge demorar, o turno termina sem ela
    let _ = tokio::time::timeout(METRICS_LAST_READ, watcher).await;
    inner.active.clear();
    drop(lease);
    reconcile(inner, &model, asked.as_deref(), reply, result).await
}

/// Lê a telemetria do edge a cada [`METRICS_INTERVAL`] até `stop`, e uma última vez depois dele
/// (a chamada final do motor termina junto com o turno).
async fn watch_metrics(inner: Arc<Inner>, model: String, sink: EventSink, stop: Arc<Notify>) {
    // só contam as requisições terminadas depois do começo do turno
    let mut seen = inner
        .inference()
        .await
        .and_then(|i| i.recent.first().map(|r| r.started_at.clone()));
    let mut live_before: Option<LiveMark> = None;
    let mut tick = tokio::time::interval(METRICS_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let last = tokio::select! {
            _ = stop.notified() => true,
            _ = tick.tick() => false,
        };
        if let Some(inference) = inner.inference().await {
            // O modelo pode pensar por minutos sem que o motor emita nada (o raciocínio não
            // chega pelo gateway Anthropic, por exemplo): o que o servidor mostra avançando conta
            // como progresso, para a proteção de 90 s não cancelar um turno vivo.
            let live = inference.live.iter().find(|l| l.model == model);
            if server_progressed(live_before, live) {
                inner.active.touch();
            }
            live_before = live.map(LiveMark::of);
            if let Some(event) = metrics_from(&inference, &model, &mut seen)
                && emit(&sink, event).is_err()
            {
                return; // a interface parou de escutar
            }
        }
        if last {
            return;
        }
    }
}

/// O que se guarda da requisição em andamento entre duas leituras da telemetria.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LiveMark {
    output_tokens: u32,
    elapsed_ms: u64,
}

impl LiveMark {
    fn of(live: &edge_client::LiveRequest) -> Self {
        Self {
            output_tokens: live.output_tokens,
            elapsed_ms: live.elapsed_ms,
        }
    }
}

/// O servidor mostra o turno avançando: a mesma requisição gerou mais tokens, ou continua lendo o
/// prompt (o tempo dela cresceu sem recomeçar). Um motor preso num laço de chamadas que falham
/// (o OpenCode repetindo um estouro de contexto) não conta: cada chamada dura pouco, não gera
/// nada, e o tempo recomeça a cada uma.
fn server_progressed(before: Option<LiveMark>, now: Option<&edge_client::LiveRequest>) -> bool {
    let (Some(before), Some(now)) = (before, now) else {
        return false;
    };
    let same_request = now.elapsed_ms > before.elapsed_ms;
    same_request
        && (now.output_tokens > before.output_tokens
            || (now.phase == "prompt" && now.elapsed_ms >= before.elapsed_ms + 500))
}

/// As métricas de uma leitura da telemetria: a velocidade da requisição em andamento e, quando uma
/// requisição nova do modelo terminou, o contexto dela (prompt mais saída). `None` sem novidade.
pub fn metrics_from(
    inference: &Inference,
    model: &str,
    seen: &mut Option<String>,
) -> Option<ChatEvent> {
    let live = inference.live.iter().find(|l| l.model == model);
    let finished = inference.recent.first().filter(|r| {
        r.model == model && !r.started_at.is_empty() && seen.as_deref() != Some(&r.started_at)
    });
    let mut tokens_per_second = live.and_then(|l| l.tokens_per_second);
    let mut context_tokens = None;
    if let Some(record) = finished {
        *seen = Some(record.started_at.clone());
        context_tokens = record
            .prompt_tokens
            .map(|prompt| prompt.saturating_add(record.output_tokens.unwrap_or(0)));
        tokens_per_second = tokens_per_second.or(record.decode_tokens_per_second);
    }
    (tokens_per_second.is_some() || context_tokens.is_some()).then_some(ChatEvent::Metrics {
        tokens_per_second,
        context_tokens,
        window: None,
    })
}

struct Target<'a> {
    kind: EngineKind,
    model: &'a str,
    workdir: &'a Path,
    settings: &'a Settings,
    effort: Option<String>,
    profile: ResolvedProfile,
    window: u32,
    permission: PermissionMode,
}

/// O texto do primeiro prompt de uma sessão nova numa conversa que já tem mensagens guardadas:
/// um bloco com as mais recentes (até [`CONTEXT_MAX_CHARS`]) e, depois, a mensagem nova. Sem
/// mensagens anteriores, o texto vai como está.
pub fn with_context(prior: &[HistoryMessage], text: &str) -> String {
    if prior.is_empty() {
        return text.to_owned();
    }
    let mut lines: Vec<String> = Vec::new();
    let mut used = 0;
    let mut omitted = false;
    for message in prior.iter().rev() {
        let who = match message.role {
            HistoryRole::User => "Usuário",
            HistoryRole::Assistant => "Assistente",
        };
        let mut body: String = message
            .content
            .chars()
            .take(CONTEXT_MESSAGE_MAX_CHARS)
            .collect();
        if message.content.chars().count() > CONTEXT_MESSAGE_MAX_CHARS {
            body.push('…');
        }
        let line = format!("{who}: {body}");
        let cost = line.chars().count();
        if used + cost > CONTEXT_MAX_CHARS && !lines.is_empty() {
            omitted = true;
            break;
        }
        used += cost;
        lines.push(line);
    }
    lines.reverse();
    let mut out = String::from(
        "Contexto desta conversa até aqui:
",
    );
    if omitted {
        out.push_str(
            "(As mensagens mais antigas foram omitidas.)
",
        );
    }
    out.push_str(&lines.join(
        "
",
    ));
    out.push_str(
        "

Nova mensagem:
",
    );
    out.push_str(text);
    out
}

async fn turn(
    inner: &Arc<Inner>,
    req: &ChatRequest,
    prior: &[HistoryMessage],
    sink: &EventSink,
    cancel: &Notify,
    target: &Target<'_>,
) -> Result<Finish, String> {
    let wanted = session_key(target.kind, target);
    let existing = inner.agents.lock().await.take(&req.conversation_id);
    let (entry, fresh) = match existing {
        Some(entry) if entry.key == wanted => (entry, false),
        stale => {
            if let Some(old) = stale {
                inner.close_entry(old).await;
            }
            let start = inner.start_session(
                target.kind,
                wanted,
                target.settings,
                session_title(&req.text),
                sink,
            );
            let started = tokio::select! {
                biased;
                _ = cancel.notified() => return Ok(Finish::Cancelled),
                started = start => started?,
            };
            (started, true)
        }
    };
    // Sessão nova numa conversa antiga (app reaberto, sessão expulsa do teto ou chave mudada): o
    // motor não conhece as mensagens guardadas, então o primeiro prompt as leva junto.
    let prompt_text = if fresh {
        with_context(prior, &req.text)
    } else {
        req.text.clone()
    };

    let mut cancelled = false;
    let mut stalled = false;
    let stall = inner.stall_timeout;
    inner.active.touch();
    let result = {
        let prompt = entry.session.prompt(&prompt_text);
        tokio::pin!(prompt);
        let mut deadline: Option<tokio::time::Instant> = None;
        loop {
            // Quanto falta para o motor completar o prazo sem avançar (esperar o usuário não conta).
            let until_stall = match inner.active.idle_for() {
                Some(idle) => stall.saturating_sub(idle),
                None => stall,
            };
            tokio::select! {
                biased;
                r = &mut prompt => break Some(r),
                _ = cancel.notified(), if !cancelled => {
                    cancelled = true;
                    deadline = Some(tokio::time::Instant::now() + CANCEL_GRACE);
                    let _ = entry.session.cancel().await;
                }
                _ = tokio::time::sleep(until_stall), if !cancelled && !stalled => {
                    if inner.active.idle_for().is_some_and(|idle| idle >= stall) {
                        stalled = true;
                        deadline = Some(tokio::time::Instant::now() + CANCEL_GRACE);
                        let _ = entry.session.cancel().await;
                    }
                }
                _ = async { tokio::time::sleep_until(deadline.expect("prazo")).await }, if deadline.is_some() => {
                    break None; // o motor não respondeu ao cancelamento: a sessão é descartada
                }
            }
        }
    };

    if stalled && !cancelled {
        // O motor travou (o OpenCode, por exemplo, repete para sempre um estouro de contexto): a
        // sessão não é confiável, então é fechada e a rodada falha com uma explicação.
        inner.close_entry(entry).await;
        return Err(STALLED.into());
    }
    let (finish, keep) = match result {
        Some(Ok(reason)) => (stop_reason(&reason, cancelled, sink)?, true),
        Some(Err(e)) => {
            inner.close_entry(entry).await;
            return if cancelled {
                Ok(Finish::Cancelled)
            } else {
                Err(first_line(&e.to_string()))
            };
        }
        None => (Finish::Cancelled, false),
    };
    if keep && !lock(&inner.deleted).contains(&req.conversation_id) {
        let evicted = inner
            .agents
            .lock()
            .await
            .put(req.conversation_id.clone(), entry);
        for old in evicted {
            inner.close_entry(old).await;
        }
        inner.schedule_idle_close();
    } else {
        inner.close_entry(entry).await;
    }
    Ok(finish)
}

/// Reconhece uma resposta que é só o envelope de erro do edge (`{"error":{"message":…,"type":…}}`),
/// com ou sem o aviso de metadados do Codex antes: o motor devolveu o erro do servidor como texto,
/// e o turno terminaria como concluído (achado 3 da rodada real de 03/12). Devolve a mensagem
/// para o usuário. Qualquer outro texto, inclusive um JSON com mais campos, é resposta.
pub(super) fn engine_error_reply(text: &str) -> Option<String> {
    edge_failure(text).map(|failure| {
        format!(
            "O servidor local recusou o pedido do motor: {}",
            failure.message
        )
    })
}

/// Um erro do edge que o motor deixou ver no lugar da resposta, ou dentro do erro do turno.
#[derive(Debug, PartialEq)]
pub(super) struct EdgeFailure {
    /// O texto do servidor, sem o invólucro do motor.
    pub message: String,
    /// O `code` do envelope, quando o motor repassa o corpo (`insufficient_capacity`).
    pub code: Option<String>,
    /// O status HTTP, quando o motor o mostra.
    pub status: Option<u16>,
}

/// Reconhece, num texto inteiro, o erro do edge como cada motor o mostra:
/// - o Codex devolve o envelope (`{"error":{…}}`), com o aviso de metadados antes ou não, ou a
///   linha `unexpected status 503 Service Unavailable: <mensagem>, url: <endereço>`;
/// - o Claude mostra `API Error: 400 <mensagem>` (a rota Anthropic do edge não traz `code`).
///
/// Um JSON com mais campos, ou qualquer outro texto, é resposta.
pub(super) fn edge_failure(text: &str) -> Option<EdgeFailure> {
    let mut rest = text.trim();
    if rest.starts_with("Warning: Model metadata for") {
        rest = rest
            .split_once("\n\n")
            .map_or("", |(_, after)| after.trim());
    }
    parse_envelope(rest)
        .or_else(|| parse_status_line(rest))
        .or_else(|| parse_api_error(rest))
}

/// O envelope de erro do edge: o da rota OpenAI (`{"error":{…}}`) ou o da Anthropic
/// (`{"type":"error","error":{…}}`).
fn parse_envelope(text: &str) -> Option<EdgeFailure> {
    let value: Value = serde_json::from_str(text.trim()).ok()?;
    let envelope = value.as_object()?;
    let anthropic = envelope.get("type").and_then(Value::as_str) == Some("error");
    if envelope.len() != if anthropic { 2 } else { 1 } {
        return None;
    }
    let error = envelope.get("error")?.as_object()?;
    error.get("type")?.as_str()?;
    let message = error.get("message")?.as_str()?.trim();
    (!message.is_empty()).then(|| EdgeFailure {
        message: message.to_owned(),
        code: error.get("code").and_then(Value::as_str).map(str::to_owned),
        status: None,
    })
}

/// Os dígitos do começo de `text` como status HTTP, e o que vem depois deles.
fn leading_status(text: &str) -> Option<(u16, &str)> {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    Some((text[..digits].parse().ok()?, &text[digits..]))
}

/// A linha de erro do Codex: o corpo da resposta (a mensagem, ou o envelope inteiro) e o endereço.
fn parse_status_line(text: &str) -> Option<EdgeFailure> {
    let (status, after) = leading_status(text.strip_prefix("unexpected status ")?)?;
    let (_, body) = after.split_once(": ")?;
    let (message, url) = body.rsplit_once(", url: ")?;
    let (message, url) = (message.trim(), url.trim());
    if message.is_empty() || url.is_empty() || url.contains(char::is_whitespace) {
        return None;
    }
    let mut failure = parse_envelope(message).unwrap_or_else(|| EdgeFailure {
        message: message.to_owned(),
        code: None,
        status: None,
    });
    failure.status = Some(status);
    Some(failure)
}

/// O erro do Claude: `API Error: <status> <mensagem ou envelope>`. No erro do turno ACP o texto
/// termina em `: {` (o JSON do erro vem nas linhas seguintes), que sai junto.
fn parse_api_error(text: &str) -> Option<EdgeFailure> {
    let (status, after) = leading_status(text.strip_prefix("API Error: ")?)?;
    let message = after.trim();
    let message = message.strip_suffix(": {").unwrap_or(message).trim();
    if message.is_empty() {
        return None;
    }
    let mut failure = parse_envelope(message).unwrap_or_else(|| EdgeFailure {
        message: message.to_owned(),
        code: None,
        status: None,
    });
    failure.status = Some(status);
    Some(failure)
}

/// O erro do edge dentro do texto do erro de um turno (`…Internal error: API Error: 400 …`).
fn failure_in_error(error: &str) -> Option<EdgeFailure> {
    let at = error.find("API Error: ")?;
    parse_api_error(&error[at..])
}

/// A frase que o edge escreve numa recusa por memória (`refusal.go`): "Não há VRAM livre para o
/// modelo X agora…" ou "O modelo X pede N GiB de VRAM… não cabe nesta máquina".
fn is_refusal_text(message: &str) -> bool {
    let message = message.trim_start();
    (message.starts_with("Não há ") && message.contains(" para o modelo "))
        || (message.starts_with("O modelo ") && message.contains("não cabe nesta máquina"))
}

/// O tamanho de um degrau (`512k` = 512), para saber qual é o maior.
fn tier_size(name: &str) -> Option<u32> {
    name.strip_suffix('k')?.parse().ok()
}

/// O degrau sugerido para carregar pode ser menor que o pedido, mesmo quando ambos cabem.
fn refuses_tier(found: &crate::server_view::ServerModelView, asked: Option<&str>) -> bool {
    if let Some(reason) = asked.and_then(|name| found.capacity.tier_reasons.get(name)) {
        return reason.starts_with("insufficient_");
    }
    if !found.available {
        return found.reason.starts_with("insufficient_");
    }
    if !found.capacity.tier_reasons.is_empty() {
        return false;
    }
    matches!(
        (found.capacity.tier.as_deref().and_then(tier_size), asked.and_then(tier_size)),
        (Some(fits), Some(asked)) if fits < asked
    )
}

async fn status_refuses(inner: &Inner, model: &str, asked: Option<&str>) -> bool {
    let view = inner.server_view().await;
    let Some(found) = view.models.iter().find(|m| m.id == model) else {
        return false;
    };
    refuses_tier(found, asked)
}

/// A recusa por memória do edge, se `failure` (ou a parada sem aviso do motor) é uma. Devolve o
/// texto para o usuário:
/// - o `code` do envelope, ou a frase da recusa num 400 ou 503, bastam;
/// - um 400 ou 503 sem `code` (a rota Anthropic, ou o Codex que só mostra o texto) vale se o status
///   do edge confirma;
/// - o OpenCode não mostra erro nenhum e repete a chamada até travar: a parada vale se o status
///   confirma.
async fn refusal_message(
    inner: &Inner,
    model: &str,
    asked: Option<&str>,
    failure: Option<&EdgeFailure>,
    stalled: bool,
) -> Option<String> {
    match failure {
        Some(f) if f.code.as_deref() == Some("insufficient_capacity") => Some(f.message.clone()),
        Some(f) if matches!(f.status, Some(400 | 503)) => (is_refusal_text(&f.message)
            || status_refuses(inner, model, asked).await)
            .then(|| f.message.clone()),
        None if stalled && status_refuses(inner, model, asked).await => Some(format!(
            "O servidor recusou o modelo {model}{} por falta de memória livre agora, e o motor não mostrou a mensagem dele. Abra o painel do servidor para ver o que falta.",
            asked.map_or(String::new(), |tier| format!(" no contexto de {tier}"))
        )),
        _ => None,
    }
}

/// Fecha a rodada do agente: se o edge recusou o modelo por memória, o resultado vira
/// `RunError::Capacity` (com o degrau pedido, para a interface oferecer "Tentar com…"); o resto
/// segue como estava. `reply` é o texto que o motor mostrou.
async fn reconcile(
    inner: &Inner,
    model: &str,
    asked: Option<&str>,
    reply: &Mutex<String>,
    result: Result<Finish, String>,
) -> Result<Finish, RunError> {
    let shown = lock(reply).clone();
    let (failure, stalled) = match &result {
        Ok(Finish::Cancelled) => return Ok(Finish::Cancelled),
        Ok(Finish::Completed) => (edge_failure(&shown), false),
        Err(message) => (
            edge_failure(&shown).or_else(|| failure_in_error(message)),
            message == STALLED,
        ),
    };
    match refusal_message(inner, model, asked, failure.as_ref(), stalled).await {
        Some(message) => Err(RunError::Capacity {
            message,
            model: model.to_owned(),
            tier: asked.map(str::to_owned),
        }),
        None => result.map_err(RunError::Message),
    }
}

fn stop_reason(reason: &str, cancelled: bool, sink: &EventSink) -> Result<Finish, String> {
    let notice = |message: &str| {
        emit(
            sink,
            ChatEvent::Notice {
                message: message.into(),
            },
        )
    };
    match reason {
        "Cancelled" => Ok(Finish::Cancelled),
        _ if cancelled => Ok(Finish::Cancelled),
        "MaxTokens" | "MaxTurnRequests" => {
            notice("O agente parou por atingir um limite. Envie outra mensagem para continuar.")?;
            Ok(Finish::Completed)
        }
        "Refusal" => {
            notice("O modelo recusou este pedido.")?;
            Ok(Finish::Completed)
        }
        _ => Ok(Finish::Completed),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_session_title_is_the_first_line_of_the_message() {
        assert_eq!(
            session_title("\n  crie   o arquivo\nsegunda linha"),
            "crie o arquivo"
        );
        assert_eq!(session_title("   \n\t"), "Conversa do Local AI");
        let long = "á".repeat(80);
        let title = session_title(&long);
        assert_eq!(title.chars().count(), SESSION_TITLE_CHARS);
        assert!(title.ends_with('…'));
    }

    fn live(phase: &str, output_tokens: u32, elapsed_ms: u64) -> edge_client::LiveRequest {
        edge_client::LiveRequest {
            model: "m".into(),
            phase: phase.into(),
            output_tokens,
            elapsed_ms,
            ..Default::default()
        }
    }

    fn mark(output_tokens: u32, elapsed_ms: u64) -> Option<LiveMark> {
        Some(LiveMark {
            output_tokens,
            elapsed_ms,
        })
    }

    #[test]
    fn tokens_generated_by_the_same_request_are_progress() {
        // o modelo pensando em silêncio: o motor não emite nada, mas o servidor gera
        assert!(server_progressed(
            mark(100, 5_000),
            Some(&live("generating", 160, 6_000))
        ));
        // a mesma requisição, parada no mesmo número de tokens, não é progresso
        assert!(!server_progressed(
            mark(160, 6_000),
            Some(&live("generating", 160, 7_000))
        ));
    }

    #[test]
    fn a_long_prompt_read_is_progress() {
        assert!(server_progressed(
            mark(0, 10_000),
            Some(&live("prompt", 0, 11_000))
        ));
    }

    #[test]
    fn a_retry_loop_of_short_failing_calls_is_not_progress() {
        // o OpenCode repetindo um estouro: cada chamada recomeça o tempo e não gera nada
        assert!(!server_progressed(
            mark(0, 800),
            Some(&live("prompt", 0, 300))
        ));
        assert!(!server_progressed(
            mark(0, 300),
            Some(&live("prompt", 0, 600))
        ));
        // uma chamada nova que já gerou mais que a anterior também não é a mesma requisição
        assert!(!server_progressed(
            mark(50, 9_000),
            Some(&live("generating", 80, 1_000))
        ));
        // sem requisição antes ou agora, nada a dizer
        assert!(!server_progressed(
            None,
            Some(&live("generating", 10, 1_000))
        ));
        assert!(!server_progressed(mark(10, 1_000), None));
    }

    fn event(kind: &str, payload: Value) -> EngineEvent {
        EngineEvent {
            at_ms: 0,
            kind: kind.into(),
            payload,
        }
    }

    #[test]
    fn message_and_thought_chunks_become_text() {
        let m = event(
            "agent_message_chunk",
            json!({"content": {"type": "text", "text": "oi"}}),
        );
        assert!(matches!(map_engine_event(&m), Some(ChatEvent::Delta { text }) if text == "oi"));
        let t = event(
            "agent_thought_chunk",
            json!({"content": {"type": "text", "text": "hm"}}),
        );
        assert!(
            matches!(map_engine_event(&t), Some(ChatEvent::Reasoning { text }) if text == "hm")
        );
        assert!(map_engine_event(&event("usage_update", json!({}))).is_none());
    }

    #[test]
    fn tool_calls_carry_status_and_detail() {
        let call = event(
            "tool_call",
            json!({"toolCallId": "t1", "title": "bash", "kind": "execute",
                   "status": "pending", "rawInput": {"command": "cargo test"}}),
        );
        let Some(ChatEvent::Tool(t)) = map_engine_event(&call) else {
            panic!("esperava Tool");
        };
        assert_eq!(t.id, "t1");
        assert_eq!(t.status, Some(ToolStatus::Pending));
        assert_eq!(t.detail.as_deref(), Some("cargo test"));
        assert_eq!(t.kind.as_deref(), Some("execute"));

        let update = event(
            "tool_call_update",
            json!({"toolCallId": "t1", "status": "completed",
                   "content": [{"type": "content", "content": {"type": "text", "text": "ok"}},
                               {"type": "diff", "path": "a.txt", "oldText": "x", "newText": "y"}]}),
        );
        let Some(ChatEvent::Tool(t)) = map_engine_event(&update) else {
            panic!("esperava Tool");
        };
        assert_eq!(t.status, Some(ToolStatus::Complete));
        assert_eq!(t.title, None);
        let detail = t.detail.unwrap();
        assert!(detail.contains("ok") && detail.contains("- x") && detail.contains("+ y"));

        let bare = event("tool_call_update", json!({"toolCallId": "t1"}));
        let Some(ChatEvent::Tool(t)) = map_engine_event(&bare) else {
            panic!("esperava Tool");
        };
        assert_eq!(
            t.status, None,
            "uma atualização sem status não muda o status"
        );
        assert!(map_engine_event(&event("tool_call", json!({}))).is_none());
    }

    #[test]
    fn long_detail_is_cut() {
        let long = "z".repeat(5000);
        let call = event(
            "tool_call",
            json!({"toolCallId": "t", "rawInput": {"command": long}}),
        );
        let Some(ChatEvent::Tool(t)) = map_engine_event(&call) else {
            panic!("esperava Tool");
        };
        assert_eq!(t.detail.unwrap().chars().count(), DETAIL_MAX_CHARS + 1);
    }

    #[test]
    fn every_profile_choice_is_part_of_the_session_key() {
        use app_core::profiles::{ContextChoice, ModePrefs, ModelProfileInfo, SamplingFields};
        let settings = Settings::default();
        let workdir = PathBuf::from("w");
        let info = ModelProfileInfo::fixed(65536);
        let key = |effort: Option<&str>, prefs: ModePrefs, window: u32| {
            let profile = app_core::profiles::resolve(&info, &prefs, Mode::Agent, false);
            session_key(
                EngineKind::Codex,
                &Target {
                    kind: EngineKind::Codex,
                    model: "m",
                    workdir: &workdir,
                    settings: &settings,
                    effort: effort.map(str::to_owned),
                    profile,
                    window,
                    permission: PermissionMode::Ask,
                },
            )
        };
        let base = || key(Some("low"), ModePrefs::default(), 65536);
        assert_eq!(base(), base());
        assert_ne!(base(), key(Some("high"), ModePrefs::default(), 65536));
        assert_ne!(base(), key(None, ModePrefs::default(), 65536));
        assert_ne!(base(), key(Some("low"), ModePrefs::default(), 32768));
        let sampled = ModePrefs {
            sampling: SamplingFields {
                temperature: Some(0.5),
                ..SamplingFields::default()
            },
            ..ModePrefs::default()
        };
        assert_ne!(base(), key(Some("low"), sampled, 65536));
        let manual = ModePrefs {
            context: Some(ContextChoice::Tier("64k".into())),
            ..ModePrefs::default()
        };
        assert_ne!(base(), key(Some("low"), manual, 65536));
    }

    #[test]
    fn the_permission_mode_is_part_of_the_session_key() {
        use app_core::profiles::{ModePrefs, ModelProfileInfo};
        let settings = Settings::default();
        let workdir = PathBuf::from("w");
        let info = ModelProfileInfo::fixed(65536);
        let key = |kind: EngineKind, permission: PermissionMode| {
            let profile =
                app_core::profiles::resolve(&info, &ModePrefs::default(), Mode::Agent, false);
            session_key(
                kind,
                &Target {
                    kind,
                    model: "m",
                    workdir: &workdir,
                    settings: &settings,
                    effort: None,
                    profile,
                    window: 65536,
                    permission,
                },
            )
        };
        for kind in [EngineKind::OpenCode, EngineKind::Claude, EngineKind::Codex] {
            let ask = key(kind, PermissionMode::Ask);
            assert_eq!(ask, key(kind, PermissionMode::Ask));
            for other in [
                PermissionMode::Edits,
                PermissionMode::Plan,
                PermissionMode::Full,
            ] {
                assert_ne!(ask, key(kind, other), "{}: {other:?}", kind.id());
            }
        }
    }

    fn edit_prompt(kind: &str) -> PermissionPrompt {
        PermissionPrompt {
            session_id: "s".into(),
            tool_call_id: "t".into(),
            title: "Edit a.txt".into(),
            kind: Some(kind.into()),
            raw_input: Some(json!({"filePath": "a.txt"})),
            options: Vec::new(),
        }
    }

    fn decider(mode: PermissionMode) -> (UiPermissionDecider, Arc<Mutex<Vec<ChatEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&events);
        let active = Arc::new(ActiveSink::default());
        active.set(Arc::new(move |event| {
            log.lock().unwrap().push(event);
            Ok(())
        }));
        let decider = UiPermissionDecider {
            pending: Arc::new(Pending::default()),
            active,
            who: "t".into(),
            timeout: Duration::from_millis(50),
            mode,
        };
        (decider, events)
    }

    #[tokio::test]
    async fn the_plan_mode_denies_an_edit_request_by_itself() {
        let (plan, events) = decider(PermissionMode::Plan);
        for kind in ["edit", "delete", "move"] {
            assert_eq!(
                plan.decide(edit_prompt(kind)).await,
                PermissionChoice::Reject,
                "{kind}"
            );
        }
        let events = events.lock().unwrap();
        assert!(
            events
                .iter()
                .all(|e| matches!(e, ChatEvent::Notice { message } if message == PLAN_DENIED)),
            "só avisos, nenhuma pergunta ao dono: {events:?}"
        );
        assert_eq!(events.len(), 3);
        assert_eq!(PLAN_DENIED, "Modo Planejar: a edição foi negada.");
    }

    #[tokio::test]
    async fn the_other_modes_and_other_requests_still_ask_the_owner() {
        // comando no Planejar: o dono decide (sem resposta no prazo, nega)
        let (plan, events) = decider(PermissionMode::Plan);
        assert_eq!(
            plan.decide(edit_prompt("execute")).await,
            PermissionChoice::Reject
        );
        assert!(matches!(
            events.lock().unwrap().as_slice(),
            [ChatEvent::PermissionRequest(_)]
        ));
        // edição nos outros modos: pergunta
        for mode in [
            PermissionMode::Ask,
            PermissionMode::Edits,
            PermissionMode::Full,
        ] {
            let (decider, events) = decider(mode);
            decider.decide(edit_prompt("edit")).await;
            assert!(
                matches!(
                    events.lock().unwrap().as_slice(),
                    [ChatEvent::PermissionRequest(_)]
                ),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn a_missing_mode_names_the_mode_and_the_engine() {
        let message = mode_unavailable_message(EngineKind::Claude, PermissionMode::Full);
        assert!(message.contains("Claude Agent") && message.contains("Controle total"));
        assert!(message.contains("Escolha outro modo"));
    }

    fn said(role: HistoryRole, content: &str) -> HistoryMessage {
        HistoryMessage {
            role,
            content: content.into(),
            attachments: Vec::new(),
        }
    }

    #[test]
    fn metrics_come_from_live_speed_and_new_finished_requests() {
        let read = |raw: serde_json::Value| edge_client::Inference::from_json(&raw);
        let mut seen = Some("t0".to_owned());
        // a requisição antiga (do turno anterior) não conta; a em andamento dá a velocidade
        let first = read(serde_json::json!({
            "live": [{ "model": "m", "phase": "generating", "tokens_per_second": 41.0 }],
            "recent": [{ "model": "m", "started_at": "t0", "prompt_tokens": 100 }]
        }));
        let Some(ChatEvent::Metrics {
            tokens_per_second,
            context_tokens,
            window,
        }) = metrics_from(&first, "m", &mut seen)
        else {
            panic!("esperava métricas");
        };
        assert_eq!(
            (tokens_per_second, context_tokens, window),
            (Some(41.0), None, None)
        );
        // terminou uma requisição nova: o contexto é prompt + saída, uma vez só
        let done = read(serde_json::json!({
            "live": [],
            "recent": [{ "model": "m", "started_at": "t1", "prompt_tokens": 9000,
                         "output_tokens": 250, "decode_tokens_per_second": 38.0 }]
        }));
        let Some(ChatEvent::Metrics {
            tokens_per_second,
            context_tokens,
            ..
        }) = metrics_from(&done, "m", &mut seen)
        else {
            panic!("esperava métricas");
        };
        assert_eq!(
            (tokens_per_second, context_tokens),
            (Some(38.0), Some(9250))
        );
        assert!(
            metrics_from(&done, "m", &mut seen).is_none(),
            "a mesma requisição não repete"
        );
        // outro modelo não é deste turno
        let other = read(serde_json::json!({
            "live": [{ "model": "x", "tokens_per_second": 10.0 }],
            "recent": [{ "model": "x", "started_at": "t2", "prompt_tokens": 5 }]
        }));
        assert!(metrics_from(&other, "m", &mut seen).is_none());
    }

    #[test]
    fn context_is_added_only_when_there_is_history() {
        assert_eq!(with_context(&[], "oi"), "oi");
        let prior = [
            said(HistoryRole::User, "pergunta"),
            said(HistoryRole::Assistant, "resposta"),
        ];
        assert_eq!(
            with_context(&prior, "agora"),
            "Contexto desta conversa até aqui:\nUsuário: pergunta\nAssistente: resposta\n\nNova mensagem:\nagora"
        );
    }

    #[test]
    fn context_keeps_the_most_recent_messages_within_the_limit() {
        let big = "y".repeat(CONTEXT_MESSAGE_MAX_CHARS);
        let mut prior = vec![said(HistoryRole::User, "MUITO_ANTIGA")];
        for _ in 0..6 {
            prior.push(said(HistoryRole::Assistant, &big));
        }
        prior.push(said(HistoryRole::User, "ULTIMA"));
        let text = with_context(&prior, "agora");
        assert!(text.contains("ULTIMA"));
        assert!(!text.contains("MUITO_ANTIGA"), "a mais antiga sai primeiro");
        assert!(text.contains("As mensagens mais antigas foram omitidas."));
        assert!(text.chars().count() < CONTEXT_MAX_CHARS + 600);
        // uma mensagem gigante é cortada
        let giant = [said(HistoryRole::Assistant, &"z".repeat(50_000))];
        assert!(with_context(&giant, "x").chars().count() < CONTEXT_MESSAGE_MAX_CHARS + 200);
    }

    #[test]
    fn permission_text_uses_the_command_when_there_is_one() {
        let prompt = PermissionPrompt {
            session_id: "s".into(),
            tool_call_id: "t".into(),
            title: "bash: cargo test".into(),
            kind: Some("execute".into()),
            raw_input: Some(json!({"command": "cargo test --workspace"})),
            options: Vec::new(),
        };
        let (title, command, description) = permission_texts(&prompt);
        assert_eq!(title, "Posso executar este comando?");
        assert_eq!(command, "cargo test --workspace");
        assert_eq!(description, "bash: cargo test");
        let plain = PermissionPrompt {
            raw_input: None,
            kind: None,
            ..prompt
        };
        assert_eq!(permission_texts(&plain).1, "bash: cargo test");
    }

    /// O texto exato que o Codex devolveu na rodada real de 03/12, e respostas que continuam respostas.
    #[test]
    fn an_edge_error_returned_as_the_answer_is_recognised() {
        let codex = "Warning: Model metadata for `gemma4-12b-qat-ud-q4xl-256k` not found. Defaulting to fallback metadata; this can degrade performance and cause issues.\n\n{\"error\":{\"message\":\"tool type \\\"web_search\\\" is not supported by the local runtime\",\"type\":\"invalid_request_error\",\"param\":\"tools[12].type\",\"code\":\"unsupported_feature\"}}\n\n\n";
        assert_eq!(
            engine_error_reply(codex).as_deref(),
            Some(
                "O servidor local recusou o pedido do motor: tool type \"web_search\" is not supported by the local runtime"
            )
        );
        assert!(engine_error_reply(r#"{"error":{"message":"x","type":"t"}}"#).is_some());
        for answer in [
            "Pronto, escrevi o arquivo.",
            "",
            r#"{"error":"x"}"#,
            r#"{"error":{"message":"x"}}"#,
            r#"{"error":{"message":"x","type":"t"},"id":1}"#,
            "Warning: Model metadata for `m` not found.\n\nTudo certo.",
            "unexpected status 503 é o que o Codex escreve quando o servidor recusa",
            "API Error: ",
        ] {
            assert_eq!(engine_error_reply(answer), None, "{answer}");
        }
    }

    fn failure(message: &str, code: Option<&str>, status: Option<u16>) -> Option<EdgeFailure> {
        Some(EdgeFailure {
            message: message.into(),
            code: code.map(str::to_owned),
            status,
        })
    }

    #[test]
    fn a_smaller_preload_does_not_turn_an_engine_error_into_a_memory_refusal() {
        let mut model = crate::server_view::ServerModelView {
            available: true,
            ..Default::default()
        };
        model.capacity.tier = Some("32k".into());
        assert!(refuses_tier(&model, Some("128k")));
        model
            .capacity
            .tier_reasons
            .insert("128k".into(), "available".into());
        model
            .capacity
            .tier_reasons
            .insert("64k".into(), "insufficient_vram_now".into());
        assert!(!refuses_tier(&model, Some("128k")));
        assert!(refuses_tier(&model, Some("64k")));
        assert!(!refuses_tier(&model, Some("unknown")));
        assert!(!refuses_tier(&model, None));
    }

    /// Como cada motor mostra a recusa por memória do edge (o 503 da rota OpenAI e o 400 da
    /// Anthropic).
    #[test]
    fn a_capacity_refusal_is_read_from_what_each_engine_shows() {
        let message = "Não há VRAM livre para o modelo m agora. Faltam 3,3 GiB.";
        let envelope = format!(
            r#"{{"error":{{"message":"{message}","type":"invalid_request_error","param":"model","code":"insufficient_capacity"}}}}"#
        );
        // o envelope inteiro, com o `code`
        assert_eq!(
            edge_failure(&envelope),
            failure(message, Some("insufficient_capacity"), None)
        );
        // o Codex: a linha de status, com a mensagem pura ou com o envelope
        let line = format!(
            "unexpected status 503 Service Unavailable: {message}, url: http://127.0.0.1:18090/v1/responses\n\n"
        );
        assert_eq!(edge_failure(&line), failure(message, None, Some(503)));
        let with_body = format!(
            "unexpected status 503 Service Unavailable: {envelope}, url: http://127.0.0.1:18090/v1/responses"
        );
        assert_eq!(
            edge_failure(&with_body),
            failure(message, Some("insufficient_capacity"), Some(503))
        );
        // o Claude: o texto da resposta e o do erro do turno ACP (com o `: {` do fim)
        let claude = format!("API Error: 400 {message}");
        assert_eq!(edge_failure(&claude), failure(message, None, Some(400)));
        let acp = format!("o turno ACP falhou: Internal error: API Error: 400 {message}: {{");
        assert_eq!(failure_in_error(&acp), failure(message, None, Some(400)));
        assert_eq!(failure_in_error("o turno ACP falhou: outra coisa"), None);
        // o envelope da Anthropic
        let anthropic =
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"x"}}"#;
        assert_eq!(edge_failure(anthropic), failure("x", None, None));
        // um erro que não é do edge, ou um status sem endereço, é resposta
        assert_eq!(edge_failure("unexpected status 503: sem endereço"), None);
        assert_eq!(
            edge_failure("unexpected status 503 X: texto, url: um endereço com espaço"),
            None
        );
        // as frases do edge que contam como recusa
        assert!(is_refusal_text(message));
        assert!(is_refusal_text(
            "Não há RAM livre para o modelo gemma agora: falta."
        ));
        assert!(is_refusal_text(
            "O modelo q pede 17,0 GiB de VRAM e a GPU tem 15,9 GiB: ele não cabe nesta máquina."
        ));
        assert!(!is_refusal_text("Não há nada para o servidor fazer"));
        assert!(!is_refusal_text(
            "prompt is too long: 70210 tokens > 65536 maximum"
        ));
        assert_eq!(
            (tier_size("512k"), tier_size("1024k"), tier_size("auto")),
            (Some(512), Some(1024), None)
        );
    }
}
