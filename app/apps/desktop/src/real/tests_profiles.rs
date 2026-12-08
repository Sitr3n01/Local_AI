//! Perfis por modelo: cabeçalhos do contrato, degraus de contexto, esforço, estouro, preferências
//! e recarga, tudo contra o `mock-llm`. Nada aqui toca a GPU, o servidor real ou o `~/.claude`.

use std::time::Duration;

use engines::EngineKind;
use mock_llm::{ContextHeaders, ContextLimit, MockModel, MockReloading, Recorded, Scenario};
use serde_json::{Value, json};

use super::RealBackend;
use super::tests::{
    Events, Harness, agent_request, deps, engine_available, harness, model_requests, request,
    script, work_dir,
};
use crate::backend::{Backend, ChatEvent, ChatRequest, DoneReason, Holder, Prefs, RunMode};

const MODEL: &str = "mock-agent";

fn cia() -> Value {
    mock_llm::example_cia(&[("32k", 32768), ("64k", 65536), ("128k", 131072)])
}

/// Um backend cujo modelo declara o bloco `cia` do exemplo do contrato.
async fn with_cia(workdir: Option<&std::path::Path>) -> Harness {
    let h = harness(Scenario::Text, workdir).await;
    h.mock.set_model_cia(MODEL, Some(cia()));
    h.backend.models_list().await.unwrap();
    script(2, 0, &h.mock);
    h
}

fn prefs(value: Value) -> Prefs {
    serde_json::from_value(value).unwrap()
}

async fn save(h: &Harness, mode: RunMode, value: Value) -> crate::backend::PrefsSaved {
    h.backend
        .model_prefs_save(MODEL.into(), mode, prefs(value))
        .await
        .unwrap()
}

fn req(run: &str, conversation: &str, text: &str) -> ChatRequest {
    ChatRequest {
        conversation_id: conversation.into(),
        ..request(run, RunMode::Chat, text)
    }
}

async fn send(h: &Harness, run: &str, conversation: &str, text: &str) -> Events {
    let events = Events::default();
    h.backend
        .chat_send(req(run, conversation, text), events.sink())
        .await
        .unwrap();
    events
}

fn chat_requests(h: &Harness) -> Vec<Recorded> {
    h.mock
        .recorded()
        .into_iter()
        .filter(|r| r.path.ends_with("/chat/completions"))
        .collect()
}

fn header(r: &Recorded, name: &str) -> Option<String> {
    r.headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
}

fn message_count(r: &Recorded) -> usize {
    r.body["messages"].as_array().unwrap().len()
}

fn notice_with(events: &Events, word: &str) -> bool {
    events
        .all()
        .iter()
        .any(|e| matches!(e, ChatEvent::Notice { message } if message.contains(word)))
}

// ---- Cabeçalhos do chat ---------------------------------------------------------------------

#[tokio::test]
async fn chat_sends_the_context_and_sampling_headers() {
    let h = with_cia(None).await;
    let first = send(&h, "r1", "c1", "oi").await;
    assert_eq!(first.error(), None, "{:?}", first.all());
    let sent = chat_requests(&h).pop().unwrap();
    assert_eq!(header(&sent, "x-cia-context").as_deref(), Some("auto"));
    assert_eq!(
        header(&sent, "x-cia-sampling").as_deref(),
        Some("v=1, mode=chat, apply=override")
    );
    // com `cia`, o esforço vai só no cabeçalho
    assert!(sent.body.get("reasoning_effort").is_none(), "{}", sent.body);

    save(
        &h,
        RunMode::Chat,
        json!({"thinking": "off", "temperature": 0.6, "topK": 20, "maxTokens": 4096}),
    )
    .await;
    send(&h, "r2", "c1", "de novo").await;
    let sent = chat_requests(&h).pop().unwrap();
    assert_eq!(
        header(&sent, "x-cia-sampling").as_deref(),
        Some(
            "v=1, mode=chat, apply=override, max_tokens=4096, temperature=0.6, thinking=off, top_k=20"
        )
    );
}

