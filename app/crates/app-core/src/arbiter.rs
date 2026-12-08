//! Árbitro de modos: um único lease global e uma fila FIFO para chat e agente.
//!
//! O servidor local tem uma só vaga de inferência, então no máximo um trabalho fica ativo.
//! Quem chega entra na fila (`enqueue`) e espera a vez (`acquire`). Antes de conceder, o
//! árbitro pergunta ao servidor (`ServerGate`) se outro app o está usando: o edge é o
//! árbitro final.
//!
//! Um ticket que entrou na fila e nunca chama `acquire` trava quem vem depois: quem
//! enfileira deve chamar `acquire` ou `cancel`.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio::time::Instant;

/// Modo de uso do servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Chat,
    Agent,
}

impl Mode {
    /// Identificador estável (`chat` ou `agent`), o mesmo usado nos cabeçalhos e no TOML.
    pub fn id(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Agent => "agent",
        }
    }

    /// Motivo mostrado ao outro modo enquanto este segura o lease.
    pub fn in_use_reason(self) -> &'static str {
        match self {
            Self::Chat => "O chat está em uso.",
            Self::Agent => "O agente está em uso.",
        }
    }
}

/// Consulta ao servidor: algum outro app está usando a vaga de inferência?
#[async_trait]
pub trait ServerGate: Send + Sync {
    /// `Some(motivo)` quando outro app está usando o servidor; `Err` quando não deu para saber.
    async fn external_busy(&self) -> anyhow::Result<Option<String>>;
}

/// Gate que nunca vê outro app (testes e uso sem servidor).
pub struct FreeGate;

#[async_trait]
impl ServerGate for FreeGate {
    async fn external_busy(&self) -> anyhow::Result<Option<String>> {
        Ok(None)
    }
}

/// Ajustes do árbitro.
#[derive(Clone, Debug)]
pub struct ArbiterOptions {
    /// Intervalo entre consultas ao servidor enquanto ele está ocupado ou falhando.
    pub recheck_interval: Duration,
    /// Espera máxima de um ticket, contada a partir de `enqueue`. `None` espera sem limite.
    pub max_wait: Option<Duration>,
}

impl Default for ArbiterOptions {
    fn default() -> Self {
        Self {
            recheck_interval: Duration::from_secs(2),
            max_wait: None,
        }
    }
}

/// Erros de `acquire`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArbiterError {
    /// A espera passou de `max_wait`.
    Timeout,
    /// O ticket foi cancelado, já foi concedido ou não existe.
    Cancelled,
}

impl fmt::Display for ArbiterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Timeout => "Tempo de espera esgotado.",
            Self::Cancelled => "Pedido cancelado.",
        })
    }
}

impl std::error::Error for ArbiterError {}

/// Lugar na fila devolvido por `enqueue`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub id: u64,
    pub mode: Mode,
    /// Posição na fila: 1 é o próximo a ser atendido.
    pub position: usize,
}

/// Trabalho com o lease.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveInfo {
    pub id: u64,
    pub mode: Mode,
    pub label: String,
}

/// Ticket esperando na fila.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueEntry {
    pub id: u64,
    pub mode: Mode,
    pub label: String,
    /// 1 é o próximo a ser atendido.
    pub position: usize,
}

/// Se um modo pode ser usado agora e, se não, por quê.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Availability {
    pub available: bool,
    pub reason: Option<String>,
}

impl Availability {
    fn yes() -> Self {
        Self {
            available: true,
            reason: None,
        }
    }

    fn no(reason: impl Into<String>) -> Self {
        Self {
            available: false,
            reason: Some(reason.into()),
        }
    }
}

/// Retrato do árbitro, enviado à interface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArbiterState {
    pub active: Option<ActiveInfo>,
    pub queue: Vec<QueueEntry>,
    pub chat: Availability,
    pub agent: Availability,
    /// Motivo dado pelo servidor quando outro app o está usando.
    pub external: Option<String>,
    /// Falha ao consultar o servidor (nova tentativa em andamento).
    pub gate_error: Option<String>,
}

