//! Sessão ACP de longa duração: uma conversa com vários turnos num mesmo processo de agente.
//!
//! O fluxo é `initialize` → `session/new` (com `mcpServers`) → `session/set_mode` (se o comando
//! exige, e falha fechado) → N vezes `session/prompt` → `close`.
//!
//! # Projeto
//!
//! A conexão ACP roda numa tarefa-ator do Tokio (a do `connect_with`); o [`AgentSession`] só
//! guarda canais, então é `Send + Sync + 'static` e pode ser usado de comandos do Tauri.
//!
//! - `prompt`, `cancel` e `close` viram mensagens para o ator. Enquanto um turno está em curso,
//!   o ator escuta as mensagens ao mesmo tempo que espera a resposta do `session/prompt`, então
//!   `cancel` e `close` nunca esperam o turno acabar.
//! - Pedidos de permissão não bloqueiam o laço de entrada da conexão: cada um vira uma tarefa
//!   que espera o [`PermissionDecider`] **ou** o cancelamento do turno (o que vier primeiro).
//!   Um decisor que nunca responde, portanto, não trava `cancel` nem `close`.
//! - A permissão nunca é concedida sozinha: sem uma opção que case com a escolha do usuário, o
//!   app recusa; sem opção de recusa, cancela o turno.
//! - Ao fim do ator (por `close` ou ao largar o [`AgentSession`]) a conexão é descartada e o
//!   SDK mata o processo do agente (e a árvore dele).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    CancelNotification, ContentBlock, EnvVariable, InitializeRequest, McpServer, McpServerStdio,
    NewSessionRequest, PermissionOptionKind, PromptRequest, RequestPermissionOutcome,
    RequestPermissionRequest, RequestPermissionResponse, SelectedPermissionOutcome,
    SessionNotification, SetSessionModeRequest, SetSessionTitleRequest, TextContent,
};
use agent_client_protocol::{AcpAgent, AcpAgentConfig, Agent, LineDirection};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot, watch};

use crate::acp::{
    AcpCommand, EngineEvent, EventSink, STDERR_TAIL, TRACE_LINE_MAX, redact, trace_enabled,
};

/// Resposta do usuário a um pedido de permissão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionChoice {
    AllowOnce,
    AllowAlways,
    Reject,
}

/// Uma opção que o motor ofereceu no pedido de permissão.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionOptionInfo {
    pub option_id: String,
    pub name: String,
    /// `allow_once`, `allow_always`, `reject_once` ou `reject_always`.
    pub kind: String,
}

/// O pedido de permissão repassado ao usuário.
#[derive(Clone, Debug)]
pub struct PermissionPrompt {
    pub session_id: String,
    pub tool_call_id: String,
    pub title: String,
    /// Tipo da ferramenta (`edit`, `execute`, `read`, ...), se o motor informou.
    pub kind: Option<String>,
    pub raw_input: Option<Value>,
    pub options: Vec<PermissionOptionInfo>,
}

/// Quem responde aos pedidos de permissão (na interface, o usuário).
#[async_trait::async_trait]
pub trait PermissionDecider: Send + Sync {
    async fn decide(&self, prompt: PermissionPrompt) -> PermissionChoice;
}

/// Servidor MCP stdio anexado à sessão (`mcpServers` do `session/new`).
#[derive(Clone, Debug)]
pub struct McpStdioServer {
    pub name: String,
    /// Caminho absoluto do executável.
    pub command: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub struct SessionConfig {
    pub command: AcpCommand,
    pub cwd: PathBuf,
    pub mcp_servers: Vec<McpStdioServer>,
    pub decider: Arc<dyn PermissionDecider>,
    pub on_event: EventSink,
    /// Título da sessão, mandado por `session/set_title` logo depois do `session/new` quando o
    /// motor anuncia `sessionCapabilities.title`. Com o título dado, o motor não gera outro: o
    /// `codex-acp` pedia o título a um modelo fixo (`gpt-5.6-luna`), que o edge não tem (404).
    pub title: Option<String>,
}

/// Resultado de mapear a escolha do usuário para uma das opções oferecidas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MappedChoice {
    /// Responder com esta opção.
    Option(String),
    /// Nenhuma opção serve (nem de recusa): cancelar o turno.
    Cancel,
}

