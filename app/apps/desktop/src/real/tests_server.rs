//! Painel do servidor e métricas do agente contra o `mock-llm`: o monitor, a reserva pelo edge, o
//! servidor parado e a telemetria lida durante um turno. Nada de servidor real.

use std::time::Duration;

use engines::EngineKind;
use mock_llm::Scenario;
use serde_json::json;

use super::tests::{Events, Harness, agent_request, engine_available, harness, work_dir};
use crate::backend::{Backend, ChatEvent, DoneReason};

/// Porta que ninguém escuta (o serviço "discard" não roda no Windows).
const CLOSED: &str = "http://127.0.0.1:9";

fn point(h: &Harness, monitor: &str, status: Option<&str>) {
    let env = &h.backend.inner().env;
    let mut settings = env.settings();
    settings.monitor_url = Some(monitor.into());
    if let Some(status) = status {
        settings.edge_status_url = Some(status.into());
    }
    env.set_settings(settings);
}

#[tokio::test]
async fn the_panel_reads_the_monitor_then_the_edge_then_reports_the_server_down() {
    let h = harness(Scenario::Text, None).await;

    // 1. Com o monitor: a máquina, a fase e os veredictos vêm do snapshot.
    point(&h, &h.mock.root_url(), None);
    h.mock.set_monitor_snapshot(Some(json!({
        "edge": { "reachable": true,
                  "status": { "active_model": "mock-agent", "gate": { "active": 1, "queued": 0 },
                              "capacity": { "model": "mock-agent" },
                              "model_statuses": [{ "id": "mock-agent", "available": true, "active": true,
                                                   "process_state": "running", "loaded_tier": "64k" }] },
                  "inference": { "live": [{ "model": "mock-agent", "phase": "generating",
                                            "tokens_per_second": 27.0, "output_tokens": 10 }] } },
        "activity": { "phase": "generating" },
        "hardware": { "vram_total_mib": 16304.0, "vram_dedicated_mib": 9000.0, "cpu_util": 9.0 }
    })));
    let view = h.backend.server_snapshot().await.unwrap();
    assert!(view.online && view.monitor);
    assert_eq!(view.phase, "generating");
    assert_eq!(view.loaded_tier.as_deref(), Some("64k"));
    assert_eq!(view.live.unwrap().tokens_per_second, Some(27.0));
    assert_eq!(view.hardware.unwrap().vram_used_mib, Some(9000.0));
    // o nome vem do que o app já listou (o status do monitor não trouxe `models`)
    assert_eq!(view.models[0].id, "mock-agent");
    assert!(!view.models[0].name.is_empty());
    // a página completa recebe o snapshot como veio e os endereços das configurações
    let detail = h.backend.server_detail().await.unwrap();
    assert_eq!(
        detail.snapshot.as_ref().unwrap()["activity"]["phase"],
        "generating"
    );
    assert!(detail.status.is_none() && detail.inference.is_none());
    let root = h.mock.root_url();
    let root = root.trim_end_matches('/');
    assert_eq!(detail.endpoints.openai, format!("{root}/v1"));
    assert_eq!(detail.endpoints.anthropic, root);
    assert_eq!(detail.endpoints.control, root);
    assert_eq!(detail.endpoints.monitor, root);

    // 2. Sem o monitor (404): o status e a telemetria do próprio edge.
    h.mock.set_monitor_snapshot(None);
    h.mock.set_inference(Some(json!({
        "live": [],
        "recent": [{ "model": "mock-agent", "started_at": "t1", "prompt_tokens": 1200,
                     "output_tokens": 80, "decode_tokens_per_second": 31.0 }]
    })));
    let view = h.backend.server_snapshot().await.unwrap();
    assert!(view.online && !view.monitor, "{view:?}");
    assert_eq!(view.phase, "idle");
    let last = view.last_request.unwrap();
    assert_eq!(
        (last.prompt_tokens, last.tokens_per_second),
        (Some(1200), Some(31.0))
    );
    let detail = h.backend.server_detail().await.unwrap();
    assert!(detail.snapshot.is_none());
    assert_eq!(detail.status.unwrap()["service"], "cia-edge");
    assert_eq!(
        detail.inference.unwrap().recent[0].prompt_tokens,
        Some(1200)
    );

    // 3. Nada responde: servidor desligado, sem erro para a interface.
    point(&h, CLOSED, Some(CLOSED));
    let view = h.backend.server_snapshot().await.unwrap();
    assert!(!view.online && !view.monitor);
    assert_eq!(view.phase, "offline");
}

