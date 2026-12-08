//! A4: os cabeçalhos do perfil (`X-CIA-Context`, `X-CIA-Sampling`) e o rótulo `X-CIA-Client`
//! chegam ao modelo em TODA requisição de cada motor (OpenCode, Claude e Codex), contra o LLM
//! falso. Também registra como cada motor reage a um estouro de contexto. Motor não instalado
//! = teste pulado.
//!
//! Os valores dos cabeçalhos são sintéticos; nada aqui chama o servidor real.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{RejectAll, Rig, prompt, rig_with_endpoint};
use engines::{CLIENT_HEADER, CLIENT_LABEL, EngineKind, ModelEndpoint};
use mock_llm::{ChatScript, ContextLimit, Recorded, Scenario};

const CONTEXT: &str = "64k";
const SAMPLING: &str = "v=1, mode=agent, apply=override, effort=medium, temperature=0.6, top_k=20";

fn profiled(endpoint: &mut ModelEndpoint) {
    endpoint.context_tokens = 65_536;
    endpoint.output_tokens = 4_096;
    endpoint.compact_tokens = Some(53_248);
    endpoint.extra_headers = vec![
        ("X-CIA-Context".into(), CONTEXT.into()),
        ("X-CIA-Sampling".into(), SAMPLING.into()),
    ];
}

fn header<'a>(r: &'a Recorded, name: &str) -> Option<&'a str> {
    r.headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Toda requisição de inferência (as que têm formato de API), de qualquer motor.
fn model_requests(rig: &Rig) -> Vec<Recorded> {
    rig.mock
        .recorded()
        .into_iter()
        .filter(|r| r.wire.is_some())
        .collect()
}

/// Confere o contexto, a amostragem e o rótulo em cada requisição e devolve quantas viu.
fn assert_profile_headers(rig: &Rig, requests: &[Recorded]) -> usize {
    let id = rig.kind.id();
    assert!(!requests.is_empty(), "{id}: nenhuma requisição de modelo");
    for r in requests {
        let what = format!("{id}: {} {}", r.method, r.path);
        assert_eq!(header(r, "X-CIA-Context"), Some(CONTEXT), "{what}");
        assert_eq!(header(r, "X-CIA-Sampling"), Some(SAMPLING), "{what}");
        assert_eq!(header(r, CLIENT_HEADER), Some(CLIENT_LABEL), "{what}");
    }
    requests.len()
}

