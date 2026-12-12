//! Backend de verdade: liga `app-core`, `edge-client`, `memory` e `engines` à interface.
//!
//! - **Configurações**: `SettingsStore` em `%APPDATA%\app.local-ai.desktop`; os avisos de leitura saem uma vez.
//! - **Árbitro**: um `ModeArbiter` para o app todo. Todo turno (chat ou agente) entra na fila,
//!   espera o lease e o devolve ao terminar, cancelar ou falhar.
//! - **Chat**: `edge-client` em streaming, com o histórico lido do `conversas.db`.
//! - **Conversas**: cada rodada grava a fala do usuário e a resposta (texto) em `conversas.db`.
//! - **Agente**: uma `AgentSession` ACP por conversa, com a ponte MCP da memória anexada.
//! - **Memória**: o corretor de concessões escuta num pipe por usuário; cada leitura pede a
//!   resposta do usuário pela interface.
//!
//! O app é só para Windows (credenciais do Windows e pipe nomeado).

mod agent;
mod chat;
pub mod chat_ui;
mod diagnostics;
mod gate;
mod grants;
mod history;
mod memory_ui;
mod pending;
mod personalization;
mod profile_map;
mod profiles;
mod server;
mod sink;
mod status;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_attachments;
#[cfg(test)]
mod tests_chat_ui;
#[cfg(test)]
mod tests_conversations;
#[cfg(test)]
mod tests_live;
#[cfg(test)]
mod tests_memory;
#[cfg(test)]
mod tests_permissions;
#[cfg(test)]
mod tests_profiles;
#[cfg(test)]
mod tests_qwen4;
#[cfg(test)]
mod tests_refusal;
#[cfg(test)]
mod tests_server;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use app_core::arbiter::{
    ArbiterOptions, ArbiterState, Lease, Mode, ModeArbiter, ServerGate, Ticket,
};
use app_core::conversations::ConversationStore;
use app_core::model_prefs::{ModelPrefsData, ModelPrefsStore};
use app_core::roles::{self, RoleCatalog};
use app_core::settings::{self, SettingsStore};
use async_trait::async_trait;
use edge_client::WindowsCredential;
use memory::MemoryStore;
use memory::broker::{Broker, DEFAULT_DECIDE_TIMEOUT, SessionRegistry, pipe_path};
use tokio::sync::Notify;

use self::gate::{EdgeEnv, EdgeGate, Probe, SharedCredential};
use self::grants::UiGrantDecider;
use self::pending::Pending;
use self::sink::{ActiveSink, emit};
use crate::backend::{
    AuditItem, Backend, ChatEvent, ChatRequest, ConversationDetail, ConversationSummary,
    DoneReason, Effort, EventSink, Holder, MemoryDraft, MemoryGrantAnswer, MemoryNote, ModeState,
    ModelInfo, PermissionAnswer, PermissionDecision, Prefs, PrefsSaved, PrefsView, ProfileFact,
    ProfileView, ProjectDraft, ProjectNote, Reloading, RunMode, SendShortcut, Settings,
};
use crate::server_control::{ClaudeView, InstalledControl, ServerAction, ServerControl};
use crate::system::{StartupState, System, WindowsSystem};

/// Se o lease demorar mais que isto, a fila é anunciada mesmo sem fila na frente
/// (outro app está usando o servidor).
/// Catálogo de papéis que acompanha o app; `modelos.toml` na pasta de dados o substitui.
const SHIPPED_ROLES: &str = include_str!("../../modelos.toml");
const ANNOUNCE_AFTER: Duration = Duration::from_millis(400);
const PROBE_TTL: Duration = Duration::from_millis(1500);

/// Como uma rodada terminou (erros vão pelo `Err`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Finish {
    Completed,
    Cancelled,
}

/// Por que uma rodada falhou.
#[derive(Debug, PartialEq)]
pub(crate) enum RunError {
    /// A mensagem para o usuário.
    Message(String),
    /// O edge recusou o modelo por falta de memória agora: o texto dele, o modelo e o degrau
    /// pedido.
    Capacity {
        message: String,
        model: String,
        tier: Option<String>,
    },
}

