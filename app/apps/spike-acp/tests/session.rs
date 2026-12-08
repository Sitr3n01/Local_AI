//! Sessões de longa duração (`AgentSession`) com cada motor real contra o LLM falso, sem GPU:
//! vários turnos, permissão interativa e cancelamento. Motor não instalado = teste pulado.

mod common;

use std::time::Duration;

use common::{HangingDecider, RejectAll, ScriptedDecider, prompt, rig};
use engines::{AgentSession, EngineKind, PermissionChoice};
use mock_llm::Scenario;

const MARK_ONE: &str = "MARCADOR_UM_4471";
const MARK_TWO: &str = "MARCADOR_DOIS_4471";

fn is_cancelled(stop: &str) -> bool {
    stop.eq_ignore_ascii_case("cancelled")
}

fn is_end_turn(stop: &str) -> bool {
    stop.eq_ignore_ascii_case("endturn")
}

/// Dois turnos na mesma sessão: a segunda requisição ao modelo leva o histórico do primeiro.
async fn multi_turn(kind: EngineKind) {
    let Some(rig) = rig(kind, Scenario::Text).await else {
        return;
    };
    let session = rig.start(std::sync::Arc::new(RejectAll), Vec::new()).await;
    let id = session.session_id().to_string();
    assert!(!id.is_empty());

    let stop = prompt(&session, kind, &format!("Primeiro turno {MARK_ONE}")).await;
    assert!(is_end_turn(&stop), "{}: stop = {stop}", kind.id());
    let after_first = rig
        .agent_requests()
        .iter()
        .filter(|r| r.body["model"] == mock_llm::MODEL_ID)
        .count();
    assert!(after_first >= 1);

    let stop = prompt(&session, kind, &format!("Segundo turno {MARK_TWO}")).await;
    assert!(is_end_turn(&stop), "{}: stop = {stop}", kind.id());
    assert_eq!(session.session_id(), id, "a sessão deve continuar a mesma");

    // O Codex manda, à parte, um pedido para gerar o título da conversa com um modelo fixo dele
    // (`gpt-5.6-luna`); ele pode chegar entre os turnos, então só contam os pedidos do modelo da sessão.
    let requests: Vec<_> = rig
        .agent_requests()
        .into_iter()
        .filter(|r| r.body["model"] == mock_llm::MODEL_ID)
        .collect();
    assert!(
        requests.len() > after_first,
        "o segundo turno não chegou ao modelo"
    );
    // A primeira requisição só conhece o primeiro turno.
    let first = requests[0].body.to_string();
    assert!(first.contains(MARK_ONE) && !first.contains(MARK_TWO));
    // A última carrega o histórico: o primeiro turno e o segundo.
    let last = requests.last().unwrap().body.to_string();
    assert!(
        last.contains(MARK_ONE) && last.contains(MARK_TWO),
        "{}: o segundo pedido não trouxe o histórico do primeiro",
        kind.id()
    );
    // As duas respostas chegaram como eventos.
    assert_eq!(
        rig.agent_text().matches(mock_llm::TEXT_REPLY).count(),
        2,
        "{}: texto do agente: {:?}",
        kind.id(),
        rig.agent_text()
    );
    session.close().await.unwrap();
}

/// Permissão interativa: um decisor roteirizado aprova o primeiro turno e recusa o segundo.
async fn interactive_permission(kind: EngineKind) {
    let Some(rig) = rig(kind, Scenario::WriteFile).await else {
        return;
    };
    let decider = ScriptedDecider::new(&[PermissionChoice::AllowOnce, PermissionChoice::Reject]);
    let session = rig.start(decider.clone(), Vec::new()).await;
    let file = rig.workspace.join(mock_llm::FILE_NAME);
    let ask = "Crie o arquivo ola.txt no diretório de trabalho.";

    let stop = prompt(&session, kind, ask).await;
    assert!(is_end_turn(&stop), "{}: stop = {stop}", kind.id());
    assert_eq!(
        std::fs::read_to_string(&file).ok().as_deref(),
        Some(mock_llm::FILE_CONTENT),
        "{}: o arquivo aprovado não foi criado",
        kind.id()
    );
    assert_eq!(decider.seen().len(), 1);

    std::fs::remove_file(&file).unwrap();
    let stop = prompt(&session, kind, ask).await;
    // Codex encerra o turno como `Cancelled` ao recusar; os outros seguem até `EndTurn`.
    assert!(
        is_end_turn(&stop) || is_cancelled(&stop),
        "{}: stop = {stop}",
        kind.id()
    );
    assert!(
        !file.exists(),
        "{}: o arquivo foi criado apesar da recusa",
        kind.id()
    );

    let seen = decider.seen();
    assert_eq!(
        seen.len(),
        2,
        "{}: pedidos: {seen:?}; resultados de ferramenta: {:?}",
        kind.id(),
        rig.mock.tool_results()
    );
    for p in &seen {
        assert_eq!(p.session_id, session.session_id());
        assert!(!p.tool_call_id.is_empty());
        assert!(!p.title.is_empty(), "{}: pedido sem título", kind.id());
        let describes_file = p.title.contains(mock_llm::FILE_NAME)
            || p.raw_input
                .as_ref()
                .is_some_and(|v| v.to_string().contains(mock_llm::FILE_NAME));
        assert!(
            describes_file,
            "{}: o pedido não menciona o arquivo: {p:?}",
            kind.id()
        );
        let kinds: Vec<&str> = p.options.iter().map(|o| o.kind.as_str()).collect();
        assert!(kinds.contains(&"allow_once"), "{}: {kinds:?}", kind.id());
        assert!(
            kinds.iter().any(|k| k.starts_with("reject")),
            "{}: {kinds:?}",
            kind.id()
        );
        assert!(p.options.iter().all(|o| !o.option_id.is_empty()));
    }
    session.close().await.unwrap();
}

