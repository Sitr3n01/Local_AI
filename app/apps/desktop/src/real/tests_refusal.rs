//! "Não cabe agora" no modo agente: o edge recusa o modelo por memória e cada motor mostra o erro
//! do jeito dele. O app reconhece a recusa e oferece o degrau que cabe, como no chat. Contra o
//! `mock-llm` (`set_capacity_refusal` com `set_capacity_refusal_all_routes`); nada toca o servidor
//! real.

use std::time::Duration;

use engines::EngineKind;
use mock_llm::{CapacityRefusal, Scenario};

use super::tests::{
    Events, Harness, agent_request, engine_available, harness, harness_with, work_dir,
};
use crate::backend::{Backend, ChatEvent, ChatRequest, DoneReason, HistoryRole, Holder, Refusal};

const MODEL: &str = "mock-agent";
/// A frase que o edge escreve numa recusa por VRAM (`refusal.go`).
const EDGE_TEXT: &str = "Não há VRAM livre para o modelo mock-agent agora: ele precisa de 8,2 GiB e há 4,9 GiB livres. Faltam 3,3 GiB.";
/// Um texto que não é o do edge: o app só reconhece a recusa pelo status do servidor.
const PLAIN_TEXT: &str = "sem memória para este contexto (mock)";

/// O mock publica dois degraus (o automático pede o `64k`, que não cabe) e recusa em todas as
/// rotas dos motores; só o `32k` cabe.
fn refuse(h: &Harness, message: &str) {
    h.mock.set_model_cia(
        MODEL,
        Some(mock_llm::example_cia(&[("32k", 32768), ("64k", 65536)])),
    );
    h.mock.set_capacity_refusal(Some(CapacityRefusal {
        model: MODEL.into(),
        message: message.into(),
        fits: Some("32k".into()),
    }));
    h.mock.set_capacity_refusal_all_routes(true);
}

async fn turn(h: &Harness, run: &str, kind: EngineKind, retry_at: Option<&str>) -> Events {
    let events = Events::default();
    let req = ChatRequest {
        context: retry_at.map(str::to_owned),
        retry: retry_at.is_some(),
        ..agent_request(run, kind, "diga olá")
    };
    h.backend.chat_send(req, events.sink()).await.unwrap();
    events
}

/// A mensagem e a recusa do erro da rodada.
fn refusal_of(events: &Events) -> Option<(String, Refusal)> {
    events.all().into_iter().find_map(|e| match e {
        ChatEvent::Error {
            message,
            refusal: Some(refusal),
            ..
        } => Some((message, refusal)),
        _ => None,
    })
}

/// A recusa chega como recusa, a vaga volta, o "Tentar com 32k" completa e a mensagem do usuário
/// fica guardada uma vez só.
async fn assert_refusal_and_retry(h: &Harness, kind: EngineKind, expected_text: Option<&str>) {
    let first = turn(h, "r1", kind, None).await;
    let (message, refusal) =
        refusal_of(&first).unwrap_or_else(|| panic!("sem recusa: {:?}", first.all()));
    if let Some(text) = expected_text {
        assert_eq!(message, text);
    }
    assert_eq!(
        refusal,
        Refusal {
            model: MODEL.into(),
            fits: Some("32k".into()),
        }
    );
    assert_eq!(first.done(), None, "{:?}", first.all());
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
    // nada do assistente fica guardado (o texto do erro que o motor mostrou não é resposta)
    let saved = h.backend.conversation_get("c1".into()).await.unwrap();
    assert_eq!(saved.messages.len(), 1, "{:?}", saved.messages);

    let again = turn(h, "r2", kind, Some("32k")).await;
    assert_eq!(again.error(), None, "{:?}", again.all());
    assert_eq!(again.done(), Some(DoneReason::Completed));
    let saved = h.backend.conversation_get("c1".into()).await.unwrap();
    let roles: Vec<_> = saved.messages.iter().map(|m| m.role).collect();
    assert_eq!(
        roles,
        [HistoryRole::User, HistoryRole::Assistant],
        "a mensagem repetida não volta ao banco"
    );
    let sent = super::tests::model_requests(&h.mock);
    let last = sent.last().expect("pedido do agente");
    assert!(
        last.headers
            .iter()
            .any(|(k, v)| k == "x-cia-context" && v == "32k"),
        "{:?}",
        last.headers
    );
    h.backend.shutdown().await;
}

/// O Codex mostra o erro do edge como a resposta (`unexpected status 503 …: <mensagem>`). Com a
/// frase do edge, o app a reconhece sozinho.
#[tokio::test(flavor = "multi_thread")]
async fn codex_shows_the_edge_refusal_as_text_and_the_app_turns_it_into_a_refusal() {
    if !engine_available(EngineKind::Codex) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    refuse(&h, EDGE_TEXT);
    h.backend.models_list().await.unwrap();
    assert_refusal_and_retry(&h, EngineKind::Codex, Some(EDGE_TEXT)).await;
}

/// O Claude mostra `API Error: 400 <mensagem>`: sem `code` na rota Anthropic, quem confirma é o
/// status do servidor (o degrau que cabe é menor que o pedido).
#[tokio::test(flavor = "multi_thread")]
async fn claude_shows_a_400_and_the_status_confirms_the_refusal() {
    if !engine_available(EngineKind::Claude) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    refuse(&h, PLAIN_TEXT);
    h.backend.models_list().await.unwrap();
    assert_refusal_and_retry(&h, EngineKind::Claude, Some(PLAIN_TEXT)).await;
}

/// O OpenCode não mostra erro nenhum: repete a chamada até o app notar que nada avança. Com o
/// status confirmando a recusa, a parada vira "Não cabe agora".
#[tokio::test(flavor = "multi_thread")]
async fn opencode_stalls_silently_and_the_status_turns_the_stall_into_a_refusal() {
    if !engine_available(EngineKind::OpenCode) {
        return;
    }
    let work = work_dir();
    let h = harness_with(Scenario::Text, Some(work.path()), |d| {
        d.agent_stall_timeout = Duration::from_secs(3);
    })
    .await;
    refuse(&h, PLAIN_TEXT);
    h.backend.models_list().await.unwrap();
    let first = turn(&h, "r1", EngineKind::OpenCode, None).await;
    let (message, refusal) =
        refusal_of(&first).unwrap_or_else(|| panic!("sem recusa: {:?}", first.all()));
    assert!(message.contains("recusou o modelo mock-agent"), "{message}");
    assert!(message.contains("contexto de 64k"), "{message}");
    assert_eq!(refusal.fits.as_deref(), Some("32k"));
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
    assert_eq!(
        h.backend.inner().agents.lock().await.len(),
        0,
        "a sessão travada não é reaproveitada"
    );

    let again = turn(&h, "r2", EngineKind::OpenCode, Some("32k")).await;
    assert_eq!(again.error(), None, "{:?}", again.all());
    assert_eq!(again.done(), Some(DoneReason::Completed));
    h.backend.shutdown().await;
}
