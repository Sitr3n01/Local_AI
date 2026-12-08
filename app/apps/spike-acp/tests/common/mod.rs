//! Peças comuns dos testes de sessão: monta o motor isolado contra o LLM falso e oferece
//! decisores de permissão roteirizados.
#![allow(dead_code)] // cada arquivo de teste usa uma parte

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engines::{
    AcpCommand, AgentSession, EngineEvent, EngineKind, McpStdioServer, ModelEndpoint,
    PermissionChoice, PermissionDecider, PermissionMode, PermissionPrompt, SessionConfig,
};
use mock_llm::{MockConfig, MockServer, Recorded, Scenario};

/// Tempo máximo de um turno nos testes.
pub const TURN_TIMEOUT: Duration = Duration::from_secs(150);

pub fn tools_dir() -> PathBuf {
    std::env::var_os("IA_SH_TOOLS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tools"))
}

/// Tudo para rodar um motor contra o LLM falso, numa pasta temporária.
pub struct Rig {
    pub kind: EngineKind,
    pub mock: MockServer,
    pub workspace: PathBuf,
    pub command: AcpCommand,
    /// A casa isolada dos motores (`<casa>/claude`, `<casa>/codex`, `<casa>/opencode`).
    pub home: PathBuf,
    pub events: Arc<Mutex<Vec<EngineEvent>>>,
    _tmp: tempfile::TempDir,
}

/// `None` (com aviso) se o motor não está instalado ou está desativado.
pub async fn rig(kind: EngineKind, scenario: Scenario) -> Option<Rig> {
    rig_with_effort(kind, scenario, None).await
}

/// Como [`rig`], com o esforço de raciocínio (`low`, `medium` ou `high`) no endpoint.
pub async fn rig_with_effort(
    kind: EngineKind,
    scenario: Scenario,
    effort: Option<&str>,
) -> Option<Rig> {
    rig_with_endpoint(kind, scenario, |endpoint| {
        endpoint.effort = effort.map(str::to_owned);
    })
    .await
}

/// Como [`rig`], deixando o teste ajustar o `ModelEndpoint` (janela, cabeçalhos, limiar...).
pub async fn rig_with_endpoint(
    kind: EngineKind,
    scenario: Scenario,
    adjust: impl FnOnce(&mut ModelEndpoint),
) -> Option<Rig> {
    rig_in_mode(kind, scenario, PermissionMode::Ask, adjust).await
}

/// Como [`rig_with_endpoint`], com o modo de permissão do agente.
pub async fn rig_in_mode(
    kind: EngineKind,
    scenario: Scenario,
    mode: PermissionMode,
    adjust: impl FnOnce(&mut ModelEndpoint),
) -> Option<Rig> {
    if !kind.enabled() {
        eprintln!("{} desativado: teste pulado", kind.id());
        return None;
    }
    if engines::launch_command(kind, &tools_dir()).is_none() {
        eprintln!("{} não instalado: teste pulado", kind.id());
        return None;
    }
    let tmp = tempfile::Builder::new()
        .prefix("ia_sh_2-session-")
        .tempdir()
        .unwrap();
    let workspace = tmp.path().join("ws");
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let mock = mock_llm::start(MockConfig {
        workspace: workspace.clone(),
        scenario,
    })
    .await
    .unwrap();
    let mut endpoint = ModelEndpoint {
        openai_base_url: mock.base_url(),
        anthropic_base_url: mock.root_url(),
        api_key: "mock-key".into(),
        model_id: mock_llm::MODEL_ID.into(),
        context_tokens: 65_536,
        output_tokens: 4_096,
        ..Default::default()
    };
    adjust(&mut endpoint);
    let command =
        engines::isolated_command_for(kind, &tools_dir(), &home, &workspace, &endpoint, None, mode)
            .unwrap();
    Some(Rig {
        kind,
        mock,
        workspace,
        command,
        home,
        events: Arc::new(Mutex::new(Vec::new())),
        _tmp: tmp,
    })
}

impl Rig {
    pub fn config(
        &self,
        decider: Arc<dyn PermissionDecider>,
        mcp_servers: Vec<McpStdioServer>,
    ) -> SessionConfig {
        let events = self.events.clone();
        SessionConfig {
            command: self.command.clone(),
            cwd: self.workspace.clone(),
            mcp_servers,
            decider,
            on_event: Arc::new(move |e: &EngineEvent| events.lock().unwrap().push(e.clone())),
            title: None,
        }
    }

