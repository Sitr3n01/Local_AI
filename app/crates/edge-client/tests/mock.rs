//! Testes do cliente do edge contra o mock-llm.

use std::time::Duration;

use edge_client::{ChatEvent, ChatMessage, ChatRequest, EdgeClient, EdgeError};
use futures::StreamExt;
use mock_llm::{ChatScript, MockBusy, MockConfig, MockModel, MockServer, Rejection, Scenario};

async fn server() -> MockServer {
    mock_llm::start(MockConfig {
        workspace: std::env::temp_dir(),
        scenario: Scenario::Text,
    })
    .await
    .unwrap()
}

fn client(s: &MockServer) -> EdgeClient {
    EdgeClient::new(&s.root_url(), Some("segredo".into()))
        .unwrap()
        .with_status_url(&s.root_url())
        .unwrap()
}

fn request() -> ChatRequest {
    ChatRequest {
        model: "mock-agent".into(),
        messages: vec![ChatMessage::text("user", "oi")],
        ..Default::default()
    }
}

#[tokio::test]
async fn modelos_com_e_sem_context_length() {
    let s = server().await;
    let c = client(&s);
    let m = c.list_models().await.unwrap();
    assert_eq!(m[0].id, "mock-agent");
    assert_eq!(m[0].context_length, None);

    s.set_models(vec![MockModel {
        id: "qwen".into(),
        context_length: Some(65536),
    }]);
    let m = c.list_models().await.unwrap();
    assert_eq!(m[0].context_length, Some(65536));
    assert_eq!(m[0].owned_by.as_deref(), Some("mock"));
    assert!(!m[0].capabilities.function_calling);

    let auth = s
        .recorded()
        .iter()
        .flat_map(|r| r.headers.clone())
        .find(|(k, _)| k == "authorization")
        .unwrap();
    assert_eq!(auth.1, "Bearer segredo");
}

#[tokio::test]
async fn stream_com_raciocinio_texto_uso_e_fim() {
    let s = server().await;
    s.set_chat_script(ChatScript {
        reasoning: vec!["pen".into(), "sando".into()],
        content: vec!["Ol".into(), "á".into()],
        prompt_tokens: 7,
        completion_tokens: 3,
    });
    let events: Vec<_> = client(&s)
        .chat_stream(request())
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        events,
        vec![
            ChatEvent::Reasoning("pen".into()),
            ChatEvent::Reasoning("sando".into()),
            ChatEvent::Content("Ol".into()),
            ChatEvent::Content("á".into()),
            ChatEvent::Usage {
                prompt_tokens: 7,
                completion_tokens: 3
            },
            ChatEvent::Done {
                finish_reason: Some("stop".into())
            },
        ]
    );
    let recorded = s.recorded();
    let body = &recorded.last().unwrap().body;
    assert_eq!(body["stream"], true);
    assert_eq!(body["stream_options"]["include_usage"], true);
}