/// Um turno de agente manda a janela no começo, a velocidade da requisição em andamento e, ao
/// terminar uma requisição nova, o contexto dela (prompt + saída).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_turn_reports_window_speed_and_context_from_the_edge() {
    let kind = EngineKind::OpenCode;
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    // a requisição antiga é de antes do turno e não conta
    h.mock.set_inference(Some(json!({
        "live": [], "recent": [{ "model": "mock-agent", "started_at": "antes", "prompt_tokens": 1 }]
    })));
    let events = Events::default();
    let backend = h.backend.clone();
    let sink = events.sink();
    let run = tokio::spawn(async move {
        backend
            .chat_send(agent_request("r1", kind, "diga olá"), sink)
            .await
    });
    events
        .wait_for("a janela do agente", |all| {
            all.iter().any(|e| {
                matches!(
                    e,
                    ChatEvent::Metrics {
                        window: Some(_),
                        ..
                    }
                )
            })
        })
        .await;
    // a leitura de base já foi feita: agora termina uma requisição nova do motor
    tokio::time::sleep(Duration::from_millis(300)).await;
    h.mock.set_inference(Some(json!({
        "live": [{ "model": "mock-agent", "phase": "generating", "tokens_per_second": 33.5 }],
        "recent": [{ "model": "mock-agent", "started_at": "agora", "prompt_tokens": 7000,
                     "output_tokens": 120, "decode_tokens_per_second": 30.0 }]
    })));
    run.await.unwrap().unwrap();
    assert_eq!(
        events.done(),
        Some(DoneReason::Completed),
        "{:?}",
        events.all()
    );
    let metrics: Vec<_> = events
        .all()
        .into_iter()
        .filter_map(|e| match e {
            ChatEvent::Metrics {
                tokens_per_second,
                context_tokens,
                window,
            } => Some((tokens_per_second, context_tokens, window)),
            _ => None,
        })
        .collect();
    assert!(
        metrics.iter().any(|m| m.2.is_some_and(|w| w > 0)),
        "{metrics:?}"
    );
    assert!(
        metrics
            .iter()
            .any(|m| m.0 == Some(33.5) && m.1 == Some(7120)),
        "a velocidade e o contexto chegam juntos: {metrics:?}"
    );
    assert_eq!(
        metrics.iter().filter(|m| m.1.is_some()).count(),
        1,
        "a mesma requisição só conta uma vez: {metrics:?}"
    );
}

