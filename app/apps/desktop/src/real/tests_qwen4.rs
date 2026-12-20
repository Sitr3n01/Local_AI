//! O Qwen 4 35B-A3B no app (item 3.2-12 do plano de migração), contra o `mock-llm` com o bloco
//! `cia` que o edge do roster de 04/12 publica (`mock_llm::qwen4_cia`): degraus de 32k a 512k e o
//! 1024k experimental, esforço `low`, `high` e `xhigh` (experimental) e raciocínio desligável.
//! Nada aqui toca a GPU, o servidor real ou o `~/.claude`.

use std::path::Path;

use app_core::arbiter::Mode;
use app_core::profiles::ContextChoice;
use engines::EngineKind;
use mock_llm::{
    ContextHeaders, MockModel, QWEN4_CEILING_TOKENS, QWEN4_ID, Recorded, Scenario,
    qwen4_capabilities, qwen4_cia,
};
use serde_json::{Value, json};

use super::RealBackend;
use super::tests::{
    Events, Harness, agent_request, deps, engine_available, harness, model_requests, request,
    script, work_dir,
};
use crate::backend::{Backend, ChatEvent, ChatRequest, DoneReason, PrefsSaved, RunMode};

/// Um backend cujo servidor publica o Qwen 4. `qualified` liga `capabilities.reasoning`, o que o
/// manifesto só fará depois dos contratos de raciocínio; hoje o edge o publica desligado.
async fn qwen4(qualified: bool, workdir: Option<&Path>) -> Harness {
    let h = harness(Scenario::Text, workdir).await;
    // o catálogo de papéis do harness só conhece os ids do mock: vale o que acompanha o app
    std::fs::remove_file(h.dir.path().join("data/modelos.toml")).unwrap();
    let (deps, _) = deps(h.dir.path(), &h.gate);
    let backend = RealBackend::new(deps);
    h.mock.set_models(vec![MockModel {
        id: QWEN4_ID.into(),
        context_length: Some(QWEN4_CEILING_TOKENS),
    }]);
    h.mock.set_model_cia(QWEN4_ID, Some(qwen4_cia(qualified)));
    h.mock
        .set_model_capabilities(QWEN4_ID, Some(qwen4_capabilities(qualified)));
    backend.models_list().await.unwrap();
    script(2, 0, &h.mock);
    Harness { backend, ..h }
}

fn chat_req(run: &str, conversation: &str, text: &str) -> ChatRequest {
    ChatRequest {
        conversation_id: conversation.into(),
        model: QWEN4_ID.into(),
        ..request(run, RunMode::Chat, text)
    }
}

async fn send(h: &Harness, run: &str, conversation: &str, text: &str) -> Events {
    let events = Events::default();
    h.backend
        .chat_send(chat_req(run, conversation, text), events.sink())
        .await
        .unwrap();
    events
}

async fn save(h: &Harness, mode: RunMode, value: Value) -> PrefsSaved {
    h.backend
        .model_prefs_save(
            QWEN4_ID.into(),
            mode,
            serde_json::from_value(value).unwrap(),
        )
        .await
        .unwrap()
}

