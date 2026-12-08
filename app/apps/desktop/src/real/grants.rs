//! Pedidos de leitura da memória: a ponte MCP pergunta ao corretor, que pergunta à interface.
//!
//! O corretor (`memory::broker`) já nega no prazo e audita tudo; aqui só se decide com a
//! resposta do usuário. Tudo falha fechado: sem rodada ativa, sem resposta ou com a janela
//! fechada, a leitura é negada.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use memory::Scope;
use memory::broker::{Decision, GrantDecider, GrantQuery};

use super::pending::Pending;
use super::sink::{ActiveSink, next_id};
use crate::backend::{ChatEvent, MemoryGrantAnswer, MemoryGrantRequest, MemoryScope};

pub fn to_ui(scope: Scope) -> MemoryScope {
    match scope {
        Scope::Profile => MemoryScope::Profile,
        Scope::Projects => MemoryScope::Projects,
        Scope::Memories => MemoryScope::Memories,
    }
}

pub fn from_ui(scope: MemoryScope) -> Scope {
    match scope {
        MemoryScope::Profile => Scope::Profile,
        MemoryScope::Projects => Scope::Projects,
        MemoryScope::Memories => Scope::Memories,
    }
}

fn scope_label(scope: Scope) -> &'static str {
    match scope {
        Scope::Profile => "o seu perfil",
        Scope::Projects => "os seus projetos",
        Scope::Memories => "as suas memórias",
    }
}

/// Quem decide os pedidos de memória.
pub struct UiGrantDecider {
    pending: Arc<Pending<Vec<MemoryScope>>>,
    active: Arc<ActiveSink>,
    /// Escopos liberados sem pergunta para a próxima sessão de agente.
    armed: Mutex<HashSet<Scope>>,
    /// Escopos já liberados por sessão do corretor.
    session_grants: Mutex<HashMap<String, HashSet<Scope>>>,
    answer_timeout: Duration,
}

impl UiGrantDecider {
    pub fn new(active: Arc<ActiveSink>, answer_timeout: Duration) -> Self {
        Self {
            pending: Arc::new(Pending::default()),
            active,
            armed: Mutex::new(HashSet::new()),
            session_grants: Mutex::new(HashMap::new()),
            answer_timeout,
        }
    }

    /// Resposta da interface: a um pedido (`request_id`) ou liberação espontânea.
    pub fn answer(&self, answer: MemoryGrantAnswer) {
        match answer.request_id {
            Some(id) => {
                // Pedido já expirado: nada a fazer, o corretor já negou.
                self.pending.resolve(&id, answer.scopes);
            }
            None => {
                let mut armed = self.armed.lock().unwrap_or_else(PoisonError::into_inner);
                armed.clear();
                armed.extend(answer.scopes.into_iter().map(from_ui));
            }
        }
    }

    /// Uma sessão de agente nasceu: ela herda o que o usuário liberou "para a próxima conversa".
    pub fn start_session(&self, session_id: &str) {
        let scopes =
            std::mem::take(&mut *self.armed.lock().unwrap_or_else(PoisonError::into_inner));
        let mut grants = self
            .session_grants
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if scopes.is_empty() {
            grants.remove(session_id);
        } else {
            grants.insert(session_id.to_owned(), scopes);
        }
    }

    pub fn end_session(&self, session_id: &str) {
        self.session_grants
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(session_id);
    }

    fn pre_granted(&self, session_id: &str, scope: Scope) -> bool {
        self.session_grants
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(session_id)
            .is_some_and(|set| set.contains(&scope))
    }
}

impl GrantDecider for UiGrantDecider {
    async fn decide(&self, query: &GrantQuery) -> Decision {
        if self.pre_granted(&query.session_id, query.scope) {
            return Decision::AllowSession;
        }
        let id = next_id("mem");
        let waiter = self.pending.register(id.clone());
        let detail = if query.query.trim().is_empty() {
            String::new()
        } else {
            let short: String = query.query.chars().take(80).collect();
            format!(": \"{short}\"")
        };
        let _hold = self.active.hold();
        let shown = self
            .active
            .emit(ChatEvent::MemoryGrantRequest(MemoryGrantRequest {
                id,
                scopes: vec![to_ui(query.scope)],
                reason: format!(
                    "{} pede para ler {} (ferramenta {}{}).",
                    query.subject,
                    scope_label(query.scope),
                    query.action,
                    detail
                ),
            }));
        if !shown {
            return Decision::Deny;
        }
        match waiter.wait(self.answer_timeout).await {
            Some(scopes) if scopes.contains(&to_ui(query.scope)) => Decision::AllowSession,
            _ => Decision::Deny,
        }
    }
}