/// Resume os pedidos por rota e número de ferramentas, sem listar cada um.
fn summarize(requests: &[Recorded]) -> String {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for r in requests {
        let tools = r.wire.map_or(0, |w| mock_llm::tools_of(w, &r.body).len());
        *counts
            .entry(format!("{} (tools={tools})", r.path))
            .or_default() += 1;
    }
    counts
        .iter()
        .map(|(k, n)| format!("{n}x {k}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Dois turnos: cada requisição ao modelo leva o perfil, inclusive as pequenas do motor
/// (título, contagem de tokens) e as de turno com histórico.
async fn profile_headers_on_every_request(kind: EngineKind) {
    let Some(rig) = rig_with_endpoint(kind, Scenario::Text, profiled).await else {
        return;
    };
    let session = rig.start(Arc::new(RejectAll), Vec::new()).await;
    prompt(&session, kind, "Primeiro turno.").await;
    prompt(&session, kind, "Segundo turno.").await;
    session.close().await.unwrap();

    let requests = model_requests(&rig);
    let seen = assert_profile_headers(&rig, &requests);
    eprintln!(
        "[perfil] {}: {seen} requisições, todas com contexto, amostragem e rótulo: {}",
        kind.id(),
        summarize(&requests)
    );

    // Requisições sem formato de API (por exemplo, o catálogo) também não podem vazar nada
    // além do rótulo; aqui só se registra o que o motor chamou.
    let others: Vec<String> = rig
        .mock
        .recorded()
        .iter()
        .filter(|r| r.wire.is_none())
        .map(|r| format!("{} {}", r.method, r.path))
        .collect();
    if !others.is_empty() {
        eprintln!("[perfil] {}: outras rotas: {others:?}", kind.id());
    }

    for r in &requests {
        let sampled = ["temperature", "top_p"]
            .iter()
            .filter(|k| r.body.get(**k).is_some())
            .collect::<Vec<_>>();
        if kind == EngineKind::OpenCode {
            // A amostragem do OpenCode vem só de `X-CIA-Sampling`.
            assert!(
                sampled.is_empty(),
                "opencode mandou {sampled:?} em {}",
                r.path
            );
        } else if !sampled.is_empty() {
            eprintln!(
                "[perfil] {}: o corpo de {} leva {sampled:?} (o `apply=override` do servidor manda)",
                kind.id(),
                r.path
            );
        }
    }
}

/// Janela e limiar de compactação por motor, no que dá para ver pelo lado do modelo.
async fn engine_limits_reach_the_model(kind: EngineKind) {
    let Some(rig) = rig_with_endpoint(kind, Scenario::Text, profiled).await else {
        return;
    };
    let session = rig.start(Arc::new(RejectAll), Vec::new()).await;
    prompt(&session, kind, "Diga oi.").await;
    session.close().await.unwrap();

    let agent = rig.agent_requests();
    assert!(!agent.is_empty(), "{}: nenhuma requisição", kind.id());
    for r in &agent {
        match r.wire {
            // O OpenCode corta a saída em `limit.output` (aqui, o teto do degrau).
            Some(mock_llm::Wire::Chat) => {
                let max = r
                    .body
                    .get("max_tokens")
                    .or_else(|| r.body.get("max_completion_tokens"))
                    .and_then(|v| v.as_u64());
                eprintln!("[limites] opencode: max_tokens no corpo = {max:?}");
                if let Some(max) = max {
                    assert!(max <= 4_096, "max_tokens {max} acima do teto do degrau");
                }
            }
            // O Claude manda `max_tokens` do `CLAUDE_CODE_MAX_OUTPUT_TOKENS`.
            Some(mock_llm::Wire::Anthropic) => {
                let max = r.body.get("max_tokens").and_then(|v| v.as_u64());
                eprintln!("[limites] claude: max_tokens no corpo = {max:?}");
                assert!(max.is_none_or(|m| m <= 4_096), "max_tokens {max:?}");
            }
            _ => {}
        }
    }
}

/// Claude: `MAX_THINKING_TOKENS` chega ao corpo (`0` desliga o raciocínio; um valor positivo vira `adaptive`, sem orçamento).
#[tokio::test(flavor = "multi_thread")]
async fn claude_thinking_budget() {
    let kind = EngineKind::Claude;
    for budget in [0_u64, 2_048] {
        let Some(rig) = rig_with_endpoint(kind, Scenario::Text, |e| {
            profiled(e);
            e.thinking_budget = Some(budget);
            e.effort = Some("low".into());
        })
        .await
        else {
            return;
        };
        let session = rig.start(Arc::new(RejectAll), Vec::new()).await;
        prompt(&session, kind, "Diga oi.").await;
        session.close().await.unwrap();
        let agent = rig.agent_requests();
        assert!(!agent.is_empty());
        for r in &agent {
            let thinking = r.body.get("thinking");
            eprintln!("[raciocínio] claude budget={budget}: thinking = {thinking:?}");
            let kind = thinking
                .and_then(|t| t.get("type"))
                .and_then(|v| v.as_str());
            if budget == 0 {
                assert!(matches!(kind, None | Some("disabled")), "{thinking:?}");
            } else {
                // O adaptador do Claude pede raciocínio `adaptive`: um orçamento positivo
                // não vira `budget_tokens`. Só o `0` desliga de fato.
                assert!(matches!(kind, Some("adaptive" | "enabled")), "{thinking:?}");
            }
        }
    }
}

/// O texto da última mensagem do pedido (a instrução do turno, ou a de resumo).
fn last_message(r: &Recorded) -> String {
    ["messages", "input"]
        .iter()
        .filter_map(|k| r.body.get(k).and_then(|v| v.as_array()))
        .filter_map(|a| a.last())
        .map(|m| m.to_string().to_lowercase())
        .next()
        .unwrap_or_default()
}

/// Estouro de contexto: depois do primeiro turno o limite do mock fica igual ao tamanho do
/// primeiro pedido, então o segundo turno recebe o 400 do contrato. Só registra a reação do
/// motor (compacta? tenta de novo? falha?) e prova que o motor não trava nem muda os cabeçalhos
/// nos pedidos que refaz.
async fn context_overflow_reaction(kind: EngineKind) {
    let Some(rig) = rig_with_endpoint(kind, Scenario::Text, profiled).await else {
        return;
    };
    let session = rig.start(Arc::new(RejectAll), Vec::new()).await;
    prompt(&session, kind, "Primeiro turno.").await;
    let before = model_requests(&rig).len();
    let first = rig.agent_requests().into_iter().next().expect("1o pedido");
    let n_ctx = mock_llm::estimate_prompt_tokens(&first.body) as u32;
    rig.mock.set_context_limit(Some(ContextLimit {
        n_ctx,
        tier: Some(CONTEXT.into()),
    }));

    let outcome =
        tokio::time::timeout(Duration::from_secs(20), session.prompt("Segundo turno.")).await;
    let (verdict, text) = match &outcome {
        Err(_) => ("sem resposta em 20 s".to_owned(), String::new()),
        Ok(Ok(stop)) => (format!("turno terminou: {stop}"), rig.agent_text()),
        Ok(Err(e)) => (
            format!(
                "turno falhou: {}",
                e.to_string().lines().next().unwrap_or("")
            ),
            rig.agent_text(),
        ),
    };
    rig.mock.set_context_limit(None);
    let _ = tokio::time::timeout(Duration::from_secs(30), session.close()).await;

    let after = model_requests(&rig);
    let retried = &after[before..];
    let over: Vec<_> = retried
        .iter()
        .filter(|r| mock_llm::estimate_prompt_tokens(&r.body) > u64::from(n_ctx))
        .collect();
    let summarising = retried
        .iter()
        .filter(|r| {
            let last = last_message(r);
            last.contains("summar") || last.contains("resum")
        })
        .count();
    eprintln!(
        "[estouro] {}: n_ctx={n_ctx}; {verdict}; pedidos depois do limite={}, acima do limite={}, \
         com pedido de resumo={summarising}; texto da resposta tem {} bytes",
        kind.id(),
        retried.len(),
        over.len(),
        text.len(),
    );
    // Todo pedido refeito continua levando o perfil.
    for r in retried {
        assert_eq!(header(r, "X-CIA-Context"), Some(CONTEXT), "{}", kind.id());
        assert_eq!(header(r, "X-CIA-Sampling"), Some(SAMPLING), "{}", kind.id());
        assert_eq!(
            header(r, CLIENT_HEADER),
            Some(CLIENT_LABEL),
            "{}",
            kind.id()
        );
    }
}

/// Compactação disparada pelo limiar: o Codex e o OpenCode compactam por conta própria
/// quando o uso informado passa do limiar, e os pedidos de compactação levam o perfil.
/// O LLM falso informa 1 token de uso, então o limiar vira 1 (Codex) ou o mock informa um
/// uso grande (OpenCode). O Claude não entra: ele estima o uso por conta própria.
async fn compaction_requests_keep_headers(kind: EngineKind) {
    let Some(rig) = rig_with_endpoint(kind, Scenario::Text, |e| {
        profiled(e);
        e.compact_tokens = Some(match kind {
            EngineKind::Codex => 1,
            _ => 4_000,
        });
    })
    .await
    else {
        return;
    };
    match kind {
        EngineKind::OpenCode => rig.mock.set_chat_script(ChatScript {
            reasoning: Vec::new(),
            content: vec![mock_llm::TEXT_REPLY.into()],
            prompt_tokens: 60_000,
            completion_tokens: 10,
        }),
        EngineKind::Codex => {}
        _ => return,
    }
    let session = rig.start(Arc::new(RejectAll), Vec::new()).await;
    let first =
        tokio::time::timeout(Duration::from_secs(20), session.prompt("Primeiro turno.")).await;
    let mut after_one = model_requests(&rig).len();
    if matches!(first, Ok(Ok(_))) {
        let second =
            tokio::time::timeout(Duration::from_secs(20), session.prompt("Segundo turno.")).await;
        if second.is_err() {
            eprintln!(
                "[compactação] {}: o 2o turno não terminou em 20 s",
                kind.id()
            );
        }
    } else {
        // O uso informado pelo LLM falso é fixo, então o OpenCode compacta em laço: o turno 1
        // nunca fecha. Só interessa que cada pedido do laço leve o perfil.
        eprintln!(
            "[compactação] {}: o 1o turno não terminou em 20 s (laço de compactação do mock)",
            kind.id()
        );
        after_one = after_one.min(1);
    }
    let _ = tokio::time::timeout(Duration::from_secs(30), session.close()).await;

    let requests = model_requests(&rig);
    assert_profile_headers(&rig, &requests);
    let second_turn = &requests[after_one.min(requests.len())..];
    let compaction = second_turn.len().saturating_sub(1);
    eprintln!(
        "[compactação] {}: turno 1 = {after_one} pedidos, turno 2 = {} pedidos ({compaction} \
         além do pedido normal): {}",
        kind.id(),
        second_turn.len(),
        summarize(second_turn)
    );
}

per_engine!(profile_headers_on_every_request);
per_engine!(engine_limits_reach_the_model);
per_engine!(context_overflow_reaction);
per_engine!(compaction_requests_keep_headers);
