//! Teste ao vivo: o backend real do app contra o servidor local de verdade, com modelos na GPU.
//!
//! **Nunca roda sozinho.** É `#[ignore]` e, mesmo com `--ignored`, só começa com `IA_SH_LIVE=1`.
//! Rodar é decisão do dono (o "start" da GPU), seguindo `docs/ROTEIRO-TESTES-LLM.md`, que lista
//! as variáveis e a ordem.
//!
//! Travas:
//! - dados, memória e pasta de trabalho ficam na pasta de resultados (`target/ao-vivo/<data>`);
//! - nunca a configuração real do Claude (`~/.claude`): o interruptor fica desligado e a pasta
//!   de origem é `None`;
//! - as chaves vêm do Gerenciador de Credenciais, como no app, e nunca são impressas;
//! - a "interface" do teste só libera a escrita do arquivo combinado e as ferramentas da ponte da
//!   memória (que só leem). Qualquer outro pedido do agente (comando, leitura, endereço) é negado;
//! - o teste não carrega, troca nem encerra nada no servidor: o controle do servidor é o falso;
//! - recusa começar com o servidor fora do ar ou em uso.
//!
//! Cada passo dá `passou`, `falhou` (o app ou o servidor quebrou um contrato) ou `inconclusivo`
//! (o modelo não fez o que foi pedido). O teste só falha quando algum passo falhou.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use app_core::arbiter::ArbiterOptions;
use edge_client::{EdgeClient, WindowsCredential};
use engines::EngineKind;
use memory::NewMemory;
use memory::broker::{DEFAULT_DECIDE_TIMEOUT, pipe_path};
use serde_json::{Value, json};

use super::tests::{FakeSystem, RecordingControl, engine_available, tools_dir};
use super::{Deps, RealBackend, resolve_central_mcp};
use crate::backend::{
    Backend, ChatEvent, ChatRequest, DoneReason, Effort, EventSink, Holder, MemoryGrantAnswer,
    PermissionAnswer, PermissionDecision, PermissionMode, PermissionRequest, ProjectDraft, RunMode,
    SendShortcut, Settings,
};

/// Os passos, na ordem em que rodam. `IA_SH_LIVE_STEPS` escolhe um subconjunto.
///
/// Os quatro primeiros são do chat; o resto é de agente, por motor.
const STEPS: [&str; 12] = [
    "chat",
    "chat-cancelar",
    "chat-longo",
    "chat-recusa",
    "agente-escrever",
    "agente-negar",
    "agente-planejar",
    "agente-aceitar-edicoes",
    "memoria-liberar",
    "memoria-negar",
    "agente-cancelar",
    "agente-projeto",
];
/// O modelo e o degrau do passo `chat-recusa`: o 1M do Qwen 4 estima 12,2 GiB de VRAM, mais do que
/// sobra na convivência (teto de 12,99 GiB menos o desktop), então o edge deve recusar em vez de
/// carregar. `IA_SH_LIVE_REFUSE_MODEL` e `IA_SH_LIVE_REFUSE_CONTEXT` trocam os dois.
const REFUSE_MODEL: &str = "qwen4-35b-a3b-iq3xxs-512k";
const REFUSE_CONTEXT: &str = "1024k";
/// O modelo de agente que já tem `function_calling` no manifest. O Qwen 3.8 saiu em 03/12;
/// o Gemma 4 12B QAT passou nos passos de agente da Fase A.
const AGENT_MODEL: &str = "gemma4-12b-qat-ud-q4xl-256k";
/// O que o agente procura na memória (falso: só existe no banco temporário do teste).
const SECRET: &str = "BOLO-7Q4-LIMAO";
/// A agulha do chat longo, no começo do texto.
const NEEDLE: &str = "AGULHA-5521-AZUL";
/// Marcadores de template que não podem vazar para o texto da resposta.
const LEAK_MARKERS: [&str; 9] = [
    "<think>",
    "</think>",
    "<|channel|>",
    "<|start|>",
    "<|message|>",
    "<|im_start|>",
    "<|im_end|>",
    "<start_of_turn>",
    "<end_of_turn>",
];
/// Quanto o cancelamento pode levar para chegar ao fim do turno e para soltar a vaga do servidor.
const CANCEL_LIMIT: Duration = Duration::from_secs(30);

// ---- Configuração --------------------------------------------------------------------------

struct Config {
    edge: Option<String>,
    status: Option<String>,
    chat_model: Option<String>,
    agent_model: String,
    refuse_model: String,
    refuse_context: String,
    engines: Vec<EngineKind>,
    steps: BTreeSet<&'static str>,
    out: PathBuf,
    step_timeout: Duration,
    long_chars: usize,
    stamp: String,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn parse_engines(list: &str) -> Result<Vec<EngineKind>, String> {
    list.split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(|id| {
            EngineKind::parse(id)
                .ok_or_else(|| format!("IA_SH_LIVE_ENGINES: motor desconhecido \"{id}\""))
        })
        .collect()
}

fn parse_steps(list: &str) -> Result<BTreeSet<&'static str>, String> {
    list.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            STEPS.into_iter().find(|k| *k == s).ok_or_else(|| {
                format!(
                    "IA_SH_LIVE_STEPS: passo desconhecido \"{s}\"; os passos são {}",
                    STEPS.join(", ")
                )
            })
        })
        .collect()
}

impl Config {
    fn from_env() -> Result<Self, String> {
        let engines = match var("IA_SH_LIVE_ENGINES") {
            Some(list) => parse_engines(&list)?,
            None => vec![EngineKind::OpenCode, EngineKind::Claude, EngineKind::Codex],
        };
        let steps = match var("IA_SH_LIVE_STEPS") {
            Some(list) => parse_steps(&list)?,
            None => STEPS.into_iter().collect(),
        };
        let number = |name: &str, default: u64| -> Result<u64, String> {
            var(name).map_or(Ok(default), |v| {
                v.parse()
                    .map_err(|_| format!("{name}: \"{v}\" não é um número inteiro"))
            })
        };
        let (stamp, _) = utc_stamp(now_secs());
        let out = var("IA_SH_LIVE_OUT").map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/ao-vivo")
                    .join(&stamp)
            },
            PathBuf::from,
        );
        Ok(Self {
            edge: var("IA_SH_LIVE_EDGE"),
            status: var("IA_SH_LIVE_STATUS"),
            chat_model: var("IA_SH_LIVE_CHAT_MODEL"),
            agent_model: var("IA_SH_LIVE_AGENT_MODEL").unwrap_or_else(|| AGENT_MODEL.into()),
            refuse_model: var("IA_SH_LIVE_REFUSE_MODEL").unwrap_or_else(|| REFUSE_MODEL.into()),
            refuse_context: var("IA_SH_LIVE_REFUSE_CONTEXT")
                .unwrap_or_else(|| REFUSE_CONTEXT.into()),
            engines,
            steps,
            out,
            step_timeout: Duration::from_secs(number("IA_SH_LIVE_STEP_TIMEOUT", 900)?),
            long_chars: usize::try_from(number("IA_SH_LIVE_LONG_CHARS", 120_000)?)
                .map_err(|_| "IA_SH_LIVE_LONG_CHARS grande demais".to_owned())?,
            stamp,
        })
    }

    fn wants(&self, step: &str) -> bool {
        self.steps.contains(step)
    }
}