#[tokio::test]
async fn a_model_without_cia_keeps_the_old_request_with_neutral_headers() {
    let h = harness(Scenario::Text, None).await;
    script(2, 0, &h.mock);
    send(&h, "r1", "c1", "oi").await;
    let sent = chat_requests(&h).pop().unwrap();
    assert_eq!(header(&sent, "x-cia-context").as_deref(), Some("auto"));
    assert_eq!(
        header(&sent, "x-cia-sampling").as_deref(),
        Some("v=1, mode=chat, apply=override")
    );
}

#[tokio::test]
async fn auto_and_a_manual_tier_differ_in_header_and_in_the_history_budget() {
    let h = with_cia(None).await;
    // 8 voltas de ~6 700 tokens: cabem no teto automático (128k), mas não em 32k
    let big = "a".repeat(20_000);
    for i in 0..8 {
        let e = send(&h, &format!("s{i}"), "c1", &big).await;
        assert_eq!(e.error(), None, "{:?}", e.all());
    }
    let auto = chat_requests(&h).pop().unwrap();
    assert_eq!(header(&auto, "x-cia-context").as_deref(), Some("auto"));
    assert_eq!(message_count(&auto), 15, "o histórico inteiro cabe no auto");

    let saved = save(&h, RunMode::Chat, json!({"context": "32k"})).await;
    assert_eq!(saved.prefs.chat.context.as_deref(), Some("32k"));
    send(&h, "m1", "c1", &big).await;
    let manual = chat_requests(&h).pop().unwrap();
    assert_eq!(header(&manual, "x-cia-context").as_deref(), Some("32k"));
    assert!(
        message_count(&manual) < 8,
        "32k aparou o histórico: {}",
        message_count(&manual)
    );
    assert_eq!(manual.body["messages"][0]["role"], "user");
}

// ---- Esforço --------------------------------------------------------------------------------

#[tokio::test]
async fn an_experimental_effort_is_locked_without_the_switch_and_unlocked_with_it() {
    let h = with_cia(None).await;
    let saved = save(&h, RunMode::Chat, json!({"effort": "xhigh"})).await;
    assert_eq!(saved.prefs.chat.effort.as_deref(), Some("xhigh"));
    assert!(
        saved.warnings.iter().any(|w| w.contains("xhigh")),
        "{:?}",
        saved.warnings
    );

    let locked = send(&h, "r1", "c1", "oi").await;
    let sent = chat_requests(&h).pop().unwrap();
    let line = header(&sent, "x-cia-sampling").unwrap();
    assert!(!line.contains("effort="), "{line}");
    assert!(notice_with(&locked, "xhigh"), "{:?}", locked.all());
    // o aviso sai uma vez só
    let again = send(&h, "r2", "c1", "oi de novo").await;
    assert!(!notice_with(&again, "xhigh"), "{:?}", again.all());

    let mut settings = h.backend.settings_get().await.unwrap();
    assert!(!settings.experimental_effort);
    settings.experimental_effort = true;
    let saved_settings = h.backend.settings_save(settings).await.unwrap();
    assert!(saved_settings.experimental_effort);
    send(&h, "r3", "c1", "agora sim").await;
    let sent = chat_requests(&h).pop().unwrap();
    let line = header(&sent, "x-cia-sampling").unwrap();
    assert!(line.contains("effort=xhigh"), "{line}");

    // um nível livre vale sem o interruptor
    let mut settings = h.backend.settings_get().await.unwrap();
    settings.experimental_effort = false;
    h.backend.settings_save(settings).await.unwrap();
    save(&h, RunMode::Chat, json!({"effort": "medium"})).await;
    send(&h, "r4", "c1", "livre").await;
    let sent = chat_requests(&h).pop().unwrap();
    assert!(
        header(&sent, "x-cia-sampling")
            .unwrap()
            .contains("effort=medium")
    );
}

// ---- Estouro de contexto --------------------------------------------------------------------