struct Waiting {
    id: u64,
    mode: Mode,
    label: String,
    deadline: Option<Instant>,
}

#[derive(Default)]
struct State {
    next_id: u64,
    queue: VecDeque<Waiting>,
    active: Option<ActiveInfo>,
    external: Option<String>,
    gate_error: Option<String>,
}

impl State {
    fn availability(&self, mode: Mode) -> Availability {
        if let Some(active) = &self.active {
            return if active.mode == mode {
                Availability::yes()
            } else {
                Availability::no(active.mode.in_use_reason())
            };
        }
        if self.external.is_some() {
            Availability::no("Ocupado por outro app.")
        } else if self.gate_error.is_some() {
            Availability::no("Não foi possível verificar o servidor.")
        } else {
            Availability::yes()
        }
    }

    fn snapshot(&self) -> ArbiterState {
        ArbiterState {
            active: self.active.clone(),
            queue: self
                .queue
                .iter()
                .enumerate()
                .map(|(i, w)| QueueEntry {
                    id: w.id,
                    mode: w.mode,
                    label: w.label.clone(),
                    position: i + 1,
                })
                .collect(),
            chat: self.availability(Mode::Chat),
            agent: self.availability(Mode::Agent),
            external: self.external.clone(),
            gate_error: self.gate_error.clone(),
        }
    }
}

struct Inner {
    gate: Arc<dyn ServerGate>,
    opts: ArbiterOptions,
    state: Mutex<State>,
    tx: watch::Sender<ArbiterState>,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Publica o retrato novo só se ele mudou. Chamado com o lock tomado.
    fn publish(&self, st: &State) {
        let new = st.snapshot();
        self.tx.send_if_modified(|cur| {
            if *cur == new {
                false
            } else {
                *cur = new;
                true
            }
        });
    }

    fn cancel_ticket(&self, id: u64) -> bool {
        let mut st = self.lock();
        let Some(pos) = st.queue.iter().position(|w| w.id == id) else {
            return false;
        };
        st.queue.remove(pos);
        if st.queue.is_empty() {
            st.external = None;
            st.gate_error = None;
        }
        self.publish(&st);
        true
    }

    /// Registra o resultado da consulta ao servidor. `rx` já vê a mudança como lida.
    fn set_gate_status(
        &self,
        external: Option<String>,
        error: Option<String>,
        rx: &mut watch::Receiver<ArbiterState>,
    ) {
        let mut st = self.lock();
        st.external = external;
        st.gate_error = error;
        self.publish(&st);
        rx.borrow_and_update();
    }
}

/// Cancela o ticket se o `acquire` for abandonado (future descartado) antes da concessão.
struct WaitGuard {
    inner: Arc<Inner>,
    id: u64,
    armed: bool,
}

impl Drop for WaitGuard {
    fn drop(&mut self) {
        if self.armed {
            self.inner.cancel_ticket(self.id);
        }
    }
}

/// Árbitro de modos. Barato de clonar: todos os clones compartilham o mesmo estado.
#[derive(Clone)]
pub struct ModeArbiter {
    inner: Arc<Inner>,
}

impl ModeArbiter {
    pub fn new(server: Arc<dyn ServerGate>, opts: ArbiterOptions) -> Self {
        let state = State::default();
        let (tx, _) = watch::channel(state.snapshot());
        Self {
            inner: Arc::new(Inner {
                gate: server,
                opts,
                state: Mutex::new(state),
                tx,
            }),
        }
    }

    /// Entra no fim da fila. A espera começa a contar para `max_wait` agora.
    pub fn enqueue(&self, mode: Mode, label: impl Into<String>) -> Ticket {
        let mut st = self.inner.lock();
        let id = st.next_id;
        st.next_id += 1;
        let deadline = self.inner.opts.max_wait.map(|w| Instant::now() + w);
        st.queue.push_back(Waiting {
            id,
            mode,
            label: label.into(),
            deadline,
        });
        let position = st.queue.len();
        self.inner.publish(&st);
        Ticket { id, mode, position }
    }