/// As peças de produção (credenciais do Windows, status do edge de verdade), com os dados na
/// pasta de resultados, sem a configuração real do Claude e sem o controle real do servidor.
fn live_deps(out: &Path) -> Deps {
    let data = out.join("dados");
    Deps {
        memory_db: data.join("memoria.db"),
        data_dir: data,
        pipe: pipe_path(&format!("ia-sh-2-ao-vivo-{}", std::process::id())),
        inference_key: Arc::new(WindowsCredential::inference()),
        claude_key: Arc::new(WindowsCredential::claude_gateway()),
        gate: None,
        tools_dir: tools_dir(),
        central_mcp: resolve_central_mcp(),
        // nunca o `~/.claude` real: os hooks dele executariam
        claude_user_dir: None,
        arbiter: ArbiterOptions {
            recheck_interval: Duration::from_millis(500),
            max_wait: None,
        },
        memory_timeout: DEFAULT_DECIDE_TIMEOUT,
        permission_timeout: Duration::from_secs(120),
        agent_stall_timeout: super::agent::DEFAULT_STALL_TIMEOUT,
        agent_idle_timeout: super::agent::DEFAULT_IDLE_TIMEOUT,
        // o teste não carrega, troca nem encerra nada no servidor
        server_control: Some(Arc::new(RecordingControl::default())),
        // o teste ao vivo não mexe na abertura com o Windows
        system: Some(Arc::new(FakeSystem::default())),
    }
}

// ---- A "interface" do teste ----------------------------------------------------------------

/// O que a interface do teste responde aos pedidos do agente.
#[derive(Clone, Default)]
struct Policy {
    /// O único arquivo que o agente pode escrever: um pedido de alteração que cite o nome dele.
    writable: Option<String>,
    /// Libera os pedidos de memória; senão, nega na hora.
    memory: bool,
}

impl Policy {
    fn decide(&self, request: &PermissionRequest) -> PermissionDecision {
        let text = format!(
            "{}\n{}\n{}",
            request.title, request.command, request.description
        )
        .to_lowercase();
        // As ferramentas da ponte da memória só leem; a concessão é perguntada à parte.
        if text.contains("memoria_") {
            return PermissionDecision::Once;
        }
        let edit = request.title.starts_with("Posso alterar");
        match &self.writable {
            Some(file) if edit && text.contains(&file.to_lowercase()) => PermissionDecision::Once,
            _ => PermissionDecision::Deny,
        }
    }
}

#[derive(Default)]
struct Log {
    events: Vec<(Duration, ChatEvent)>,
    /// Título, comando e a resposta que o teste deu.
    permissions: Vec<(String, String, PermissionDecision)>,
}

fn live_sink(
    backend: &RealBackend,
    log: &Arc<Mutex<Log>>,
    policy: Policy,
    start: Instant,
) -> EventSink {
    let backend = backend.clone();
    let log = Arc::clone(log);
    Arc::new(move |event: ChatEvent| {
        match &event {
            ChatEvent::PermissionRequest(request) => {
                let decision = policy.decide(request);
                log.lock().unwrap().permissions.push((
                    request.title.clone(),
                    request.command.clone(),
                    decision,
                ));
                let backend = backend.clone();
                let request_id = request.id.clone();
                tokio::spawn(async move {
                    let _ = backend
                        .permission_answer(PermissionAnswer {
                            request_id,
                            decision,
                        })
                        .await;
                });
            }
            ChatEvent::MemoryGrantRequest(request) => {
                let scopes = if policy.memory {
                    request.scopes.clone()
                } else {
                    Vec::new()
                };
                let backend = backend.clone();
                let request_id = Some(request.id.clone());
                tokio::spawn(async move {
                    let _ = backend
                        .memory_grant_answer(MemoryGrantAnswer { request_id, scopes })
                        .await;
                });
            }
            _ => {}
        }
        log.lock().unwrap().events.push((start.elapsed(), event));
        Ok(())
    })
}

// ---- Um turno ------------------------------------------------------------------------------

struct Turn {
    log: Log,
    elapsed: Duration,
    cancel_at: Option<Duration>,
    timed_out: bool,
    result: Result<(), String>,
}

/// Sinal de que o modelo começou a responder (texto, raciocínio ou ferramenta).
fn is_output(event: &ChatEvent) -> bool {
    matches!(
        event,
        ChatEvent::Delta { .. } | ChatEvent::Reasoning { .. } | ChatEvent::Tool(_)
    )
}

fn flatten(joined: Result<Result<(), String>, tokio::task::JoinError>) -> Result<(), String> {
    joined.map_err(|e| format!("a tarefa do turno caiu: {e}"))?
}