/// As ações do servidor chegam ao controle (aqui, o falso dos testes) com o plano de controle
/// das configurações; as que tiram o modelo de alguém esperam o app soltar a vaga.
#[tokio::test]
async fn server_actions_reach_the_control_and_wait_for_the_app() {
    use std::sync::Arc;

    use app_core::arbiter::Mode;

    use super::tests::{RecordingControl, harness_with};
    use crate::server_control::{ClaudeView, ServerAction};

    let control = Arc::new(RecordingControl {
        claude: ClaudeView {
            known: true,
            available: true,
            gateway_ok: false,
            detail: Some("Gateway Claude indisponível".into()),
        },
        ..RecordingControl::default()
    });
    let shared = Arc::clone(&control);
    let h = harness_with(Scenario::Text, None, move |deps| {
        deps.server_control = Some(shared);
    })
    .await;

    // 1. Com o app livre, a ação vai para o controle com o plano de controle configurado.
    h.backend
        .server_action(ServerAction::Load {
            model: "mock-agent".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        control.actions.lock().unwrap().as_slice(),
        &[ServerAction::Load {
            model: "mock-agent".into()
        }]
    );
    let url = control.urls.lock().unwrap()[0].clone();
    assert!(url.starts_with("http://127.0.0.1:"), "{url}");

    // 2. Com o app segurando a vaga, carregar e encerrar esperam; abrir o Claude não.
    let arbiter = &h.backend.inner().arbiter;
    let lease = arbiter
        .acquire(arbiter.enqueue(Mode::Chat, "teste"))
        .await
        .unwrap();
    for action in [
        ServerAction::Switch { model: "x".into() },
        ServerAction::Unload { model: "x".into() },
        ServerAction::Stop,
    ] {
        let error = h.backend.server_action(action).await.unwrap_err();
        assert!(error.contains("Espere a resposta do app"), "{error}");
    }
    h.backend
        .server_action(ServerAction::ClaudeOfficial)
        .await
        .unwrap();
    drop(lease);
    assert_eq!(
        control.actions.lock().unwrap().len(),
        2,
        "só o Claude passou"
    );

    // 3. O retrato do Claude sai da bandeja uma vez e fica guardado.
    let first = h.backend.server_claude().await.unwrap();
    let second = h.backend.server_claude().await.unwrap();
    assert_eq!(first, second);
    assert!(first.available && !first.gateway_ok);
    assert_eq!(
        control
            .claude_reads
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );
}

/// O erro do controle chega à interface como veio, e a vez de agir é solta depois dele.
#[tokio::test]
async fn a_failed_server_action_reports_and_frees_the_turn() {
    use std::sync::Arc;

    use super::tests::{RecordingControl, harness_with};
    use crate::server_control::ServerAction;

    let control = Arc::new(RecordingControl {
        fail: Some("O modelo não cabe com as margens de segurança atuais.".into()),
        ..RecordingControl::default()
    });
    let shared = Arc::clone(&control);
    let h = harness_with(Scenario::Text, None, move |deps| {
        deps.server_control = Some(shared);
    })
    .await;
    for _ in 0..2 {
        let error = h
            .backend
            .server_action(ServerAction::Load { model: "m".into() })
            .await
            .unwrap_err();
        assert_eq!(
            error,
            "O modelo não cabe com as margens de segurança atuais."
        );
    }
    assert_eq!(control.actions.lock().unwrap().len(), 2);
}

/// Com o edge no ar e o monitor fora, o painel pede ao controle que suba o monitor, no máximo uma
/// vez por minuto; com o monitor no ar, não pede.
#[tokio::test]
async fn the_panel_asks_for_the_monitor_when_only_the_edge_answers() {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use super::tests::{RecordingControl, harness_with};

    let control = Arc::new(RecordingControl::default());
    let shared = Arc::clone(&control);
    let h = harness_with(Scenario::Text, None, move |deps| {
        deps.server_control = Some(shared);
    })
    .await;
    point(&h, CLOSED, None);
    h.backend.server_snapshot().await.unwrap();
    h.backend.server_snapshot().await.unwrap();
    for _ in 0..50 {
        if control.monitor_calls.load(Ordering::SeqCst) > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(control.monitor_calls.load(Ordering::SeqCst), 1);

    // com o monitor respondendo, ninguém pede de novo
    *h.backend.inner().monitor_attempt.lock().unwrap() = None;
    point(&h, &h.mock.root_url(), None);
    h.mock
        .set_monitor_snapshot(Some(json!({ "edge": { "reachable": true, "status": {} } })));
    h.backend.server_snapshot().await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(control.monitor_calls.load(Ordering::SeqCst), 1);
}

/// Com o modelo carregando no servidor e a resposta demorando, a conversa recebe a linha de estado
/// com o progresso da carga; a linha não entra na resposta guardada.
#[tokio::test]
async fn a_slow_answer_gets_the_status_line_from_the_server() {
    use super::tests::{Events, request};
    use crate::backend::RunMode;

    let h = harness(Scenario::Text, None).await;
    point(&h, &h.mock.root_url(), None);
    h.mock.set_monitor_snapshot(Some(json!({
        "edge": { "reachable": true,
                  "status": { "gate": { "active": 1, "queued": 0, "active_client": "ia-sh" } } },
        "activity": { "phase": "loading", "progress": { "model": "mock-chat", "ratio": 0.42 } }
    })));
    h.mock.set_token_delay(Duration::from_millis(1100));
    let events = Events::default();
    h.backend
        .chat_send(request("status-1", RunMode::Chat, "oi"), events.sink())
        .await
        .unwrap();
    let all = events.all();
    let loading = all.iter().any(|e| {
        matches!(e, ChatEvent::Status { phase, progress, .. }
            if phase == "loading" && *progress == Some(0.42))
    });
    assert!(loading, "{all:?}");
    // nenhuma linha depois do fim da rodada
    let done = all
        .iter()
        .position(|e| matches!(e, ChatEvent::Done { .. }))
        .unwrap();
    assert!(
        all[done..]
            .iter()
            .all(|e| !matches!(e, ChatEvent::Status { .. }))
    );
    assert!(!events.text().contains("Carregando"));
}
