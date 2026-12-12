//! Pedidos de leitura da memória: a ponte MCP pergunta ao corretor, que pergunta à interface.
//!
//! O corretor (`memory::broker`) já nega no prazo e audita tudo; aqui só se decide com a
//! resposta do usuário. Tudo falha fechado: sem rodada ativa, sem resposta ou com a janela
//! fechada, a leitura é negada.

use std::sync::Arc;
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

fn scope_label(scope: Scope) -> &'static str {
    match scope {
        Scope::Profile => "o seu perfil",
        Scope::Projects => "os seus projetos",
        Scope::Memories => "as suas memórias",
    }
}

/// Folga de espera do decisor sobre o prazo do corretor, para nunca ficar preso se ele sumir.
const WAIT_MARGIN: Duration = Duration::from_secs(5);

/// Quem decide os pedidos de memória.
pub struct UiGrantDecider {
    pub(super) pending: Arc<Pending<Vec<MemoryScope>>>,
    active: Arc<ActiveSink>,
    /// O prazo do corretor: é ele que nega sem resposta, e é o que a interface mostra.
    decide_timeout: Duration,
}

impl UiGrantDecider {
    /// `decide_timeout` é o prazo do corretor (`Broker::bind`); o decisor espera um pouco mais.
    pub fn new(active: Arc<ActiveSink>, decide_timeout: Duration) -> Self {
        Self {
            pending: Arc::new(Pending::default()),
            active,
            decide_timeout,
        }
    }

    /// Resposta da interface a um pedido. `false`: o pedido já expirou e o corretor já negou.
    pub fn answer(&self, answer: MemoryGrantAnswer) -> bool {
        self.pending.resolve(&answer.request_id, answer.scopes)
    }
}

impl GrantDecider for UiGrantDecider {
    async fn decide(&self, query: &GrantQuery) -> Decision {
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
                timeout_secs: self.decide_timeout.as_secs(),
            }));
        if !shown {
            return Decision::Deny;
        }
        match waiter.wait(self.decide_timeout + WAIT_MARGIN).await {
            Some(scopes) if scopes.contains(&to_ui(query.scope)) => Decision::AllowSession,
            _ => Decision::Deny,
        }
    }
}
