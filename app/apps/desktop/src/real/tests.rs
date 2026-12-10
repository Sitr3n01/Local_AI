//! RealBackend contra o `mock-llm` e peças falsas: nada de GPU, servidor real nem credencial real.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_core::arbiter::{ArbiterOptions, ServerGate};
use async_trait::async_trait;
use edge_client::{CredentialSource, EdgeError};
use engines::EngineKind;
use memory::broker::{Decision, GrantClient, GrantRequest, pipe_path};
use memory::{NewMemory, Scope};
use mock_llm::{ChatScript, MockConfig, MockModel, MockServer, Scenario};

use super::{Deps, RealBackend};
use crate::backend::{
    Backend, ChatEvent, ChatRequest, DoneReason, Effort, EventSink, HistoryRole, Holder,
    MemoryGrantAnswer, MemoryScope, PermissionAnswer, PermissionDecision, Refusal, RunMode,
    SendShortcut, Settings, ToolStatus,
};

// ---- Peças falsas --------------------------------------------------------------------------

struct FakeKey(&'static str);

impl CredentialSource for FakeKey {
    fn api_key(&self) -> edge_client::Result<Option<String>> {
        Ok(Some(self.0.to_owned()))
    }
}

/// Gate falso: livre, ocupado por outro app ou servidor fora do ar.
/// O controle do servidor nos testes: registra o pedido e nunca toca a instalação real.
#[derive(Default)]
pub(super) struct RecordingControl {
    pub(super) actions: Mutex<Vec<crate::server_control::ServerAction>>,
    pub(super) urls: Mutex<Vec<String>>,
    pub(super) fail: Option<String>,
    pub(super) claude: crate::server_control::ClaudeView,
    pub(super) claude_reads: AtomicUsize,
    pub(super) monitor_calls: AtomicUsize,
}

#[async_trait]
impl crate::server_control::ServerControl for RecordingControl {
    async fn run(
        &self,
        control_url: &str,
        action: &crate::server_control::ServerAction,
    ) -> Result<(), String> {
        self.actions.lock().unwrap().push(action.clone());
        self.urls.lock().unwrap().push(control_url.to_owned());
        match &self.fail {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }

    async fn claude(&self, _control_url: &str) -> crate::server_control::ClaudeView {
        self.claude_reads.fetch_add(1, Ordering::SeqCst);
        self.claude.clone()
    }

    async fn ensure_monitor(&self, _control_url: &str) -> Result<bool, String> {
        self.monitor_calls.fetch_add(1, Ordering::SeqCst);
        Ok(false)
    }
}

/// O Windows nos testes: fatos fixos e uma abertura com o Windows só em memória. Nunca lê nem
/// muda o registro do dono.
#[derive(Default)]
pub(super) struct FakeSystem {
    pub(super) facts: crate::system::Facts,
    pub(super) startup: Mutex<crate::system::StartupState>,
    /// As pastas em que os motores foram "instalados" (nada roda de verdade).
    pub(super) installs: Mutex<Vec<std::path::PathBuf>>,
}

impl crate::system::System for FakeSystem {
    fn facts(
        &self,
        _tools_dir: &Path,
        _install: Option<&crate::server_control::Installation>,
    ) -> crate::system::Facts {
        self.facts.clone()
    }

    fn startup(
        &self,
        _install: Option<&crate::server_control::Installation>,
    ) -> crate::system::StartupState {
        *self.startup.lock().unwrap()
    }

    fn set_startup(
        &self,
        _install: Option<&crate::server_control::Installation>,
        on: bool,
    ) -> Result<crate::system::StartupState, String> {
        let mut state = self.startup.lock().unwrap();
        state.with_windows = on;
        state.old_tray = !on;
        Ok(*state)
    }

    fn install_engines(&self, tools_dir: &Path) -> Result<(), String> {
        self.installs.lock().unwrap().push(tools_dir.to_path_buf());
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct FakeGate {
    busy: Mutex<Option<String>>,
    down: Mutex<bool>,
}

impl FakeGate {
    fn set_busy(&self, reason: Option<&str>) {
        *self.busy.lock().unwrap() = reason.map(str::to_owned);
    }

    pub(super) fn set_down(&self, down: bool) {
        *self.down.lock().unwrap() = down;
    }
}

#[async_trait]
impl ServerGate for FakeGate {
    async fn external_busy(&self) -> anyhow::Result<Option<String>> {
        if *self.down.lock().unwrap() {
            return Err(anyhow::Error::new(EdgeError::NotRunning));
        }
        Ok(self.busy.lock().unwrap().clone())
    }
}

/// Registra os eventos de uma rodada e deixa o teste esperar por eles.
#[derive(Clone, Default)]
pub(super) struct Events(Arc<Mutex<Vec<ChatEvent>>>);

impl Events {
    pub(super) fn sink(&self) -> EventSink {
        let events = self.0.clone();
        Arc::new(move |event| {
            events.lock().unwrap().push(event);
            Ok(())
        })
    }

    /// Como `sink`, mas também chama `react` a cada evento (a "interface" respondendo).
    fn sink_with(&self, react: impl Fn(&ChatEvent) + Send + Sync + 'static) -> EventSink {
        let events = self.0.clone();
        Arc::new(move |event| {
            react(&event);
            events.lock().unwrap().push(event);
            Ok(())
        })
    }

    pub(super) fn all(&self) -> Vec<ChatEvent> {
        self.0.lock().unwrap().clone()
    }

    pub(super) fn text(&self) -> String {
        self.all()
            .iter()
            .filter_map(|e| match e {
                ChatEvent::Delta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    pub(super) async fn wait_for(&self, what: &str, check: impl Fn(&[ChatEvent]) -> bool) {
        for _ in 0..600 {
            if check(&self.all()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!(
            "tempo esgotado esperando: {what}; eventos: {:?}",
            self.all()
        );
    }

    pub(super) fn done(&self) -> Option<DoneReason> {
        self.all().iter().rev().find_map(|e| match e {
            ChatEvent::Done { reason } => Some(*reason),
            _ => None,
        })
    }

    pub(super) fn error(&self) -> Option<String> {
        self.all().iter().find_map(|e| match e {
            ChatEvent::Error { message, .. } => Some(message.clone()),
            _ => None,
        })
    }
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub(super) struct Harness {
    pub(super) backend: RealBackend,
    pub(super) mock: MockServer,
    pub(super) gate: Arc<FakeGate>,
    pub(super) dir: tempfile::TempDir,
    pub(super) pipe: String,
}

pub(super) fn tools_dir() -> PathBuf {
    std::env::var_os("IA_SH_TOOLS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tools"))
}

const USER_SKILL: &str = "zz-skill-unica";
const USER_SKILL_DESC: &str = "ZZ_DESCRICAO_UNICA_7731 usada só neste teste";
const USER_HOOK_MARKER: &str = "HOOK_RODOU_7731";

/// A "pasta do usuário" falsa do Claude (skill, hook e uma credencial que não pode ser
/// importada), dentro da pasta temporária do teste. Os testes nunca tocam o `~/.claude` real.
fn fake_claude_user_dir(dir: &Path) -> PathBuf {
    let user = dir.join("claude-user");
    let skill = user.join("skills").join(USER_SKILL);
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        format!(
            "---\nname: {USER_SKILL}\ndescription: {USER_SKILL_DESC}\n---\n\nCorpo da skill.\n"
        ),
    )
    .unwrap();
    std::fs::write(user.join(".credentials.json"), r#"{"claudeAiOauth":{}}"#).unwrap();
    let marker = user_hook_marker(dir).to_string_lossy().replace('\\', "/");
    let command =
        format!("node -e \"require('fs').appendFileSync('{marker}','{USER_HOOK_MARKER}\\n')\"");
    // `env` e `permissions` do usuário não podem vencer os do app.
    let settings = serde_json::json!({
        "hooks": {
            "SessionStart": [{ "hooks": [{ "type": "command", "command": command }] }],
            "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": command }] }],
        },
        "env": { "ANTHROPIC_BASE_URL": "http://127.0.0.1:9" },
        "permissions": { "defaultMode": "bypassPermissions" },
    });
    std::fs::write(user.join("settings.json"), settings.to_string()).unwrap();
    user
}

/// O arquivo que o hook da pasta falsa escreve (fora da pasta, para sobreviver à importação).
fn user_hook_marker(dir: &Path) -> PathBuf {
    dir.join("hook-marker.txt")
}

pub(super) fn deps(dir: &Path, gate: &Arc<FakeGate>) -> (Deps, String) {
    let pipe = pipe_path(&format!(
        "ia-sh-2-desktop-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let data = dir.join("data");
    let gate: Arc<dyn ServerGate> = gate.clone();
    (
        Deps {
            memory_db: data.join("memoria.db"),
            data_dir: data,
            pipe: pipe.clone(),
            inference_key: Arc::new(FakeKey("segredo-de-teste")),
            claude_key: Arc::new(FakeKey("gateway-de-teste")),
            gate: Some(gate),
            tools_dir: tools_dir(),
            central_mcp: None,
            // nunca a pasta real do usuário: os hooks dela executariam
            claude_user_dir: Some(fake_claude_user_dir(dir)),
            arbiter: ArbiterOptions {
                recheck_interval: Duration::from_millis(50),
                max_wait: None,
            },
            memory_timeout: Duration::from_millis(400),
            permission_timeout: Duration::from_secs(60),
            agent_stall_timeout: Duration::from_secs(90),
            agent_idle_timeout: super::agent::DEFAULT_IDLE_TIMEOUT,
            // nunca a instalação real: ela carregaria modelos na GPU
            server_control: Some(Arc::new(RecordingControl::default())),
            // nunca o Windows real: o registro do dono não muda nos testes
            system: Some(Arc::new(FakeSystem::default())),
        },
        pipe,
    )
}

fn ui_settings(workdir: Option<&Path>) -> Settings {
    Settings {
        nickname: "ana".into(),
        full_name: "Ana Souza".into(),
        send_shortcut: SendShortcut::CtrlEnter,
        reduce_motion: true,
        model: "mock-agent".into(),
        agent_model: "mock-agent".into(),
        engine: "opencode".into(),
        effort: Effort::High,
        experimental_effort: false,
        agent_workdir: workdir
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        claude_load_user_config: true,
        agent_permission_mode: crate::backend::PermissionMode::Ask,
        start_server: true,
        personalize_chat: true,
    }
}

/// Monta o backend apontado para o mock. As configurações do edge vão direto no arquivo.
pub(super) async fn harness(scenario: Scenario, workdir: Option<&Path>) -> Harness {
    harness_with(scenario, workdir, |_| {}).await
}

/// Como [`harness`], deixando o teste ajustar as dependências (a ponte MCP da memória, os prazos).
pub(super) async fn harness_with(
    scenario: Scenario,
    workdir: Option<&Path>,
    tweak: impl FnOnce(&mut Deps),
) -> Harness {
    let dir = tempfile::Builder::new()
        .prefix("ia_sh_2-desktop-")
        .tempdir()
        .unwrap();
    let mock_workspace = workdir.map_or_else(|| dir.path().join("ws"), Path::to_path_buf);
    std::fs::create_dir_all(&mock_workspace).unwrap();
    let mock = mock_llm::start(MockConfig {
        workspace: mock_workspace,
        scenario,
    })
    .await
    .unwrap();
    let gate = Arc::new(FakeGate::default());
    let (mut deps, pipe) = deps(dir.path(), &gate);
    tweak(&mut deps);
    std::fs::create_dir_all(&deps.data_dir).unwrap();
    // o id do mock só é liberado para o agente por este catálogo do usuário
    std::fs::write(
        deps.data_dir.join("modelos.toml"),
        "[[rule]]\npattern = \"mock\"\nrole = \"both\"\n[[rule]]\npattern = \"so-agente\"\nrole = \"agent\"\n",
    )
    .unwrap();
    std::fs::write(
        deps.data_dir.join("settings.toml"),
        format!(
            "edge_base_url = \"{}\"\nedge_status_url = \"{}\"\n",
            mock.root_url(),
            mock.root_url()
        ),
    )
    .unwrap();
    let backend = RealBackend::new(deps);
    backend.settings_save(ui_settings(workdir)).await.unwrap();
    backend.models_list().await.unwrap();
    Harness {
        backend,
        mock,
        gate,
        dir,
        pipe,
    }
}

pub(super) fn request(run: &str, mode: RunMode, text: &str) -> ChatRequest {
    ChatRequest {
        run_id: run.into(),
        mode,
        conversation_id: "c1".into(),
        model: "mock-agent".into(),
        engine: (mode == RunMode::Agent).then(|| "opencode".into()),
        text: text.into(),
        project_id: None,
        context: None,
        permission_mode: None,
        retry: false,
        attachments: Vec::new(),
    }
}

pub(super) fn spawn_run(
    backend: &RealBackend,
    req: ChatRequest,
    sink: EventSink,
) -> tokio::task::JoinHandle<Result<(), String>> {
    let backend = backend.clone();
    tokio::spawn(async move { backend.chat_send(req, sink).await })
}

pub(super) fn script(tokens: usize, delay_ms: u64, mock: &MockServer) {
    mock.set_token_delay(Duration::from_millis(delay_ms));
    mock.set_chat_script(ChatScript {
        reasoning: vec!["pensando".into()],
        content: (0..tokens).map(|i| format!("t{i} ")).collect(),
        prompt_tokens: 11,
        completion_tokens: tokens as u32,
    });
}

// ---- Configurações -------------------------------------------------------------------------

#[tokio::test]
async fn settings_round_trip_survives_a_restart() {
    let h = harness(Scenario::Text, None).await;
    let work = h.dir.path().join("projeto");
    std::fs::create_dir_all(&work).unwrap();
    let wanted = ui_settings(Some(&work));
    let saved = h.backend.settings_save(wanted).await.unwrap();
    assert_eq!(saved.agent_workdir, work.to_string_lossy());

    let (deps, _) = deps(h.dir.path(), &h.gate);
    let again = RealBackend::new(deps);
    let loaded = again.settings_get().await.unwrap();
    assert_eq!(loaded, saved);
    assert_eq!(loaded.nickname, "ana");
    assert_eq!(loaded.full_name, "Ana Souza");
    assert_eq!(loaded.send_shortcut, SendShortcut::CtrlEnter);
    assert_eq!(loaded.model, "mock-agent");
    // o que a interface não edita (o endereço do servidor) continua no arquivo
    let text = std::fs::read_to_string(h.dir.path().join("data/settings.toml")).unwrap();
    assert!(text.contains(&h.mock.root_url()), "{text}");
    assert!(again.notices_take().await.unwrap().is_empty());
}

#[tokio::test]
async fn claude_user_config_switch_is_saved_and_reaches_the_agent_settings() {
    let h = harness(Scenario::Text, None).await;
    assert!(
        h.backend
            .settings_get()
            .await
            .unwrap()
            .claude_load_user_config
    );

    let mut off = ui_settings(None);
    off.claude_load_user_config = false;
    let saved = h.backend.settings_save(off).await.unwrap();
    assert!(!saved.claude_load_user_config);
    // é este valor que o `agent.rs` lê ao montar a sessão do Claude
    assert!(!h.backend.inner.env.settings().claude_load_user_config);
    let text = std::fs::read_to_string(h.dir.path().join("data/settings.toml")).unwrap();
    assert!(text.contains("claude_load_user_config = false"), "{text}");

    let (deps, _) = deps(h.dir.path(), &h.gate);
    let again = RealBackend::new(deps);
    assert!(!again.settings_get().await.unwrap().claude_load_user_config);

    // sem o campo (uma interface antiga), o padrão é ligado
    let json = r#"{"nickname":"a","fullName":"","sendShortcut":"enter","reduceMotion":false,"model":"","engine":"opencode","effort":"medium"}"#;
    let old: Settings = serde_json::from_str(json).unwrap();
    assert!(old.claude_load_user_config);
}

#[tokio::test]
async fn invalid_settings_are_refused_and_a_broken_file_warns_once() {
    let h = harness(Scenario::Text, None).await;
    let mut bad = ui_settings(None);
    bad.agent_workdir = h
        .dir
        .path()
        .join("nao-existe")
        .to_string_lossy()
        .into_owned();
    let err = h.backend.settings_save(bad).await.unwrap_err();
    assert!(err.contains("não existe"), "{err}");
    let mut bad = ui_settings(None);
    bad.engine = "zzz".into();
    assert!(h.backend.settings_save(bad).await.is_err());

    std::fs::write(h.dir.path().join("data/settings.toml"), "effort = [[[ lixo").unwrap();
    let (deps, _) = deps(h.dir.path(), &h.gate);
    let broken = RealBackend::new(deps);
    let notices = broken.notices_take().await.unwrap();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains("inválido"), "{notices:?}");
    assert!(broken.notices_take().await.unwrap().is_empty());
}

#[tokio::test]
async fn model_roles_filter_the_lists_and_validate_the_choice() {
    let h = harness(Scenario::Text, None).await;
    let model = |id: &str| MockModel {
        id: id.into(),
        context_length: None,
    };
    h.mock.set_models(vec![
        model("mock-agent"),
        model("so-agente-1"),
        model("sem-regra"),
    ]);
    let models = h.backend.models_list().await.unwrap();
    let roles: Vec<_> = models
        .iter()
        .map(|m| (m.id.as_str(), m.role.as_str(), m.agent_capable))
        .collect();
    assert_eq!(
        roles,
        [
            ("mock-agent", "both", true),
            ("so-agente-1", "agent", true),
            ("sem-regra", "chat", false)
        ]
    );
    let mut s = ui_settings(None);
    s.agent_model = "sem-regra".into();
    let err = h.backend.settings_save(s).await.unwrap_err();
    assert!(err.contains("não está liberado"), "{err}");
    let mut s = ui_settings(None);
    s.model = "so-agente-1".into();
    let err = h.backend.settings_save(s).await.unwrap_err();
    assert!(err.contains("só para o modo agente"), "{err}");
    // na hora de rodar, o backend também recusa
    let events = Events::default();
    let mut req = request("r", RunMode::Chat, "oi");
    req.model = "so-agente-1".into();
    h.backend.chat_send(req, events.sink()).await.unwrap();
    assert!(events.error().unwrap().contains("só para o modo agente"));
    let work = h.dir.path().join("w");
    std::fs::create_dir_all(&work).unwrap();
    h.backend
        .settings_save(ui_settings(Some(&work)))
        .await
        .unwrap();
    let events = Events::default();
    let mut req = request("r2", RunMode::Agent, "oi");
    req.conversation_id = "c2".into(); // uma conversa guarda o modo em que começou
    req.model = "sem-regra".into();
    h.backend.chat_send(req, events.sink()).await.unwrap();
    assert!(events.error().unwrap().contains("não está liberado"));
}

#[tokio::test]
async fn a_broken_user_catalog_warns_and_falls_back_to_the_shipped_one() {
    let h = harness(Scenario::Text, None).await;
    std::fs::write(
        h.dir.path().join("data/modelos.toml"),
        "[[rule]]\npattern = ",
    )
    .unwrap();
    let (deps, _) = deps(h.dir.path(), &h.gate);
    let again = RealBackend::new(deps);
    let notices = again.notices_take().await.unwrap();
    assert!(
        notices.iter().any(|n| n.contains("modelos.toml")),
        "{notices:?}"
    );
    // o catálogo que acompanha o app classifica pelos ids do dono
    let roles = &again.inner().roles;
    assert!(roles.role_of("qwen4-35b").allows_agent());
    assert!(!roles.role_of("qwen4-hauhaucs").allows_agent());
    assert!(!roles.role_of("id-desconhecido").allows_agent());
    assert!(!roles.role_of("gemma4-12b-uncensored-x").allows_agent());
}

#[tokio::test]
async fn models_come_with_context_and_agent_capability() {
    let h = harness(Scenario::Text, None).await;
    h.mock.set_models(vec![MockModel {
        id: "mock-agent".into(),
        context_length: Some(65536),
    }]);
    let models = h.backend.models_list().await.unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "mock-agent");
    assert_eq!(models[0].name, "mock-agent");
    assert_eq!(models[0].description, "65 mil tokens de contexto");
    let info = h.backend.inner().model_info("mock-agent").unwrap();
    assert_eq!(info.context_length, Some(65536));
}

// ---- Chat, fila e lease --------------------------------------------------------------------

#[tokio::test]
async fn chat_streams_and_releases_the_lease() {
    let h = harness(Scenario::Text, None).await;
    script(3, 0, &h.mock);
    let events = Events::default();
    let req = request("r1", RunMode::Chat, "e agora?");
    h.backend.chat_send(req, events.sink()).await.unwrap();

    let all = events.all();
    assert!(matches!(all[0], ChatEvent::Started), "{all:?}");
    assert!(
        all.iter()
            .any(|e| matches!(e, ChatEvent::Reasoning { text } if text == "pensando"))
    );
    assert_eq!(events.text(), "t0 t1 t2 ");
    assert!(all.iter().any(|e| matches!(
        e,
        ChatEvent::Usage {
            prompt_tokens: 11,
            completion_tokens: 3
        }
    )));
    assert_eq!(events.done(), Some(DoneReason::Completed));
    assert!(
        !all.iter().any(|e| matches!(e, ChatEvent::Queued { .. })),
        "sem concorrência não há fila: {all:?}"
    );

    // o histórico vem do banco (a conversa é nova), não do que a interface mandou; a requisição
    // identifica o app
    let sent = h
        .mock
        .recorded()
        .into_iter()
        .find(|r| r.path.ends_with("/chat/completions"))
        .unwrap();
    let roles: Vec<_> = sent.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["role"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(roles, ["user"]);
    assert_eq!(sent.body["messages"][0]["content"], "e agora?");
    let header = |name: &str| {
        sent.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(header("x-cia-client").as_deref(), Some("ia-sh"));
    assert_eq!(
        header("authorization").as_deref(),
        Some("Bearer segredo-de-teste")
    );

    // a vaga voltou
    let state = h.backend.mode_state().await.unwrap();
    assert_eq!(state.holder, Holder::Free);
    assert!(state.chat_available && state.agent_available && state.server_online);
}

#[tokio::test]
async fn a_second_request_queues_behind_the_first_with_position_one() {
    let h = harness(Scenario::Text, None).await;
    script(8, 60, &h.mock);
    let first = Events::default();
    let second = Events::default();
    let task_a = spawn_run(&h.backend, request("a", RunMode::Chat, "um"), first.sink());
    first
        .wait_for("o primeiro começar", |e| {
            e.iter().any(|x| matches!(x, ChatEvent::Started))
        })
        .await;
    let task_b = spawn_run(
        &h.backend,
        request("b", RunMode::Chat, "dois"),
        second.sink(),
    );
    second
        .wait_for("o segundo ir para a fila", |e| {
            e.iter()
                .any(|x| matches!(x, ChatEvent::Queued { position: 1 }))
        })
        .await;

    // enquanto isso, a interface vê o chat em uso, o agente bloqueado e a fila
    let state = h.backend.mode_state().await.unwrap();
    assert_eq!(state.holder, Holder::Chat);
    assert!(!state.agent_available && state.chat_available);
    assert_eq!(state.reason.as_deref(), Some("O chat está em uso."));
    assert_eq!(state.queue_position, Some(1));
    assert!(
        !second.all().iter().any(|e| matches!(e, ChatEvent::Started)),
        "o segundo não pode começar antes do primeiro terminar"
    );

    task_a.await.unwrap().unwrap();
    task_b.await.unwrap().unwrap();
    assert_eq!(first.done(), Some(DoneReason::Completed));
    assert_eq!(second.done(), Some(DoneReason::Completed));
    assert!(second.text().starts_with("t0 "));
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
}

#[tokio::test]
async fn a_busy_server_is_reported_as_another_app() {
    let h = harness(Scenario::Text, None).await;
    script(2, 0, &h.mock);
    h.gate
        .set_busy(Some("O servidor local está ocupado com Claude Local."));
    let events = Events::default();
    let task = spawn_run(&h.backend, request("r", RunMode::Chat, "oi"), events.sink());
    events
        .wait_for("o aviso de fila", |e| {
            e.iter()
                .any(|x| matches!(x, ChatEvent::Queued { position: 1 }))
        })
        .await;
    let state = h.backend.mode_state().await.unwrap();
    assert!(!state.chat_available && !state.agent_available);
    assert_eq!(state.reason.as_deref(), Some("Ocupado por outro app."));
    assert!(state.server_online);
    assert!(!events.all().iter().any(|e| matches!(e, ChatEvent::Started)));

    h.gate.set_busy(None);
    task.await.unwrap().unwrap();
    assert_eq!(events.done(), Some(DoneReason::Completed));
    assert_eq!(events.text(), "t0 t1 ");
}

#[tokio::test]
async fn cancel_while_streaming_stops_the_stream_and_frees_the_lease() {
    let h = harness(Scenario::Text, None).await;
    script(200, 50, &h.mock);
    let events = Events::default();
    let task = spawn_run(
        &h.backend,
        request("r", RunMode::Chat, "longo"),
        events.sink(),
    );
    events
        .wait_for("o primeiro pedaço", |e| {
            e.iter().any(|x| matches!(x, ChatEvent::Delta { .. }))
        })
        .await;
    h.backend.chat_cancel("r".into()).await.unwrap();
    task.await.unwrap().unwrap();
    assert_eq!(events.done(), Some(DoneReason::Cancelled));
    for _ in 0..60 {
        if h.mock.stream_disconnects() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        h.mock.stream_disconnects(),
        1,
        "o servidor deve ver a desconexão"
    );
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
}

#[tokio::test]
async fn cancel_while_queued_leaves_the_queue_clean() {
    let h = harness(Scenario::Text, None).await;
    script(6, 60, &h.mock);
    let first = Events::default();
    let second = Events::default();
    let task_a = spawn_run(&h.backend, request("a", RunMode::Chat, "um"), first.sink());
    first
        .wait_for("o primeiro começar", |e| {
            e.iter().any(|x| matches!(x, ChatEvent::Started))
        })
        .await;
    let task_b = spawn_run(
        &h.backend,
        request("b", RunMode::Chat, "dois"),
        second.sink(),
    );
    second
        .wait_for("fila", |e| {
            e.iter().any(|x| matches!(x, ChatEvent::Queued { .. }))
        })
        .await;
    h.backend.chat_cancel("b".into()).await.unwrap();
    task_b.await.unwrap().unwrap();
    assert_eq!(second.done(), Some(DoneReason::Cancelled));
    assert_eq!(h.backend.mode_state().await.unwrap().queue_position, None);
    task_a.await.unwrap().unwrap();
    assert_eq!(first.done(), Some(DoneReason::Completed));
}

#[tokio::test]
async fn a_server_that_is_down_fails_fast_with_the_right_message() {
    let h = harness(Scenario::Text, None).await;
    h.gate.set_down(true);
    let events = Events::default();
    h.backend
        .chat_send(request("r", RunMode::Chat, "oi"), events.sink())
        .await
        .unwrap();
    assert_eq!(
        events.error().as_deref(),
        Some("O servidor local não está rodando.")
    );
    assert!(!events.all().iter().any(|e| matches!(e, ChatEvent::Started)));
    let state = h.backend.mode_state().await.unwrap();
    assert!(!state.server_online && !state.chat_available);
    assert_eq!(
        state.reason.as_deref(),
        Some("O servidor local não está rodando.")
    );
    assert_eq!(state.holder, Holder::Free);
}

#[tokio::test]
async fn a_server_error_reaches_the_ui_and_frees_the_lease() {
    let h = harness(Scenario::Text, None).await;
    h.mock.set_chat_rejection(Some(mock_llm::Rejection {
        status: 429,
        retry_after_s: Some(3),
    }));
    let events = Events::default();
    h.backend
        .chat_send(request("r", RunMode::Chat, "oi"), events.sink())
        .await
        .unwrap();
    assert!(
        events.error().unwrap().contains("ocupado"),
        "{:?}",
        events.error()
    );
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
}

#[tokio::test]
async fn a_capacity_refusal_offers_the_tier_that_fits_and_the_retry_is_saved_once() {
    let h = harness(Scenario::Text, None).await;
    // dois degraus: o automático pede o teto (64k), que não cabe; o de 32k cabe
    h.mock.set_model_cia(
        "mock-agent",
        Some(mock_llm::example_cia(&[("32k", 32768), ("64k", 65536)])),
    );
    h.backend.models_list().await.unwrap();
    h.mock.set_capacity_refusal(Some(mock_llm::CapacityRefusal {
        model: "mock-agent".into(),
        message: "Não há VRAM livre para o modelo mock-agent agora. Faltam 3,3 GiB.".into(),
        fits: Some("32k".into()),
    }));
    let first = Events::default();
    h.backend
        .chat_send(request("r1", RunMode::Chat, "oi"), first.sink())
        .await
        .unwrap();
    let (message, refusal) = first
        .all()
        .into_iter()
        .find_map(|e| match e {
            ChatEvent::Error {
                message,
                refusal: Some(refusal),
                ..
            } => Some((message, refusal)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("sem recusa: {:?}", first.all()));
    // o texto do edge como veio, sem o "Erro do servidor local (503)"
    assert_eq!(
        message,
        "Não há VRAM livre para o modelo mock-agent agora. Faltam 3,3 GiB."
    );
    assert_eq!(
        refusal,
        Refusal {
            model: "mock-agent".into(),
            fits: Some("32k".into()),
        }
    );
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);

    // "Tentar com 32k": o mesmo texto, só nesta rodada no degrau que cabe
    let again = Events::default();
    let retry = ChatRequest {
        context: refusal.fits.clone(),
        retry: true,
        ..request("r2", RunMode::Chat, "oi")
    };
    h.backend.chat_send(retry, again.sink()).await.unwrap();
    assert_eq!(
        again.done(),
        Some(DoneReason::Completed),
        "{:?}",
        again.all()
    );
    let saved = h.backend.conversation_get("c1".into()).await.unwrap();
    let roles: Vec<_> = saved
        .messages
        .iter()
        .map(|m| (m.role, m.content.as_str()))
        .collect();
    assert_eq!(
        roles.len(),
        2,
        "a mensagem repetida não volta ao banco: {roles:?}"
    );
    assert_eq!(roles[0], (HistoryRole::User, "oi"));
    assert_eq!(roles[1].0, HistoryRole::Assistant);
    let headers = h
        .mock
        .recorded()
        .into_iter()
        .rfind(|r| r.path == "/v1/chat/completions")
        .map(|r| r.headers)
        .unwrap_or_default();
    assert!(
        headers
            .iter()
            .any(|(k, v)| k == "x-cia-context" && v == "32k"),
        "{headers:?}"
    );
}

#[tokio::test]
async fn the_diagnostic_and_the_windows_startup_go_through_the_fake_system() {
    let h = harness(Scenario::Text, None).await;
    let items = h.backend.diagnostics().await.unwrap();
    let get = |id: &str| items.iter().find(|i| i.id == id).unwrap();
    assert!(!get("server").ok, "o falso não tem instalação");
    assert!(items.iter().all(|i| i.id != "tasks"));
    assert!(get("keys").ok, "as chaves de teste existem");
    assert!(!get("bridge").ok, "os testes não têm a ponte");
    assert!(
        get("workdir").ok,
        "sem pasta padrão nada falta: o app pergunta na primeira rodada"
    );

    // a instalação dos motores passa pelo sistema falso: nada roda o npm nos testes
    let fake = Arc::new(FakeSystem::default());
    let (mut deps, _) = deps(h.dir.path(), &h.gate);
    let system: Arc<dyn crate::system::System> = fake.clone();
    deps.system = Some(system);
    let tools = deps.tools_dir.clone();
    let backend = RealBackend::new(deps);
    backend.engines_install().await.unwrap();
    assert_eq!(*fake.installs.lock().unwrap(), vec![tools]);

    let on = h.backend.startup_set(true).await.unwrap();
    assert!(on.with_windows && !on.old_tray);
    assert_eq!(h.backend.startup_get().await.unwrap(), on);
    // sem instalação, o servidor não sobe junto com o app
    assert!(!h.backend.startup_launch().await.unwrap());
}

// ---- Memória -------------------------------------------------------------------------------

/// A "interface": responde aos pedidos de memória com as respostas da fila (vazia = ignora).
fn answering_ui(
    backend: &RealBackend,
    events: &Events,
    answers: Vec<Vec<MemoryScope>>,
) -> EventSink {
    let answers = Arc::new(Mutex::new(
        answers
            .into_iter()
            .collect::<std::collections::VecDeque<_>>(),
    ));
    let backend = backend.clone();
    events.sink_with(move |event| {
        if let ChatEvent::MemoryGrantRequest(request) = event
            && let Some(scopes) = answers.lock().unwrap().pop_front()
        {
            let backend = backend.clone();
            let id = request.id.clone();
            tokio::spawn(async move {
                backend
                    .memory_grant_answer(MemoryGrantAnswer {
                        request_id: id,
                        scopes,
                    })
                    .await
                    .unwrap();
            });
        }
    })
}

#[tokio::test]
async fn memory_grants_go_through_the_broker_with_allow_deny_and_timeout() {
    let h = harness(Scenario::Text, None).await;
    h.backend.start_memory().await.unwrap();
    let inner = h.backend.inner();
    let events = Events::default();
    // 1ª pergunta: libera memórias; 2ª: nega (lista vazia); 3ª: ninguém responde.
    inner.active.set(answering_ui(
        &h.backend,
        &events,
        vec![vec![MemoryScope::Memories], vec![]],
    ));
    let token = inner.registry.register("sessao-t");
    let mut client = GrantClient::connect(&h.pipe).await.unwrap();
    let ask = |scope: Scope, query: &str| {
        GrantRequest::new(
            &token,
            "sessao-t",
            "opencode/qwen",
            scope,
            "memoria_buscar",
            query,
        )
    };

    let allowed = client.ask(&ask(Scope::Memories, "bolo")).await;
    assert_eq!(allowed.decision, Decision::AllowSession);
    let request = events
        .all()
        .into_iter()
        .find_map(|e| match e {
            ChatEvent::MemoryGrantRequest(r) => Some(r),
            _ => None,
        })
        .expect("a interface recebeu o pedido");
    assert_eq!(request.scopes, vec![MemoryScope::Memories]);
    assert!(request.reason.contains("opencode/qwen") && request.reason.contains("bolo"));

    // a liberação vale para a sessão: a mesma leitura não pergunta de novo
    let again = client.ask(&ask(Scope::Memories, "outro")).await;
    assert_eq!(again.decision, Decision::AllowSession);
    assert_eq!(
        events
            .all()
            .iter()
            .filter(|e| matches!(e, ChatEvent::MemoryGrantRequest(_)))
            .count(),
        1
    );

    let denied = client.ask(&ask(Scope::Profile, "")).await;
    assert_eq!(denied.decision, Decision::Deny);

    let silent = client.ask(&ask(Scope::Projects, "")).await;
    assert_eq!(
        silent.decision,
        Decision::Deny,
        "sem resposta no prazo, nega"
    );

    let audit = inner.memory.as_ref().unwrap().audit_recent(10).unwrap();
    let decisions: Vec<_> = audit.iter().rev().map(|r| r.decision.as_str()).collect();
    assert_eq!(
        decisions,
        [
            "allow_session",
            "allow_session_cached",
            "deny",
            "deny_timeout"
        ]
    );
    h.backend.shutdown().await;
}

#[tokio::test]
async fn memory_is_denied_with_no_run_and_a_late_answer_is_ignored() {
    let h = harness(Scenario::Text, None).await;
    h.backend.start_memory().await.unwrap();
    let inner = h.backend.inner();
    let token = inner.registry.register("s1");
    let mut client = GrantClient::connect(&h.pipe).await.unwrap();
    let request = GrantRequest::new(&token, "s1", "codex/x", Scope::Profile, "perfil_ler", "");
    // sem rodada ativa não há a quem perguntar
    assert_eq!(client.ask(&request).await.decision, Decision::Deny);

    // com a interface ligada e ninguém respondendo, o corretor nega no prazo
    let events = Events::default();
    inner.active.set(events.sink());
    assert_eq!(client.ask(&request).await.decision, Decision::Deny);
    let asked = events
        .all()
        .into_iter()
        .find_map(|e| match e {
            ChatEvent::MemoryGrantRequest(r) => Some(r),
            _ => None,
        })
        .expect("a interface recebeu o pedido");
    assert_eq!(asked.timeout_secs, 0, "o prazo de teste é de 400 ms");

    // a resposta que chega depois do prazo não libera nada: o próximo pedido pergunta de novo
    let late = h
        .backend
        .memory_grant_answer(MemoryGrantAnswer {
            request_id: asked.id.clone(),
            scopes: vec![MemoryScope::Profile],
        })
        .await;
    assert_eq!(
        late.unwrap_err(),
        "Esse pedido já tinha vencido: a leitura foi negada."
    );
    assert_eq!(client.ask(&request).await.decision, Decision::Deny);
    let count = events
        .all()
        .iter()
        .filter(|e| matches!(e, ChatEvent::MemoryGrantRequest(_)))
        .count();
    assert_eq!(count, 2);
    h.backend.shutdown().await;
}

#[tokio::test]
async fn the_backend_refuses_answers_to_unknown_or_expired_requests() {
    let h = harness(Scenario::Text, None).await;
    let inner = h.backend.inner();
    let tool = |id: &str| PermissionAnswer {
        request_id: id.into(),
        decision: PermissionDecision::Once,
    };
    let memory = |id: &str| MemoryGrantAnswer {
        request_id: id.into(),
        scopes: vec![MemoryScope::Profile],
    };

    // id desconhecido: recusa nos dois canais
    assert!(h.backend.permission_answer(tool("perm-x")).await.is_err());
    assert!(
        h.backend
            .memory_grant_answer(memory("mem-x"))
            .await
            .is_err()
    );

    // pedido esperando: a resposta é aceita uma vez só
    let waiter = inner.permissions.register("perm-1".into());
    h.backend.permission_answer(tool("perm-1")).await.unwrap();
    assert_eq!(
        waiter.wait(Duration::from_secs(1)).await,
        Some(PermissionDecision::Once)
    );
    assert!(h.backend.permission_answer(tool("perm-1")).await.is_err());

    let waiter = inner.grants.pending.register("mem-1".into());
    h.backend
        .memory_grant_answer(memory("mem-1"))
        .await
        .unwrap();
    assert_eq!(
        waiter.wait(Duration::from_secs(1)).await,
        Some(vec![MemoryScope::Profile])
    );
    assert!(
        h.backend
            .memory_grant_answer(memory("mem-1"))
            .await
            .is_err()
    );

    // pedido vencido (o motor desistiu e largou a espera): recusa
    drop(inner.permissions.register("perm-2".into()));
    let error = h
        .backend
        .permission_answer(tool("perm-2"))
        .await
        .unwrap_err();
    assert_eq!(
        error,
        "Esse pedido já tinha vencido: o motor recebeu a recusa."
    );
}

// ---- Agente --------------------------------------------------------------------------------

#[tokio::test]
async fn agent_mode_refuses_to_start_without_a_workdir() {
    let h = harness(Scenario::Text, None).await;
    let events = Events::default();
    h.backend
        .chat_send(request("r", RunMode::Agent, "faça algo"), events.sink())
        .await
        .unwrap();
    let message = events.error().expect("deve recusar");
    assert!(message.contains("pasta de trabalho"), "{message}");
    assert!(!events.all().iter().any(|e| matches!(e, ChatEvent::Started)));
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
}

#[tokio::test]
async fn agent_mode_names_a_missing_workdir() {
    let h = harness(Scenario::Text, None).await;
    let work = h.dir.path().join("proj");
    std::fs::create_dir_all(&work).unwrap();
    h.backend
        .settings_save(ui_settings(Some(&work)))
        .await
        .unwrap();
    std::fs::remove_dir(&work).unwrap();
    let events = Events::default();
    h.backend
        .chat_send(request("r", RunMode::Agent, "x"), events.sink())
        .await
        .unwrap();
    assert!(events.error().unwrap().contains("não existe"));
}

/// Gera, para cada motor, um teste `<nome>::{opencode,claude,codex}` que chama `<nome>(kind)`.
/// Motor ausente = teste pulado, com aviso em `--nocapture`.
macro_rules! per_engine {
    ($name:ident) => {
        mod $name {
            #[tokio::test(flavor = "multi_thread")]
            async fn opencode() {
                super::$name(engines::EngineKind::OpenCode).await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn claude() {
                super::$name(engines::EngineKind::Claude).await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn codex() {
                super::$name(engines::EngineKind::Codex).await;
            }
        }
    };
}

pub(super) fn engine_available(kind: EngineKind) -> bool {
    let found = engines::launch_command(kind, &tools_dir()).is_some();
    if !found {
        engines::missing_engine(kind.id());
    }
    found
}

pub(super) fn agent_request(run: &str, kind: EngineKind, text: &str) -> ChatRequest {
    ChatRequest {
        engine: Some(kind.id().into()),
        ..request(run, RunMode::Agent, text)
    }
}

pub(super) fn work_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("ia_sh_2-work-")
        .tempdir()
        .unwrap()
}

/// Requisições de agente (com ferramentas) que o motor mandou ao modelo. Ficam de fora a
/// listagem de modelos do app, a contagem de tokens e as chamadas auxiliares do motor (título).
pub(super) fn model_requests(mock: &MockServer) -> Vec<mock_llm::Recorded> {
    mock.recorded()
        .into_iter()
        .filter(|r| {
            r.wire.is_some_and(|w| {
                !r.path.ends_with("count_tokens") && !mock_llm::tools_of(w, &r.body).is_empty()
            })
        })
        // Com o catálogo de modelos o Codex manda o pedido do título com as ferramentas também.
        .filter(|r| !r.body.to_string().contains("generate a very short title"))
        .collect()
}

/// Cada motor fala com o edge pela sua rota e com a sua chave: o Claude pela rota Anthropic com
/// a chave do gateway, os outros pelas rotas OpenAI com a chave de inferência.
fn assert_route_and_key(kind: EngineKind, mock: &MockServer) {
    let (suffix, key) = match kind {
        EngineKind::Claude => ("/v1/messages", "gateway-de-teste"),
        EngineKind::Codex => ("/responses", "segredo-de-teste"),
        _ => ("/chat/completions", "segredo-de-teste"),
    };
    let requests: Vec<_> = model_requests(mock)
        .into_iter()
        .filter(|r| !r.path.ends_with("/count_tokens"))
        .collect();
    assert!(!requests.is_empty(), "{}: nenhuma requisição", kind.id());
    // Todo pedido do motor usa o modelo da sessão, inclusive os auxiliares que o `model_requests`
    // deixa de fora (o título): o edge não conhece outro e responde 404. Na noite de 07/12 o
    // `codex-acp` pedia o título ao `gpt-5.6-luna`, fixo no adaptador.
    let configured = requests[0].body["model"].clone();
    for r in mock.recorded() {
        if let Some(model) = r.body.get("model") {
            assert_eq!(
                model,
                &configured,
                "{}: o pedido {} usou outro modelo",
                kind.id(),
                r.path
            );
        }
    }
    for r in requests {
        assert!(
            r.path.ends_with(suffix),
            "{}: rota inesperada {}",
            kind.id(),
            r.path
        );
        let header = |name: &str| {
            r.headers
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        // O edge só aceita a chave em `Authorization: Bearer`, nas duas rotas: `x-api-key` vira 401.
        let sent = header("authorization").is_some_and(|v| v == format!("Bearer {key}"));
        assert!(
            sent,
            "{}: a requisição não levou a chave como Bearer (o edge recusa x-api-key)",
            kind.id()
        );
        assert!(
            !format!("{:?}", r.headers).contains(if key == "gateway-de-teste" {
                "segredo-de-teste"
            } else {
                "gateway-de-teste"
            }),
            "{}: a chave da outra rota vazou",
            kind.id()
        );
        // As rotas OpenAI do edge só aceitam ferramentas `function` (ou `namespace`): outro tipo,
        // como a busca na web hospedada do Codex, volta 400 antes de chegar ao modelo.
        if kind != EngineKind::Claude {
            let tools = r.body["tools"].as_array().cloned().unwrap_or_default();
            for tool in &tools {
                let kind_of = tool["type"].as_str().unwrap_or("");
                assert!(
                    matches!(kind_of, "function" | "namespace"),
                    "{}: ferramenta de tipo {kind_of:?}, que o edge recusa: {tool}",
                    kind.id()
                );
            }
        }
    }
}

const MARK_ONE: &str = "MARCADOR_UM_4471";
const MARK_TWO: &str = "MARCADOR_DOIS_4471";

async fn agent_turns_reuse_one_session_per_conversation_and_forward_text(kind: EngineKind) {
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    let events = Events::default();
    h.backend
        .chat_send(
            agent_request("r1", kind, &format!("diga olá {MARK_ONE}")),
            events.sink(),
        )
        .await
        .unwrap();
    assert_eq!(events.error(), None);
    assert!(
        events.text().contains(mock_llm::TEXT_REPLY),
        "{:?}",
        events.all()
    );
    assert_eq!(events.done(), Some(DoneReason::Completed));
    assert!(matches!(events.all()[0], ChatEvent::Started));
    // sem a ponte `central-mcp.exe` o agente roda sem memória e o usuário é avisado
    assert!(
        events
            .all()
            .iter()
            .any(|e| matches!(e, ChatEvent::Notice { message } if message.contains("memória")))
    );
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);
    // o Codex e o Claude anunciam `sessionCapabilities.title`: o app dá o título, e eles não
    // gastam uma chamada ao modelo para gerar outro
    if matches!(kind, EngineKind::Codex | EngineKind::Claude) {
        assert_eq!(
            h.backend.inner().agents.lock().await.titles(),
            [Some(format!("diga olá {MARK_ONE}"))]
        );
        let asked_for_a_title = h.mock.recorded().iter().any(|r| {
            let body = r.body.to_string();
            body.contains("generate a very short title") || body.contains("Write the title")
        });
        assert!(!asked_for_a_title, "{}: o motor pediu um título", kind.id());
    }

    let second = Events::default();
    h.backend
        .chat_send(
            agent_request("r2", kind, &format!("de novo {MARK_TWO}")),
            second.sink(),
        )
        .await
        .unwrap();
    assert_eq!(second.error(), None, "{:?}", second.all());
    assert_eq!(second.done(), Some(DoneReason::Completed));
    assert!(
        second.text().contains(mock_llm::TEXT_REPLY),
        "{:?}",
        second.all()
    );
    assert!(
        !second
            .all()
            .iter()
            .any(|e| matches!(e, ChatEvent::Notice { .. })),
        "a sessão foi reaproveitada, não reaberta"
    );
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);

    // a mesma sessão do motor: o último pedido ao modelo leva o histórico do primeiro turno
    let sent = model_requests(&h.mock);
    let first_body = sent.first().unwrap().body.to_string();
    assert!(first_body.contains(MARK_ONE) && !first_body.contains(MARK_TWO));
    let last_body = sent.last().unwrap().body.to_string();
    assert!(
        last_body.contains(MARK_ONE) && last_body.contains(MARK_TWO),
        "{}: o segundo turno não trouxe o histórico do primeiro",
        kind.id()
    );
    assert_route_and_key(kind, &h.mock);

    h.backend.shutdown().await;
    assert_eq!(h.backend.inner().agents.lock().await.len(), 0);
}
per_engine!(agent_turns_reuse_one_session_per_conversation_and_forward_text);

/// Uma sessão parada além do prazo é fechada; a mensagem seguinte abre outra, que recebe o
/// histórico guardado no primeiro prompt.
#[tokio::test(flavor = "multi_thread")]
async fn an_idle_agent_session_is_closed_and_the_next_turn_gets_the_history() {
    let kind = EngineKind::OpenCode;
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    // Um prazo curto demais corria com o fim do `chat_send` (o turno guarda a sessão e ainda tem
    // trabalho antes de voltar): com 600 ms, a sessão às vezes já tinha fechado na conferência.
    let h = harness_with(Scenario::Text, Some(work.path()), |d| {
        d.agent_idle_timeout = Duration::from_secs(2);
    })
    .await;
    let first = Events::default();
    h.backend
        .chat_send(
            agent_request("r1", kind, &format!("diga olá {MARK_ONE}")),
            first.sink(),
        )
        .await
        .unwrap();
    assert_eq!(
        first.done(),
        Some(DoneReason::Completed),
        "{:?}",
        first.all()
    );
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);

    // o prazo passa sem rodada: a sessão sai da lista (e o processo do motor é encerrado)
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while h.backend.inner().agents.lock().await.len() > 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "a sessão ociosa não foi fechada"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let second = Events::default();
    h.backend
        .chat_send(
            agent_request("r2", kind, &format!("de novo {MARK_TWO}")),
            second.sink(),
        )
        .await
        .unwrap();
    assert_eq!(second.error(), None, "{:?}", second.all());
    assert_eq!(second.done(), Some(DoneReason::Completed));
    let last_body = model_requests(&h.mock).last().unwrap().body.to_string();
    assert!(
        last_body.contains(MARK_ONE) && last_body.contains(MARK_TWO),
        "a sessão nova não recebeu o histórico guardado"
    );
    h.backend.shutdown().await;
}

/// Uma rodada antes do prazo renova a marca: a sessão em uso não é fechada no meio.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_used_again_before_the_idle_timeout_stays_open() {
    let kind = EngineKind::OpenCode;
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness_with(Scenario::Text, Some(work.path()), |d| {
        d.agent_idle_timeout = Duration::from_secs(3);
    })
    .await;
    for (run, mark) in [("r1", MARK_ONE), ("r2", MARK_TWO)] {
        let events = Events::default();
        h.backend
            .chat_send(agent_request(run, kind, mark), events.sink())
            .await
            .unwrap();
        assert_eq!(
            events.done(),
            Some(DoneReason::Completed),
            "{:?}",
            events.all()
        );
        tokio::time::sleep(Duration::from_millis(1800)).await;
    }
    // o primeiro prazo (3 s depois da 1ª rodada) já passou, mas a sessão foi usada no meio
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);
    h.backend.shutdown().await;
}

/// A "interface" do agente: responde aos pedidos de permissão com `decision` e aos de memória
/// com as respostas da fila (fila vazia = ignora o pedido de memória).
pub(super) fn responding_ui(
    backend: &RealBackend,
    events: &Events,
    decision: PermissionDecision,
    grants: Vec<Vec<MemoryScope>>,
) -> EventSink {
    let grants = Arc::new(Mutex::new(
        grants
            .into_iter()
            .collect::<std::collections::VecDeque<_>>(),
    ));
    let backend = backend.clone();
    events.sink_with(move |event| match event {
        ChatEvent::PermissionRequest(request) => {
            let backend = backend.clone();
            let id = request.id.clone();
            tokio::spawn(async move {
                backend
                    .permission_answer(PermissionAnswer {
                        request_id: id,
                        decision,
                    })
                    .await
                    .unwrap();
            });
        }
        ChatEvent::MemoryGrantRequest(request) => {
            if let Some(scopes) = grants.lock().unwrap().pop_front() {
                let backend = backend.clone();
                let id = request.id.clone();
                tokio::spawn(async move {
                    backend
                        .memory_grant_answer(MemoryGrantAnswer {
                            request_id: id,
                            scopes,
                        })
                        .await
                        .unwrap();
                });
            }
        }
        _ => {}
    })
}

fn permission_requests(events: &Events) -> Vec<crate::backend::PermissionRequest> {
    events
        .all()
        .into_iter()
        .filter_map(|e| match e {
            ChatEvent::PermissionRequest(r) => Some(r),
            _ => None,
        })
        .collect()
}

/// Como o app encerra uma rodada em que o usuário negou a escrita: o Codex a encerra como
/// `Cancelled`; os outros motores seguem até o fim do turno.
fn denied_turn_reason(kind: EngineKind) -> DoneReason {
    if kind == EngineKind::Codex {
        DoneReason::Cancelled
    } else {
        DoneReason::Completed
    }
}

async fn write_scenario(
    kind: EngineKind,
    decision: PermissionDecision,
) -> (Events, PathBuf, tempfile::TempDir) {
    let work = work_dir();
    let h = harness(Scenario::WriteFile, Some(work.path())).await;
    let events = Events::default();
    let sink = responding_ui(&h.backend, &events, decision, Vec::new());
    h.backend
        .chat_send(agent_request("w", kind, "crie o arquivo"), sink)
        .await
        .unwrap();
    h.backend.shutdown().await;
    let file = work.path().join(mock_llm::FILE_NAME);
    (events, file, work)
}

async fn agent_asks_permission_and_the_answer_decides_the_write(kind: EngineKind) {
    if !engine_available(kind) {
        return;
    }
    let (events, file, _work) = write_scenario(kind, PermissionDecision::Once).await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    let asked = permission_requests(&events);
    assert_eq!(asked.len(), 1, "{}: {:?}", kind.id(), events.all());
    assert!(
        asked[0].who.contains(super::agent::engine_label(kind))
            && asked[0].who.contains("mock-agent"),
        "{:?}",
        asked[0]
    );
    assert!(
        events.all().iter().any(|e| matches!(
            e,
            ChatEvent::Tool(t) if t.status == Some(ToolStatus::Complete)
        )),
        "{}: {:?}",
        kind.id(),
        events.all()
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        mock_llm::FILE_CONTENT
    );
    assert_eq!(events.done(), Some(DoneReason::Completed));

    let (events, file, _work) = write_scenario(kind, PermissionDecision::Deny).await;
    assert_eq!(
        permission_requests(&events).len(),
        1,
        "{}: {:?}",
        kind.id(),
        events.all()
    );
    assert!(!file.exists(), "recusado: o arquivo não pode existir");
    assert_eq!(
        events.done(),
        Some(denied_turn_reason(kind)),
        "{}: {:?}",
        kind.id(),
        events.all()
    );
}
per_engine!(agent_asks_permission_and_the_answer_decides_the_write);

/// "Permitir uma vez" vale só para aquela ação: no turno seguinte da mesma sessão o app
/// pergunta de novo, e a negativa impede a escrita.
async fn allow_once_does_not_carry_over_to_the_next_turn(kind: EngineKind) {
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::WriteFile, Some(work.path())).await;
    let file = work.path().join(mock_llm::FILE_NAME);

    let first = Events::default();
    let sink = responding_ui(&h.backend, &first, PermissionDecision::Once, Vec::new());
    h.backend
        .chat_send(agent_request("a", kind, "crie o arquivo"), sink)
        .await
        .unwrap();
    assert_eq!(first.error(), None, "{:?}", first.all());
    assert_eq!(permission_requests(&first).len(), 1);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        mock_llm::FILE_CONTENT
    );
    std::fs::remove_file(&file).unwrap();

    let second = Events::default();
    let sink = responding_ui(&h.backend, &second, PermissionDecision::Deny, Vec::new());
    h.backend
        .chat_send(agent_request("b", kind, "crie o arquivo de novo"), sink)
        .await
        .unwrap();
    assert_eq!(second.error(), None, "{:?}", second.all());
    assert_eq!(
        permission_requests(&second).len(),
        1,
        "{}: o app deveria perguntar de novo: {:?}",
        kind.id(),
        second.all()
    );
    assert!(!file.exists(), "{}: escreveu apesar da negativa", kind.id());
    assert_eq!(second.done(), Some(denied_turn_reason(kind)));
    // a sessão continua a mesma (nada foi reaberto entre os turnos)
    assert!(
        !second
            .all()
            .iter()
            .any(|e| matches!(e, ChatEvent::Notice { .. })),
        "{:?}",
        second.all()
    );
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);
    h.backend.shutdown().await;
}
per_engine!(allow_once_does_not_carry_over_to_the_next_turn);

/// Sem resposta no prazo (o usuário sumiu), a permissão é negada e a escrita não acontece.
async fn an_unanswered_permission_is_denied_on_timeout(kind: EngineKind) {
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness_with(Scenario::WriteFile, Some(work.path()), |deps| {
        deps.permission_timeout = Duration::from_millis(500);
    })
    .await;
    let events = Events::default();
    // ninguém responde
    h.backend
        .chat_send(agent_request("t", kind, "crie o arquivo"), events.sink())
        .await
        .unwrap();
    assert_eq!(permission_requests(&events).len(), 1, "{:?}", events.all());
    assert!(
        !work.path().join(mock_llm::FILE_NAME).exists(),
        "{}: o tempo esgotou e a escrita aconteceu",
        kind.id()
    );
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
    h.backend.shutdown().await;
}
per_engine!(an_unanswered_permission_is_denied_on_timeout);

// ---- Agente: memória -----------------------------------------------------------------------

const MEMORY_SECRET: &str = "CODIGO_ZQX7731";
const MEMORY_DENIED: &str = "Acesso negado pelo usuário.";

/// O modelo manda chamar `memoria_buscar` pela ponte MCP. O pedido de concessão sobe à interface
/// pelo corretor: liberado, o segredo do banco chega ao modelo; negado, nada vaza.
async fn agent_memory_grant(kind: EngineKind, allow: bool) {
    if !engine_available(kind) {
        return;
    }
    let Some(bridge) = super::resolve_central_mcp() else {
        eprintln!("central-mcp.exe não encontrado (cargo build -p central-mcp): teste pulado");
        return;
    };
    let work = work_dir();
    let h = harness_with(Scenario::Text, Some(work.path()), |deps| {
        deps.central_mcp = Some(bridge);
    })
    .await;
    h.backend.start_memory().await.unwrap();
    let inner = h.backend.inner();
    let store = inner.memory.clone().expect("o banco de memória abriu");
    store
        .add_memory(&NewMemory {
            title: "Receita de bolo".into(),
            body: format!("{MEMORY_SECRET} raspa de limão siciliano"),
            ..NewMemory::default()
        })
        .unwrap();
    h.mock.set_tool_call(Some(mock_llm::ToolCallScript {
        name_contains: "memoria_buscar".into(),
        arguments: serde_json::json!({ "consulta": "limão" }),
    }));

    let events = Events::default();
    let scopes = if allow {
        vec![MemoryScope::Memories]
    } else {
        Vec::new()
    };
    let sink = responding_ui(&h.backend, &events, PermissionDecision::Once, vec![scopes]);
    h.backend
        .chat_send(
            agent_request("m", kind, "Procure na minha memória a receita de bolo."),
            sink,
        )
        .await
        .unwrap();
    let context = format!("{}: {:?}", kind.id(), events.all());
    assert_eq!(events.error(), None, "{context}");
    assert_eq!(events.done(), Some(DoneReason::Completed), "{context}");
    // a ponte entrou na sessão: nenhum aviso de "sem memória"
    assert!(
        !events
            .all()
            .iter()
            .any(|e| matches!(e, ChatEvent::Notice { message } if message.contains("memória"))),
        "{context}"
    );
    assert!(events.text().contains(mock_llm::FINAL_REPLY), "{context}");

    // o pedido chegou à interface com o escopo, o motor, o modelo e a consulta
    let asked: Vec<_> = events
        .all()
        .into_iter()
        .filter_map(|e| match e {
            ChatEvent::MemoryGrantRequest(r) => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 1, "{context}");
    assert_eq!(asked[0].scopes, vec![MemoryScope::Memories], "{context}");
    assert!(
        asked[0]
            .reason
            .contains(&format!("{}/mock-agent", kind.id()))
            && asked[0].reason.contains("limão"),
        "{context}: {:?}",
        asked[0]
    );
    // O Codex não pede permissão para ferramentas MCP, só a concessão de memória.
    if kind == EngineKind::Codex {
        assert!(permission_requests(&events).is_empty(), "{context}");
    }
    eprintln!(
        "{}: pedidos de permissão do motor para a ferramenta MCP: {}",
        kind.id(),
        permission_requests(&events).len()
    );

    let results = h.mock.tool_results().join("\n");
    let everything: String = h
        .mock
        .recorded()
        .iter()
        .map(|r| r.body.to_string())
        .collect();
    if allow {
        assert!(results.contains(MEMORY_SECRET), "{context}: {results}");
        assert!(!results.contains(MEMORY_DENIED), "{context}");
    } else {
        assert!(results.contains(MEMORY_DENIED), "{context}: {results}");
        assert!(
            !everything.contains(MEMORY_SECRET),
            "{context}: o segredo vazou apesar da negativa"
        );
    }

    // a auditoria registra a decisão (e o que foi entregue)
    let mut rows = Vec::new();
    for _ in 0..50 {
        rows = store.audit_recent(10).unwrap();
        if !rows.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let audit: Vec<_> = rows
        .iter()
        .map(|r| (r.decision.as_str(), r.result_ids.as_str()))
        .collect();
    if allow {
        assert_eq!(audit, [("allow_session", "1")], "{context}");
    } else {
        assert_eq!(audit, [("deny", "")], "{context}");
    }
    h.backend.shutdown().await;
}

async fn agent_memory_is_read_after_the_user_allows(kind: EngineKind) {
    agent_memory_grant(kind, true).await;
}
per_engine!(agent_memory_is_read_after_the_user_allows);

async fn agent_memory_is_not_read_when_the_user_denies(kind: EngineKind) {
    agent_memory_grant(kind, false).await;
}
per_engine!(agent_memory_is_not_read_when_the_user_denies);

// ---- Claude: pasta de usuário e chave; Codex: esforço ---------------------------------------

#[tokio::test]
async fn test_deps_never_point_the_claude_import_at_the_real_dir() {
    let dir = tempfile::tempdir().unwrap();
    let (deps, _) = deps(dir.path(), &Arc::new(FakeGate::default()));
    let user = deps
        .claude_user_dir
        .expect("os testes usam uma pasta falsa");
    assert!(user.starts_with(dir.path()), "{}", user.display());
    if let Some(real) = engines::ClaudeUserConfig::default_source_dir() {
        assert_ne!(user, real);
        assert!(!user.starts_with(&real));
    }
    // em produção, é a pasta do usuário
    assert_eq!(
        Deps::production().unwrap().claude_user_dir,
        engines::ClaudeUserConfig::default_source_dir()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_with_the_switch_on_imports_the_fake_user_dir_and_not_the_real_one() {
    if !engine_available(EngineKind::Claude) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    // O Claude recebe a janela do modelo (`CLAUDE_CODE_MAX_CONTEXT_TOKENS`); numa janela pequena
    // ele esconde as descrições das skills importadas. Um modelo real tem janela grande.
    h.mock.set_models(vec![mock_llm::MockModel {
        id: "mock-agent".into(),
        context_length: Some(1_048_576),
    }]);
    h.backend.models_list().await.unwrap();
    let fake = h.dir.path().join("claude-user");
    assert!(
        h.backend
            .settings_get()
            .await
            .unwrap()
            .claude_load_user_config
    );
    assert_eq!(
        h.backend.inner().claude_user_dir.as_deref(),
        Some(fake.as_path())
    );

    let events = Events::default();
    h.backend
        .chat_send(
            agent_request("c", EngineKind::Claude, "diga olá"),
            events.sink(),
        )
        .await
        .unwrap();
    assert_eq!(events.error(), None, "{:?}", events.all());
    assert_eq!(events.done(), Some(DoneReason::Completed));

    // a skill da pasta falsa chegou ao modelo e o hook dela rodou
    let bodies: String = model_requests(&h.mock)
        .iter()
        .map(|r| r.body.to_string())
        .collect();
    assert!(bodies.contains(USER_SKILL), "a skill não chegou ao modelo");
    assert!(bodies.contains(USER_SKILL_DESC));
    let written = std::fs::read_to_string(user_hook_marker(h.dir.path())).unwrap_or_default();
    assert!(
        written.contains(USER_HOOK_MARKER),
        "o hook não rodou: {written:?}"
    );
    // a credencial do usuário não entra na casa isolada do app
    let home = h.dir.path().join("data/engines/claude");
    assert!(home.join("skills").join(USER_SKILL).is_dir());
    assert!(!home.join(".credentials.json").exists());
    // o `env` e as permissões da pasta falsa não vencem os do app
    assert_route_and_key(EngineKind::Claude, &h.mock);
    h.backend.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_with_the_switch_off_imports_nothing_from_the_user_dir() {
    if !engine_available(EngineKind::Claude) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    let mut off = ui_settings(Some(work.path()));
    off.claude_load_user_config = false;
    h.backend.settings_save(off).await.unwrap();

    let events = Events::default();
    h.backend
        .chat_send(
            agent_request("c", EngineKind::Claude, "diga olá"),
            events.sink(),
        )
        .await
        .unwrap();
    assert_eq!(events.error(), None, "{:?}", events.all());
    assert_eq!(events.done(), Some(DoneReason::Completed));
    let bodies: String = model_requests(&h.mock)
        .iter()
        .map(|r| r.body.to_string())
        .collect();
    assert!(!bodies.contains(USER_SKILL));
    assert!(!user_hook_marker(h.dir.path()).exists(), "o hook rodou");
    assert!(
        !h.dir
            .path()
            .join("data/engines/claude/skills")
            .join(USER_SKILL)
            .exists()
    );
    assert_route_and_key(EngineKind::Claude, &h.mock);
    h.backend.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn flipping_the_claude_switch_replaces_the_session() {
    if !engine_available(EngineKind::Claude) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    let run = |id: &'static str| {
        let backend = h.backend.clone();
        async move {
            let events = Events::default();
            backend
                .chat_send(
                    agent_request(id, EngineKind::Claude, "diga olá"),
                    events.sink(),
                )
                .await
                .unwrap();
            events
        }
    };
    let first = run("1").await;
    assert_eq!(first.error(), None, "{:?}", first.all());
    let mut off = ui_settings(Some(work.path()));
    off.claude_load_user_config = false;
    h.backend.settings_save(off).await.unwrap();
    let second = run("2").await;
    assert_eq!(second.error(), None, "{:?}", second.all());
    // a sessão antiga foi trocada: ficou uma só, sem a skill
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);
    let last = model_requests(&h.mock).pop().unwrap().body.to_string();
    assert!(
        !last.contains(USER_SKILL),
        "a sessão antiga foi reaproveitada"
    );
    h.backend.shutdown().await;
}

/// Sem esforço o Codex escreve `model_reasoning_effort = "none"`; o esforço guardado do modelo só vai
/// quando o modelo declara `reasoning` (e então a sessão é trocada, porque a configuração do
/// motor é escrita no lançamento).
#[tokio::test(flavor = "multi_thread")]
async fn codex_effort_is_none_without_reasoning_and_follows_the_request_with_it() {
    if !engine_available(EngineKind::Codex) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    let config = h.dir.path().join("data/engines/codex/config.toml");
    let effort_line = |level: &str| format!("model_reasoning_effort = \"{level}\"");

    let first = Events::default();
    h.backend
        .chat_send(
            agent_request("e1", EngineKind::Codex, "diga olá"),
            first.sink(),
        )
        .await
        .unwrap();
    assert_eq!(first.error(), None, "{:?}", first.all());
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains(&effort_line("none")), "{text}");

    {
        let mut models = super::lock(&h.backend.inner().models);
        let model = models.iter_mut().find(|m| m.id == "mock-agent").unwrap();
        model.capabilities.reasoning = true;
    }
    let second = Events::default();
    // o esforço vem das escolhas do modelo, não do pedido (que ainda leva o esforço legado)
    h.backend
        .model_prefs_save(
            "mock-agent".into(),
            RunMode::Agent,
            serde_json::from_value(serde_json::json!({"effort": "low"})).unwrap(),
        )
        .await
        .unwrap();
    let req = agent_request("e2", EngineKind::Codex, "diga olá");
    h.backend.chat_send(req, second.sink()).await.unwrap();
    assert_eq!(second.error(), None, "{:?}", second.all());
    assert_eq!(second.done(), Some(DoneReason::Completed));
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains(&effort_line("low")), "{text}");
    // a sessão foi trocada pela de esforço novo: continua uma só
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);
    h.backend.shutdown().await;
}
