//! O destino dos eventos da rodada em andamento, compartilhado com quem pergunta ao usuário
//! no meio dela (permissões do agente e pedidos de memória).

use std::collections::{HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::backend::{ChatEvent, EventSink};

/// Manda um evento à interface; o erro vira texto e encerra a rodada.
pub fn emit(sink: &EventSink, event: ChatEvent) -> Result<(), String> {
    sink(event).map_err(|_| "A janela deixou de acompanhar esta resposta.".to_owned())
}

/// Id novo e único no processo para pedidos que a interface responde (`perm-3`).
pub fn next_id(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    format!("{prefix}-{}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// Quantas assinaturas de eventos recentes contam como "já vistas" (veja [`ActiveSink::note`]).
const RECENT_SIGNATURES: usize = 32;

/// Canal da rodada de agente em curso (no máximo uma: o árbitro só dá uma vaga). Também marca o
/// último progresso do motor, para o app notar quando o agente para de avançar.
pub struct ActiveSink {
    sink: Mutex<Option<EventSink>>,
    last_progress: Mutex<Instant>,
    /// Assinaturas dos últimos eventos de progresso.
    recent: Mutex<VecDeque<u64>>,
    /// Ferramentas começadas e ainda não terminadas (uma delas pode demorar sem emitir nada).
    open_tools: Mutex<HashSet<String>>,
    /// Quantas perguntas ao usuário esperam resposta (o agente parado nelas não está travado).
    holds: AtomicUsize,
}

impl Default for ActiveSink {
    fn default() -> Self {
        Self {
            sink: Mutex::new(None),
            last_progress: Mutex::new(Instant::now()),
            recent: Mutex::new(VecDeque::new()),
            open_tools: Mutex::new(HashSet::new()),
            holds: AtomicUsize::new(0),
        }
    }
}

/// Enquanto existe, o agente espera o usuário e o relógio de progresso não corre.
pub struct Hold<'a>(&'a ActiveSink);

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        self.0.holds.fetch_sub(1, Ordering::AcqRel);
        self.0.touch();
    }
}

impl ActiveSink {
    pub fn set(&self, sink: EventSink) {
        *self.sink.lock().unwrap_or_else(PoisonError::into_inner) = Some(sink);
        self.recent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.open_tools
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.touch();
    }

    pub fn clear(&self) {
        *self.sink.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// O motor andou: texto, raciocínio ou ferramenta.
    pub fn touch(&self) {
        *self
            .last_progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    /// Um evento do motor chegou. Só conta como progresso o que o motor ainda não disse há pouco:
    /// um motor preso num laço de tentativas repete as mesmas mensagens, e isso não é avanço.
    pub fn note(&self, signature: &str) {
        let mut hasher = DefaultHasher::new();
        signature.hash(&mut hasher);
        let key = hasher.finish();
        let mut recent = self.recent.lock().unwrap_or_else(PoisonError::into_inner);
        if recent.contains(&key) {
            return;
        }
        if recent.len() >= RECENT_SIGNATURES {
            recent.pop_front();
        }
        recent.push_back(key);
        drop(recent);
        self.touch();
    }

    /// Uma ferramenta começou (`open`) ou terminou (`!open`): enquanto há uma aberta, o motor
    /// pode ficar quieto sem estar travado.
    pub fn tool(&self, id: &str, open: bool) {
        let mut tools = self
            .open_tools
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if open {
            tools.insert(id.to_owned());
        } else {
            tools.remove(id);
        }
        drop(tools);
        self.touch();
    }

    /// Pausa o relógio de progresso até o fim da pergunta ao usuário.
    pub fn hold(&self) -> Hold<'_> {
        self.holds.fetch_add(1, Ordering::AcqRel);
        Hold(self)
    }

    /// Há quanto tempo o motor não avança; `None` enquanto espera o usuário ou roda uma ferramenta.
    pub fn idle_for(&self) -> Option<Duration> {
        let tools_open = !self
            .open_tools
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty();
        if self.holds.load(Ordering::Acquire) > 0 || tools_open {
            return None;
        }
        let last = *self
            .last_progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Some(last.elapsed())
    }

    /// `true` se havia uma rodada ativa e a interface recebeu o evento.
    pub fn emit(&self, event: ChatEvent) -> bool {
        let sink = self
            .sink
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        sink.is_some_and(|sink| sink(event).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_clock_runs_and_pauses_while_the_user_is_asked() {
        let active = ActiveSink::default();
        std::thread::sleep(Duration::from_millis(30));
        assert!(active.idle_for().unwrap() >= Duration::from_millis(30));
        active.touch();
        assert!(active.idle_for().unwrap() < Duration::from_millis(30));
        let hold = active.hold();
        assert_eq!(active.idle_for(), None, "esperar o usuário não conta");
        drop(hold);
        assert!(active.idle_for().unwrap() < Duration::from_millis(30));
    }

    #[test]
    fn repeated_events_are_not_progress_and_a_running_tool_is_not_a_stall() {
        let active = ActiveSink::default();
        active.note("agent_message_chunk|Teste do motor");
        std::thread::sleep(Duration::from_millis(40));
        active.note("agent_message_chunk|Teste do motor");
        assert!(
            active.idle_for().unwrap() >= Duration::from_millis(40),
            "a mesma mensagem de novo não é avanço"
        );
        active.note("agent_message_chunk|outra coisa");
        assert!(active.idle_for().unwrap() < Duration::from_millis(40));
        active.tool("t1", true);
        assert_eq!(active.idle_for(), None, "ferramenta em execução");
        active.tool("t1", false);
        assert!(active.idle_for().is_some());
    }
}