async fn experimental_effort(h: &Harness, on: bool) {
    let mut settings = h.backend.settings_get().await.unwrap();
    settings.experimental_effort = on;
    h.backend.settings_save(settings).await.unwrap();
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

fn sampling_of(r: &Recorded) -> String {
    header(r, "x-cia-sampling").expect("X-CIA-Sampling")
}

fn notice_with(events: &Events, word: &str) -> bool {
    events
        .all()
        .iter()
        .any(|e| matches!(e, ChatEvent::Notice { message } if message.contains(word)))
}

// ---- O perfil na interface -------------------------------------------------------------------

#[tokio::test]
async fn the_qwen4_profile_reaches_the_ui_with_the_right_tiers_and_labels() {
    let h = qwen4(true, None).await;
    let models = serde_json::to_value(h.backend.models_list().await.unwrap()).unwrap();
    assert_eq!(models.as_array().unwrap().len(), 1);
    assert_eq!(models[0]["role"], "both");
    let profile = &models[0]["profile"];
    assert_eq!(profile["fixed"], false);
    assert_eq!(profile["autoCeiling"], "512k");
    assert_eq!(profile["reasoningQualified"], true);
    assert_eq!(profile["thinkingToggle"], true);
    let tiers = profile["tiers"].as_array().unwrap();
    let column = |key: &str| -> Vec<Value> { tiers.iter().map(|t| t[key].clone()).collect() };
    assert_eq!(
        column("name"),
        ["32k", "128k", "256k", "512k", "1024k"].map(Value::from)
    );
    // o rótulo vira "1M" só no degrau de 1024k
    assert_eq!(
        column("label"),
        ["32k", "128k", "256k", "512k", "1M"].map(Value::from)
    );
    assert_eq!(
        column("tokens"),
        [32_768, 131_072, 262_144, 524_288, 1_048_576].map(Value::from)
    );
    assert_eq!(
        column("experimental"),
        [false, false, false, false, true].map(Value::from)
    );
    // o experimental ainda não foi medido, então o servidor não o dá como admissível
    assert_eq!(
        column("admissible"),
        [true, true, true, true, false].map(Value::from)
    );
    let effort = |mode: &str| profile["modes"][mode]["effort"].clone();
    assert_eq!(
        effort("chat"),
        json!({"default": "low", "selectable": ["low", "high"], "experimental": ["xhigh"]})
    );
    assert_eq!(
        effort("agent"),
        json!({"default": "high", "selectable": ["low", "high"], "experimental": ["xhigh"]})
    );
    assert_eq!(profile["modes"]["agent"]["thinking"], "on");
    assert_eq!(profile["modes"]["chat"]["maxTokens"], 16384);
    assert_eq!(
        profile["modes"]["chat"]["samplingWhenThinkingOff"]["presencePenalty"],
        1.5
    );
}

#[tokio::test]
async fn while_reasoning_is_not_qualified_the_profile_says_off_and_has_no_toggle() {
    let h = qwen4(false, None).await;
    let models = serde_json::to_value(h.backend.models_list().await.unwrap()).unwrap();
    let profile = &models[0]["profile"];
    assert_eq!(profile["reasoningQualified"], false);
    assert_eq!(profile["thinkingToggle"], false);
    assert_eq!(profile["modes"]["chat"]["thinking"], "off");
    assert_eq!(profile["modes"]["agent"]["thinking"], "off");
    // os degraus não dependem do raciocínio
    assert_eq!(profile["autoCeiling"], "512k");
    assert_eq!(profile["tiers"].as_array().unwrap().len(), 5);
}

// ---- Esforço ---------------------------------------------------------------------------------

#[tokio::test]
async fn effort_levels_follow_the_cia_block_and_xhigh_needs_the_switch() {
    let h = qwen4(true, None).await;
    // sem escolha nenhuma, o padrão é do servidor: nada de esforço no cabeçalho
    let first = send(&h, "r1", "c1", "oi").await;
    assert_eq!(first.error(), None, "{:?}", first.all());
    let sent = chat_requests(&h).pop().unwrap();
    assert_eq!(sampling_of(&sent), "v=1, mode=chat, apply=override");
    assert_eq!(header(&sent, "x-cia-context").as_deref(), Some("auto"));
    assert!(sent.body.get("reasoning_effort").is_none(), "{}", sent.body);

    // `high` é livre; o padrão do chat é `low`
    let saved = save(&h, RunMode::Chat, json!({"effort": "high"})).await;
    assert!(saved.warnings.is_empty(), "{:?}", saved.warnings);
    send(&h, "r2", "c1", "de novo").await;
    assert_eq!(
        sampling_of(&chat_requests(&h).pop().unwrap()),
        "v=1, mode=chat, apply=override, effort=high"
    );

    // `xhigh` é experimental: sem o interruptor volta ao padrão, com um aviso, uma vez só
    let saved = save(&h, RunMode::Chat, json!({"effort": "xhigh"})).await;
    assert!(
        saved.warnings.iter().any(|w| w.contains("xhigh")),
        "{:?}",
        saved.warnings
    );
    let locked = send(&h, "r3", "c1", "trancado").await;
    assert!(notice_with(&locked, "xhigh"), "{:?}", locked.all());
    assert_eq!(
        sampling_of(&chat_requests(&h).pop().unwrap()),
        "v=1, mode=chat, apply=override"
    );
    let again = send(&h, "r4", "c1", "outra vez").await;
    assert!(!notice_with(&again, "xhigh"));

    experimental_effort(&h, true).await;
    send(&h, "r5", "c1", "liberado").await;
    assert_eq!(
        sampling_of(&chat_requests(&h).pop().unwrap()),
        "v=1, mode=chat, apply=override, effort=xhigh"
    );

    // um nível que o modelo não declara (`medium`) nunca vai, nem com o interruptor
    let saved = save(&h, RunMode::Chat, json!({"effort": "medium"})).await;
    assert!(
        saved.warnings.iter().any(|w| w.contains("medium")),
        "{:?}",
        saved.warnings
    );
    send(&h, "r6", "c1", "médio").await;
    assert!(
        !sampling_of(&chat_requests(&h).pop().unwrap()).contains("effort="),
        "o modelo não tem o nível medium"
    );
}

#[tokio::test]
async fn thinking_off_reaches_the_edge_as_the_header_and_never_as_an_effort() {
    let h = qwen4(true, None).await;
    experimental_effort(&h, true).await;
    save(
        &h,
        RunMode::Chat,
        json!({"thinking": "off", "effort": "xhigh"}),
    )
    .await;
    let off = send(&h, "r1", "c1", "sem pensar").await;
    assert_eq!(off.error(), None, "{:?}", off.all());
    let sent = chat_requests(&h).pop().unwrap();
    // o edge molda o corpo (`enable_thinking`) a partir do cabeçalho: o app não manda esforço
    assert_eq!(
        sampling_of(&sent),
        "v=1, mode=chat, apply=override, thinking=off"
    );
    for key in ["reasoning_effort", "chat_template_kwargs", "thinking"] {
        assert!(sent.body.get(key).is_none(), "{key}: {}", sent.body);
    }

    // ligado de novo, com um esforço
    save(
        &h,
        RunMode::Chat,
        json!({"thinking": "on", "effort": "high"}),
    )
    .await;
    send(&h, "r2", "c1", "pensando").await;
    assert_eq!(
        sampling_of(&chat_requests(&h).pop().unwrap()),
        "v=1, mode=chat, apply=override, effort=high, thinking=on"
    );
}

#[tokio::test]
async fn an_unqualified_qwen4_is_always_sent_with_thinking_off() {
    let h = qwen4(false, None).await;
    experimental_effort(&h, true).await;
    let saved = save(
        &h,
        RunMode::Chat,
        json!({"thinking": "on", "effort": "xhigh"}),
    )
    .await;
    assert!(
        saved
            .warnings
            .iter()
            .any(|w| w.contains("raciocínio qualificado")),
        "{:?}",
        saved.warnings
    );
    let events = send(&h, "r1", "c1", "oi").await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    let sent = chat_requests(&h).pop().unwrap();
    // o edge responde 400 a esforço para um modelo sem a capacidade: só o `thinking=off` vai
    assert_eq!(
        sampling_of(&sent),
        "v=1, mode=chat, apply=override, thinking=off"
    );
    assert!(sent.body.get("reasoning_effort").is_none(), "{}", sent.body);
}

// ---- Degraus: automático, manual e o 1M ------------------------------------------------------

#[tokio::test]
async fn auto_is_the_512k_ceiling_and_the_1m_tier_only_enters_when_chosen() {
    let h = qwen4(true, None).await;
    let inner = h.backend.inner();
    let auto = inner.resolve_profile(QWEN4_ID, Mode::Chat, None);
    assert_eq!(auto.context, ContextChoice::Auto);
    assert_eq!(auto.tier.as_deref(), Some("512k"));
    assert_eq!(auto.window_tokens, 524_288);
    assert_eq!(auto.compact_threshold, Some(450_560));
    assert_eq!(auto.max_output, Some(16_384));
    assert_eq!(auto.max_tokens, Some(16_384));
    assert!(auto.warnings.is_empty(), "{:?}", auto.warnings);

    // nem o interruptor experimental faz o automático chegar ao 1M
    experimental_effort(&h, true).await;
    let still = inner.resolve_profile(QWEN4_ID, Mode::Agent, None);
    assert_eq!(still.tier.as_deref(), Some("512k"));
    assert_eq!(still.context_header(), "auto");

    // escolhido pelo nome, o 1M vale (o experimental não é "não admissível" para quem escolhe)
    let saved = save(&h, RunMode::Chat, json!({"context": "1024k"})).await;
    assert!(saved.warnings.is_empty(), "{:?}", saved.warnings);
    assert_eq!(saved.prefs.chat.context.as_deref(), Some("1024k"));
    let manual = inner.resolve_profile(QWEN4_ID, Mode::Chat, None);
    assert_eq!(manual.context_header(), "1024k");
    assert_eq!(manual.tier.as_deref(), Some("1024k"));
    assert_eq!(manual.window_tokens, 1_048_576);
    assert_eq!(manual.compact_threshold, Some(917_504));
    assert!(manual.warnings.is_empty(), "{:?}", manual.warnings);
    // o outro modo continua no automático
    assert_eq!(
        inner
            .resolve_profile(QWEN4_ID, Mode::Agent, None)
            .context_header(),
        "auto"
    );

    // o cabeçalho da requisição leva o degrau escolhido
    let events = send(&h, "r1", "c1", "oi").await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    let sent = chat_requests(&h).pop().unwrap();
    assert_eq!(header(&sent, "x-cia-context").as_deref(), Some("1024k"));

    // "Tentar com 512k" (a recusa por memória): o degrau só desta rodada, sem mexer no guardado
    let retry = inner.resolve_profile(QWEN4_ID, Mode::Chat, Some("512k"));
    assert_eq!(retry.context_header(), "512k");
    assert_eq!(retry.window_tokens, 524_288);
    assert_eq!(
        inner
            .resolve_profile(QWEN4_ID, Mode::Chat, None)
            .context_header(),
        "1024k"
    );
}

#[tokio::test]
async fn the_served_1m_window_reaches_the_ring_without_overflowing() {
    let h = qwen4(true, None).await;
    save(&h, RunMode::Chat, json!({"context": "1024k"})).await;
    h.mock.set_context_headers(Some(ContextHeaders {
        tier: "1024k".into(),
        window: 1_048_576,
        event: "grow".into(),
    }));
    let events = send(&h, "r1", "c1", "oi").await;
    assert!(
        events.all().iter().any(|e| matches!(
            e,
            ChatEvent::Context { tier: Some(t), window: Some(1_048_576), event: Some(ev) }
                if t == "1024k" && ev == "grow"
        )),
        "{:?}",
        events.all()
    );
    let json = serde_json::to_value(
        events
            .all()
            .iter()
            .find(|e| matches!(e, ChatEvent::Context { .. }))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(json["window"], 1_048_576);
    assert_eq!(json["tier"], "1024k");
}

/// A recusa da noite de 07/12: o 1M (experimental) não cabe, mas o teto de 512k cabe, e o edge
/// diz no status só que o modelo está disponível, sem nomear o degrau. O "Tentar com" oferece o
/// teto do perfil em vez de sumir.
#[tokio::test]
async fn a_refused_1m_offers_the_ceiling_when_the_status_names_no_tier() {
    let h = qwen4(true, None).await;
    save(&h, RunMode::Chat, json!({"context": "1024k"})).await;
    h.mock.set_capacity_refusal(Some(mock_llm::CapacityRefusal {
        model: QWEN4_ID.into(),
        message: "Não há VRAM livre para o modelo no contexto de 1024k agora. Faltam 0,8 GiB."
            .into(),
        fits: None,
    }));
    h.mock.set_capacity_ceiling_fits(true);
    let events = send(&h, "r1", "c1", "oi").await;
    let refusal = events
        .all()
        .into_iter()
        .find_map(|e| match e {
            ChatEvent::Error {
                refusal: Some(refusal),
                ..
            } => Some(refusal),
            _ => None,
        })
        .unwrap_or_else(|| panic!("sem recusa: {:?}", events.all()));
    assert_eq!(refusal.model, QWEN4_ID);
    assert_eq!(refusal.fits.as_deref(), Some("512k"));

    // sem o teto cabendo, o modelo inteiro não cabe: nada a oferecer
    h.mock.set_capacity_ceiling_fits(false);
    let again = send(&h, "r2", "c2", "oi").await;
    let none = again.all().into_iter().find_map(|e| match e {
        ChatEvent::Error {
            refusal: Some(refusal),
            ..
        } => Some(refusal),
        _ => None,
    });
    assert_eq!(none.and_then(|r| r.fits), None);
}

/// A janela de carga de 32k não limita o pedido manual. O botão usa os
/// veredictos por janela e muda só a tentativa que segue a recusa.
#[tokio::test]
async fn a_refused_1m_offers_512k_even_with_a_32k_preload() {
    let h = qwen4(true, None).await;
    save(&h, RunMode::Chat, json!({"context": "1024k"})).await;
    h.mock.set_capacity_refusal(Some(mock_llm::CapacityRefusal {
        model: QWEN4_ID.into(),
        message: "Não há VRAM livre para 1024k.".into(),
        fits: Some("32k".into()),
    }));
    h.mock.set_capacity_tier_reasons(&[
        ("32k", "available"),
        ("128k", "available"),
        ("256k", "available"),
        ("512k", "available"),
        ("1024k", "insufficient_vram_now"),
    ]);

    let first = send(&h, "r1", "c1", "oi").await;
    let fits = first.all().into_iter().find_map(|event| match event {
        ChatEvent::Error { refusal, .. } => refusal.and_then(|r| r.fits),
        _ => None,
    });
    assert_eq!(fits.as_deref(), Some("512k"));
    let retry = ChatRequest {
        context: fits,
        retry: true,
        ..chat_req("r2", "c1", "oi")
    };
    let again = Events::default();
    h.backend.chat_send(retry, again.sink()).await.unwrap();
    assert_eq!(
        again.done(),
        Some(DoneReason::Completed),
        "{:?}",
        again.all()
    );
    let _ = send(&h, "r3", "c2", "olá").await;
    let requests = chat_requests(&h);
    let tiers: Vec<_> = requests
        .iter()
        .filter_map(|r| header(r, "x-cia-context"))
        .collect();
    assert_eq!(tiers, ["1024k", "512k", "1024k"]);
}

/// Pedido já no teto que não coube: o teto não é oferecido de novo como "Tentar com".
#[tokio::test]
async fn the_ceiling_is_not_offered_again_when_it_was_the_tier_refused() {
    let h = qwen4(true, None).await;
    save(&h, RunMode::Chat, json!({"context": "512k"})).await;
    h.mock.set_capacity_refusal(Some(mock_llm::CapacityRefusal {
        model: QWEN4_ID.into(),
        message: "Não há VRAM livre para o modelo agora.".into(),
        fits: None,
    }));
    h.mock.set_capacity_ceiling_fits(true);
    let events = send(&h, "r1", "c1", "oi").await;
    let refusal = events
        .all()
        .into_iter()
        .find_map(|e| match e {
            ChatEvent::Error {
                refusal: Some(refusal),
                ..
            } => Some(refusal),
            _ => None,
        })
        .unwrap_or_else(|| panic!("sem recusa: {:?}", events.all()));
    assert_eq!(refusal.fits, None);
}

// ---- O corte do histórico com 512k e 1M ------------------------------------------------------

#[tokio::test]
async fn the_history_is_cut_by_the_512k_window_and_kept_whole_by_the_1m_one() {
    let h = qwen4(true, None).await;
    // 12 turnos de 200 000 caracteres (~66 670 tokens estimados) cada um
    let big = "a".repeat(200_000);
    for i in 0..11 {
        let e = send(&h, &format!("a{i}"), "auto", &big).await;
        assert_eq!(e.error(), None, "{:?}", e.all());
    }
    let last = send(&h, "a11", "auto", &big).await;
    assert_eq!(last.error(), None, "{:?}", last.all());
    let auto = chat_requests(&h).pop().unwrap();
    assert_eq!(header(&auto, "x-cia-context").as_deref(), Some("auto"));
    // orçamento do 512k: 85 % de (524 288 - 16 384) = 431 718 tokens; sobram 365 048 para o
    // histórico depois da mensagem nova, o que dá 5 pares de fala
    let kept = auto.body["messages"].as_array().unwrap().len();
    assert_eq!(kept, 11, "5 pares e a mensagem nova");
    assert_eq!(auto.body["messages"][0]["role"], "user");
    assert_eq!(
        auto.body["messages"].as_array().unwrap().last().unwrap()["content"],
        big.as_str()
    );

    // no 1M o orçamento é de 877 363 tokens e os 11 pares anteriores cabem inteiros
    save(&h, RunMode::Chat, json!({"context": "1024k"})).await;
    for i in 0..11 {
        let e = send(&h, &format!("b{i}"), "um-m", &big).await;
        assert_eq!(e.error(), None, "{:?}", e.all());
    }
    let last = send(&h, "b11", "um-m", &big).await;
    assert_eq!(last.error(), None, "{:?}", last.all());
    let one_m = chat_requests(&h).pop().unwrap();
    assert_eq!(header(&one_m, "x-cia-context").as_deref(), Some("1024k"));
    assert_eq!(
        one_m.body["messages"].as_array().unwrap().len(),
        23,
        "o histórico inteiro cabe em 1M"
    );
}

// ---- Agente ----------------------------------------------------------------------------------

/// Uma rodada do agente no Qwen 4 e as requisições de modelo que ela fez.
async fn agent_turn(h: &Harness, kind: EngineKind, run: &str) -> (Events, Vec<Recorded>) {
    let events = Events::default();
    let req = ChatRequest {
        model: QWEN4_ID.into(),
        ..agent_request(run, kind, "diga olá")
    };
    h.backend.chat_send(req, events.sink()).await.unwrap();
    (events, model_requests(&h.mock))
}

/// O Codex recebe a janela, a compactação e o esforço do perfil (`config.toml` do lançamento), e o
/// servidor recebe os cabeçalhos. O 1M e o `xhigh` só vão quando escolhidos (e liberados).
#[tokio::test(flavor = "multi_thread")]
async fn codex_gets_the_qwen4_window_effort_and_headers_from_the_profile() {
    if !engine_available(EngineKind::Codex) {
        return;
    }
    let work = work_dir();
    let h = qwen4(true, Some(work.path())).await;
    let config =
        || std::fs::read_to_string(h.dir.path().join("data/engines/codex/config.toml")).unwrap();
    let last_sampling = |requests: &[Recorded]| sampling_of(requests.last().unwrap());

    // padrão: o teto automático de 512k e o esforço `high` do agente
    let (events, requests) = agent_turn(&h, EngineKind::Codex, "g1").await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    assert_eq!(events.done(), Some(DoneReason::Completed));
    assert!(
        events.all().iter().any(|e| matches!(
            e,
            ChatEvent::Metrics {
                window: Some(524_288),
                ..
            }
        )),
        "{:?}",
        events.all()
    );
    let text = config();
    assert!(text.contains("model_context_window = 524288\n"), "{text}");
    assert!(
        text.contains("model_auto_compact_token_limit = 450560\n"),
        "{text}"
    );
    assert!(
        text.contains("model_reasoning_effort = \"high\"\n"),
        "{text}"
    );
    assert_eq!(
        header(requests.last().unwrap(), "x-cia-context").as_deref(),
        Some("auto")
    );
    assert_eq!(last_sampling(&requests), "v=1, mode=agent, apply=override");

    // raciocínio desligado: o Codex pede esforço "none" e o servidor recebe `thinking=off`
    save(&h, RunMode::Agent, json!({"thinking": "off"})).await;
    let (events, requests) = agent_turn(&h, EngineKind::Codex, "g2").await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    assert!(config().contains("model_reasoning_effort = \"none\"\n"));
    assert_eq!(
        last_sampling(&requests),
        "v=1, mode=agent, apply=override, thinking=off"
    );

    // 1M e xhigh, escolhidos e com o interruptor ligado
    experimental_effort(&h, true).await;
    save(
        &h,
        RunMode::Agent,
        json!({"context": "1024k", "thinking": "on", "effort": "xhigh"}),
    )
    .await;
    let (events, requests) = agent_turn(&h, EngineKind::Codex, "g3").await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    assert!(
        events.all().iter().any(|e| matches!(
            e,
            ChatEvent::Metrics {
                window: Some(1_048_576),
                ..
            }
        )),
        "{:?}",
        events.all()
    );
    let text = config();
    assert!(text.contains("model_context_window = 1048576\n"), "{text}");
    assert!(
        text.contains("model_auto_compact_token_limit = 917504\n"),
        "{text}"
    );
    assert!(
        text.contains("model_reasoning_effort = \"xhigh\"\n"),
        "{text}"
    );
    assert_eq!(
        header(requests.last().unwrap(), "x-cia-context").as_deref(),
        Some("1024k")
    );
    assert_eq!(
        last_sampling(&requests),
        "v=1, mode=agent, apply=override, effort=xhigh, thinking=on"
    );
    // cada mudança trocou a sessão: sobra uma só
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);
    h.backend.shutdown().await;
}

/// O OpenCode manda o esforço e os cabeçalhos do perfil em toda chamada; com o raciocínio
/// desligado nenhum esforço vai ao motor.
#[tokio::test(flavor = "multi_thread")]
async fn opencode_gets_the_qwen4_effort_and_headers_from_the_profile() {
    if !engine_available(EngineKind::OpenCode) {
        return;
    }
    let work = work_dir();
    let h = qwen4(true, Some(work.path())).await;
    let (events, requests) = agent_turn(&h, EngineKind::OpenCode, "o1").await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    let sent = requests.last().unwrap();
    assert_eq!(header(sent, "x-cia-context").as_deref(), Some("auto"));
    assert_eq!(sampling_of(sent), "v=1, mode=agent, apply=override");
    assert_eq!(sent.body["reasoning_effort"], "high");

    save(&h, RunMode::Agent, json!({"thinking": "off"})).await;
    let (events, requests) = agent_turn(&h, EngineKind::OpenCode, "o2").await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    let sent = requests.last().unwrap();
    assert_eq!(
        sampling_of(sent),
        "v=1, mode=agent, apply=override, thinking=off"
    );
    assert!(sent.body.get("reasoning_effort").is_none(), "{}", sent.body);
    h.backend.shutdown().await;
}