#[tokio::test]
async fn an_overflow_trims_the_history_and_retries_once() {
    let h = with_cia(None).await;
    let big = "b".repeat(6000);
    for i in 0..12 {
        let e = send(&h, &format!("s{i}"), "c1", &big).await;
        assert_eq!(e.error(), None, "{:?}", e.all());
    }
    let before = chat_requests(&h).len();
    h.mock.set_context_limit(Some(ContextLimit {
        n_ctx: 20_000,
        tier: Some("64k".into()),
    }));
    h.mock.set_context_headers(Some(ContextHeaders {
        tier: "64k".into(),
        window: 65536,
        event: "retry-grow".into(),
    }));
    let events = send(&h, "retry", "c1", &big).await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    assert_eq!(events.done(), Some(DoneReason::Completed));
    assert!(notice_with(&events, "encurtado"), "{:?}", events.all());
    assert_eq!(events.text(), "t0 t1 ");
    let sent = chat_requests(&h);
    assert_eq!(sent.len(), before + 2, "uma recusada e uma refeita");
    let (rejected, retried) = (&sent[before], &sent[before + 1]);
    assert!(message_count(retried) < message_count(rejected));
    assert_eq!(
        retried.body["messages"].as_array().unwrap().last().unwrap()["content"],
        big.as_str(),
        "a mensagem nova sempre vai"
    );
    // o contexto que atendeu a rodada chega à interface
    assert!(
        events.all().iter().any(|e| matches!(
            e,
            ChatEvent::Context { tier: Some(t), window: Some(65536), event: Some(ev) }
                if t == "64k" && ev == "retry-grow"
        )),
        "{:?}",
        events.all()
    );
}

#[tokio::test]
async fn a_second_overflow_becomes_a_clear_error_and_frees_the_lease() {
    let h = with_cia(None).await;
    let big = "c".repeat(3000);
    for i in 0..3 {
        send(&h, &format!("s{i}"), "c1", &big).await;
    }
    let before = chat_requests(&h).len();
    h.mock.set_context_limit(Some(ContextLimit {
        n_ctx: 200,
        tier: Some("64k".into()),
    }));
    let events = send(&h, "boom", "c1", &big).await;
    let error = events.error().expect("o segundo estouro vira erro");
    assert!(error.contains("grande demais"), "{error}");
    assert!(error.contains("200"), "{error}");
    assert_eq!(chat_requests(&h).len(), before + 2, "uma só nova tentativa");
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
}

#[tokio::test]
async fn an_overflow_with_nothing_to_trim_fails_without_retrying() {
    let h = with_cia(None).await;
    h.mock.set_context_limit(Some(ContextLimit {
        n_ctx: 100,
        tier: None,
    }));
    let before = chat_requests(&h).len();
    let events = send(&h, "r1", "c1", &"d".repeat(3000)).await;
    assert!(events.error().is_some_and(|e| e.contains("grande demais")));
    assert_eq!(chat_requests(&h).len(), before + 1);
}

#[tokio::test]
async fn the_served_context_is_forwarded_to_the_ui() {
    let h = with_cia(None).await;
    h.mock.set_context_headers(Some(ContextHeaders {
        tier: "128k".into(),
        window: 131072,
        event: "grow".into(),
    }));
    let events = send(&h, "r1", "c1", "oi").await;
    let all = events.all();
    assert!(
        all.iter().any(|e| matches!(
            e,
            ChatEvent::Context { tier: Some(t), window: Some(131072), event: Some(ev) }
                if t == "128k" && ev == "grow"
        )),
        "{all:?}"
    );
    let json = serde_json::to_value(
        all.iter()
            .find(|e| matches!(e, ChatEvent::Context { .. }))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        json,
        json!({"type": "context", "tier": "128k", "window": 131072, "event": "grow"})
    );
    // sem cabeçalhos do servidor, não há evento
    h.mock.set_context_headers(None);
    let silent = send(&h, "r2", "c1", "de novo").await;
    assert!(
        !silent
            .all()
            .iter()
            .any(|e| matches!(e, ChatEvent::Context { .. }))
    );
}

// ---- Estado ---------------------------------------------------------------------------------