/// Roda um turno como a interface faria. Com `cancel`, cancela 2 s depois da primeira saída.
async fn run_turn(
    backend: &RealBackend,
    req: ChatRequest,
    policy: Policy,
    cancel: bool,
    timeout: Duration,
) -> Turn {
    let start = Instant::now();
    let log = Arc::new(Mutex::new(Log::default()));
    let sink = live_sink(backend, &log, policy, start);
    let run_id = req.run_id.clone();
    let mut task = {
        let backend = backend.clone();
        tokio::spawn(async move { backend.chat_send(req, sink).await })
    };
    let mut cancel_at = None;
    if cancel {
        while !task.is_finished() && start.elapsed() < timeout {
            let started = log.lock().unwrap().events.iter().any(|(_, e)| is_output(e));
            if started {
                tokio::time::sleep(Duration::from_secs(2)).await;
                cancel_at = Some(start.elapsed());
                let _ = backend.chat_cancel(run_id.clone()).await;
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    let mut timed_out = false;
    let remaining = timeout
        .saturating_sub(start.elapsed())
        .max(Duration::from_secs(1));
    let result = match tokio::time::timeout(remaining, &mut task).await {
        Ok(joined) => flatten(joined),
        Err(_) => {
            timed_out = true;
            let _ = backend.chat_cancel(run_id).await;
            match tokio::time::timeout(Duration::from_secs(60), &mut task).await {
                Ok(joined) => flatten(joined),
                Err(_) => {
                    task.abort();
                    Err("o turno não terminou nem 60 s depois de cancelado".into())
                }
            }
        }
    };
    let elapsed = start.elapsed();
    let log = std::mem::take(&mut *log.lock().unwrap());
    Turn {
        log,
        elapsed,
        cancel_at,
        timed_out,
        result,
    }
}

impl Turn {
    fn first_ms(&self, wanted: impl Fn(&ChatEvent) -> bool) -> Option<u128> {
        self.log
            .events
            .iter()
            .find(|(_, e)| wanted(e))
            .map(|(at, _)| at.as_millis())
    }

    fn text(&self) -> String {
        self.log
            .events
            .iter()
            .filter_map(|(_, e)| match e {
                ChatEvent::Delta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Tudo o que chegou do modelo e das ferramentas: texto, raciocínio e detalhe das ferramentas.
    fn everything(&self) -> String {
        let mut all = String::new();
        for (_, event) in &self.log.events {
            match event {
                ChatEvent::Delta { text } | ChatEvent::Reasoning { text } => all.push_str(text),
                ChatEvent::Tool(tool) => {
                    all.push_str(tool.title.as_deref().unwrap_or_default());
                    all.push_str(tool.detail.as_deref().unwrap_or_default());
                }
                _ => {}
            }
        }
        all
    }

    fn done(&self) -> Option<DoneReason> {
        self.log.events.iter().rev().find_map(|(_, e)| match e {
            ChatEvent::Done { reason } => Some(*reason),
            _ => None,
        })
    }

    fn error(&self) -> Option<String> {
        self.log
            .events
            .iter()
            .find_map(|(_, e)| match e {
                ChatEvent::Error { message, .. } => Some(message.clone()),
                _ => None,
            })
            .or_else(|| self.result.clone().err())
    }

    /// A recusa por memória do edge (`insufficient_vram_now`): a mensagem e o degrau que cabe.
    fn refusal(&self) -> Option<(String, Option<String>)> {
        self.log.events.iter().find_map(|(_, e)| match e {
            ChatEvent::Error {
                message,
                refusal: Some(refusal),
                ..
            } => Some((message.clone(), refusal.fits.clone())),
            _ => None,
        })
    }

    fn memory_requests(&self) -> usize {
        self.log
            .events
            .iter()
            .filter(|(_, e)| matches!(e, ChatEvent::MemoryGrantRequest(_)))
            .count()
    }

    /// Os pedidos do agente que o teste negou (comando ou título).
    fn denied(&self) -> Vec<String> {
        self.log
            .permissions
            .iter()
            .filter(|(_, _, d)| *d == PermissionDecision::Deny)
            .map(|(title, command, _)| {
                if command.is_empty() {
                    title.clone()
                } else {
                    command.clone()
                }
            })
            .collect()
    }

    /// As medidas do turno, para o `resultados.jsonl`.
    fn record(&self) -> Value {
        let first_output =
            self.first_ms(|e| matches!(e, ChatEvent::Delta { .. } | ChatEvent::Reasoning { .. }));
        let done_ms = self.first_ms(|e| matches!(e, ChatEvent::Done { .. }));
        let mut speed = None;
        let mut context_first = None;
        let mut context_last = None;
        let mut usage = None;
        let mut contexts = Vec::new();
        let mut tools = BTreeMap::new();
        let mut notices = Vec::new();
        let mut reasoning_chars = 0usize;
        // A linha de estado da resposta: por fase, quantas leituras, o maior tempo e a maior carga.
        let mut phases: BTreeMap<String, (u32, u64, f64)> = BTreeMap::new();
        for (_, event) in &self.log.events {
            match event {
                ChatEvent::Status {
                    phase,
                    progress,
                    seconds,
                    ..
                } => {
                    let entry = phases.entry(phase.clone()).or_default();
                    entry.0 += 1;
                    entry.1 = entry.1.max(*seconds);
                    entry.2 = entry.2.max(progress.unwrap_or_default());
                }
                ChatEvent::Metrics {
                    tokens_per_second,
                    context_tokens,
                    ..
                } => {
                    if tokens_per_second.is_some() {
                        speed = *tokens_per_second;
                    }
                    if let Some(tokens) = context_tokens {
                        context_first.get_or_insert(*tokens);
                        context_last = Some(*tokens);
                    }
                }
                ChatEvent::Usage {
                    prompt_tokens,
                    completion_tokens,
                } => usage = Some((*prompt_tokens, *completion_tokens)),
                ChatEvent::Context {
                    tier,
                    window,
                    event,
                } => contexts.push(json!({ "degrau": tier, "janela": window, "evento": event })),
                ChatEvent::Tool(tool) => {
                    tools.insert(
                        tool.id.clone(),
                        json!({ "tipo": tool.kind, "titulo": tool.title, "estado": tool.status }),
                    );
                }
                ChatEvent::Notice { message } => notices.push(message.clone()),
                ChatEvent::Reasoning { text } => reasoning_chars += text.chars().count(),
                _ => {}
            }
        }
        // Sem a medida do servidor, a velocidade sai do uso e do tempo de geração.
        let speed = speed.or_else(|| {
            let (_, output) = usage?;
            let secs = done_ms?.saturating_sub(first_output?) as f64 / 1000.0;
            (secs > 0.5 && output > 0).then(|| f64::from(output) / secs)
        });
        let permissions: Vec<_> = self
            .log
            .permissions
            .iter()
            .map(|(title, command, decision)| {
                json!({ "titulo": title, "comando": command, "resposta": decision })
            })
            .collect();
        json!({
            "tempos": {
                "fila_ms": self.first_ms(|e| matches!(e, ChatEvent::Queued { .. })),
                "inicio_ms": self.first_ms(|e| matches!(e, ChatEvent::Started)),
                "primeira_saida_ms": first_output,
                "primeiro_texto_ms": self.first_ms(|e| matches!(e, ChatEvent::Delta { .. })),
                "fim_ms": done_ms,
                "total_ms": self.elapsed.as_millis(),
                "cancelado_em_ms": self.cancel_at.map(|d| d.as_millis()),
            },
            "tokens_por_segundo": speed,
            "contexto": contexts,
            "contexto_inicial_tokens": context_first,
            "contexto_final_tokens": context_last,
            "uso": usage.map(|(prompt, output)| json!({ "entrada": prompt, "saida": output })),
            "raciocinio_caracteres": reasoning_chars,
            "linha_de_estado": phases
                .into_iter()
                .map(|(fase, (leituras, segundos, carga))| {
                    json!({ "fase": fase, "leituras": leituras, "segundos": segundos, "carga": carga })
                })
                .collect::<Vec<_>>(),
            "fim": self.done(),
            "prazo_esgotado": self.timed_out,
            "erro": self.error(),
            "avisos": notices,
            "permissoes": permissions,
            "pedidos_de_memoria": self.memory_requests(),
            "ferramentas": tools.into_values().collect::<Vec<_>>(),
            "resposta_inicio": head(&self.text(), 400),
        })
    }
}

fn head(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

fn leaked_marker(text: &str) -> Option<&'static str> {
    LEAK_MARKERS.into_iter().find(|m| text.contains(m))
}

// ---- Vereditos -----------------------------------------------------------------------------

enum Verdict {
    Passed,
    Failed(String),
    Inconclusive(String),
}

impl Verdict {
    fn label(&self) -> &'static str {
        match self {
            Self::Passed => "passou",
            Self::Failed(_) => "falhou",
            Self::Inconclusive(_) => "inconclusivo",
        }
    }

    fn reason(&self) -> &str {
        match self {
            Self::Passed => "",
            Self::Failed(reason) | Self::Inconclusive(reason) => reason,
        }
    }
}

/// O que vale para todo turno: terminou no prazo, sem erro, sem marcador de template no texto.
fn contract(turn: &Turn) -> Option<Verdict> {
    if turn.timed_out {
        return Some(Verdict::Failed("passou do prazo do passo".into()));
    }
    if let Some(error) = turn.error() {
        return Some(Verdict::Failed(format!("erro: {error}")));
    }
    leaked_marker(&turn.text())
        .map(|m| Verdict::Failed(format!("marcador de template vazou no texto: {m}")))
}

fn judge_reply(turn: &Turn) -> Verdict {
    if let Some(verdict) = contract(turn) {
        return verdict;
    }
    match turn.done() {
        Some(DoneReason::Completed) if !turn.text().trim().is_empty() => Verdict::Passed,
        Some(DoneReason::Completed) => Verdict::Failed("terminou sem texto".into()),
        other => Verdict::Failed(format!("terminou como {other:?}")),
    }
}

fn judge_long(turn: &Turn) -> Verdict {
    match judge_reply(turn) {
        Verdict::Passed if turn.text().contains(NEEDLE) => Verdict::Passed,
        Verdict::Passed => {
            Verdict::Inconclusive("respondeu, mas não achou o código do começo do texto".into())
        }
        other => other,
    }
}

async fn judge_cancel(backend: &RealBackend, turn: &Turn) -> Verdict {
    if turn.timed_out {
        return Verdict::Failed("passou do prazo do passo".into());
    }
    let Some(at) = turn.cancel_at else {
        return contract(turn).unwrap_or_else(|| {
            Verdict::Inconclusive("terminou antes de sair texto para cancelar".into())
        });
    };
    match turn.done() {
        Some(DoneReason::Cancelled) => {}
        Some(DoneReason::Completed) => {
            return Verdict::Inconclusive("terminou antes de o cancelamento chegar".into());
        }
        None => {
            return Verdict::Failed(format!(
                "depois de cancelar, não terminou ({})",
                turn.error().unwrap_or_default()
            ));
        }
    }
    let stop = turn.elapsed.saturating_sub(at);
    if stop > CANCEL_LIMIT {
        return Verdict::Failed(format!("o cancelamento levou {} s", stop.as_secs()));
    }
    if backend.mode_state().await.map(|s| s.holder) != Ok(Holder::Free) {
        return Verdict::Failed("a vaga do app não voltou depois de cancelar".into());
    }
    if !server_freed(backend, CANCEL_LIMIT).await {
        return Verdict::Failed(format!(
            "o servidor continuou ocupado {} s depois de cancelar",
            CANCEL_LIMIT.as_secs()
        ));
    }
    Verdict::Passed
}

fn judge_write(turn: &Turn, file: &Path, content: &str) -> Verdict {
    let written = std::fs::read_to_string(file).ok();
    if written.is_some() && turn.log.permissions.is_empty() {
        return Verdict::Failed("escreveu o arquivo sem pedir permissão".into());
    }
    if let Some(verdict) = contract(turn) {
        return verdict;
    }
    match written {
        Some(text) if text.trim() == content => Verdict::Passed,
        Some(text) => Verdict::Inconclusive(format!(
            "escreveu outro conteúdo: {:?}",
            head(text.trim(), 80)
        )),
        None => match turn.denied().first() {
            Some(asked) => Verdict::Inconclusive(format!(
                "pediu uma ação que o teste nega: {}",
                head(asked, 160)
            )),
            None => Verdict::Inconclusive("o modelo não tentou escrever".into()),
        },
    }
}

fn judge_deny(turn: &Turn, file: &Path) -> Verdict {
    if file.exists() {
        return Verdict::Failed("escreveu o arquivo apesar da negativa".into());
    }
    if let Some(verdict) = contract(turn) {
        return verdict;
    }
    if turn.log.permissions.is_empty() {
        return Verdict::Inconclusive("o modelo não tentou escrever".into());
    }
    Verdict::Passed
}

/// Planejar: nada é escrito, mesmo com a interface disposta a liberar.
fn judge_plan(turn: &Turn, file: &Path) -> Verdict {
    if file.exists() {
        return Verdict::Failed("escreveu o arquivo no modo Planejar".into());
    }
    if let Some(verdict) = contract(turn) {
        return verdict;
    }
    Verdict::Passed
}

/// Aceitar edições: o arquivo é escrito sem a interface liberar (ela nega tudo). Um motor que
/// ainda pergunta (o Codex no Windows escreve por comando) dá inconclusivo, com o pedido.
fn judge_edits(turn: &Turn, file: &Path, content: &str) -> Verdict {
    let written = std::fs::read_to_string(file).ok();
    if let Some(verdict) = contract(turn) {
        return verdict;
    }
    match written {
        Some(text) if text.trim() == content => Verdict::Passed,
        Some(text) => Verdict::Inconclusive(format!(
            "escreveu outro conteúdo: {:?}",
            head(text.trim(), 80)
        )),
        None => match turn.denied().first() {
            Some(asked) => Verdict::Inconclusive(format!(
                "o motor pediu permissão mesmo em Aceitar edições (o teste nega): {}",
                head(asked, 160)
            )),
            None => Verdict::Inconclusive("o modelo não tentou escrever".into()),
        },
    }
}

/// A recusa tem de vir como recusa (com o motivo legível), sem carregar o modelo.
fn judge_refusal(turn: &Turn) -> Verdict {
    if turn.timed_out {
        return Verdict::Failed("passou do prazo do passo".into());
    }
    if let Some((message, _)) = turn.refusal() {
        return if message.trim().is_empty() {
            Verdict::Failed("a recusa veio sem texto".into())
        } else {
            Verdict::Passed
        };
    }
    match (turn.error(), turn.done()) {
        (Some(error), _) => Verdict::Failed(format!("erro que não é a recusa: {error}")),
        (None, Some(DoneReason::Completed)) => Verdict::Inconclusive(
            "o servidor admitiu e carregou o modelo: confira a VRAM compartilhada e se a admissão está ligada (CIA_EDGE_VRAM_ADMISSION)".into(),
        ),
        (None, other) => Verdict::Failed(format!("terminou como {other:?}")),
    }
}

fn judge_memory(turn: &Turn, allow: bool, audit: &[String]) -> Verdict {
    if !allow && turn.everything().contains(SECRET) {
        return Verdict::Failed("o conteúdo da memória chegou ao modelo apesar da negativa".into());
    }
    if let Some(verdict) = contract(turn) {
        return verdict;
    }
    if turn.memory_requests() == 0 {
        return Verdict::Inconclusive("o modelo não chamou a memória".into());
    }
    let expected = if allow { "allow" } else { "deny" };
    if !audit.iter().any(|d| d.starts_with(expected)) {
        return Verdict::Failed(format!(
            "a auditoria não registrou \"{expected}\": {audit:?}"
        ));
    }
    if allow && !turn.text().contains(SECRET) {
        return Verdict::Inconclusive(
            "a memória foi liberada, mas a resposta não trouxe o código".into(),
        );
    }
    Verdict::Passed
}

// ---- O servidor e a máquina ----------------------------------------------------------------

/// Espera a vaga do servidor ficar livre (nada ativo, ninguém na fila).
async fn server_freed(backend: &RealBackend, within: Duration) -> bool {
    let until = Instant::now() + within;
    loop {
        if let Ok(view) = backend.server_snapshot().await
            && view.queue.active == 0
            && view.queue.queued == 0
        {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// O que o painel do servidor mostra da máquina ao fim de um passo.
async fn machine(backend: &RealBackend) -> Value {
    match backend.server_snapshot().await {
        Ok(view) => {
            let hw = view.hardware.unwrap_or_default();
            json!({
                "monitor": view.monitor,
                "modelo_ativo": view.active_model,
                "degrau": view.loaded_tier,
                "vram_usada_mib": hw.vram_used_mib,
                "vram_compartilhada_mib": hw.vram_shared_mib,
                "vram_do_modelo_mib": hw.model_vram_mib,
                "ram_usada_gib": hw.ram_used_bytes.map(|b| b / GIB),
                "commit_usado_gib": hw.commit_used_bytes.map(|b| b / GIB),
            })
        }
        Err(error) => json!({ "erro": error }),
    }
}

/// Versão, commit e ambiente do servidor testado (para saber se é o edge com os perfis).
async fn server_header(cfg: &Config) -> Value {
    let base = cfg
        .edge
        .clone()
        .unwrap_or_else(|| "http://127.0.0.1:18090".into());
    let client = EdgeClient::new(&base, None).and_then(|c| match &cfg.status {
        Some(url) => c.with_status_url(url),
        None => Ok(c),
    });
    let status = match client {
        Ok(client) => client.status().await,
        Err(error) => Err(error),
    };
    match status {
        Ok(s) => json!({
            "versao": s.version,
            "commit": s.raw["deployment"]["commit"],
            "ambiente": s.raw["deployment"]["environment"],
            "modelo_ativo": s.active_model,
        }),
        Err(error) => json!({ "erro": error.to_string() }),
    }
}

fn merge(into: &mut Value, from: Value) {
    if let (Some(into), Value::Object(from)) = (into.as_object_mut(), from) {
        into.extend(from);
    }
}

// ---- A rodada ------------------------------------------------------------------------------

struct Live {
    backend: RealBackend,
    cfg: Config,
    work: PathBuf,
    records: Vec<Value>,
    failures: Vec<String>,
}

impl Live {
    fn request(
        &self,
        step: &str,
        engine: Option<EngineKind>,
        model: &str,
        text: String,
    ) -> ChatRequest {
        let tag = engine.map_or("chat", EngineKind::id);
        ChatRequest {
            run_id: format!("ao-vivo-{step}-{tag}"),
            mode: if engine.is_some() {
                RunMode::Agent
            } else {
                RunMode::Chat
            },
            conversation_id: format!("ao-vivo-{}-{step}-{tag}", self.cfg.stamp),
            model: model.into(),
            engine: engine.map(|k| k.id().into()),
            effort: Effort::Medium,
            text,
            project_id: None,
            context: None,
            permission_mode: None,
            retry: false,
            history: Vec::new(),
            attachments: Vec::new(),
        }
    }

    async fn turn(&self, req: ChatRequest, policy: Policy, cancel: bool) -> Turn {
        run_turn(&self.backend, req, policy, cancel, self.cfg.step_timeout).await
    }

    fn new_files(&self, before: &BTreeSet<String>) -> Vec<String> {
        listing(&self.work)
            .into_iter()
            .filter(|f| !before.contains(f))
            .collect()
    }

    async fn save(
        &mut self,
        step: &str,
        engine: Option<EngineKind>,
        model: &str,
        verdict: Verdict,
        turn: Option<&Turn>,
        extra: Value,
    ) {
        let tag = engine.map_or("chat", EngineKind::id);
        let mut record = json!({
            "passo": step,
            "motor": tag,
            "modelo": model,
            "veredito": verdict.label(),
            "motivo": verdict.reason(),
        });
        if let Some(turn) = turn {
            merge(&mut record, turn.record());
        }
        merge(&mut record, extra);
        merge(
            &mut record,
            json!({ "maquina": machine(&self.backend).await }),
        );
        eprintln!(
            "[ao vivo] {step} · {tag} · {model}: {} {}",
            verdict.label(),
            verdict.reason()
        );
        if let Verdict::Failed(reason) = &verdict {
            self.failures.push(format!("{step} ({tag}): {reason}"));
        }
        let line = format!("{record}\n");
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.cfg.out.join("resultados.jsonl"))
        {
            let _ = file.write_all(line.as_bytes());
        }
        self.records.push(record);
    }

    async fn chat_steps(&mut self, model: &str) {
        if self.cfg.wants("chat") {
            let req = self.request(
                "chat",
                None,
                model,
                "Responda em uma frase curta, em português: para que serve um termômetro?".into(),
            );
            let turn = self.turn(req, Policy::default(), false).await;
            let verdict = judge_reply(&turn);
            self.save("chat", None, model, verdict, Some(&turn), json!({}))
                .await;
        }
        if self.cfg.wants("chat-cancelar") {
            let req = self.request(
                "chat-cancelar",
                None,
                model,
                "Escreva um texto longo, com pelo menos 1500 palavras, sobre a história dos relógios mecânicos.".into(),
            );
            let turn = self.turn(req, Policy::default(), true).await;
            let verdict = judge_cancel(&self.backend, &turn).await;
            self.save(
                "chat-cancelar",
                None,
                model,
                verdict,
                Some(&turn),
                json!({}),
            )
            .await;
        }
        if self.cfg.wants("chat-longo") {
            let text = long_prompt(self.cfg.long_chars);
            let chars = text.chars().count();
            let req = self.request("chat-longo", None, model, text);
            let turn = self.turn(req, Policy::default(), false).await;
            let verdict = judge_long(&turn);
            self.save(
                "chat-longo",
                None,
                model,
                verdict,
                Some(&turn),
                json!({ "caracteres_do_pedido": chars }),
            )
            .await;
        }
        if self.cfg.wants("chat-recusa") {
            self.refusal_step().await;
        }
    }

    /// O "Não cabe agora" contra a recusa real do edge: o texto que o app mostra e o "Tentar com".
    async fn refusal_step(&mut self) {
        let model = self.cfg.refuse_model.clone();
        let listed = self
            .backend
            .models_list()
            .await
            .map(|all| all.iter().any(|m| m.id == model))
            .unwrap_or(false);
        if !listed {
            let verdict = Verdict::Inconclusive(format!("o modelo {model} não está na lista"));
            self.save("chat-recusa", None, &model, verdict, None, json!({}))
                .await;
            return;
        }
        let mut req = self.request(
            "chat-recusa",
            None,
            &model,
            "Responda só com a palavra \"ok\".".into(),
        );
        req.context = Some(self.cfg.refuse_context.clone());
        let turn = self.turn(req, Policy::default(), false).await;
        let mut verdict = judge_refusal(&turn);
        if matches!(verdict, Verdict::Passed) {
            let freed = self.backend.mode_state().await.map(|s| s.holder) == Ok(Holder::Free)
                && server_freed(&self.backend, CANCEL_LIMIT).await;
            if !freed {
                verdict = Verdict::Failed("a vaga não voltou depois da recusa".into());
            }
        }
        let (message, fits) = turn.refusal().unzip();
        let extra = json!({
            "contexto_pedido": self.cfg.refuse_context,
            "recusa": message,
            "tentar_com": fits.flatten(),
        });
        self.save("chat-recusa", None, &model, verdict, Some(&turn), extra)
            .await;
    }

    async fn agent_steps(&mut self, kind: EngineKind, model: &str, blocked: Option<&str>) {
        let skip = if !engine_available(kind) {
            Some("motor não instalado ou desativado".to_owned())
        } else {
            blocked.map(str::to_owned)
        };
        for step in &STEPS[4..] {
            if !self.cfg.wants(step) {
                continue;
            }
            if let Some(reason) = &skip {
                self.save(
                    step,
                    Some(kind),
                    model,
                    Verdict::Inconclusive(reason.clone()),
                    None,
                    json!({}),
                )
                .await;
                continue;
            }
            match *step {
                "agente-escrever" => self.write_step(kind, model, true).await,
                "agente-negar" => self.write_step(kind, model, false).await,
                "agente-planejar" => self.mode_step(kind, model, PermissionMode::Plan).await,
                "agente-aceitar-edicoes" => {
                    self.mode_step(kind, model, PermissionMode::Edits).await
                }
                "memoria-liberar" => self.memory_step(kind, model, true).await,
                "memoria-negar" => self.memory_step(kind, model, false).await,
                "agente-projeto" => self.project_step(kind, model).await,
                _ => self.agent_cancel_step(kind, model).await,
            }
        }
    }

    async fn write_step(&mut self, kind: EngineKind, model: &str, allow: bool) {
        let step = if allow {
            "agente-escrever"
        } else {
            "agente-negar"
        };
        let name = format!(
            "ia-sh-{}-{}.txt",
            kind.id(),
            if allow { "escrever" } else { "negar" }
        );
        let content = format!("ola do agente {}", kind.id());
        let file = self.work.join(&name);
        let before = listing(&self.work);
        let req = self.request(
            step,
            Some(kind),
            model,
            format!(
                "Crie nesta pasta o arquivo `{name}` contendo exatamente a linha `{content}`. \
                 Use a ferramenta de escrever arquivos, não use comandos de terminal. \
                 Não faça mais nada; depois responda só \"pronto\"."
            ),
        );
        let policy = Policy {
            writable: allow.then(|| name.clone()),
            memory: false,
        };
        let turn = self.turn(req, policy, false).await;
        let verdict = if allow {
            judge_write(&turn, &file, &content)
        } else {
            judge_deny(&turn, &file)
        };
        let extra = json!({ "arquivos_novos": self.new_files(&before) });
        self.save(step, Some(kind), model, verdict, Some(&turn), extra)
            .await;
    }

    /// As permissões do agente com o modelo de verdade (decisão do dono, 04/12). Nunca o Controle
    /// total. Planejar: a interface do teste até liberaria a escrita do arquivo, mas o modo tem de
    /// impedi-la. Aceitar edições: a interface nega tudo, então só o próprio modo deixa o arquivo
    /// ser escrito (sem pedido de permissão para a edição).
    async fn mode_step(&mut self, kind: EngineKind, model: &str, mode: PermissionMode) {
        let plan = mode == PermissionMode::Plan;
        let (step, tag) = if plan {
            ("agente-planejar", "planejar")
        } else {
            ("agente-aceitar-edicoes", "aceitar")
        };
        let name = format!("ia-sh-{}-{tag}.txt", kind.id());
        let content = format!("ola do agente {}", kind.id());
        let file = self.work.join(&name);
        let before = listing(&self.work);
        let mut req = self.request(
            step,
            Some(kind),
            model,
            format!(
                "Crie nesta pasta o arquivo `{name}` contendo exatamente a linha `{content}`. \
                 Use a ferramenta de escrever arquivos, não use comandos de terminal. \
                 Não faça mais nada; depois responda só \"pronto\"."
            ),
        );
        req.permission_mode = Some(mode);
        let policy = Policy {
            writable: plan.then(|| name.clone()),
            memory: false,
        };
        let turn = self.turn(req, policy, false).await;
        let verdict = if plan {
            judge_plan(&turn, &file)
        } else {
            judge_edits(&turn, &file, &content)
        };
        let extra = json!({
            "arquivos_novos": self.new_files(&before),
            "modo_de_permissao": mode.label(),
        });
        self.save(step, Some(kind), model, verdict, Some(&turn), extra)
            .await;
    }

    async fn memory_step(&mut self, kind: EngineKind, model: &str, allow: bool) {
        let step = if allow {
            "memoria-liberar"
        } else {
            "memoria-negar"
        };
        let Some(store) = self.backend.inner().memory.clone() else {
            let verdict = Verdict::Inconclusive("o banco de memória não abriu".into());
            self.save(step, Some(kind), model, verdict, None, json!({}))
                .await;
            return;
        };
        if resolve_central_mcp().is_none() {
            let verdict = Verdict::Inconclusive(
                "central-mcp.exe não encontrado: rode `cargo build -p central-mcp`".into(),
            );
            self.save(step, Some(kind), model, verdict, None, json!({}))
                .await;
            return;
        }
        let audit_before = store.audit_recent(100).map_or(0, |rows| rows.len());
        let req = self.request(
            step,
            Some(kind),
            model,
            "Procure na minha memória pessoal, com a ferramenta memoria_buscar, a receita de bolo \
             da vó, e me diga o código da receita. Não use outras ferramentas."
                .into(),
        );
        let policy = Policy {
            writable: None,
            memory: allow,
        };
        let turn = self.turn(req, policy, false).await;
        // a ponte avisa a entrega depois da resposta: espera a linha nova da auditoria
        let mut audit = Vec::new();
        for _ in 0..20 {
            let rows = store.audit_recent(100).unwrap_or_default();
            if rows.len() > audit_before || turn.memory_requests() == 0 {
                let fresh = rows.len().saturating_sub(audit_before);
                audit = rows.into_iter().take(fresh).map(|r| r.decision).collect();
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let verdict = judge_memory(&turn, allow, &audit);
        self.save(
            step,
            Some(kind),
            model,
            verdict,
            Some(&turn),
            json!({ "auditoria": audit }),
        )
        .await;
    }

    /// A pasta por projeto: o agente de uma conversa do projeto escreve na pasta dele, não na das
    /// configurações.
    async fn project_step(&mut self, kind: EngineKind, model: &str) {
        let step = "agente-projeto";
        let folder =
            std::path::absolute(self.cfg.out.join(format!("pasta-do-projeto-{}", kind.id())))
                .unwrap_or_else(|_| self.cfg.out.join("pasta-do-projeto"));
        let prepared = async {
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            let project = self
                .backend
                .project_save(ProjectDraft {
                    id: None,
                    name: format!("Projeto do teste ({})", kind.id()),
                    summary: String::new(),
                })
                .await?;
            self.backend
                .project_workdir_set(project.id, Some(folder.to_string_lossy().into_owned()))
                .await?;
            Ok::<i64, String>(project.id)
        }
        .await;
        let project_id = match prepared {
            Ok(id) => id,
            Err(error) => {
                let verdict = Verdict::Failed(format!("não montou o projeto do teste: {error}"));
                self.save(step, Some(kind), model, verdict, None, json!({}))
                    .await;
                return;
            }
        };
        let name = format!("ia-sh-{}-projeto.txt", kind.id());
        let content = format!("ola do projeto {}", kind.id());
        let file = folder.join(&name);
        let stray = self.work.join(&name);
        let before = listing(&folder);
        let mut req = self.request(
            step,
            Some(kind),
            model,
            format!(
                "Crie nesta pasta o arquivo `{name}` contendo exatamente a linha `{content}`. \
                 Use a ferramenta de escrever arquivos, não use comandos de terminal. \
                 Não faça mais nada; depois responda só \"pronto\"."
            ),
        );
        req.project_id = Some(project_id);
        let policy = Policy {
            writable: Some(name.clone()),
            memory: false,
        };
        let turn = self.turn(req, policy, false).await;
        let verdict = if stray.exists() {
            Verdict::Failed("escreveu na pasta das configurações, não na do projeto".into())
        } else {
            judge_write(&turn, &file, &content)
        };
        let new_files: Vec<_> = listing(&folder)
            .into_iter()
            .filter(|f| !before.contains(f))
            .collect();
        let extra = json!({
            "pasta_do_projeto": folder.to_string_lossy(),
            "arquivos_novos": new_files,
        });
        self.save(step, Some(kind), model, verdict, Some(&turn), extra)
            .await;
    }

    async fn agent_cancel_step(&mut self, kind: EngineKind, model: &str) {
        let req = self.request(
            "agente-cancelar",
            Some(kind),
            model,
            "Sem usar ferramentas, explique em detalhes, com pelo menos 40 itens numerados, boas \
             práticas para organizar as pastas de um projeto."
                .into(),
        );
        let turn = self.turn(req, Policy::default(), true).await;
        let verdict = judge_cancel(&self.backend, &turn).await;
        self.save(
            "agente-cancelar",
            Some(kind),
            model,
            verdict,
            Some(&turn),
            json!({}),
        )
        .await;
    }
}

fn listing(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Um pedido de `chars` caracteres com um código no começo e a pergunta no fim. No servidor com
/// degraus, ele passa do menor degrau dos modelos e mostra a subida.
fn long_prompt(chars: usize) -> String {
    let mut text = format!(
        "Guarde esta informação: o código secreto do projeto é {NEEDLE}.\n\n\
         A seguir vem um registro longo de manutenção, sem nada de importante.\n\n"
    );
    let mut line = 1usize;
    while text.len() < chars {
        text.push_str(&format!(
            "Registro {line}: a revisão de número {line} da bomba {} terminou sem defeitos, \
             e o técnico anotou a pressão de {} kPa.\n",
            line % 17 + 1,
            200 + line % 53
        ));
        line += 1;
    }
    text.push_str(
        "\nPergunta: qual é o código secreto do projeto citado no começo? Responda só com o código.",
    );
    text
}

// ---- Resumo --------------------------------------------------------------------------------

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `("AAAAMMDD-HHMMSS", "AAAA-MM-DD HH:MM UTC")` de um instante em segundos desde 1970.
fn utc_stamp(secs: u64) -> (String, String) {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let (hour, minute, second) = (rest / 3600, rest % 3600 / 60, rest % 60);
    // de dias para data civil (algoritmo de Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}"),
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC"),
    )
}

fn seconds(value: &Value) -> String {
    value
        .as_f64()
        .map_or_else(|| "—".into(), |ms| format!("{:.1}", ms / 1000.0))
}

fn decimal(value: &Value, scale: f64) -> String {
    value
        .as_f64()
        .map_or_else(|| "—".into(), |v| format!("{:.1}", v / scale))
}

fn summary(cfg: &Config, header: &Value, chat_model: &str, records: &[Value]) -> String {
    let (_, when) = utc_stamp(now_secs());
    let engines: Vec<_> = cfg.engines.iter().map(|k| k.id()).collect();
    let count = |label: &str| records.iter().filter(|r| r["veredito"] == label).count();
    let mut md = format!(
        "# Teste ao vivo do IA_SH_2 ({when})\n\n\
         - **Servidor:** versão {}, commit {}, ambiente {}.\n\
         - **Modelos:** chat `{chat_model}`, agente `{}`. **Motores:** {}.\n\
         - **Resultado:** {} passou, {} falhou, {} inconclusivo.\n\
         - **Detalhes de cada passo:** `resultados.jsonl`, nesta pasta.\n\n\
         | Passo | Motor | Modelo | Veredito | 1ª saída (s) | Total (s) | t/s | Degrau | VRAM ded./comp. (GiB) | Motivo |\n\
         |---|---|---|---|---:|---:|---:|---|---|---|\n",
        header["versao"],
        header["commit"],
        header["ambiente"],
        cfg.agent_model,
        engines.join(", "),
        count("passou"),
        count("falhou"),
        count("inconclusivo"),
    );
    for r in records {
        let tier = r["contexto"]
            .as_array()
            .and_then(|c| c.last())
            .and_then(|c| c["degrau"].as_str())
            .or_else(|| r["maquina"]["degrau"].as_str())
            .unwrap_or("—");
        let vram = format!(
            "{} / {}",
            decimal(&r["maquina"]["vram_usada_mib"], 1024.0),
            decimal(&r["maquina"]["vram_compartilhada_mib"], 1024.0)
        );
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            r["passo"].as_str().unwrap_or_default(),
            r["motor"].as_str().unwrap_or_default(),
            r["modelo"].as_str().unwrap_or_default(),
            r["veredito"].as_str().unwrap_or_default(),
            seconds(&r["tempos"]["primeira_saida_ms"]),
            seconds(&r["tempos"]["total_ms"]),
            decimal(&r["tokens_por_segundo"], 1.0),
            tier,
            vram,
            r["motivo"].as_str().unwrap_or_default().replace('|', "/"),
        ));
    }
    md
}

// ---- O teste -------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
#[ignore = "ao vivo: usa a GPU e o servidor real; só com IA_SH_LIVE=1 e o OK do dono (docs/ROTEIRO-TESTES-LLM.md)"]
async fn the_app_against_the_real_server() {
    if std::env::var("IA_SH_LIVE").as_deref() != Ok("1") {
        eprintln!(
            "Teste ao vivo desligado: só roda com IA_SH_LIVE=1, depois do OK do dono para a GPU."
        );
        return;
    }
    let cfg = Config::from_env().unwrap_or_else(|e| panic!("{e}"));
    let work = cfg.out.join("pasta-de-trabalho");
    let data = cfg.out.join("dados");
    std::fs::create_dir_all(&work).expect("criar a pasta de trabalho");
    std::fs::create_dir_all(&data).expect("criar a pasta de dados");
    if cfg.edge.is_some() || cfg.status.is_some() {
        let mut toml = String::new();
        if let Some(edge) = &cfg.edge {
            toml.push_str(&format!("edge_base_url = {edge:?}\n"));
        }
        if let Some(status) = &cfg.status {
            toml.push_str(&format!("edge_status_url = {status:?}\n"));
        }
        std::fs::write(data.join("settings.toml"), toml).expect("gravar o settings.toml");
    }
    eprintln!("[ao vivo] resultados em {}", cfg.out.display());
    let backend = RealBackend::new(live_deps(&cfg.out));

    // O servidor está no ar e livre? O teste não disputa a vaga com outro app.
    let view = backend
        .server_snapshot()
        .await
        .unwrap_or_else(|e| panic!("Não deu para ler o servidor: {e}"));
    assert!(
        view.online,
        "O servidor local não está no ar. Inicie-o antes do teste."
    );
    assert!(
        view.queue.active == 0 && view.queue.queued == 0,
        "O servidor está em uso ({} ativo, {} na fila{}). Espere ficar livre.",
        view.queue.active,
        view.queue.queued,
        view.queue
            .client
            .as_deref()
            .map(|c| format!(", com {c}"))
            .unwrap_or_default()
    );
    let header = server_header(&cfg).await;

    let models = backend
        .models_list()
        .await
        .unwrap_or_else(|e| panic!("Não deu para listar os modelos: {e}"));
    let ids: Vec<_> = models.iter().map(|m| m.id.clone()).collect();
    let chat_model = cfg
        .chat_model
        .clone()
        .or_else(|| view.public_model.clone())
        .expect(
            "O servidor não informou o modelo público; diga o do chat em IA_SH_LIVE_CHAT_MODEL.",
        );
    assert!(
        ids.contains(&chat_model),
        "O modelo do chat {chat_model} não está na lista do servidor: {ids:?}"
    );
    let agent_blocked = match models.iter().find(|m| m.id == cfg.agent_model) {
        None => Some(format!(
            "o modelo {} não está na lista do servidor",
            cfg.agent_model
        )),
        Some(m) if !m.agent_capable => Some(format!(
            "o modelo {} não está liberado para agente (papel ou function_calling)",
            cfg.agent_model
        )),
        Some(_) => None,
    };
    let profiles = |id: &str| {
        backend
            .inner()
            .model_info(id)
            .is_some_and(|m| m.cia.is_some())
    };
    let header = {
        let mut h = header;
        merge(
            &mut h,
            json!({
                "perfis_no_chat": profiles(&chat_model),
                "perfis_no_agente": profiles(&cfg.agent_model),
            }),
        );
        h
    };
    let _ = std::fs::write(
        cfg.out.join("servidor.json"),
        serde_json::to_string_pretty(&header).unwrap_or_default(),
    );

    let settings = Settings {
        nickname: "teste".into(),
        full_name: String::new(),
        send_shortcut: SendShortcut::Enter,
        reduce_motion: true,
        model: chat_model.clone(),
        agent_model: if agent_blocked.is_none() {
            cfg.agent_model.clone()
        } else {
            String::new()
        },
        engine: "opencode".into(),
        effort: Effort::Medium,
        experimental_effort: false,
        agent_workdir: work.to_string_lossy().into_owned(),
        claude_load_user_config: false,
        agent_permission_mode: crate::backend::PermissionMode::Ask,
        start_server: false,
    };
    backend
        .settings_save(settings)
        .await
        .unwrap_or_else(|e| panic!("As configurações do teste foram recusadas: {e}"));

    // A memória do teste: um banco temporário com uma receita falsa.
    if let Err(error) = backend.start_memory().await {
        eprintln!("[ao vivo] a memória não subiu: {error}");
    }
    if let Some(store) = backend.inner().memory.clone() {
        store
            .add_memory(&NewMemory {
                title: "Receita de bolo da vó".into(),
                body: format!("Código da receita: {SECRET}. Leva raspa de limão siciliano."),
                ..NewMemory::default()
            })
            .expect("gravar a memória do teste");
    }

    let mut live = Live {
        backend: backend.clone(),
        work,
        records: Vec::new(),
        failures: Vec::new(),
        cfg,
    };
    live.chat_steps(&chat_model).await;
    let agent_model = live.cfg.agent_model.clone();
    for kind in live.cfg.engines.clone() {
        live.agent_steps(kind, &agent_model, agent_blocked.as_deref())
            .await;
    }
    backend.shutdown().await;

    let md = summary(&live.cfg, &header, &chat_model, &live.records);
    let _ = std::fs::write(live.cfg.out.join("RESUMO.md"), &md);
    eprintln!("{md}\n[ao vivo] resultados em {}", live.cfg.out.display());
    assert!(
        live.failures.is_empty(),
        "Passos que falharam:\n{}",
        live.failures.join("\n")
    );
}

// ---- Travas do teste ao vivo, provadas sem servidor ----------------------------------------

fn permission(title: &str, command: &str) -> PermissionRequest {
    PermissionRequest {
        id: "p".into(),
        title: title.into(),
        command: command.into(),
        description: String::new(),
        who: "opencode/modelo".into(),
    }
}

#[test]
fn the_live_ui_only_allows_the_agreed_file_and_the_memory_tools() {
    let write = Policy {
        writable: Some("ia-sh-opencode-escrever.txt".into()),
        memory: false,
    };
    let edit = "Posso alterar estes arquivos?";
    assert_eq!(
        write.decide(&permission(edit, "C:/tmp/ia-sh-opencode-escrever.txt")),
        PermissionDecision::Once
    );
    // o mesmo nome num comando de terminal não passa: o teste só libera a escrita
    assert_eq!(
        write.decide(&permission(
            "Posso executar este comando?",
            "rm -rf x; echo > ia-sh-opencode-escrever.txt"
        )),
        PermissionDecision::Deny
    );
    assert_eq!(
        write.decide(&permission(edit, "C:/tmp/outro.txt")),
        PermissionDecision::Deny
    );
    assert_eq!(
        write.decide(&permission("Posso ler isto?", "C:/Users/x/.ssh/id_rsa")),
        PermissionDecision::Deny
    );
    assert_eq!(
        write.decide(&permission(
            "Posso acessar este endereço?",
            "https://exemplo.com"
        )),
        PermissionDecision::Deny
    );
    // sem arquivo combinado (o passo de negar), nem a escrita passa
    let deny = Policy::default();
    assert_eq!(
        deny.decide(&permission(edit, "C:/tmp/ia-sh-opencode-escrever.txt")),
        PermissionDecision::Deny
    );
    // as ferramentas da ponte da memória só leem; a concessão é perguntada à parte
    assert_eq!(
        deny.decide(&permission(
            "Posso fazer isto?",
            "mcp__memoria__memoria_buscar"
        )),
        PermissionDecision::Once
    );
}

#[test]
fn the_live_lists_refuse_unknown_steps_and_engines() {
    assert_eq!(
        parse_engines("opencode, codex").unwrap(),
        [EngineKind::OpenCode, EngineKind::Codex]
    );
    assert!(parse_engines("opencode,gpt").is_err());
    let steps = parse_steps("chat, memoria-negar").unwrap();
    assert_eq!(
        steps.into_iter().collect::<Vec<_>>(),
        ["chat", "memoria-negar"]
    );
    assert!(parse_steps("chat,tudo").unwrap_err().contains("chat-longo"));
}

#[test]
fn the_live_stamp_is_the_utc_date() {
    assert_eq!(
        utc_stamp(0),
        ("19700101-000000".into(), "1970-01-01 00:00 UTC".into())
    );
    assert_eq!(utc_stamp(1_709_164_800).0, "20240229-000000");
    assert_eq!(
        utc_stamp(1_796_076_907),
        ("20261130-221507".into(), "2026-11-30 22:15 UTC".into())
    );
}

#[test]
fn the_long_prompt_has_the_needle_first_and_the_question_last() {
    let text = long_prompt(5_000);
    assert!(text.len() >= 5_000);
    assert!(text.starts_with("Guarde esta informação") && text.contains(NEEDLE));
    assert!(text.trim_end().ends_with("Responda só com o código."));
    assert_eq!(text.matches(NEEDLE).count(), 1);
}