/// Cancelamento no meio de um turno longo (o mock demora entre os pedaços).
async fn cancel_during_long_turn(kind: EngineKind) {
    let Some(rig) = rig(kind, Scenario::Text).await else {
        return;
    };
    rig.mock.set_token_delay(Duration::from_secs(30));
    let session = std::sync::Arc::new(rig.start(std::sync::Arc::new(RejectAll), Vec::new()).await);
    let turn = {
        let session = session.clone();
        tokio::spawn(async move { session.prompt("Responda devagar.").await })
    };
    rig.wait_agent_request(Duration::from_secs(120)).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let t0 = std::time::Instant::now();
    session.cancel().await.unwrap();
    let stop = tokio::time::timeout(Duration::from_secs(20), turn)
        .await
        .unwrap_or_else(|_| panic!("{}: o turno não terminou após o cancelamento", kind.id()))
        .unwrap()
        .unwrap();
    assert!(is_cancelled(&stop), "{}: stop = {stop}", kind.id());
    assert!(t0.elapsed() < Duration::from_secs(20));
    let session = std::sync::Arc::try_unwrap(session)
        .ok()
        .expect("só uma referência");
    tokio::time::timeout(Duration::from_secs(20), session.close())
        .await
        .expect("close travou")
        .unwrap();
}

/// Decisor que nunca responde: o cancelamento libera o pedido pendente e o turno termina.
async fn cancel_with_silent_decider(kind: EngineKind) {
    let Some(rig) = rig(kind, Scenario::WriteFile).await else {
        return;
    };
    let decider = HangingDecider::new();
    let session = std::sync::Arc::new(rig.start(decider.clone(), Vec::new()).await);
    let turn = {
        let session = session.clone();
        tokio::spawn(async move { session.prompt("Crie o arquivo ola.txt.").await })
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while *decider.asked.lock().unwrap() == 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "{}: o pedido de permissão não chegou",
            kind.id()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    session.cancel().await.unwrap();
    let stop = tokio::time::timeout(Duration::from_secs(20), turn)
        .await
        .unwrap_or_else(|_| panic!("{}: o turno travou esperando o decisor", kind.id()))
        .unwrap()
        .unwrap();
    assert!(is_cancelled(&stop), "{}: stop = {stop}", kind.id());
    assert!(!rig.workspace.join(mock_llm::FILE_NAME).exists());
    let session = std::sync::Arc::try_unwrap(session)
        .ok()
        .expect("só uma referência");
    tokio::time::timeout(Duration::from_secs(20), session.close())
        .await
        .expect("close travou")
        .unwrap();
}

/// `close` com um turno parado num pedido que ninguém responde (quem chamou `prompt` desistiu)
/// também não trava, e o turno pendente é cancelado.
async fn close_with_silent_decider(kind: EngineKind) {
    let Some(rig) = rig(kind, Scenario::WriteFile).await else {
        return;
    };
    let decider = HangingDecider::new();
    let session = std::sync::Arc::new(rig.start(decider.clone(), Vec::new()).await);
    let turn = {
        let session = session.clone();
        tokio::spawn(async move { session.prompt("Crie o arquivo ola.txt.").await })
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while *decider.asked.lock().unwrap() == 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "{}: o pedido de permissão não chegou",
            kind.id()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    turn.abort();
    let _ = turn.await;
    let session = std::sync::Arc::try_unwrap(session)
        .ok()
        .expect("só uma referência");
    tokio::time::timeout(Duration::from_secs(20), session.close())
        .await
        .unwrap_or_else(|_| panic!("{}: close travou", kind.id()))
        .unwrap();
    assert!(!rig.workspace.join(mock_llm::FILE_NAME).exists());
}

#[test]
fn agent_session_e_send_sync_static() {
    fn check<T: Send + Sync + 'static>() {}
    check::<AgentSession>();
}

per_engine!(multi_turn);
per_engine!(interactive_permission);
per_engine!(cancel_during_long_turn);
per_engine!(cancel_with_silent_decider);
per_engine!(close_with_silent_decider);