#[tokio::test]
async fn repasse_leva_o_corpo_e_os_cabecalhos_e_devolve_o_sse_como_veio() {
    let s = server().await;
    s.set_chat_script(ChatScript {
        reasoning: vec![],
        content: vec!["Oi".into()],
        prompt_tokens: 2,
        completion_tokens: 1,
    });
    let body = br#"{"model":"mock-agent","stream":true,"messages":[{"role":"user","content":"oi"}],"timings_per_token":true}"#;
    let fwd = client(&s)
        .forward_chat(body.to_vec(), Some("auto"), Some("temperature=0.5"))
        .await
        .unwrap();
    assert_eq!(fwd.status, 200);
    assert!(fwd.content_type.unwrap().starts_with("text/event-stream"));
    let raw: Vec<u8> = fwd
        .body
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .flat_map(|chunk| chunk.unwrap().to_vec())
        .collect();
    let text = String::from_utf8(raw).unwrap();
    assert!(text.contains(r#""content":"Oi""#), "{text}");
    assert!(text.contains("[DONE]"));

    let sent = s.recorded().into_iter().last().unwrap();
    assert_eq!(sent.path, "/v1/chat/completions");
    // o corpo vai como veio, até os campos que o cliente não conhece
    assert_eq!(sent.body["timings_per_token"], true);
    let header = |name: &str| {
        sent.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(header("authorization").as_deref(), Some("Bearer segredo"));
    assert_eq!(header("x-cia-context").as_deref(), Some("auto"));
    assert_eq!(header("x-cia-sampling").as_deref(), Some("temperature=0.5"));
    assert_eq!(header("x-cia-client").as_deref(), Some("ia-sh"));
}

#[tokio::test]
async fn repasse_devolve_o_erro_do_edge_sem_trocar() {
    let s = server().await;
    s.set_chat_rejection(Some(Rejection {
        status: 503,
        retry_after_s: None,
    }));
    let fwd = client(&s)
        .forward_chat(
            br#"{"model":"mock-agent","messages":[]}"#.to_vec(),
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(fwd.status, 503);
}

#[tokio::test]
async fn stream_padrao_do_mock() {
    let s = server().await;
    let events: Vec<_> = client(&s).chat_stream(request()).collect().await;
    assert!(matches!(events.last().unwrap(), Ok(ChatEvent::Done { .. })));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Ok(ChatEvent::Content(_))))
    );
}

#[tokio::test]
async fn soltar_o_stream_cancela_a_requisicao() {
    let s = server().await;
    s.set_token_delay(Duration::from_millis(100));
    s.set_chat_script(ChatScript {
        reasoning: vec![],
        content: (0..200).map(|i| format!("t{i} ")).collect(),
        prompt_tokens: 1,
        completion_tokens: 200,
    });
    let mut stream = Box::pin(client(&s).chat_stream(request()));
    assert!(matches!(
        stream.next().await.unwrap().unwrap(),
        ChatEvent::Content(_)
    ));
    drop(stream);
    for _ in 0..50 {
        if s.stream_disconnects() == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("o mock não viu a desconexão");
}

#[tokio::test]
async fn toda_requisicao_leva_o_rotulo_do_cliente() {
    let s = server().await;
    let c = client(&s);
    c.list_models().await.unwrap();
    c.status().await.unwrap();
    let _ = c.chat_stream(request()).collect::<Vec<_>>().await;
    let recorded = s.recorded();
    assert!(recorded.len() >= 2, "{recorded:?}");
    for r in recorded {
        let label = r.headers.iter().find(|(k, _)| k == "x-cia-client");
        assert_eq!(label.map(|(_, v)| v.as_str()), Some("ia-sh"), "{r:?}");
    }
}

#[tokio::test]
async fn http_429_traz_retry_after() {
    let s = server().await;
    s.set_chat_rejection(Some(Rejection {
        status: 429,
        retry_after_s: Some(7),
    }));
    let first = client(&s).chat_stream(request()).next().await.unwrap();
    let err = first.unwrap_err();
    assert!(matches!(
        err,
        EdgeError::Busy {
            retry_after_s: Some(7)
        }
    ));
    assert_eq!(
        err.to_string(),
        "O servidor local está ocupado. Tente de novo em 7 s."
    );
}

#[tokio::test]
async fn erros_de_credencial_e_servidor() {
    let s = server().await;
    let c = client(&s);
    s.set_chat_rejection(Some(Rejection {
        status: 401,
        retry_after_s: None,
    }));
    assert!(matches!(
        c.chat_stream(request()).next().await.unwrap(),
        Err(EdgeError::Credential)
    ));
    s.set_chat_rejection(Some(Rejection {
        status: 503,
        retry_after_s: None,
    }));
    let err = c.chat_stream(request()).next().await.unwrap().unwrap_err();
    assert!(
        matches!(&err, EdgeError::Server { status: 503, body } if body.contains("ocupado")),
        "{err}"
    );
}

#[tokio::test]
async fn conexao_recusada() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let c = EdgeClient::new(&format!("http://127.0.0.1:{port}"), None).unwrap();
    let err = c.list_models().await.unwrap_err();
    assert!(matches!(err, EdgeError::NotRunning));
    assert_eq!(err.to_string(), "O servidor local não está rodando.");
    let err = c.chat_stream(request()).next().await.unwrap().unwrap_err();
    assert!(matches!(err, EdgeError::NotRunning));
}

#[tokio::test]
async fn status_livre_e_ocupado() {
    let s = server().await;
    let c = client(&s);
    let st = c.status().await.unwrap();
    assert!(st.ready);
    assert_eq!(st.busy_reason(), None);

    s.set_busy(Some(MockBusy {
        active_client: "Claude Local".into(),
        active_model: "qwen".into(),
        waiting: 1,
        oldest_wait_seconds: 5.0,
    }));
    let st = c.status().await.unwrap();
    assert_eq!(st.active_model.as_deref(), Some("qwen"));
    assert_eq!(st.gate.active_client.as_deref(), Some("Claude Local"));
    assert_eq!(st.raw["service"], "cia-edge");
    assert_eq!(
        st.busy_reason().unwrap(),
        "O servidor local está ocupado com Claude Local (modelo qwen), com 1 na fila (o mais antigo espera 5 s)."
    );
}

// ---------------------------------------------------------------- perfis (contrato v1)

use edge_client::parse_context_overflow;
use mock_llm::{ContextHeaders, ContextLimit, MockReloading};
use serde_json::{Value, json};

fn header_of(r: &mock_llm::Recorded, name: &str) -> Option<String> {
    r.headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
}

fn last_chat(s: &MockServer) -> mock_llm::Recorded {
    s.recorded()
        .into_iter()
        .rfind(|r| r.path == "/v1/chat/completions")
        .unwrap()
}

#[tokio::test]
async fn bloco_cia_completo_e_tipado() {
    let s = server().await;
    s.set_models(vec![MockModel {
        id: "qwen".into(),
        context_length: Some(131072),
    }]);
    s.set_model_cia(
        "qwen",
        Some(mock_llm::example_cia(&[
            ("32k", 32768),
            ("64k", 65536),
            ("128k", 131072),
        ])),
    );
    let m = client(&s).list_models().await.unwrap().remove(0);
    let cia = m.cia.clone().expect("bloco cia");
    assert_eq!((cia.v, cia.weight_class.as_deref()), (1, Some("heavy")));
    assert_eq!(cia.context.default, "auto");
    assert_eq!(cia.context.auto_ceiling.as_deref(), Some("128k"));
    let t = cia.context.tier("64k").unwrap();
    assert_eq!((t.tokens, t.max_output_tokens), (65536, 8192));
    assert_eq!(t.compact_threshold_tokens, 49152);
    assert!(!t.experimental && t.admissible);
    assert_eq!(cia.context.auto_ceiling_tier().unwrap().tokens, 131072);
    assert!(cia.reasoning.qualified && cia.reasoning.thinking_toggle);
    assert_eq!(cia.reasoning.effort_levels, ["low", "medium", "xhigh"]);
    let agent = cia.modes.agent.unwrap();
    assert_eq!(agent.thinking.as_deref(), Some("on"));
    assert_eq!(agent.effort.default.as_deref(), Some("medium"));
    assert_eq!(agent.effort.experimental, ["xhigh"]);
    assert_eq!(agent.set.as_deref(), Some("thinking"));
    assert_eq!(agent.sampling.temperature, Some(1.0));
    assert_eq!(agent.sampling.top_k, Some(20));
    assert_eq!(agent.set_when_thinking_off.as_deref(), Some("instruct"));
    let off = agent.sampling_when_thinking_off.unwrap();
    assert_eq!((off.top_p, off.presence_penalty), (Some(0.8), Some(1.5)));
    assert_eq!(agent.max_tokens, Some(8192));
    assert!(cia.modes.chat.is_some());
    assert_eq!(m.context_tiers().len(), 3);
}

#[tokio::test]
async fn sem_cia_o_modelo_vira_um_degrau_fixo() {
    let s = server().await;
    s.set_models(vec![MockModel {
        id: "velho".into(),
        context_length: Some(65536),
    }]);
    let m = client(&s).list_models().await.unwrap().remove(0);
    assert_eq!(m.cia, None);
    let t = m.fixed_tier().unwrap();
    assert_eq!((t.name.as_str(), t.tokens), ("64k", 65536));
    assert_eq!(
        (t.max_output_tokens, t.compact_threshold_tokens),
        (8192, 52428)
    );
    assert!(!t.experimental && t.admissible);
    assert_eq!(m.context_tiers(), vec![t]);
    // Sem janela informada não há degrau.
    let sem = edge_client::ModelInfo {
        context_length: None,
        ..m
    };
    assert_eq!(sem.fixed_tier(), None);
    assert!(sem.context_tiers().is_empty());
}

#[tokio::test]
async fn cabecalhos_de_contexto_e_amostragem_saem_na_requisicao() {
    let s = server().await;
    let line = "v=1, mode=agent, apply=override, effort=medium, temperature=0.6, top_k=20";
    let req = ChatRequest {
        context: Some("64k".into()),
        sampling_header: Some(line.into()),
        ..request()
    };
    let _ = client(&s).chat_stream(req).collect::<Vec<_>>().await;
    let r = last_chat(&s);
    assert_eq!(header_of(&r, "x-cia-context").as_deref(), Some("64k"));
    assert_eq!(header_of(&r, "x-cia-sampling").as_deref(), Some(line));
    // Sem os campos, nenhum dos dois cabeçalhos sai.
    let _ = client(&s).chat_stream(request()).collect::<Vec<_>>().await;
    let r = last_chat(&s);
    assert_eq!(header_of(&r, "x-cia-context"), None);
    assert_eq!(header_of(&r, "x-cia-sampling"), None);
    // Valor impossível de enviar: erro sem repetir o conteúdo.
    let bad = ChatRequest {
        sampling_header: Some("v=1\nsegredo".into()),
        ..request()
    };
    let err = client(&s)
        .chat_stream(bad)
        .next()
        .await
        .unwrap()
        .unwrap_err();
    assert!(matches!(err, EdgeError::Protocol(_)));
    assert!(!err.to_string().contains("segredo"));
}

#[tokio::test]
async fn evento_de_contexto_vem_primeiro_no_stream() {
    let s = server().await;
    s.set_context_headers(Some(ContextHeaders {
        tier: "64k".into(),
        window: 65536,
        event: "grow".into(),
    }));
    let events: Vec<_> = client(&s)
        .chat_stream(request())
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        events[0],
        ChatEvent::Context {
            tier: Some("64k".into()),
            window: Some(65536),
            event: Some("grow".into())
        }
    );
    assert!(matches!(events.last().unwrap(), ChatEvent::Done { .. }));
    // Sem cabeçalhos do servidor, o evento não existe.
    s.set_context_headers(None);
    let events = client(&s).chat_stream(request()).collect::<Vec<_>>().await;
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Ok(ChatEvent::Context { .. })))
    );
}