#[tokio::test]
async fn the_mode_state_shows_the_servers_reload() {
    let h = with_cia(None).await;
    assert_eq!(h.backend.mode_state().await.unwrap().reloading, None);
    h.mock.set_reloading(Some(MockReloading {
        model: MODEL.into(),
        tier: "128k".into(),
        reason: "grow".into(),
        since_ms: 900,
    }));
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let state = h.backend.mode_state().await.unwrap();
    let reloading = state.reloading.clone().expect("recarga em andamento");
    assert_eq!(
        (
            reloading.model.as_str(),
            reloading.tier.as_deref(),
            reloading.reason.as_str()
        ),
        (MODEL, Some("128k"), "grow")
    );
    let json = serde_json::to_value(&state).unwrap();
    assert_eq!(
        json["reloading"],
        json!({"model": MODEL, "tier": "128k", "reason": "grow"})
    );
    h.mock.set_reloading(None);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(h.backend.mode_state().await.unwrap().reloading, None);
}

// ---- Preferências ---------------------------------------------------------------------------

#[tokio::test]
async fn prefs_round_trip_drop_bad_fields_and_survive_a_restart() {
    let h = with_cia(None).await;
    let empty = h.backend.model_prefs_get(MODEL.into()).await.unwrap();
    assert_eq!(empty, crate::backend::PrefsView::default());

    let saved = save(
        &h,
        RunMode::Chat,
        json!({
            "context": "64k", "effort": "medium", "thinking": "off",
            "temperature": "quente", "topP": 5.0, "topK": 20, "maxTokens": -3,
            "repeatPenalty": 1.1,
        }),
    )
    .await;
    let chat = &saved.prefs.chat;
    assert_eq!(chat.context.as_deref(), Some("64k"));
    assert_eq!(chat.thinking.as_deref(), Some("off"));
    assert_eq!(chat.top_k, Some(20));
    assert_eq!(chat.repeat_penalty, Some(1.1));
    assert_eq!(
        (chat.temperature, chat.top_p, chat.max_tokens),
        (None, None, None)
    );
    for key in ["temperature", "topP", "maxTokens"] {
        assert!(
            saved
                .warnings
                .iter()
                .any(|w| w.contains(key) || w.contains("top_p")),
            "{key}: {:?}",
            saved.warnings
        );
    }
    assert_eq!(saved.prefs.agent, Prefs::default());

    // um degrau que o modelo não tem cai sozinho
    let bad_tier = save(
        &h,
        RunMode::Agent,
        json!({"context": "512k", "effort": "enorme"}),
    )
    .await;
    assert_eq!(bad_tier.prefs.agent, Prefs::default());
    assert_eq!(bad_tier.warnings.len(), 2, "{:?}", bad_tier.warnings);

    // o arquivo guarda só as sobrescritas e o app reaberto lê o mesmo
    let file = std::fs::read_to_string(h.dir.path().join("data/model-prefs.toml")).unwrap();
    assert!(file.contains("[model.mock-agent.chat]"), "{file}");
    assert!(file.contains("context = \"64k\""), "{file}");
    assert!(!file.contains(".agent]"), "{file}");
    let (deps, _) = deps(h.dir.path(), &h.gate);
    let again = RealBackend::new(deps);
    assert_eq!(
        again.model_prefs_get(MODEL.into()).await.unwrap(),
        saved.prefs
    );

    let reset = h
        .backend
        .model_prefs_reset(MODEL.into(), RunMode::Chat)
        .await
        .unwrap();
    assert_eq!(reset.prefs, crate::backend::PrefsView::default());
    assert!(reset.warnings.is_empty());
}

#[tokio::test]
async fn prefs_json_matches_the_contract_for_the_ui() {
    let h = with_cia(None).await;
    let saved = save(&h, RunMode::Chat, json!({"context": "auto", "topK": 40})).await;
    let json = serde_json::to_value(&saved).unwrap();
    assert_eq!(json["warnings"], json!([]));
    assert_eq!(
        json["prefs"]["chat"],
        json!({
            "context": "auto", "thinking": null, "effort": null, "temperature": null,
            "topP": null, "topK": 40, "minP": null, "presencePenalty": null,
            "repeatPenalty": null, "maxTokens": null
        })
    );
    assert_eq!(json["prefs"]["agent"]["context"], Value::Null);
}