    /// Tira um ticket da fila. `false` se ele não está esperando (já concedido ou inexistente).
    /// O `acquire` dele termina com `ArbiterError::Cancelled`.
    pub fn cancel(&self, id: u64) -> bool {
        self.inner.cancel_ticket(id)
    }

    /// Espera a vez do ticket. Descartar o future cancela o ticket.
    pub async fn acquire(&self, ticket: Ticket) -> Result<Lease, ArbiterError> {
        let inner = &self.inner;
        let id = ticket.id;
        let mut guard = WaitGuard {
            inner: Arc::clone(inner),
            id,
            armed: true,
        };
        let mut rx = inner.tx.subscribe();
        let mut next_check: Option<Instant> = None;
        loop {
            rx.borrow_and_update();
            let (pos, deadline, free) = {
                let st = inner.lock();
                let Some(pos) = st.queue.iter().position(|w| w.id == id) else {
                    guard.armed = false;
                    return Err(ArbiterError::Cancelled);
                };
                (pos, st.queue[pos].deadline, st.active.is_none())
            };
            if deadline.is_some_and(|d| Instant::now() >= d) {
                return Err(ArbiterError::Timeout);
            }
            if pos != 0 || !free {
                wait(&mut rx, deadline, None).await;
                continue;
            }
            if next_check.is_some_and(|t| Instant::now() < t) {
                wait(&mut rx, deadline, next_check).await;
                continue;
            }

            let answer = match deadline {
                Some(d) => tokio::time::timeout_at(d, inner.gate.external_busy())
                    .await
                    .map_err(|_| ArbiterError::Timeout)?,
                None => inner.gate.external_busy().await,
            };
            match answer {
                Ok(None) => {
                    let mut st = inner.lock();
                    if st.queue.front().is_some_and(|w| w.id == id) && st.active.is_none() {
                        let w = st.queue.pop_front().expect("fila não vazia");
                        st.active = Some(ActiveInfo {
                            id,
                            mode: w.mode,
                            label: w.label,
                        });
                        st.external = None;
                        st.gate_error = None;
                        inner.publish(&st);
                        guard.armed = false;
                        return Ok(Lease {
                            inner: Arc::clone(inner),
                            id,
                            mode: ticket.mode,
                        });
                    }
                }
                Ok(Some(reason)) => {
                    inner.set_gate_status(Some(reason), None, &mut rx);
                    next_check = Some(Instant::now() + inner.opts.recheck_interval);
                    wait(&mut rx, deadline, next_check).await;
                }
                Err(e) => {
                    let msg = format!("Não foi possível verificar o servidor: {e}");
                    inner.set_gate_status(None, Some(msg), &mut rx);
                    next_check = Some(Instant::now() + inner.opts.recheck_interval);
                    wait(&mut rx, deadline, next_check).await;
                }
            }
        }
    }

    /// Retrato atual.
    pub fn snapshot(&self) -> ArbiterState {
        self.inner.tx.borrow().clone()
    }

    /// Acompanha as mudanças de estado.
    pub fn subscribe(&self) -> watch::Receiver<ArbiterState> {
        self.inner.tx.subscribe()
    }
}

/// Espera uma mudança de estado ou um dos dois instantes.
async fn wait(
    rx: &mut watch::Receiver<ArbiterState>,
    deadline: Option<Instant>,
    next_check: Option<Instant>,
) {
    tokio::select! {
        _ = rx.changed() => {}
        _ = sleep_until_opt(deadline) => {}
        _ = sleep_until_opt(next_check) => {}
    }
}

async fn sleep_until_opt(at: Option<Instant>) {
    match at {
        Some(t) => tokio::time::sleep_until(t).await,
        None => std::future::pending().await,
    }
}

/// O lease do servidor. Libera ao ser descartado.
pub struct Lease {
    inner: Arc<Inner>,
    id: u64,
    mode: Mode,
}

impl Lease {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Id do ticket que originou o lease.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Retrato atual do árbitro.
    pub fn snapshot(&self) -> ArbiterState {
        self.inner.tx.borrow().clone()
    }