async fn post_raw(s: &MockServer, path: &str, body: Value) -> (u16, String) {
    let resp = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("{}{path}", s.root_url()))
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .unwrap();
    (resp.status().as_u16(), resp.text().await.unwrap())
}

fn big_prompt() -> String {
    "x".repeat(3000)
}

#[tokio::test]
async fn estouro_no_chat_em_stream_vira_context_overflow() {
    let s = server().await;
    s.set_context_limit(Some(ContextLimit {
        n_ctx: 512,
        tier: Some("64k".into()),
    }));
    let mut req = request();
    req.messages[0].content = big_prompt();
    let err = client(&s)
        .chat_stream(req)
        .next()
        .await
        .unwrap()
        .unwrap_err();
    let EdgeError::ContextOverflow {
        n_prompt,
        n_ctx,
        tier,
    } = &err
    else {
        panic!("esperava ContextOverflow, veio {err:?}");
    };
    assert!(*n_prompt > *n_ctx);
    assert_eq!((*n_ctx, tier.as_deref()), (512, Some("64k")));
    let text = err.to_string();
    assert!(
        text.contains("degrau 64k") && text.contains("Apare o histórico"),
        "{text}"
    );
    // Dentro do limite, passa.
    let ok = client(&s).chat_stream(request()).collect::<Vec<_>>().await;
    assert!(matches!(ok.last().unwrap(), Ok(ChatEvent::Done { .. })));
}