#[tokio::test]
async fn the_old_global_effort_migrates_to_the_current_models_once() {
    let h = harness(Scenario::Text, None).await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("data")).unwrap();
    std::fs::write(
        dir.path().join("data/settings.toml"),
        "chat_model = \"mock-agent\"\nagent_model = \"outro\"\neffort = \"high\"\n",
    )
    .unwrap();
    let (deps, _) = deps(dir.path(), &h.gate);
    let backend = RealBackend::new(deps);
    let got = backend.model_prefs_get("mock-agent".into()).await.unwrap();
    assert_eq!(got.chat.effort.as_deref(), Some("high"));
    assert_eq!(got.agent.effort, None);
    let other = backend.model_prefs_get("outro".into()).await.unwrap();
    assert_eq!(other.agent.effort.as_deref(), Some("high"));
}

// ---- Perfil na lista de modelos -------------------------------------------------------------

#[tokio::test]
async fn the_model_list_carries_the_profile_in_the_ui_shape() {
    let h = harness(Scenario::Text, None).await;
    h.mock.set_models(vec![
        MockModel {
            id: MODEL.into(),
            context_length: Some(131072),
        },
        MockModel {
            id: "mock-antigo".into(),
            context_length: Some(65536),
        },
        MockModel {
            id: "so-agente".into(),
            context_length: Some(1_048_576),
        },
    ]);
    h.mock.set_model_cia(MODEL, Some(cia()));
    h.mock.set_model_cia(
        "so-agente",
        Some(mock_llm::example_cia(&[
            ("32k", 32768),
            ("1024k", 1_048_576),
        ])),
    );
    let models = serde_json::to_value(h.backend.models_list().await.unwrap()).unwrap();
    let by_id = |id: &str| {
        models
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == id)
            .unwrap_or_else(|| panic!("{id} ausente: {models}"))
            .clone()
    };

    let main = by_id(MODEL)["profile"].clone();
    assert_eq!(main["fixed"], false);
    assert_eq!(main["autoCeiling"], "128k");
    assert_eq!(main["reasoningQualified"], true);
    assert_eq!(main["thinkingToggle"], true);
    assert_eq!(
        main["tiers"][1],
        json!({"name": "64k", "label": "64k", "tokens": 65536,
               "experimental": false, "admissible": true})
    );
    let chat = &main["modes"]["chat"];
    assert_eq!(chat["thinking"], "on");
    assert_eq!(
        chat["effort"],
        json!({"default": "medium", "selectable": ["medium"], "experimental": ["xhigh"]})
    );
    assert_eq!(
        chat["sampling"],
        json!({"temperature": 1.0, "topP": 0.95, "topK": 20, "minP": 0.0,
               "presencePenalty": 0.0, "repeatPenalty": 1.0})
    );
    assert_eq!(chat["samplingWhenThinkingOff"]["temperature"], 0.7);
    assert_eq!(chat["maxTokens"], 8192);
    assert!(main["modes"]["agent"].is_object());

    // sem `cia`: um degrau fixo, sem padrões
    let old = by_id("mock-antigo")["profile"].clone();
    assert_eq!(old["fixed"], true);
    assert_eq!(old["tiers"].as_array().unwrap().len(), 1);
    assert_eq!(old["tiers"][0]["tokens"], 65536);
    assert_eq!(old["modes"], json!({"chat": null, "agent": null}));

    // o papel exclui o modo chat; o degrau de 1024k aparece como "1M"
    let agent_only = by_id("so-agente");
    assert_eq!(agent_only["role"], "agent");
    assert_eq!(agent_only["profile"]["modes"]["chat"], Value::Null);
    assert!(agent_only["profile"]["modes"]["agent"].is_object());
    assert_eq!(agent_only["profile"]["tiers"][1]["label"], "1M");
}

// ---- Agente ---------------------------------------------------------------------------------