/// Escolhe a opção pelo `kind`, nunca pela posição nem pelo nome.
///
/// - `AllowOnce` → `allow_once`; `AllowAlways` → `allow_always`; `Reject` → `reject_once`
///   (depois `reject_always`).
/// - Se o `kind` pedido não foi oferecido, recusa (`reject_once`, depois `reject_always`);
///   se nem isso existir, cancela. Nunca aprova uma opção diferente da pedida.
pub fn map_choice(options: &[PermissionOptionInfo], choice: PermissionChoice) -> MappedChoice {
    let find = |kind: &str| options.iter().find(|o| o.kind == kind);
    let wanted = match choice {
        PermissionChoice::AllowOnce => find("allow_once"),
        PermissionChoice::AllowAlways => find("allow_always"),
        PermissionChoice::Reject => None,
    };
    wanted
        .or_else(|| find("reject_once"))
        .or_else(|| find("reject_always"))
        .map_or(MappedChoice::Cancel, |o| {
            MappedChoice::Option(o.option_id.clone())
        })
}

/// Informações da abertura da sessão (para relatórios e diagnóstico).
#[derive(Clone, Debug, Default)]
pub struct SessionInfo {
    pub agent_info: Option<Value>,
    pub session_modes: Option<Value>,
    pub session_mode_applied: Option<String>,
    /// O título que o motor guardou (`session/set_title`), se ele aceitou um.
    pub title_applied: Option<String>,
}

/// O motor não oferece o modo de sessão que o app exige: a sessão não abre, em vez de seguir
/// num modo mais permissivo. Chega a quem chamou `AgentSession::start` dentro do `anyhow::Error`
/// (`downcast_ref`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeUnavailable {
    /// O id do modo pedido (`bypassPermissions`).
    pub wanted: String,
    /// Os ids que o motor ofereceu.
    pub offered: Vec<String>,
}

impl std::fmt::Display for ModeUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "o motor não oferece o modo de sessão {:?}; modos: {:?}",
            self.wanted, self.offered
        )
    }
}

impl std::error::Error for ModeUnavailable {}

enum Cmd {
    Prompt {
        text: String,
        reply: oneshot::Sender<anyhow::Result<String>>,
    },
    Cancel,
    Close {
        done: oneshot::Sender<()>,
    },
}

struct Ready {
    session_id: String,
    info: SessionInfo,
}

/// Quanto o `close` espera o agente encerrar o turno cancelado antes de largar o processo.
const CLOSE_GRACE: Duration = Duration::from_secs(3);
/// Quanto o `close` espera o ator terminar.
const CLOSE_JOIN: Duration = Duration::from_secs(15);

pub struct AgentSession {
    session_id: String,
    info: SessionInfo,
    cmd_tx: mpsc::UnboundedSender<Cmd>,
    stderr: Arc<Mutex<Vec<String>>>,
    task: tokio::task::JoinHandle<Result<(), agent_client_protocol::Error>>,
}

impl AgentSession {
    /// Sobe o agente, faz `initialize` e `session/new` (com os servidores MCP) e aplica o
    /// modo de sessão exigido por `cfg.command.session_mode`.
    pub async fn start(cfg: SessionConfig) -> anyhow::Result<AgentSession> {
        let started = Instant::now();
        let stderr: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let stderr_sink = stderr.clone();
        let trace = trace_enabled();
        let command = &cfg.command;
        let agent = AcpAgent::new(
            AcpAgentConfig::new(&command.program)
                .args(command.args.iter().cloned())
                .envs(command.env.iter().map(|(k, v)| (k.clone(), v.clone()))),
        )
        .with_debug(move |line, direction| {
            if trace {
                let shown: String = redact(line).chars().take(TRACE_LINE_MAX).collect();
                eprintln!("[acp {direction:?}] {shown}");
            }
            if direction == LineDirection::Stderr {
                let mut lines = stderr_sink.lock().expect("stderr lock");
                lines.push(redact(line).into_owned());
                let excess = lines.len().saturating_sub(STDERR_TAIL);
                lines.drain(..excess);
            }
        });

        let session_mode = command.session_mode.clone();
        let title = cfg
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned);
        let mode_error: Arc<Mutex<Option<ModeUnavailable>>> = Arc::new(Mutex::new(None));
        let mode_error_sink = mode_error.clone();
        let cwd = cfg.cwd.clone();
        let mcp_servers: Vec<McpServer> = cfg
            .mcp_servers
            .iter()
            .map(|s| {
                McpServer::Stdio(
                    McpServerStdio::new(s.name.clone(), s.command.clone())
                        .args(s.args.clone())
                        .env(
                            s.env
                                .iter()
                                .map(|(k, v)| EnvVariable::new(k.clone(), v.clone()))
                                .collect(),
                        ),
                )
            })
            .collect();

