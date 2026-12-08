//! A linha de estado da conversa: o que o servidor faz com o pedido enquanto não aparece nada
//! novo na resposta (carregando o modelo, lendo o contexto, gerando sem texto visível, atendendo
//! outro programa). Ela lê o mesmo retrato do painel do servidor, uma vez por segundo, só
//! enquanto a rodada dura, e avisa a interface quando a fase muda ou o número dela anda.
//!
//! O servidor ainda não diz quantos tokens do prompt já leu: a leitura mostra o tempo.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::Notify;

use super::{Inner, emit, lock};
use crate::backend::{ChatEvent, EventSink};
use crate::server_view::ServerView;

/// Intervalo das leituras.
const TICK: Duration = Duration::from_secs(1);
/// Sem nada novo na resposta por este tempo, a rodada está quieta e a linha pode aparecer.
const QUIET: Duration = Duration::from_secs(2);

/// O que a linha mostra.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub(super) phase: &'static str,
    pub(super) progress: Option<f64>,
    pub(super) tokens: Option<u32>,
    pub(super) client: Option<String>,
}

impl Line {
    const NONE: Self = Self {
        phase: "none",
        progress: None,
        tokens: None,
        client: None,
    };

    fn of(phase: &'static str) -> Self {
        Self {
            phase,
            ..Self::NONE
        }
    }
}

/// A linha a partir do retrato do servidor. `quiet` diz se a rodada está há [`QUIET`] sem texto,
/// raciocínio, ferramenta ou pedido novo: com coisa aparecendo, a própria resposta é o retorno.
pub(super) fn line_for(view: &ServerView, quiet: bool) -> Line {
    if !view.online {
        return Line::NONE;
    }
    let other = view
        .queue
        .client
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty() && *c != edge_client::CLIENT_LABEL);
    match view.phase.as_str() {
        "loading" => Line {
            progress: view.load_progress.map(|p| p.clamp(0.0, 1.0)),
            ..Line::of("loading")
        },
        _ if !quiet => Line::NONE,
        _ if other.is_some() && view.queue.active > 0 => Line {
            client: other.map(str::to_owned),
            ..Line::of("waiting")
        },
        "prompt" => Line::of("reading"),
        "generating" => Line {
            tokens: view
                .live
                .as_ref()
                .map(|live| live.output_tokens)
                .filter(|t| *t > 0),
            ..Line::of("thinking")
        },
        _ => Line::NONE,
    }
}

/// A marca do último sinal de vida da resposta, começando quieta. Quem não passa eventos (o Llama
/// Chat repassa bytes) a renova a cada pedaço que chega.
pub(super) fn mark() -> Arc<Mutex<Instant>> {
    let start = Instant::now()
        .checked_sub(QUIET)
        .unwrap_or_else(Instant::now);
    Arc::new(Mutex::new(start))
}

/// Embrulha o destino dos eventos para marcar a hora do último evento que aparece na resposta.
pub(super) fn track(sink: &EventSink) -> (EventSink, Arc<Mutex<Instant>>) {
    let seen = mark();
    let marked = Arc::clone(&seen);
    let sink = Arc::clone(sink);
    let tracked: EventSink = Arc::new(move |event| {
        if matches!(
            event,
            ChatEvent::Delta { .. }
                | ChatEvent::Reasoning { .. }
                | ChatEvent::Tool(_)
                | ChatEvent::PermissionRequest(_)
                | ChatEvent::MemoryGrantRequest(_)
        ) {
            *lock(&marked) = Instant::now();
        }
        sink(event)
    });
    (tracked, seen)
}

/// Acompanha uma rodada até [`Watch::stop`].
pub(super) struct Watch {
    stop: Arc<Notify>,
    task: tokio::task::JoinHandle<()>,
}

impl Watch {
    /// Começa a ler o retrato a cada [`TICK`]. A linha vai para `sink` (o destino cru: ela não
    /// entra na resposta guardada); `seen` é a marca de [`track`].
    pub(super) fn start(inner: Arc<Inner>, sink: EventSink, seen: Arc<Mutex<Instant>>) -> Self {
        let stop = Arc::new(Notify::new());
        let halt = Arc::clone(&stop);
        let task = tokio::spawn(async move {
            let mut shown = Line::NONE;
            let mut since = Instant::now();
            let mut sent_seconds = None;
            loop {
                tokio::select! {
                    () = halt.notified() => break,
                    () = tokio::time::sleep(TICK) => {}
                }
                let view = inner.server_view().await;
                let quiet = lock(&seen).elapsed() >= QUIET;
                let line = line_for(&view, quiet);
                if line.phase != shown.phase {
                    since = Instant::now();
                    sent_seconds = None;
                }
                let seconds = since.elapsed().as_secs();
                // "none" só vai uma vez, para apagar a linha; as outras andam a cada segundo
                let unchanged = line == shown && sent_seconds == Some(seconds);
                if unchanged || (line.phase == "none" && shown.phase == "none") {
                    continue;
                }
                let event = ChatEvent::Status {
                    phase: line.phase.to_owned(),
                    progress: line.progress,
                    seconds,
                    tokens: line.tokens,
                    client: line.client.clone(),
                };
                if emit(&sink, event).is_err() {
                    break;
                }
                sent_seconds = Some(seconds);
                shown = line;
            }
        });
        Self { stop, task }
    }

    /// Para de ler e espera a última leitura terminar, para nenhuma linha chegar depois do fim.
    pub(super) async fn stop(mut self) {
        self.stop.notify_one();
        let _ = (&mut self.task).await;
    }
}

/// Solto sem [`Watch::stop`] (o pedido do Llama Chat acaba dentro do stream da resposta, onde não
/// dá para esperar), para de ler na hora.
impl Drop for Watch {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server_view::{LiveView, QueueView};

    fn view(phase: &str) -> ServerView {
        ServerView {
            online: true,
            phase: phase.into(),
            ..ServerView::default()
        }
    }

    #[test]
    fn the_line_follows_the_server_phase_only_while_the_answer_is_quiet() {
        let mut loading = view("loading");
        loading.load_progress = Some(0.42);
        let line = line_for(&loading, false);
        assert_eq!((line.phase, line.progress), ("loading", Some(0.42)));

        assert_eq!(line_for(&view("prompt"), true).phase, "reading");
        assert_eq!(line_for(&view("prompt"), false).phase, "none");

        let mut silent = view("generating");
        silent.live = Some(LiveView {
            model: "m".into(),
            output_tokens: 312,
            ..LiveView::default()
        });
        let line = line_for(&silent, true);
        assert_eq!((line.phase, line.tokens), ("thinking", Some(312)));
        assert_eq!(line_for(&silent, false).phase, "none");

        assert_eq!(line_for(&view("idle"), true).phase, "none");
        let mut offline = view("loading");
        offline.online = false;
        assert_eq!(line_for(&offline, true).phase, "none");
    }

    #[test]
    fn another_program_on_the_server_means_waiting_and_the_app_does_not() {
        let mut busy = view("generating");
        busy.queue = QueueView {
            active: 1,
            queued: 1,
            client: Some("claude-local".into()),
        };
        let line = line_for(&busy, true);
        assert_eq!(
            (line.phase, line.client.as_deref()),
            ("waiting", Some("claude-local"))
        );
        busy.queue.client = Some(edge_client::CLIENT_LABEL.into());
        assert_eq!(line_for(&busy, true).phase, "thinking");
    }
}