/// O OpenCode manda os cabeçalhos do perfil em toda chamada de modelo, e uma escolha nova troca
/// a sessão (a configuração do motor é escrita no lançamento).
#[tokio::test(flavor = "multi_thread")]
async fn opencode_agent_requests_carry_the_profile_headers_and_follow_prefs() {
    if !engine_available(EngineKind::OpenCode) {
        return;
    }
    let work = work_dir();
    let h = with_cia(Some(work.path())).await;
    let first = Events::default();
    h.backend
        .chat_send(
            agent_request("a1", EngineKind::OpenCode, "diga olá"),
            first.sink(),
        )
        .await
        .unwrap();
    assert_eq!(first.error(), None, "{:?}", first.all());
    let sent = model_requests(&h.mock).pop().expect("pedido do agente");
    assert_eq!(header(&sent, "x-cia-context").as_deref(), Some("auto"));
    assert_eq!(
        header(&sent, "x-cia-sampling").as_deref(),
        Some("v=1, mode=agent, apply=override")
    );

    save(
        &h,
        RunMode::Agent,
        json!({"context": "64k", "temperature": 0.5}),
    )
    .await;
    let second = Events::default();
    h.backend
        .chat_send(
            agent_request("a2", EngineKind::OpenCode, "de novo"),
            second.sink(),
        )
        .await
        .unwrap();
    assert_eq!(second.error(), None, "{:?}", second.all());
    let sent = model_requests(&h.mock).pop().unwrap();
    assert_eq!(header(&sent, "x-cia-context").as_deref(), Some("64k"));
    assert_eq!(
        header(&sent, "x-cia-sampling").as_deref(),
        Some("v=1, mode=agent, apply=override, temperature=0.5")
    );
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);
    h.backend.shutdown().await;
}

/// O OpenCode repete para sempre um estouro de contexto. O app nota que nada avança, cancela o
/// turno, explica em português e devolve a vaga.
#[tokio::test(flavor = "multi_thread")]
async fn a_stalled_agent_turn_is_cancelled_with_a_clear_error_and_frees_the_lease() {
    if !engine_available(EngineKind::OpenCode) {
        return;
    }
    let work = work_dir();
    // O prazo vale também para o primeiro turno, que inclui a partida a frio do OpenCode: com a
    // suíte inteira rodando em paralelo ela passava de 3 s e o turno normal "travava".
    let stall = Duration::from_secs(10);
    let h = super::tests::harness_with(Scenario::Text, Some(work.path()), |d| {
        d.agent_stall_timeout = stall;
    })
    .await;
    h.mock.set_model_cia(MODEL, Some(cia()));
    h.backend.models_list().await.unwrap();
    // um primeiro turno normal; depois o limite do mock fica igual ao tamanho do primeiro
    // pedido, e o segundo turno recebe o 400 de estouro a cada tentativa do motor
    let first = Events::default();
    h.backend
        .chat_send(
            agent_request("s0", EngineKind::OpenCode, "diga olá"),
            first.sink(),
        )
        .await
        .unwrap();
    assert_eq!(first.error(), None, "{:?}", first.all());
    let first_request = model_requests(&h.mock).remove(0);
    h.mock.set_context_limit(Some(ContextLimit {
        n_ctx: mock_llm::estimate_prompt_tokens(&first_request.body) as u32,
        tier: Some("64k".into()),
    }));
    let events = Events::default();
    let started = std::time::Instant::now();
    tokio::time::timeout(
        Duration::from_secs(60),
        h.backend.chat_send(
            agent_request("s1", EngineKind::OpenCode, "de novo"),
            events.sink(),
        ),
    )
    .await
    .expect("o turno deve terminar")
    .unwrap();
    let error = events.error().expect("erro de travamento");
    assert!(error.contains("parou de avançar"), "{error}");
    assert!(error.contains("conversa nova"), "{error}");
    assert!(started.elapsed() >= stall, "{:?}", started.elapsed());
    assert_eq!(h.backend.mode_state().await.unwrap().holder, Holder::Free);
    assert_eq!(
        h.backend.inner().agents.lock().await.len(),
        0,
        "a sessão travada não é reaproveitada"
    );
    h.backend.shutdown().await;
}