    /// Acompanha as mudanças de estado.
    pub fn subscribe(&self) -> watch::Receiver<ArbiterState> {
        self.inner.tx.subscribe()
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut st = self.inner.lock();
        if st.active.as_ref().is_some_and(|a| a.id == self.id) {
            st.active = None;
            self.inner.publish(&st);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use proptest::prelude::*;
    use tokio::task::JoinHandle;

    use super::*;

    /// Gate com respostas roteirizadas; depois do roteiro, o servidor fica livre.
    struct ScriptGate {
        script: Mutex<VecDeque<Result<Option<String>, String>>>,
        calls: AtomicUsize,
    }

    impl ScriptGate {
        fn new(script: Vec<Result<Option<String>, String>>) -> Arc<Self> {
            Arc::new(Self {
                script: Mutex::new(script.into()),
                calls: AtomicUsize::new(0),
            })
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl ServerGate for ScriptGate {
        async fn external_busy(&self) -> anyhow::Result<Option<String>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            match self.script.lock().unwrap().pop_front() {
                Some(Ok(v)) => Ok(v),
                Some(Err(e)) => Err(anyhow::anyhow!(e)),
                None => Ok(None),
            }
        }
    }

    fn free_arbiter() -> ModeArbiter {
        ModeArbiter::new(Arc::new(FreeGate), ArbiterOptions::default())
    }

    async fn settle() {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn modo_oposto_fica_indisponivel_com_motivo() {
        let arb = free_arbiter();
        let t = arb.enqueue(Mode::Agent, "tarefa");
        let lease = arb.acquire(t).await.unwrap();
        assert_eq!(lease.mode(), Mode::Agent);
        let s = arb.snapshot();
        assert_eq!(s.active.as_ref().unwrap().label, "tarefa");
        assert!(s.agent.available);
        assert!(!s.chat.available);
        assert_eq!(s.chat.reason.as_deref(), Some("O agente está em uso."));
        drop(lease);
        let s = arb.snapshot();
        assert!(s.active.is_none() && s.chat.available && s.agent.available);
    }

    #[tokio::test(start_paused = true)]
    async fn estado_serializa() {
        let arb = free_arbiter();
        arb.enqueue(Mode::Chat, "a");
        let json = serde_json::to_value(arb.snapshot()).unwrap();
        assert_eq!(json["queue"][0]["mode"], "chat");
        assert_eq!(json["queue"][0]["position"], 1);
        assert_eq!(json["agent"]["available"], true);
    }

    #[tokio::test(start_paused = true)]
    async fn fila_unica_e_posicoes() {
        let arb = free_arbiter();
        let a = arb.enqueue(Mode::Chat, "a");
        let b = arb.enqueue(Mode::Agent, "b");
        let c = arb.enqueue(Mode::Chat, "c");
        assert_eq!((a.position, b.position, c.position), (1, 2, 3));
        let la = arb.acquire(a).await.unwrap();
        let s = arb.snapshot();
        assert_eq!(
            s.queue.iter().map(|q| q.position).collect::<Vec<_>>(),
            [1, 2]
        );

        let arb2 = arb.clone();
        let hb = tokio::spawn(async move { arb2.acquire(b).await.map(|l| l.id()) });
        settle().await;
        assert!(!hb.is_finished(), "b deve esperar a vez");
        drop(la);
        assert_eq!(hb.await.unwrap().unwrap(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn cancel_encerra_o_acquire() {
        let arb = free_arbiter();
        let a = arb.enqueue(Mode::Chat, "a");
        let b = arb.enqueue(Mode::Chat, "b");
        let la = arb.acquire(a).await.unwrap();
        let arb2 = arb.clone();
        let b_id = b.id;
        let hb = tokio::spawn(async move { arb2.acquire(b).await.map(|_| ()) });
        settle().await;
        assert!(arb.cancel(b_id));
        assert_eq!(hb.await.unwrap(), Err(ArbiterError::Cancelled));
        assert!(!arb.cancel(b_id), "cancelar de novo não faz nada");
        assert!(arb.snapshot().queue.is_empty());
        drop(la);
    }

    #[tokio::test(start_paused = true)]
    async fn descartar_o_future_cancela_o_ticket() {
        let arb = free_arbiter();
        let a = arb.enqueue(Mode::Chat, "a");
        let b = arb.enqueue(Mode::Chat, "b");
        let la = arb.acquire(a).await.unwrap();
        let arb2 = arb.clone();
        let hb = tokio::spawn(async move { arb2.acquire(b).await.map(|_| ()) });
        settle().await;
        hb.abort();
        settle().await;
        assert!(arb.snapshot().queue.is_empty());
        drop(la);
    }

    #[tokio::test(start_paused = true)]
    async fn servidor_ocupado_segura_o_ticket_e_reconsulta() {
        let gate = ScriptGate::new(vec![
            Ok(Some("Claude Local".into())),
            Ok(Some("Claude Local".into())),
        ]);
        let arb = ModeArbiter::new(gate.clone(), ArbiterOptions::default());
        let t = arb.enqueue(Mode::Chat, "oi");
        let arb2 = arb.clone();
        let h = tokio::spawn(async move { arb2.acquire(t).await.map(|l| l.id()) });
        settle().await;

        let s = arb.snapshot();
        assert_eq!(s.external.as_deref(), Some("Claude Local"));
        assert_eq!(s.chat.reason.as_deref(), Some("Ocupado por outro app."));
        assert!(!s.agent.available);
        assert_eq!(s.queue.len(), 1);
        assert_eq!(gate.calls(), 1);

        // Antes do intervalo não reconsulta.
        tokio::time::advance(Duration::from_millis(1900)).await;
        settle().await;
        assert_eq!(gate.calls(), 1);
        assert!(!h.is_finished());

        tokio::time::advance(Duration::from_millis(200)).await;
        settle().await;
        assert_eq!(gate.calls(), 2);
        assert!(!h.is_finished());

        tokio::time::advance(Duration::from_secs(2)).await;
        assert_eq!(h.await.unwrap().unwrap(), 0);
        let s = arb.snapshot();
        assert!(s.external.is_none());
        assert!(s.active.is_none(), "o lease foi solto ao fim da tarefa");
        assert_eq!(gate.calls(), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn erro_do_gate_nao_concede_e_tenta_de_novo() {
        let gate = ScriptGate::new(vec![Err("sem resposta".into())]);
        let opts = ArbiterOptions {
            recheck_interval: Duration::from_secs(1),
            ..Default::default()
        };
        let arb = ModeArbiter::new(gate.clone(), opts);
        let t = arb.enqueue(Mode::Agent, "x");
        let arb2 = arb.clone();
        let h = tokio::spawn(async move { arb2.acquire(t).await.map(|_| ()) });
        settle().await;

        let s = arb.snapshot();
        assert!(s.active.is_none());
        let err = s.gate_error.expect("deve expor o erro");
        assert!(err.contains("sem resposta"), "{err}");
        assert!(!s.agent.available);

        tokio::time::advance(Duration::from_secs(1)).await;
        h.await.unwrap().unwrap();
        assert_eq!(gate.calls(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn espera_maxima_esgota() {
        let gate = ScriptGate::new(
            (0..100)
                .map(|_| Ok(Some("outro".to_string())))
                .collect::<Vec<_>>(),
        );
        let opts = ArbiterOptions {
            max_wait: Some(Duration::from_secs(5)),
            ..Default::default()
        };
        let arb = ModeArbiter::new(gate, opts);
        let t = arb.enqueue(Mode::Chat, "x");
        let err = arb.acquire(t).await.map(|_| ()).unwrap_err();
        assert_eq!(err, ArbiterError::Timeout);
        assert_eq!(err.to_string(), "Tempo de espera esgotado.");
        let s = arb.snapshot();
        assert!(s.queue.is_empty() && s.external.is_none());
        assert!(s.chat.available);
    }

    #[tokio::test(start_paused = true)]
    async fn espera_maxima_na_fila_atras_de_outro_lease() {
        let opts = ArbiterOptions {
            max_wait: Some(Duration::from_secs(3)),
            ..Default::default()
        };
        let arb = ModeArbiter::new(Arc::new(FreeGate), opts);
        let a = arb.enqueue(Mode::Agent, "a");
        let la = arb.acquire(a).await.unwrap();
        let b = arb.enqueue(Mode::Chat, "b");
        let err = arb.acquire(b).await.map(|_| ()).unwrap_err();
        assert_eq!(err, ArbiterError::Timeout);
        drop(la);
    }

    #[derive(Clone, Debug)]
    enum Op {
        Enqueue(bool),
        Cancel(usize),
        Abort(usize),
        Release,
    }

    fn op_strategy() -> impl Strategy<Value = Op> {
        prop_oneof![
            4 => any::<bool>().prop_map(Op::Enqueue),
            2 => any::<usize>().prop_map(Op::Cancel),
            1 => any::<usize>().prop_map(Op::Abort),
            3 => Just(Op::Release),
        ]
    }

    struct Pending {
        id: u64,
        handle: JoinHandle<()>,
    }

    /// Roda a sequência contra um modelo simples (fila + ativo) e confere o árbitro a cada passo.
    fn run_ops(ops: Vec<Op>) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap();
        rt.block_on(async move {
            let arb = free_arbiter();
            let leases: Arc<Mutex<Vec<Lease>>> = Arc::default();
            let grants: Arc<Mutex<Vec<u64>>> = Arc::default();
            let mut pending: Vec<Pending> = Vec::new();
            let mut active: Option<u64> = None;
            let mut expected_grants: Vec<u64> = Vec::new();

            for op in ops {
                match op {
                    Op::Enqueue(agent) => {
                        let mode = if agent { Mode::Agent } else { Mode::Chat };
                        let ticket = arb.enqueue(mode, "t");
                        let id = ticket.id;
                        let (arb2, leases2, grants2) =
                            (arb.clone(), leases.clone(), grants.clone());
                        let handle = tokio::spawn(async move {
                            if let Ok(lease) = arb2.acquire(ticket).await {
                                grants2.lock().unwrap().push(id);
                                leases2.lock().unwrap().push(lease);
                            }
                        });
                        pending.push(Pending { id, handle });
                    }
                    Op::Cancel(k) if !pending.is_empty() => {
                        let p = pending.remove(k % pending.len());
                        assert!(arb.cancel(p.id));
                        p.handle.await.unwrap();
                    }
                    Op::Abort(k) if !pending.is_empty() => {
                        pending.remove(k % pending.len()).handle.abort();
                    }
                    Op::Release if active.is_some() => {
                        let lease = leases.lock().unwrap().pop();
                        drop(lease);
                        active = None;
                    }
                    _ => {}
                }
                settle().await;

                // Modelo: com o servidor livre, o primeiro da fila assume assim que não há ativo.
                if active.is_none() && !pending.is_empty() {
                    let p = pending.remove(0);
                    active = Some(p.id);
                    expected_grants.push(p.id);
                }

                let held = leases.lock().unwrap().len();
                assert_eq!(
                    held,
                    usize::from(active.is_some()),
                    "dois leases ao mesmo tempo"
                );
                assert_eq!(
                    *grants.lock().unwrap(),
                    expected_grants,
                    "ordem FIFO quebrada"
                );
                let s = arb.snapshot();
                assert_eq!(s.active.as_ref().map(|a| a.id), active);
                let queue_ids: Vec<u64> = s.queue.iter().map(|q| q.id).collect();
                let model_ids: Vec<u64> = pending.iter().map(|p| p.id).collect();
                assert_eq!(queue_ids, model_ids);
                let positions: Vec<usize> = s.queue.iter().map(|q| q.position).collect();
                assert_eq!(positions, (1..=queue_ids.len()).collect::<Vec<_>>());
                if let Some(a) = &s.active {
                    let (own, other) = match a.mode {
                        Mode::Chat => (&s.chat, &s.agent),
                        Mode::Agent => (&s.agent, &s.chat),
                    };
                    assert!(own.available && !other.available);
                } else {
                    assert!(s.chat.available && s.agent.available);
                }
            }
        });
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn nunca_dois_leases_e_fifo(ops in prop::collection::vec(op_strategy(), 1..40)) {
            run_ops(ops);
        }
    }
}