        // `true` = o turno em curso foi cancelado (libera os pedidos de permissão pendentes).
        let (cancel_tx, _) = watch::channel(false);
        let cancel_tx = Arc::new(cancel_tx);
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<Cmd>();
        let (ready_tx, ready_rx) = oneshot::channel::<Ready>();

        let on_event = cfg.on_event.clone();
        let decider = cfg.decider.clone();
        let perm_cancel = cancel_tx.clone();
        let task = tokio::spawn(async move {
            agent_client_protocol::Client
                .v1()
                .name("ia-sh-2")
                .on_receive_notification(
                    async move |notification: SessionNotification, _cx| {
                        let payload =
                            serde_json::to_value(&notification.update).unwrap_or(Value::Null);
                        let kind = payload
                            .get("sessionUpdate")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown")
                            .to_string();
                        on_event(&EngineEvent {
                            at_ms: started.elapsed().as_millis(),
                            kind,
                            payload,
                        });
                        Ok(())
                    },
                    agent_client_protocol::on_receive_notification!(),
                )
                .on_receive_request(
                    async move |request: RequestPermissionRequest, responder, cx| {
                        let prompt = permission_prompt(&request);
                        let decider = decider.clone();
                        let mut cancelled = perm_cancel.subscribe();
                        // Fora do laço de entrada: o pedido espera o usuário sem travar o resto.
                        cx.spawn(async move {
                            let outcome = tokio::select! {
                                biased;
                                _ = cancelled.wait_for(|c| *c) => {
                                    RequestPermissionOutcome::Cancelled
                                }
                                choice = decider.decide(prompt.clone()) => {
                                    match map_choice(&prompt.options, choice) {
                                        MappedChoice::Option(id) => RequestPermissionOutcome::Selected(
                                            SelectedPermissionOutcome::new(id),
                                        ),
                                        MappedChoice::Cancel => RequestPermissionOutcome::Cancelled,
                                    }
                                }
                            };
                            responder.respond(RequestPermissionResponse::new(outcome))
                        })
                    },
                    agent_client_protocol::on_receive_request!(),
                )
                .connect_with(agent, async move |connection: ConnectionTo<Agent>| {
                    let init = connection
                        .send_request(InitializeRequest::new(ProtocolVersion::V1))
                        .block_task()
                        .await?;
                    let session = connection
                        .send_request(NewSessionRequest::new(cwd).mcp_servers(mcp_servers))
                        .block_task()
                        .await?;
                    let mut info = SessionInfo {
                        agent_info: serde_json::to_value(&init.agent_info).ok(),
                        session_modes: serde_json::to_value(&session.modes).ok(),
                        session_mode_applied: None,
                        title_applied: None,
                    };
                    if let Some(wanted) = &session_mode {
                        let offered = session.modes.as_ref().is_some_and(|m| {
                            m.available_modes
                                .iter()
                                .any(|mode| mode.id.to_string() == *wanted)
                        });
                        if !offered {
                            let missing = ModeUnavailable {
                                wanted: wanted.clone(),
                                offered: session.modes.as_ref().map_or_else(Vec::new, |m| {
                                    m.available_modes
                                        .iter()
                                        .map(|mode| mode.id.to_string())
                                        .collect()
                                }),
                            };
                            let data = Value::String(missing.to_string());
                            *mode_error_sink.lock().expect("mode lock") = Some(missing);
                            return Err(agent_client_protocol::Error::internal_error().data(data));
                        }
                        connection
                            .send_request(SetSessionModeRequest::new(
                                session.session_id.clone(),
                                wanted.clone(),
                            ))
                            .block_task()
                            .await?;
                        info.session_mode_applied = Some(wanted.clone());
                    }
                    // Antes do primeiro turno: o motor que gera título o faz ao fim dele. Só para
                    // quem anuncia a capacidade, e um erro não fecha a sessão (o título é cosmético).
                    let titles = init
                        .agent_capabilities
                        .session_capabilities
                        .title
                        .is_some();
                    if let (Some(title), true) = (&title, titles) {
                        let answer = connection
                            .send_request(SetSessionTitleRequest::new(
                                session.session_id.clone(),
                                title.clone(),
                            ))
                            .block_task()
                            .await;
                        info.title_applied = answer.ok().map(|stored| stored.title);
                    }
                    let session_id = session.session_id.clone();
                    if ready_tx
                        .send(Ready {
                            session_id: session_id.to_string(),
                            info,
                        })
                        .is_err()
                    {
                        return Ok(()); // quem chamou `start` desistiu
                    }
                    run_commands(connection, session_id, cmd_rx, cancel_tx).await;
                    Ok(())
                })
                .await
        });

