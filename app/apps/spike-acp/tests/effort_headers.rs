//! A1 e A8: o esforço de raciocínio e o rótulo `X-CIA-Client` chegam ao modelo por cada motor
//! (OpenCode, Claude e Codex), contra o LLM falso. Motor não instalado = teste pulado.
//!
//! Campo de esforço que cada motor manda:
//! - OpenCode (Chat): `reasoning_effort`;
//! - Codex (Responses): `reasoning.effort`;
//! - Claude (Anthropic): `output_config.effort`. O gateway do edge decodifica e DESCARTA esse
//!   campo (`anthropic.go`), então aqui só se prova que o CLI o manda, não que o modelo o recebe.

mod common;

use std::sync::Arc;

use common::{RejectAll, Rig, prompt, rig, rig_with_effort};
use engines::{CLIENT_HEADER, CLIENT_LABEL, EngineKind};
use mock_llm::{Recorded, Scenario, Wire};

/// Faz um turno de texto e encerra a sessão.
async fn one_turn(rig: &Rig, kind: EngineKind) {
    let session = rig.start(Arc::new(RejectAll), Vec::new()).await;
    prompt(&session, kind, "Diga oi.").await;
    session.close().await.unwrap();
}

/// O esforço que a requisição de modelo carrega, no campo da API do motor.
fn sent_effort(r: &Recorded) -> Option<String> {
    let value = match r.wire? {
        Wire::Chat => r.body.get("reasoning_effort"),
        Wire::Responses => r.body.pointer("/reasoning/effort"),
        Wire::Anthropic => r.body.pointer("/output_config/effort"),
    };
    value.and_then(|v| v.as_str()).map(str::to_owned)
}

fn header<'a>(r: &'a Recorded, name: &str) -> Option<&'a str> {
    r.headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Cada requisição de agente do motor leva o esforço pedido.
async fn effort_in_body(kind: EngineKind) {
    for effort in ["low", "medium", "high"] {
        let Some(rig) = rig_with_effort(kind, Scenario::Text, Some(effort)).await else {
            return;
        };
        one_turn(&rig, kind).await;
        let requests = rig.agent_requests();
        assert!(!requests.is_empty(), "{}: nenhuma requisição", kind.id());
        for r in &requests {
            assert_eq!(
                sent_effort(r).as_deref(),
                Some(effort),
                "{}: esforço errado em {} {}",
                kind.id(),
                r.method,
                r.path,
            );
        }
        if kind == EngineKind::Claude {
            // O esforço do Claude vai por variável de ambiente; o raciocínio por orçamento
            // de tokens continua desligado (o gateway recusa blocos `thinking` no histórico).
            let env = &rig.command.env;
            assert_eq!(env["CLAUDE_CODE_EFFORT_LEVEL"], effort);
            assert!(!env.contains_key("MAX_THINKING_TOKENS"));
        }
    }
}

/// Sem esforço, nenhum motor manda um esforço que o app não pediu, com a exceção dos padrões
/// próprios dos motores: o Codex recebe "none" explícito (senão mandaria "medium") e o Claude
/// manda o "high" padrão do CLI, que o gateway descarta.
async fn no_effort_requested(kind: EngineKind) {
    let Some(rig) = rig(kind, Scenario::Text).await else {
        return;
    };
    one_turn(&rig, kind).await;
    let requests = rig.agent_requests();
    assert!(!requests.is_empty(), "{}: nenhuma requisição", kind.id());
    let expected = match kind {
        EngineKind::OpenCode => None,
        EngineKind::Codex => Some("none"),
        _ => Some("high"),
    };
    for r in &requests {
        assert_eq!(
            sent_effort(r).as_deref(),
            expected,
            "{}: esforço inesperado em {}",
            kind.id(),
            r.path
        );
        if kind == EngineKind::OpenCode {
            assert!(r.body.get("reasoning").is_none() && r.body.get("thinking").is_none());
        }
    }
    if kind == EngineKind::Claude {
        assert!(!rig.command.env.contains_key("CLAUDE_CODE_EFFORT_LEVEL"));
    }
}

/// Toda requisição que o motor faz ao servidor de modelo leva `X-CIA-Client: ia-sh`.
async fn client_header_on_every_request(kind: EngineKind) {
    let Some(rig) = rig(kind, Scenario::Text).await else {
        return;
    };
    one_turn(&rig, kind).await;
    assert!(!rig.agent_requests().is_empty());
    for r in &rig.mock.recorded() {
        assert_eq!(
            header(r, CLIENT_HEADER),
            Some(CLIENT_LABEL),
            "{}: {} {} sem {CLIENT_HEADER}",
            kind.id(),
            r.method,
            r.path,
        );
    }
}

per_engine!(effort_in_body);
per_engine!(no_effort_requested);
per_engine!(client_header_on_every_request);