#[tokio::test]
async fn estouro_nas_tres_rotas_sem_stream_e_com_stream() {
    let s = server().await;
    s.set_context_limit(Some(ContextLimit {
        n_ctx: 512,
        tier: Some("32k".into()),
    }));
    let text = big_prompt();
    for stream in [false, true] {
        let (status, body) = post_raw(
            &s,
            "/v1/chat/completions",
            json!({ "model": "m", "stream": stream,
                    "messages": [{ "role": "user", "content": text }] }),
        )
        .await;
        assert_eq!(status, 400, "{body}");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["error"]["code"], "context_length_exceeded");
        assert!(matches!(
            parse_context_overflow(&body),
            Some(EdgeError::ContextOverflow { n_ctx: 512, tier: Some(t), .. }) if t == "32k"
        ));

        let (status, body) = post_raw(
            &s,
            "/v1/responses",
            json!({ "model": "m", "stream": stream,
                    "input": [{ "role": "user", "content": text }] }),
        )
        .await;
        assert_eq!(status, 400, "{body}");
        assert!(matches!(
            parse_context_overflow(&body),
            Some(EdgeError::ContextOverflow { n_ctx: 512, .. })
        ));

        let (status, body) = post_raw(
            &s,
            "/v1/messages",
            json!({ "model": "m", "stream": stream, "max_tokens": 8,
                    "messages": [{ "role": "user", "content": text }] }),
        )
        .await;
        assert_eq!(status, 400, "{body}");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["type"], "error");
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .starts_with("prompt is too long: ")
        );
        match parse_context_overflow(&body) {
            Some(EdgeError::ContextOverflow {
                n_prompt,
                n_ctx: 512,
                tier: None,
            }) => assert!(n_prompt > 512),
            other => panic!("esperava ContextOverflow Anthropic, veio {other:?}"),
        }
    }
}