        match ready_rx.await {
            Ok(ready) => Ok(AgentSession {
                session_id: ready.session_id,
                info: ready.info,
                cmd_tx,
                stderr,
                task,
            }),
            Err(_) => {
                // O ator terminou antes de abrir a sessão: o erro está no resultado dele.
                let missing = mode_error.lock().expect("mode lock").take();
                let reason = match task.await {
                    Ok(Ok(())) => "o agente encerrou antes de abrir a sessão".to_string(),
                    Ok(Err(err)) => err.to_string(),
                    Err(join) => format!("a tarefa da sessão falhou: {join}"),
                };
                if let Some(missing) = missing {
                    return Err(anyhow::Error::new(missing));
                }
                Err(anyhow::anyhow!(
                    "a sessão ACP não abriu: {reason}\n--- stderr do agente (fim) ---\n{}",
                    stderr.lock().expect("stderr lock").join("\n")
                ))
            }
        }
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Como a sessão foi aberta (agente, modos, modo aplicado).
    pub fn info(&self) -> &SessionInfo {
        &self.info
    }

    /// Últimas linhas de stderr do agente.
    pub fn stderr_tail(&self) -> Vec<String> {
        self.stderr.lock().expect("stderr lock").clone()
    }

    /// Manda um turno e espera o fim. Devolve o motivo de parada no formato de depuração do
    /// SDK (`EndTurn`, `Cancelled`, `MaxTokens`, ...). Um turno por vez: outro `prompt` durante
    /// um turno em curso falha.
    pub async fn prompt(&self, text: &str) -> anyhow::Result<String> {
        let (reply, rx) = oneshot::channel();
        self.cmd_tx
            .send(Cmd::Prompt {
                text: text.to_string(),
                reply,
            })
            .map_err(|_| self.closed_error())?;
        match rx.await {
            Ok(result) => result,
            Err(_) => Err(self.closed_error()),
        }
    }

    /// Envia `session/cancel` ao agente. Sem turno em curso, não faz nada. Os pedidos de
    /// permissão pendentes são respondidos com "cancelado". O turno termina com `Cancelled`.
    pub async fn cancel(&self) -> anyhow::Result<()> {
        self.cmd_tx
            .send(Cmd::Cancel)
            .map_err(|_| self.closed_error())
    }

    /// Encerra a sessão: cancela o turno em curso (se houver) e mata o processo do agente.
    pub async fn close(self) -> anyhow::Result<()> {
        let (done, done_rx) = oneshot::channel();
        if self.cmd_tx.send(Cmd::Close { done }).is_ok() {
            let _ = tokio::time::timeout(CLOSE_JOIN, done_rx).await;
        }
        drop(self.cmd_tx);
        match tokio::time::timeout(CLOSE_JOIN, self.task).await {
            Ok(_) => Ok(()),
            Err(_) => anyhow::bail!("o agente não encerrou em {CLOSE_JOIN:?}"),
        }
    }

    fn closed_error(&self) -> anyhow::Error {
        anyhow::anyhow!(
            "a sessão ACP já foi encerrada\n--- stderr do agente (fim) ---\n{}",
            self.stderr.lock().expect("stderr lock").join("\n")
        )
    }
}

fn permission_prompt(request: &RequestPermissionRequest) -> PermissionPrompt {
    let fields = &request.tool_call.fields;
    PermissionPrompt {
        session_id: request.session_id.to_string(),
        tool_call_id: request.tool_call.tool_call_id.to_string(),
        title: fields.title.clone().unwrap_or_default(),
        kind: fields.kind.as_ref().and_then(wire_name),
        raw_input: fields.raw_input.clone(),
        options: request
            .options
            .iter()
            .map(|o| PermissionOptionInfo {
                option_id: o.option_id.to_string(),
                name: o.name.clone(),
                kind: option_kind_name(o.kind),
            })
            .collect(),
    }
}

fn option_kind_name(kind: PermissionOptionKind) -> String {
    wire_name(&kind).unwrap_or_else(|| format!("{kind:?}"))
}

/// Nome do valor na rede (`allow_once`, `edit`, ...), via serde.
fn wire_name<T: serde::Serialize>(value: &T) -> Option<String> {
    serde_json::to_value(value)
        .ok()?
        .as_str()
        .map(str::to_owned)
}