    pub async fn start(
        &self,
        decider: Arc<dyn PermissionDecider>,
        mcp_servers: Vec<McpStdioServer>,
    ) -> AgentSession {
        tokio::time::timeout(
            TURN_TIMEOUT,
            AgentSession::start(self.config(decider, mcp_servers)),
        )
        .await
        .unwrap_or_else(|_| panic!("{}: a sessão não abriu a tempo", self.kind.id()))
        .unwrap_or_else(|e| panic!("{}: a sessão não abriu: {e}", self.kind.id()))
    }

    /// Todo o texto de resposta do agente até agora.
    pub fn agent_text(&self) -> String {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.kind == "agent_message_chunk")
            .filter_map(EngineEvent::text)
            .collect()
    }

    /// Requisições de agente (com ferramentas) que o motor mandou ao modelo.
    pub fn agent_requests(&self) -> Vec<Recorded> {
        self.mock
            .recorded()
            .into_iter()
            .filter(|r| {
                r.wire.is_some_and(|w| {
                    !r.path.ends_with("count_tokens") && !mock_llm::tools_of(w, &r.body).is_empty()
                })
            })
            .collect()
    }

    /// Espera o motor mandar a primeira requisição de agente (o turno chegou ao modelo).
    pub async fn wait_agent_request(&self, within: Duration) {
        let deadline = tokio::time::Instant::now() + within;
        while self.agent_requests().is_empty() {
            assert!(
                tokio::time::Instant::now() < deadline,
                "{}: nenhuma requisição de agente em {within:?}",
                self.kind.id()
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

pub async fn prompt(session: &AgentSession, kind: EngineKind, text: &str) -> String {
    tokio::time::timeout(TURN_TIMEOUT, session.prompt(text))
        .await
        .unwrap_or_else(|_| panic!("{}: o turno não terminou a tempo", kind.id()))
        .unwrap_or_else(|e| panic!("{}: o turno falhou: {e}", kind.id()))
}

/// Responde na ordem do roteiro (depois dele, recusa) e guarda o que viu.
pub struct ScriptedDecider {
    answers: Mutex<VecDeque<PermissionChoice>>,
    pub seen: Mutex<Vec<PermissionPrompt>>,
}

impl ScriptedDecider {
    pub fn new(answers: &[PermissionChoice]) -> Arc<Self> {
        Arc::new(Self {
            answers: Mutex::new(answers.iter().copied().collect()),
            seen: Mutex::new(Vec::new()),
        })
    }

    pub fn seen(&self) -> Vec<PermissionPrompt> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl PermissionDecider for ScriptedDecider {
    async fn decide(&self, prompt: PermissionPrompt) -> PermissionChoice {
        self.seen.lock().unwrap().push(prompt);
        self.answers
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(PermissionChoice::Reject)
    }
}

/// Nunca responde: prova que `cancel` e `close` não dependem do usuário.
pub struct HangingDecider {
    pub asked: Mutex<usize>,
}

impl HangingDecider {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            asked: Mutex::new(0),
        })
    }
}

#[async_trait::async_trait]
impl PermissionDecider for HangingDecider {
    async fn decide(&self, _prompt: PermissionPrompt) -> PermissionChoice {
        *self.asked.lock().unwrap() += 1;
        std::future::pending().await
    }
}

/// Aprova tudo (a permissão de ferramenta do motor; a da memória é outra coisa) e guarda o que viu.
pub struct AllowAll {
    pub seen: Mutex<Vec<PermissionPrompt>>,
}

impl AllowAll {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            seen: Mutex::new(Vec::new()),
        })
    }
}

#[async_trait::async_trait]
impl PermissionDecider for AllowAll {
    async fn decide(&self, prompt: PermissionPrompt) -> PermissionChoice {
        self.seen.lock().unwrap().push(prompt);
        PermissionChoice::AllowOnce
    }
}

/// Nega tudo.
pub struct RejectAll;

#[async_trait::async_trait]
impl PermissionDecider for RejectAll {
    async fn decide(&self, _prompt: PermissionPrompt) -> PermissionChoice {
        PermissionChoice::Reject
    }
}

/// Um teste por motor (OpenCode, Claude, Codex), pulando o que não estiver instalado.
#[macro_export]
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