impl From<String> for RunError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for RunError {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

/// Tudo de que o backend depende de fora; os testes trocam as peças por falsas.
pub struct Deps {
    /// Pasta das configurações e dos dados do app (`%APPDATA%\app.local-ai.desktop`).
    pub data_dir: PathBuf,
    /// Arquivo do banco de memória.
    pub memory_db: PathBuf,
    /// Caminho completo do pipe do corretor.
    pub pipe: String,
    /// Chave das rotas OpenAI-compatíveis.
    pub inference_key: SharedCredential,
    /// Token do gateway Claude (rota Anthropic).
    pub claude_key: SharedCredential,
    /// `None` usa o status do edge; os testes injetam um gate falso.
    pub gate: Option<Arc<dyn ServerGate>>,
    /// Pasta `.tools` com os adaptadores Node (Claude e Codex).
    pub tools_dir: PathBuf,
    /// Executável da ponte MCP da memória, se encontrado.
    pub central_mcp: Option<PathBuf>,
    /// Pasta de origem da configuração do usuário do Claude (skills, hooks, CLAUDE.md), lida só
    /// com o interruptor ligado. Em produção é `%USERPROFILE%\.claude`; os testes apontam para
    /// uma pasta falsa, porque os hooks da pasta real executariam.
    pub claude_user_dir: Option<PathBuf>,
    /// Ajustes do árbitro.
    pub arbiter: ArbiterOptions,
    /// Prazo para o usuário responder a um pedido de memória.
    pub memory_timeout: Duration,
    /// Prazo para o usuário responder a um pedido de permissão do agente.
    pub permission_timeout: Duration,
    /// Sem nenhum progresso do agente (texto, raciocínio ou ferramenta) por este tempo, o turno
    /// é cancelado com um erro. Esperar a resposta do usuário não conta.
    pub agent_stall_timeout: Duration,
    /// Uma sessão de agente parada (sem rodada) por este tempo é fechada; a próxima mensagem da
    /// conversa abre outra, com o histórico guardado reinjetado.
    pub agent_idle_timeout: Duration,
    /// Quem executa as ações do servidor. `None` usa a instalação real; os testes passam um
    /// falso, porque a real carregaria modelos na GPU.
    pub server_control: Option<Arc<dyn ServerControl>>,
    /// Quem lê e muda o Windows (diagnóstico e abertura com o Windows). `None` usa o real; os
    /// testes passam um falso, porque o real mexeria no registro do dono.
    pub system: Option<Arc<dyn System>>,
}

impl Deps {
    /// Peças de produção: pastas do usuário, credenciais do Windows, status do edge.
    pub fn production() -> Result<Self, String> {
        let data_dir = SettingsStore::default_dir()
            .ok_or("A variável APPDATA não está definida; não há onde guardar os dados do app.")?;
        let user = std::env::var("USERNAME").unwrap_or_default();
        let user: String = user
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        Ok(Self {
            memory_db: data_dir.join("memoria.db"),
            pipe: pipe_path(&format!("local-ai-memoria-{user}")),
            inference_key: Arc::new(WindowsCredential::inference()),
            claude_key: Arc::new(WindowsCredential::claude_gateway()),
            gate: None,
            tools_dir: resolve_tools_dir(&data_dir),
            central_mcp: resolve_central_mcp(),
            claude_user_dir: engines::ClaudeUserConfig::default_source_dir(),
            arbiter: ArbiterOptions {
                recheck_interval: Duration::from_millis(500),
                max_wait: None,
            },
            memory_timeout: DEFAULT_DECIDE_TIMEOUT,
            permission_timeout: Duration::from_secs(120),
            agent_stall_timeout: agent::DEFAULT_STALL_TIMEOUT,
            agent_idle_timeout: agent::DEFAULT_IDLE_TIMEOUT,
            server_control: None,
            system: None,
            data_dir,
        })
    }
}

/// `.tools` (adaptadores Node): `IA_SH_TOOLS`, uma pasta `.tools` acima do executável
/// (a pasta do repositório, quando roda de `target/`) ou `<dados>/tools`.
pub fn resolve_tools_dir(data_dir: &Path) -> PathBuf {
    if let Some(dir) = std::env::var_os("IA_SH_TOOLS").map(PathBuf::from) {
        return dir;
    }
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(6) {
            let candidate = dir.join(".tools");
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    data_dir.join("tools")
}

/// A ponte da memória (`central-mcp.exe`): `IA_SH_CENTRAL_MCP`, ao lado do executável ou na
/// pasta de cima (o executável de testes fica em `target/debug/deps`).
pub fn resolve_central_mcp() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("IA_SH_CENTRAL_MCP").map(PathBuf::from) {
        return path.is_file().then_some(path);
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .take(2)
        .map(|dir| dir.join("central-mcp.exe"))
        .find(|p| p.is_file())
}

pub(crate) struct Inner {
    store: SettingsStore,
    pub(crate) env: Arc<EdgeEnv>,
    pub(crate) roles: RoleCatalog,
    inference_key: SharedCredential,
    claude_key: SharedCredential,
    gate: Arc<dyn ServerGate>,
    pub(crate) arbiter: ModeArbiter,
    runs: Mutex<HashMap<String, Arc<Notify>>>,
    notices: Mutex<Vec<String>>,
    models: Mutex<Vec<edge_client::ModelInfo>>,
    /// Escolhas do usuário por modelo e modo (`model-prefs.toml`).
    prefs_store: ModelPrefsStore,
    prefs: Mutex<ModelPrefsData>,
    /// Avisos de perfil já mostrados (cada um sai uma vez até as escolhas mudarem).
    announced: Mutex<HashSet<String>>,
    reloading_cache: Mutex<Option<(Instant, Option<Reloading>)>>,
    probe_cache: Mutex<Option<(Instant, Probe)>>,
    permissions: Arc<Pending<PermissionDecision>>,
    permission_timeout: Duration,
    stall_timeout: Duration,
    /// Uma sessão de agente parada por este tempo é fechada.
    idle_timeout: Duration,
    pub(crate) grants: Arc<UiGrantDecider>,
    pub(crate) active: Arc<ActiveSink>,
    pub(crate) registry: SessionRegistry,
    memory: Option<Arc<MemoryStore>>,
    /// Histórico das conversas (`conversas.db`), separado da memória.
    conversations: Option<Arc<ConversationStore>>,
    /// Conversas apagadas nesta execução: uma rodada em andamento não as recria.
    deleted: Mutex<HashSet<String>>,
    memory_ready: AtomicBool,
    memory_timeout: Duration,
    broker_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    pipe: String,
    memory_db: PathBuf,
    tools_dir: PathBuf,
    central_mcp: Option<PathBuf>,
    claude_user_dir: Option<PathBuf>,
    engines_home: PathBuf,
    agents: tokio::sync::Mutex<agent::AgentStore>,
    session_counter: AtomicU64,
    /// As ações do servidor (carregar, trocar, iniciar, Claude Desktop).
    control: Arc<dyn ServerControl>,
    /// Uma ação do servidor por vez, como na bandeja.
    server_busy: AtomicBool,
    /// O Claude Desktop visto pela bandeja (o retrato sai de um processo: guardado por um tempo).
    claude_cache: Mutex<Option<(Instant, ClaudeView)>>,
    /// Quando o app tentou subir o monitor pela última vez (no máximo uma vez por minuto).
    pub(crate) monitor_attempt: Mutex<Option<Instant>>,
    /// O diagnóstico e a abertura com o Windows.
    system: Arc<dyn System>,
    /// O endereço do Llama Chat (`chat_ui.rs`) ou por que ele não abriu; `None` antes de abrir.
    chat_ui: Mutex<Option<Result<String, String>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Inner {
    pub(crate) fn notice(&self, text: impl Into<String>) {
        lock(&self.notices).push(text.into());
    }

    pub(crate) fn next_session(&self) -> u64 {
        self.session_counter.fetch_add(1, Ordering::Relaxed)
    }

    pub(crate) fn memory_ready(&self) -> bool {
        self.memory_ready.load(Ordering::Acquire)
    }

    pub(crate) fn model_info(&self, id: &str) -> Option<edge_client::ModelInfo> {
        lock(&self.models).iter().find(|m| m.id == id).cloned()
    }

    /// O nome do modelo como o menu de modelos o mostra: o curto, com o desempate das variantes
    /// (`server_view::short_names`). `None` para um modelo fora da lista do servidor.
    pub(crate) fn model_name(&self, id: &str) -> Option<String> {
        let models = lock(&self.models);
        let list: Vec<_> = models
            .iter()
            .map(|m| (m.id.as_str(), m.display_name.as_deref()))
            .collect();
        let names = crate::server_view::short_names(&list);
        models
            .iter()
            .zip(names)
            .find(|(m, _)| m.id == id)
            .map(|(_, name)| name)
    }

    /// Confere os anexos de uma mensagem: só no chat, só para um modelo que o servidor diz que
    /// lê imagens, e só imagens dentro dos limites.
    fn accept_attachments(
        &self,
        req: &ChatRequest,
    ) -> Result<Vec<app_core::conversations::MessageAttachment>, String> {
        if req.attachments.is_empty() {
            return Ok(Vec::new());
        }
        if req.mode == RunMode::Agent {
            return Err("Fotos e vídeos só vão no modo chat.".into());
        }
        let known = self.model_info(&req.model);
        if !known.as_ref().is_some_and(|m| m.capabilities.vision) {
            let name = self
                .model_name(&req.model)
                .unwrap_or_else(|| req.model.clone());
            return Err(format!(
                "O {name} não lê imagens. Escolha um modelo com visão ou tire os anexos."
            ));
        }
        crate::attachments::check(&req.attachments)
    }

    /// Olha o servidor (com cache curto para a consulta periódica da interface).
    async fn probe(&self, fresh: bool) -> Probe {
        if !fresh
            && let Some((at, probe)) = lock(&self.probe_cache).clone()
            && at.elapsed() < PROBE_TTL
        {
            return probe;
        }
        let probe = Probe::from_gate(self.gate.external_busy().await);
        *lock(&self.probe_cache) = Some((Instant::now(), probe.clone()));
        probe
    }

    /// Falha cedo, com a mensagem certa, se o servidor não está rodando.
    pub(crate) async fn ensure_online(&self) -> Result<(), String> {
        match self.probe(true).await {
            Probe::Down(message) => Err(message),
            Probe::Free | Probe::Busy(_) => Ok(()),
        }
    }

    /// Entra na fila e espera a vez, avisando a posição. `Ok(None)`: cancelado enquanto esperava.
    pub(crate) async fn lease(
        &self,
        mode: Mode,
        label: &str,
        sink: &EventSink,
        cancel: &Notify,
    ) -> Result<Option<Lease>, String> {
        let ticket: Ticket = self.arbiter.enqueue(mode, label);
        let contended = ticket.position > 1 || self.arbiter.snapshot().active.is_some();
        let mut announced = contended;
        let mut last = None;
        if contended {
            last = Some(ticket.position as u32);
            emit(
                sink,
                ChatEvent::Queued {
                    position: ticket.position as u32,
                },
            )?;
        }
        let mut changes = self.arbiter.subscribe();
        let acquire = self.arbiter.acquire(ticket.clone());
        tokio::pin!(acquire);
        let grace = tokio::time::sleep(ANNOUNCE_AFTER);
        tokio::pin!(grace);
        loop {
            tokio::select! {
                biased;
                // Descartar `acquire` cancela o ticket.
                _ = cancel.notified() => return Ok(None),
                lease = &mut acquire => return lease.map(Some).map_err(|e| e.to_string()),
                _ = changes.changed() => {}
                _ = &mut grace, if !announced => announced = true,
            }
            if announced
                && let Some(position) = queue_position(&self.arbiter.snapshot(), ticket.id)
                && last != Some(position)
            {
                last = Some(position);
                emit(sink, ChatEvent::Queued { position })?;
            }
        }
    }

    fn state_for_ui(&self, probe: Option<&Probe>) -> ModeState {
        map_state(&self.arbiter.snapshot(), probe)
    }
}

fn queue_position(state: &ArbiterState, id: u64) -> Option<u32> {
    state
        .queue
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.position as u32)
}

/// Estado do árbitro (e, com o app livre, do servidor) no formato da interface.
fn map_state(state: &ArbiterState, probe: Option<&Probe>) -> ModeState {
    let holder = match state.active.as_ref().map(|a| a.mode) {
        Some(Mode::Chat) => Holder::Chat,
        Some(Mode::Agent) => Holder::Agent,
        None => Holder::Free,
    };
    let mut chat_available = state.chat.available;
    let mut agent_available = state.agent.available;
    let mut reason = state
        .chat
        .reason
        .clone()
        .filter(|_| !chat_available)
        .or_else(|| state.agent.reason.clone().filter(|_| !agent_available));
    let mut server_online = state.gate_error.is_none();
    if holder == Holder::Free && state.queue.is_empty() {
        match probe {
            Some(Probe::Busy(why)) => {
                (chat_available, agent_available) = (false, false);
                reason = Some(why.clone());
            }
            Some(Probe::Down(why)) => {
                (chat_available, agent_available) = (false, false);
                reason = Some(why.clone());
                server_online = false;
            }
            Some(Probe::Free) | None => {}
        }
    }
    ModeState {
        holder,
        chat_available,
        agent_available,
        reason,
        queue_position: state.queue.last().map(|e| e.position as u32),
        server_online,
        reloading: None,
    }
}

/// O backend real. Barato de clonar.
#[derive(Clone)]
pub struct RealBackend {
    inner: Arc<Inner>,
}

impl RealBackend {
    /// Monta o backend: lê as configurações e abre o banco de memória. O corretor da memória só
    /// começa a escutar em [`start_memory`](Self::start_memory).
    pub fn new(deps: Deps) -> Self {
        let store = SettingsStore::new(&deps.data_dir);
        let loaded = store.load();
        let mut notices = Vec::new();
        if let Some(warning) = loaded.warning {
            notices.push(warning);
        }
        // O esforço global de antes vira escolha do modelo atual, uma vez só.
        let prefs_store = ModelPrefsStore::new(&deps.data_dir);
        if let Err(e) = prefs_store.migrate_legacy_effort(&loaded.settings) {
            notices.push(format!(
                "Não foi possível migrar o esforço de raciocínio para as preferências dos modelos ({e:#})."
            ));
        }
        let loaded_prefs = prefs_store.load();
        if let Some(warning) = loaded_prefs.warning {
            notices.push(warning);
        }
        let memory = match open_memory(&deps.memory_db) {
            Ok(store) => Some(Arc::new(store)),
            Err(e) => {
                notices.push(format!(
                    "A memória pessoal não pôde ser aberta ({e}). O agente roda sem acesso a ela."
                ));
                None
            }
        };
        let conversations = match ConversationStore::open(deps.data_dir.join("conversas.db")) {
            Ok(store) => Some(Arc::new(store)),
            Err(e) => {
                notices.push(format!(
                    "As conversas não puderam ser abertas ({e:#}). O app segue sem guardar o histórico."
                ));
                None
            }
        };
        let roles = load_roles(&deps.data_dir, &mut notices);
        let env = Arc::new(EdgeEnv::new(
            loaded.settings,
            Arc::clone(&deps.inference_key),
        ));
        let gate: Arc<dyn ServerGate> = deps
            .gate
            .unwrap_or_else(|| Arc::new(EdgeGate::new(Arc::clone(&env))));
        let active = Arc::new(ActiveSink::default());
        let inner = Inner {
            store,
            env,
            roles,
            inference_key: deps.inference_key,
            claude_key: deps.claude_key,
            arbiter: ModeArbiter::new(Arc::clone(&gate), deps.arbiter),
            gate,
            runs: Mutex::new(HashMap::new()),
            notices: Mutex::new(notices),
            models: Mutex::new(Vec::new()),
            prefs_store,
            prefs: Mutex::new(loaded_prefs.prefs),
            announced: Mutex::new(HashSet::new()),
            reloading_cache: Mutex::new(None),
            probe_cache: Mutex::new(None),
            permissions: Arc::new(Pending::default()),
            permission_timeout: deps.permission_timeout,
            stall_timeout: deps.agent_stall_timeout,
            idle_timeout: deps.agent_idle_timeout,
            // O corretor aplica o prazo e audita "deny_timeout"; o decisor espera um pouco mais
            // só para nunca ficar preso se o corretor sumir.
            grants: Arc::new(UiGrantDecider::new(
                Arc::clone(&active),
                deps.memory_timeout,
            )),
            active,
            registry: SessionRegistry::new(),
            memory,
            conversations,
            deleted: Mutex::new(HashSet::new()),
            memory_ready: AtomicBool::new(false),
            memory_timeout: deps.memory_timeout,
            broker_task: Mutex::new(None),
            pipe: deps.pipe,
            memory_db: deps.memory_db,
            tools_dir: deps.tools_dir,
            central_mcp: deps.central_mcp,
            claude_user_dir: deps.claude_user_dir,
            engines_home: deps.data_dir.join("engines"),
            agents: tokio::sync::Mutex::new(agent::AgentStore::default()),
            session_counter: AtomicU64::new(1),
            control: deps
                .server_control
                .unwrap_or_else(|| Arc::new(InstalledControl)),
            server_busy: AtomicBool::new(false),
            claude_cache: Mutex::new(None),
            monitor_attempt: Mutex::new(None),
            system: deps.system.unwrap_or_else(|| Arc::new(WindowsSystem)),
            chat_ui: Mutex::new(None),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    /// Faz o corretor da memória escutar no pipe. Precisa de um runtime Tokio.
    /// Sem banco aberto, não faz nada (o agente roda sem memória e o usuário já foi avisado).
    pub async fn start_memory(&self) -> Result<(), String> {
        let inner = &self.inner;
        let Some(store) = inner.memory.clone() else {
            return Ok(());
        };
        let broker = Broker::bind(
            &inner.pipe,
            inner.registry.clone(),
            Arc::clone(&inner.grants),
            store,
            inner.memory_timeout,
        )
        .map_err(|e| {
            let message = format!(
                "A memória pessoal não pôde ser servida ({e}). Talvez outra janela do app esteja aberta."
            );
            inner.notice(message.clone());
            message
        })?;
        let task = tokio::spawn(async move {
            let _ = broker.run().await;
        });
        *lock(&inner.broker_task) = Some(task);
        inner.memory_ready.store(true, Ordering::Release);
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn inner(&self) -> &Arc<Inner> {
        &self.inner
    }
}

/// O catálogo do usuário, se válido; senão o que acompanha o app (com aviso se o do usuário
/// estiver quebrado).
fn load_roles(data_dir: &Path, notices: &mut Vec<String>) -> RoleCatalog {
    match RoleCatalog::from_file(&data_dir.join("modelos.toml")) {
        Ok(Some(catalog)) => return catalog,
        Ok(None) => {}
        Err(e) => notices.push(format!(
            "O arquivo modelos.toml está inválido ({e:#}). Usando a classificação que acompanha o app."
        )),
    }
    RoleCatalog::from_toml(SHIPPED_ROLES).expect("modelos.toml embutido é válido")
}

fn open_memory(path: &Path) -> Result<MemoryStore, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    MemoryStore::open(path).map_err(|e| e.to_string())
}

// ---- Configurações: tipos do app-core <-> tipos da interface -----------------------------------

fn effort_from_core(e: settings::Effort) -> Effort {
    match e {
        settings::Effort::Low => Effort::Low,
        settings::Effort::Medium => Effort::Medium,
        settings::Effort::High => Effort::High,
    }
}

fn effort_to_core(e: Effort) -> settings::Effort {
    match e {
        Effort::Low => settings::Effort::Low,
        Effort::Medium => settings::Effort::Medium,
        Effort::High => settings::Effort::High,
    }
}

fn settings_to_ui(s: &settings::Settings) -> Settings {
    Settings {
        nickname: s.profile.nickname.clone(),
        full_name: s.profile.display_name.clone(),
        send_shortcut: match s.send_shortcut {
            settings::SendShortcut::Enter => SendShortcut::Enter,
            settings::SendShortcut::CtrlEnter => SendShortcut::CtrlEnter,
        },
        reduce_motion: s.reduced_motion,
        model: s.chat_model.clone().unwrap_or_default(),
        agent_model: s.agent_model.clone().unwrap_or_default(),
        engine: s.engine.clone(),
        effort: effort_from_core(s.effort),
        experimental_effort: s.experimental_effort,
        agent_workdir: s
            .agent_workdir
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        claude_load_user_config: s.claude_load_user_config,
        agent_permission_mode: s.agent_permission_mode,
        start_server: s.start_server,
        personalize_chat: s.personalize_chat,
    }
}

/// Aplica o que a interface edita sobre as configurações guardadas (o resto fica como está).
fn apply_ui(
    base: &settings::Settings,
    ui: &Settings,
    catalog: &RoleCatalog,
) -> Result<settings::Settings, String> {
    let mut s = base.clone();
    s.profile.nickname = ui.nickname.trim().to_owned();
    s.profile.display_name = ui.full_name.trim().to_owned();
    s.send_shortcut = match ui.send_shortcut {
        SendShortcut::Enter => settings::SendShortcut::Enter,
        SendShortcut::CtrlEnter => settings::SendShortcut::CtrlEnter,
    };
    s.reduced_motion = ui.reduce_motion;
    s.effort = effort_to_core(ui.effort);
    s.experimental_effort = ui.experimental_effort;
    s.engine = ui.engine.clone();
    s.claude_load_user_config = ui.claude_load_user_config;
    s.agent_permission_mode = ui.agent_permission_mode;
    s.start_server = ui.start_server;
    s.personalize_chat = ui.personalize_chat;
    let pick = |value: &str| Some(value.trim().to_owned()).filter(|v| !v.is_empty());
    s.chat_model = pick(&ui.model);
    s.agent_model = pick(&ui.agent_model);
    // Só se recusa o que mudou: uma escolha antiga não trava o resto das configurações.
    let changed = |new: &Option<String>, old: &Option<String>| new.clone().filter(|_| new != old);
    roles::validate_models(
        catalog,
        changed(&s.chat_model, &base.chat_model).as_deref(),
        changed(&s.agent_model, &base.agent_model).as_deref(),
    )
    .map_err(|e| e.to_string())?;
    let workdir = ui.agent_workdir.trim();
    s.agent_workdir = if workdir.is_empty() {
        None
    } else {
        let path = PathBuf::from(workdir);
        if !path.is_dir() {
            return Err(format!(
                "A pasta de trabalho do agente não existe: {workdir}."
            ));
        }
        Some(path)
    };
    Ok(s)
}

fn describe_model(m: &edge_client::ModelInfo) -> String {
    match m.context_length {
        Some(tokens) if tokens >= 1000 => format!("{} mil tokens de contexto", tokens / 1000),
        Some(tokens) => format!("{tokens} tokens de contexto"),
        None => "Modelo local".into(),
    }
}

#[async_trait]
impl Backend for RealBackend {
    async fn settings_get(&self) -> Result<Settings, String> {
        Ok(settings_to_ui(&self.inner.env.settings()))
    }

    async fn settings_save(&self, settings: Settings) -> Result<Settings, String> {
        let inner = &self.inner;
        let updated = apply_ui(&inner.env.settings(), &settings, &inner.roles)?;
        inner.store.save(&updated).map_err(|e| e.to_string())?;
        inner.env.set_settings(updated.clone());
        Ok(settings_to_ui(&updated))
    }

    async fn models_list(&self) -> Result<Vec<ModelInfo>, String> {
        let inner = &self.inner;
        let client = inner.env.client().map_err(|e| e.to_string())?;
        let models = client.list_models().await.map_err(|e| e.to_string())?;
        // o nome curto ("Gemma 4 12B QAT", não "Gemma 4 12B QAT | UD-Q4_K_XL | 256k context"), o
        // mesmo das telas do servidor; dois iguais ganham o sufixo da quantização
        let names = crate::server_view::short_names(
            &models
                .iter()
                .map(|m| (m.id.as_str(), m.display_name.as_deref()))
                .collect::<Vec<_>>(),
        );
        let shown = models
            .iter()
            .zip(names)
            .map(|(m, name)| {
                let role = inner.roles.role_of(&m.id);
                let profile = ProfileView::new(
                    &profile_map::profile_info(m),
                    role.allows_chat(),
                    role.allows_agent(),
                );
                ModelInfo {
                    id: m.id.clone(),
                    name,
                    description: describe_model(m),
                    agent_capable: role.allows_agent(),
                    role: role.to_string(),
                    vision: m.capabilities.vision,
                    tools: m.capabilities.function_calling,
                    profile,
                }
            })
            .collect();
        *lock(&inner.models) = models;
        Ok(shown)
    }

    async fn chat_send(&self, req: ChatRequest, sink: EventSink) -> Result<(), String> {
        let inner = &self.inner;
        if req.text.trim().is_empty() && req.attachments.is_empty() {
            return emit(
                &sink,
                ChatEvent::Error {
                    message: "Escreva uma mensagem antes de enviar.".into(),
                    retract: false,
                    refusal: None,
                },
            );
        }
        // A conversa do Llama Chat é a cópia do que está nele: continuar aqui seria apagado pela
        // próxima cópia.
        if req.conversation_id.starts_with(chat_ui::ID_PREFIX) {
            return emit(
                &sink,
                ChatEvent::Error {
                    message: "Esta conversa é do Llama Chat: continue nele.".into(),
                    retract: false,
                    refusal: None,
                },
            );
        }
        // Os anexos são conferidos antes de qualquer coisa ser gravada.
        let attached = match inner.accept_attachments(&req) {
            Ok(attached) => attached,
            Err(message) => {
                return emit(
                    &sink,
                    ChatEvent::Error {
                        message,
                        retract: false,
                        refusal: None,
                    },
                );
            }
        };
        let cancel = Arc::new(Notify::new());
        let _registered = RunGuard::new(inner, &req.run_id, Arc::clone(&cancel));
        // Cria a conversa (se é nova), lê o que veio antes e grava a fala do usuário.
        let prior = match inner.begin_turn(&req, attached).await {
            Ok(prior) => prior,
            Err(message) => {
                return emit(
                    &sink,
                    ChatEvent::Error {
                        message,
                        retract: false,
                        refusal: None,
                    },
                );
            }
        };
        let (tapped, reply) = history::tap(&sink);
        // a linha de estado: o que o servidor faz enquanto a resposta não mostra nada novo
        let (tapped, seen) = status::track(&tapped);
        let watch = status::Watch::start(Arc::clone(inner), Arc::clone(&sink), seen);
        let outcome = match req.mode {
            RunMode::Chat => chat::run(inner, &req, &prior, &tapped, &cancel).await,
            RunMode::Agent => agent::run(inner, &req, &prior, &tapped, &cancel, &reply).await,
        };
        watch.stop().await;
        // O Codex devolve um erro do edge como se fosse a resposta: o turno vira erro, a
        // resposta não é gravada e a interface troca o texto mostrado pela mensagem.
        let (outcome, retract) = match outcome {
            Ok(Finish::Completed) if req.mode == RunMode::Agent => {
                let shown = lock(&reply).clone();
                match agent::engine_error_reply(&shown) {
                    Some(message) => (Err(RunError::Message(message)), true),
                    None => (Ok(Finish::Completed), false),
                }
            }
            other => (other, false),
        };
        // Concluída ou cancelada: o que o usuário viu fica. Erro: nada do assistente.
        if outcome.is_ok() {
            let text = lock(&reply).clone();
            if let Err(message) = inner.save_reply(&req.conversation_id, &text).await {
                emit(&sink, ChatEvent::Notice { message })?;
            }
        }
        match outcome {
            Ok(Finish::Completed) => emit(
                &sink,
                ChatEvent::Done {
                    reason: DoneReason::Completed,
                },
            ),
            Ok(Finish::Cancelled) => emit(
                &sink,
                ChatEvent::Done {
                    reason: DoneReason::Cancelled,
                },
            ),
            // A falha chega como evento (a interface a mostra na própria resposta).
            Err(RunError::Message(message)) => emit(
                &sink,
                ChatEvent::Error {
                    message,
                    retract,
                    refusal: None,
                },
            ),
            Err(RunError::Capacity {
                message,
                model,
                tier,
            }) => {
                let refusal = inner.refusal(&model, tier.as_deref()).await;
                emit(
                    &sink,
                    ChatEvent::Error {
                        message,
                        retract: false,
                        refusal: Some(refusal),
                    },
                )
            }
        }
    }

    async fn chat_cancel(&self, run_id: String) -> Result<(), String> {
        if let Some(cancel) = lock(&self.inner.runs).get(&run_id) {
            cancel.notify_one();
        }
        Ok(())
    }

    async fn mode_state(&self) -> Result<ModeState, String> {
        let inner = &self.inner;
        let snapshot = inner.arbiter.snapshot();
        let idle = snapshot.active.is_none() && snapshot.queue.is_empty();
        let probe = if idle {
            Some(inner.probe(false).await)
        } else {
            None
        };
        let mut state = inner.state_for_ui(probe.as_ref());
        state.reloading = inner.reloading().await;
        Ok(state)
    }

    async fn permission_answer(&self, answer: PermissionAnswer) -> Result<(), String> {
        // Pedido que já expirou: o motor já recebeu "recusado"; a interface precisa saber.
        if self
            .inner
            .permissions
            .resolve(&answer.request_id, answer.decision)
        {
            Ok(())
        } else {
            Err("Esse pedido já tinha vencido: o motor recebeu a recusa.".into())
        }
    }

    async fn memory_grant_answer(&self, answer: MemoryGrantAnswer) -> Result<(), String> {
        if self.inner.grants.answer(answer) {
            Ok(())
        } else {
            Err("Esse pedido já tinha vencido: a leitura foi negada.".into())
        }
    }

    async fn memory_list(&self) -> Result<Vec<MemoryNote>, String> {
        self.inner.memory_notes().await
    }

    async fn memory_save(&self, draft: MemoryDraft) -> Result<MemoryNote, String> {
        self.inner.memory_write(draft).await
    }

    async fn memory_delete(&self, id: i64) -> Result<(), String> {
        self.inner.memory_remove(id).await
    }

    async fn project_list(&self) -> Result<Vec<ProjectNote>, String> {
        self.inner.project_notes().await
    }

    async fn project_save(&self, draft: ProjectDraft) -> Result<ProjectNote, String> {
        self.inner.project_write(draft).await
    }

    async fn project_delete(&self, id: i64) -> Result<(), String> {
        self.inner.project_remove(id).await?;
        self.inner.conversations_leave_project(id).await
    }

    async fn profile_get(&self) -> Result<Vec<ProfileFact>, String> {
        self.inner.profile_facts().await
    }

    async fn profile_set(&self, fact: ProfileFact) -> Result<ProfileFact, String> {
        self.inner.profile_write(fact).await
    }

    async fn profile_delete(&self, key: String) -> Result<(), String> {
        self.inner.profile_remove(key).await
    }

    async fn audit_recent(&self, limit: Option<usize>) -> Result<Vec<AuditItem>, String> {
        self.inner.audit_rows(limit).await
    }

    async fn conversation_list(
        &self,
        limit: Option<usize>,
        project_id: Option<i64>,
    ) -> Result<Vec<ConversationSummary>, String> {
        self.inner.conversation_summaries(limit, project_id).await
    }

    async fn conversation_move(
        &self,
        id: String,
        project_id: Option<i64>,
    ) -> Result<ConversationSummary, String> {
        self.inner.conversation_relocate(id, project_id).await
    }

    async fn project_workdir_get(&self, project_id: i64) -> Result<Option<String>, String> {
        self.inner.project_workdir(project_id).await
    }

    async fn project_workdir_set(
        &self,
        project_id: i64,
        workdir: Option<String>,
    ) -> Result<Option<String>, String> {
        self.inner.project_workdir_update(project_id, workdir).await
    }

    async fn conversation_get(&self, id: String) -> Result<ConversationDetail, String> {
        self.inner.conversation_detail(id).await
    }

    async fn diagnostics(&self) -> Result<Vec<crate::backend::DiagnosticItem>, String> {
        Ok(self.inner.diagnostics().await)
    }

    async fn engines_install(&self) -> Result<(), String> {
        self.inner.install_engines().await
    }

    async fn startup_get(&self) -> Result<StartupState, String> {
        Ok(self.inner.startup_state().await)
    }

    async fn startup_set(&self, on: bool) -> Result<StartupState, String> {
        self.inner.startup_switch(on).await
    }

    async fn startup_launch(&self) -> Result<bool, String> {
        self.inner.launch_server().await
    }

    async fn conversation_rename(&self, id: String, title: String) -> Result<String, String> {
        self.inner.conversation_retitle(id, title).await
    }

    async fn conversation_delete(&self, id: String) -> Result<(), String> {
        self.inner.conversation_remove(id).await
    }

    async fn model_prefs_get(&self, model: String) -> Result<PrefsView, String> {
        Ok(self.inner.prefs_view(model.trim()))
    }

    async fn model_prefs_save(
        &self,
        model: String,
        mode: RunMode,
        prefs: Prefs,
    ) -> Result<PrefsSaved, String> {
        self.inner.prefs_write(&model, mode, Some(&prefs))
    }

    async fn model_prefs_reset(&self, model: String, mode: RunMode) -> Result<PrefsSaved, String> {
        self.inner.prefs_write(&model, mode, None)
    }

    async fn server_snapshot(&self) -> Result<crate::server_view::ServerView, String> {
        Ok(self.inner.server_view().await)
    }

    async fn server_detail(&self) -> Result<crate::server_view::ServerDetail, String> {
        Ok(self.inner.server_detail().await)
    }

    async fn server_action(&self, action: ServerAction) -> Result<(), String> {
        self.inner.server_action(action).await
    }

    async fn server_claude(&self) -> Result<ClaudeView, String> {
        Ok(self.inner.server_claude().await)
    }

    async fn notices_take(&self) -> Result<Vec<String>, String> {
        Ok(std::mem::take(&mut *lock(&self.inner.notices)))
    }

    async fn chat_ui(&self) -> Result<crate::backend::ChatUiInfo, String> {
        Ok(self.chat_ui_info())
    }

    async fn shutdown(&self) {
        let inner = &self.inner;
        for cancel in lock(&inner.runs).values() {
            cancel.notify_one();
        }
        // Sessões travadas não seguram a saída do app: passado o prazo, o app sai assim mesmo.
        let _ = tokio::time::timeout(SHUTDOWN_LIMIT, inner.close_agents()).await;
        if let Some(task) = lock(&inner.broker_task).take() {
            task.abort();
        }
    }
}

/// O máximo que a saída do app espera as sessões de agente fecharem.
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(10);

/// Mantém a rodada na tabela (para `chat_cancel`) enquanto ela existe.
struct RunGuard<'a> {
    inner: &'a Inner,
    run_id: String,
}

impl<'a> RunGuard<'a> {
    fn new(inner: &'a Inner, run_id: &str, cancel: Arc<Notify>) -> Self {
        lock(&inner.runs).insert(run_id.to_owned(), cancel);
        Self {
            inner,
            run_id: run_id.to_owned(),
        }
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        lock(&self.inner.runs).remove(&self.run_id);
    }
}

#[cfg(test)]
mod unit {
    use super::*;
    use app_core::arbiter::{ActiveInfo, Availability, QueueEntry};

    const SERVER_DOWN: &str = "O servidor local não está rodando.";

    fn state(active: Option<Mode>, queue: usize) -> ArbiterState {
        let avail = |m: Mode| match active {
            Some(a) if a != m => Availability {
                available: false,
                reason: Some(a.in_use_reason().into()),
            },
            _ => Availability {
                available: true,
                reason: None,
            },
        };
        ArbiterState {
            active: active.map(|mode| ActiveInfo {
                id: 1,
                mode,
                label: "x".into(),
            }),
            queue: (0..queue)
                .map(|i| QueueEntry {
                    id: 10 + i as u64,
                    mode: Mode::Chat,
                    label: "y".into(),
                    position: i + 1,
                })
                .collect(),
            chat: avail(Mode::Chat),
            agent: avail(Mode::Agent),
            external: None,
            gate_error: None,
        }
    }

    #[test]
    fn the_other_mode_is_blocked_with_a_reason() {
        let s = map_state(&state(Some(Mode::Agent), 0), None);
        assert_eq!(s.holder, Holder::Agent);
        assert!(!s.chat_available && s.agent_available);
        assert_eq!(s.reason.as_deref(), Some("O agente está em uso."));
        assert_eq!(s.queue_position, None);
    }

    #[test]
    fn the_queue_position_is_the_newest_request() {
        let s = map_state(&state(Some(Mode::Chat), 2), None);
        assert_eq!(s.queue_position, Some(2));
    }

    #[test]
    fn an_idle_app_reports_what_the_server_says() {
        let free = state(None, 0);
        let down = map_state(&free, Some(&Probe::Down(SERVER_DOWN.into())));
        assert!(!down.server_online && !down.chat_available && !down.agent_available);
        assert_eq!(down.reason.as_deref(), Some(SERVER_DOWN));
        let busy = map_state(&free, Some(&Probe::Busy("ocupado".into())));
        assert!(busy.server_online && !busy.chat_available);
        let ok = map_state(&free, Some(&Probe::Free));
        assert!(ok.chat_available && ok.agent_available && ok.reason.is_none());
    }

    #[test]
    fn model_descriptions_show_the_window() {
        let mut m = edge_client::ModelInfo {
            id: "a".into(),
            context_length: Some(65536),
            owned_by: None,
            display_name: None,
            capabilities: Default::default(),
            cia: None,
        };
        assert_eq!(describe_model(&m), "65 mil tokens de contexto");
        m.context_length = None;
        assert_eq!(describe_model(&m), "Modelo local");
    }
}