#[test]
fn estouro_so_reconhece_os_formatos_do_contrato() {
    assert!(parse_context_overflow("nao e json").is_none());
    assert!(parse_context_overflow(r#"{"error":{"code":"queue_full","message":"x"}}"#).is_none());
    // O código sem os números não basta.
    assert!(
        parse_context_overflow(r#"{"error":{"code":"context_length_exceeded","message":"x"}}"#)
            .is_none()
    );
    let ok = parse_context_overflow(
        r#"{"type":"error","error":{"type":"invalid_request_error","message":"prompt is too long: 70210 tokens > 65536 maximum"}}"#,
    );
    assert!(matches!(
        ok,
        Some(EdgeError::ContextOverflow {
            n_prompt: 70210,
            n_ctx: 65536,
            tier: None
        })
    ));
}

#[tokio::test]
async fn status_traz_degrau_carregado_e_recarga() {
    let s = server().await;
    let c = client(&s);
    let st = c.status().await.unwrap();
    assert!(st.models.is_empty() && st.gate.reloading.is_none());
    s.set_loaded_tier("qwen", Some("64k"));
    s.set_loaded_tier("gemma", None);
    s.set_reloading(Some(MockReloading {
        model: "qwen".into(),
        tier: "128k".into(),
        reason: "grow".into(),
        since_ms: 1200,
    }));
    let st = c.status().await.unwrap();
    assert_eq!(st.loaded_tier("qwen"), Some("64k"));
    assert_eq!(st.loaded_tier("gemma"), None);
    let r = st.gate.reloading.unwrap();
    assert_eq!(
        (
            r.model.as_str(),
            r.tier.as_str(),
            r.reason.as_str(),
            r.since_ms
        ),
        ("qwen", "128k", "grow", 1200)
    );
    s.set_reloading(None);
    assert!(c.status().await.unwrap().gate.reloading.is_none());
}

#[tokio::test]
async fn mock_sem_configuracao_nao_muda() {
    let s = server().await;
    let c = client(&s);
    let m = c.list_models().await.unwrap().remove(0);
    assert_eq!(m.cia, None);
    let events: Vec<_> = c.chat_stream(request()).collect().await;
    assert!(
        events
            .iter()
            .all(|e| !matches!(e, Ok(ChatEvent::Context { .. })))
    );
    let (status, body) = post_raw(
        &s,
        "/v1/chat/completions",
        json!({ "model": "m", "messages": [{ "role": "user", "content": big_prompt() }] }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let st = c.status().await.unwrap();
    assert!(st.models.is_empty() && st.raw.get("models").is_none());
    assert!(st.raw["gate"].get("reloading").is_none());
}

#[tokio::test]
async fn o_qwen4_do_mock_chega_ao_cliente_como_o_edge_o_publica() {
    let s = server().await;
    s.set_models(vec![MockModel {
        id: mock_llm::QWEN4_ID.into(),
        context_length: Some(mock_llm::QWEN4_CEILING_TOKENS),
    }]);
    s.set_model_cia(mock_llm::QWEN4_ID, Some(mock_llm::qwen4_cia(true)));
    s.set_model_capabilities(mock_llm::QWEN4_ID, Some(mock_llm::qwen4_capabilities(true)));
    let models = client(&s).list_models().await.unwrap();
    let qwen = &models[0];
    assert_eq!(qwen.context_length, Some(524_288));
    assert!(qwen.capabilities.reasoning && !qwen.capabilities.function_calling);
    let cia = qwen.cia.as_ref().unwrap();
    assert_eq!(cia.context.auto_ceiling.as_deref(), Some("512k"));
    let names: Vec<_> = cia.context.tiers.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["32k", "128k", "256k", "512k", "1024k"]);
    let last = cia.context.tiers.last().unwrap();
    assert_eq!(
        (last.tokens, last.experimental, last.admissible),
        (1_048_576, true, false)
    );
    assert_eq!(cia.context.tiers[3].compact_threshold_tokens, 450_560);
    assert_eq!(cia.reasoning.effort_levels, ["low", "high", "xhigh"]);
    let agent = cia.modes.agent.as_ref().unwrap();
    assert_eq!(agent.effort.default.as_deref(), Some("high"));
    assert_eq!(agent.effort.experimental, ["xhigh"]);

    // sem a qualificação o edge publica o raciocínio desligado e sem níveis
    s.set_model_cia(mock_llm::QWEN4_ID, Some(mock_llm::qwen4_cia(false)));
    let models = client(&s).list_models().await.unwrap();
    let cia = models[0].cia.as_ref().unwrap();
    assert!(!cia.reasoning.qualified && cia.reasoning.effort_levels.is_empty());
    assert_eq!(
        cia.modes.chat.as_ref().unwrap().thinking.as_deref(),
        Some("off")
    );
}

#[tokio::test]
async fn a_recusa_por_memoria_so_chega_as_rotas_dos_motores_quando_pedido() {
    let s = server().await;
    s.set_capacity_refusal(Some(mock_llm::CapacityRefusal {
        model: "mock-agent".into(),
        message: "sem VRAM (mock)".into(),
        fits: Some("32k".into()),
    }));
    let http = reqwest::Client::new();
    let responses = serde_json::json!({ "model": "mock-agent", "input": "oi", "stream": false });
    let messages = serde_json::json!({ "model": "mock-agent", "max_tokens": 16,
        "messages": [{ "role": "user", "content": "oi" }] });
    let post = |path: &'static str, body: &serde_json::Value, context: Option<&'static str>| {
        let mut request = http.post(format!("{}{path}", s.root_url())).json(body);
        if let Some(tier) = context {
            request = request.header("x-cia-context", tier);
        }
        async move {
            let response = request.send().await.unwrap();
            let status = response.status().as_u16();
            (status, response.json::<serde_json::Value>().await.unwrap())
        }
    };
    // o padrão de antes: só o chat recusa
    assert_eq!(post("/v1/responses", &responses, None).await.0, 200);
    assert_eq!(post("/v1/messages", &messages, None).await.0, 200);

    s.set_capacity_refusal_all_routes(true);
    // a rota OpenAI: 503 com o `code`
    let (status, body) = post("/v1/responses", &responses, None).await;
    assert_eq!(status, 503);
    assert_eq!(body["error"]["code"], "insufficient_capacity");
    assert_eq!(body["error"]["message"], "sem VRAM (mock)");
    // a Anthropic: 400 sem `code` (o Claude repete um 5xx dez vezes)
    let (status, body) = post("/v1/messages", &messages, None).await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        serde_json::json!({ "type": "error", "error": {
            "type": "invalid_request_error", "message": "sem VRAM (mock)" } })
    );
    // no degrau que cabe, passa
    assert_eq!(post("/v1/responses", &responses, Some("32k")).await.0, 200);
    assert_eq!(post("/v1/messages", &messages, Some("32k")).await.0, 200);

    // um prompt de contexto longo (3 MiB) não bate no limite padrão do corpo
    s.set_capacity_refusal(None);
    let big = serde_json::json!({ "model": "mock-agent", "stream": false,
        "messages": [{ "role": "user", "content": "a".repeat(3 * 1024 * 1024) }] });
    assert_eq!(post("/v1/chat/completions", &big, None).await.0, 200);
}

#[tokio::test]
async fn capacidade_de_pular_o_raciocinio_ausente_vale_falso() {
    let s = server().await;
    let c = client(&s);
    s.set_model_capabilities(
        "mock-agent",
        Some(serde_json::json!({ "reasoning": true, "reasoning_control": true })),
    );
    assert!(
        c.list_models().await.unwrap()[0]
            .capabilities
            .reasoning_control
    );
    s.set_model_capabilities("mock-agent", Some(serde_json::json!({ "reasoning": true })));
    assert!(
        !c.list_models().await.unwrap()[0]
            .capabilities
            .reasoning_control
    );
}

#[tokio::test]
async fn pular_o_raciocinio_cobre_o_edge_novo_o_modelo_parado_e_o_antigo() {
    use edge_client::ControlOutcome;
    use mock_llm::ReasoningControl;
    let s = server().await;
    let c = client(&s);
    // edge antigo: 404, sem erro
    assert_eq!(
        c.end_reasoning("chatcmpl-1", "mock-agent").await.unwrap(),
        ControlOutcome::Unsupported
    );
    s.set_reasoning_control(Some(ReasoningControl::Done));
    assert_eq!(
        c.end_reasoning("chatcmpl-1", "mock-agent").await.unwrap(),
        ControlOutcome::Done
    );
    let sent = s
        .recorded()
        .into_iter()
        .rfind(|r| r.path == "/v1/chat/completions/control")
        .unwrap();
    assert_eq!(
        sent.body,
        serde_json::json!({ "action": "reasoning_end", "id": "chatcmpl-1", "model": "mock-agent" })
    );
    assert!(
        sent.headers
            .iter()
            .any(|(k, v)| k == "authorization" && v == "Bearer segredo")
    );
    s.set_reasoning_control(Some(ReasoningControl::NotRunning));
    match c.end_reasoning("chatcmpl-1", "mock-agent").await.unwrap() {
        ControlOutcome::NotRunning(message) => assert!(message.contains("não está rodando")),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn props_do_modelo_so_quando_carregado_e_sem_erro_no_edge_antigo() {
    use mock_llm::PropsAnswer;
    let s = server().await;
    let c = client(&s);
    assert_eq!(
        c.model_props("mock-agent").await.unwrap(),
        None,
        "edge antigo"
    );
    s.set_model_props("mock-agent", Some(PropsAnswer::NotLoaded));
    assert_eq!(c.model_props("mock-agent").await.unwrap(), None, "parado");
    let props =
        serde_json::json!({ "chat_template": "x", "default_generation_settings": { "n_ctx": 8 } });
    s.set_model_props("mock-agent", Some(PropsAnswer::Props(props.clone())));
    assert_eq!(c.model_props("mock-agent").await.unwrap(), Some(props));
    let read = s
        .recorded()
        .into_iter()
        .rfind(|r| r.path.ends_with("/props"))
        .unwrap();
    assert!(
        read.headers
            .iter()
            .any(|(k, v)| k == "authorization" && v == "Bearer segredo")
    );
}

#[tokio::test]
async fn o_contexto_que_atendeu_vem_com_a_resposta_repassada() {
    let s = server().await;
    let c = client(&s);
    let body = serde_json::to_vec(&serde_json::json!({
        "model": "mock-agent", "stream": true, "messages": [{ "role": "user", "content": "oi" }]
    }))
    .unwrap();
    assert_eq!(
        c.forward_chat(body.clone(), None, None)
            .await
            .unwrap()
            .context,
        None
    );
    s.set_context_headers(Some(mock_llm::ContextHeaders {
        tier: "128k".into(),
        window: 131_072,
        event: "retry-grow".into(),
    }));
    let context = c
        .forward_chat(body, None, None)
        .await
        .unwrap()
        .context
        .unwrap();
    assert_eq!(context.tier.as_deref(), Some("128k"));
    assert_eq!(context.window, Some(131_072));
    assert!(context.grew());
}