/// Laço do ator: atende `prompt`, `cancel` e `close` até a sessão acabar.
async fn run_commands(
    connection: ConnectionTo<Agent>,
    session_id: agent_client_protocol::v1::schema::SessionId,
    mut rx: mpsc::UnboundedReceiver<Cmd>,
    cancelled: Arc<watch::Sender<bool>>,
) {
    let send_cancel = |connection: &ConnectionTo<Agent>| {
        cancelled.send_replace(true);
        let _ = connection.send_notification(CancelNotification::new(session_id.clone()));
    };
    loop {
        let Some(cmd) = rx.recv().await else {
            return; // `AgentSession` largada sem `close`: encerra e mata o agente
        };
        match cmd {
            Cmd::Cancel => {} // nenhum turno em curso
            Cmd::Close { done } => {
                let _ = done.send(());
                return;
            }
            Cmd::Prompt { text, reply } => {
                cancelled.send_replace(false);
                let turn = connection
                    .send_request(PromptRequest::new(
                        session_id.clone(),
                        vec![ContentBlock::Text(TextContent::new(text))],
                    ))
                    .block_task();
                tokio::pin!(turn);
                let mut closing: Option<oneshot::Sender<()>> = None;
                let mut grace: Option<std::pin::Pin<Box<tokio::time::Sleep>>> = None;
                let result = loop {
                    tokio::select! {
                        response = &mut turn => break Some(response),
                        _ = async { grace.as_mut().expect("grace").await }, if grace.is_some() => {
                            break None; // o agente não respondeu ao cancelamento a tempo
                        }
                        cmd = rx.recv(), if closing.is_none() => match cmd {
                            None => {
                                send_cancel(&connection);
                                grace = Some(Box::pin(tokio::time::sleep(CLOSE_GRACE)));
                                closing = Some(oneshot::channel().0);
                            }
                            Some(Cmd::Cancel) => send_cancel(&connection),
                            Some(Cmd::Close { done }) => {
                                send_cancel(&connection);
                                grace = Some(Box::pin(tokio::time::sleep(CLOSE_GRACE)));
                                closing = Some(done);
                            }
                            Some(Cmd::Prompt { reply, .. }) => {
                                let _ = reply.send(Err(anyhow::anyhow!(
                                    "já existe um turno em curso nesta sessão"
                                )));
                            }
                        },
                    }
                };
                match result {
                    Some(response) => {
                        let _ = reply.send(
                            response
                                .map(|r| format!("{:?}", r.stop_reason))
                                .map_err(|e| anyhow::anyhow!("o turno ACP falhou: {e}")),
                        );
                    }
                    None => {
                        let _ = reply.send(Err(anyhow::anyhow!(
                            "a sessão foi encerrada durante o turno"
                        )));
                    }
                }
                if let Some(done) = closing {
                    let _ = done.send(());
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opt(id: &str, kind: &str) -> PermissionOptionInfo {
        PermissionOptionInfo {
            option_id: id.into(),
            name: id.into(),
            kind: kind.into(),
        }
    }

    fn option(id: &str) -> MappedChoice {
        MappedChoice::Option(id.into())
    }

    #[test]
    fn escolhe_pelo_kind_e_nao_pela_posicao() {
        let options = [
            opt("r", "reject_once"),
            opt("a", "allow_once"),
            opt("aa", "allow_always"),
        ];
        assert_eq!(
            map_choice(&options, PermissionChoice::AllowOnce),
            option("a")
        );
        assert_eq!(
            map_choice(&options, PermissionChoice::AllowAlways),
            option("aa")
        );
        assert_eq!(map_choice(&options, PermissionChoice::Reject), option("r"));
    }

    #[test]
    fn sem_o_kind_pedido_recusa_e_nunca_aprova_outro() {
        // Pediu "sempre", mas só há "uma vez": recusa em vez de aprovar o que não foi pedido.
        let options = [opt("a", "allow_once"), opt("r", "reject_once")];
        assert_eq!(
            map_choice(&options, PermissionChoice::AllowAlways),
            option("r")
        );
        // Pediu "uma vez", mas só há "sempre": recusa.
        let options = [opt("aa", "allow_always"), opt("ra", "reject_always")];
        assert_eq!(
            map_choice(&options, PermissionChoice::AllowOnce),
            option("ra")
        );
    }

    #[test]
    fn sem_opcao_de_recusa_cancela_o_turno() {
        let only_allow = [opt("a", "allow_once")];
        assert_eq!(
            map_choice(&only_allow, PermissionChoice::AllowAlways),
            MappedChoice::Cancel
        );
        assert_eq!(
            map_choice(&only_allow, PermissionChoice::Reject),
            MappedChoice::Cancel
        );
        assert_eq!(
            map_choice(&[], PermissionChoice::AllowOnce),
            MappedChoice::Cancel
        );
    }
}
