//! O Llama Chat (chat_ui.rs) contra o `mock-llm`: a página, o `/props`, o repasse do chat ao
//! edge na vaga única, a guarda do endereço e a cópia das conversas para o `conversas.db`.

use std::time::Duration;

use app_core::arbiter::Mode;
use mock_llm::{ChatScript, Scenario};
use serde_json::{Value, json};

use super::chat_ui::shape_request;
use super::tests::{Events, Harness, harness, request};
use crate::backend::{Backend, HistoryRole, ProfileFact, RunMode};

/// Abre o Llama Chat numa porta livre e devolve o endereço.
async fn served(h: &Harness) -> String {
    let listener = h.backend.bind_chat_ui(0).unwrap();
    let backend = h.backend.clone();
    tokio::spawn(async move { backend.serve_chat_ui(listener).await.unwrap() });
    h.backend.chat_ui_info().url.unwrap()
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

/// Um `POST` como a própria página faz: com o `Origin` dela.
fn post(url: &str, path: &str, body: &Value) -> reqwest::RequestBuilder {
    http()
        .post(format!("{url}{path}"))
        .header("origin", url)
        .json(body)
}

#[tokio::test]
async fn the_page_carries_the_app_additions_and_opens_only_inside_the_app() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;

    let page = http().get(format!("{url}/")).send().await.unwrap();
    assert_eq!(page.status(), 200);
    let csp = page.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(csp.contains("frame-ancestors"), "{csp}");
    assert!(csp.contains("http://tauri.localhost"), "{csp}");
    let html = page.text().await.unwrap();
    let script = html.find("./ia-sh/llama.js").expect("o script do app");
    let first_module = html.find("_app/immutable").unwrap();
    assert!(
        script < first_module,
        "o script do app roda antes da interface"
    );
    assert!(html.contains("<html lang=\"pt-BR\">"));
    // o tema Ahri vem antes do estilo do app, que usa as variáveis dele
    let theme = html.find("./ia-sh/ahri-tema.css").expect("o tema Ahri");
    assert!(theme < html.find("./ia-sh/llama.css").expect("o estilo do app"));
    let ahri = http()
        .get(format!("{url}/ia-sh/ahri-tema.css"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(ahri.contains("--ahri-canvas:"), "{ahri}");
    assert!(
        ahri.contains(":root.dark"),
        "o escuro como o Llama Chat o marca"
    );
    assert!(
        !ahri.contains("--canvas:"),
        "tudo com o prefixo, sem colidir"
    );

    let extra = http()
        .get(format!("{url}/ia-sh/llama.js"))
        .send()
        .await
        .unwrap();
    assert_eq!(extra.status(), 200);
    assert!(
        extra.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/javascript")
    );
    let css = http()
        .get(format!("{url}/ia-sh/llama.css"))
        .send()
        .await
        .unwrap();
    assert!(
        css.text()
            .await
            .unwrap()
            .contains("viewBox=\"0 0 600 600\"")
    );

    // um arquivo da interface: sempre relido (o app o traduz na hora de servir)
    let module = &html[first_module..];
    let name = &module[..module.find('"').unwrap()];
    let asset = http().get(format!("{url}/{name}")).send().await.unwrap();
    assert_eq!(asset.status(), 200, "{name}");
    assert_eq!(asset.headers()["cache-control"], "no-cache");

    let missing = http().get(format!("{url}/nada.js")).send().await.unwrap();
    assert_eq!(missing.status(), 404);
}

#[tokio::test]
async fn props_describe_the_chat_model_chosen_in_the_app() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    let props: Value = http()
        .get(format!("{url}/props"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(props["model_alias"], "mock-agent");
    assert_eq!(props["ui_agent"], true);
    assert_eq!(props["cors_proxy_enabled"], false);
    assert_eq!(props["total_slots"], 1);
    let models: Value = http()
        .get(format!("{url}/v1/models"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(models["data"][0]["id"], "mock-agent");
    // o que o llama-server tem e o app desliga
    let tools = http().get(format!("{url}/tools")).send().await.unwrap();
    assert_eq!(tools.status(), 403);
    let lookup: Value = post(
        &url,
        "/v1/streams/lookup",
        &json!({ "conversation_ids": ["a"] }),
    )
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    assert_eq!(lookup, json!([]));
}

#[tokio::test]
async fn the_chat_reaches_the_edge_with_the_key_and_the_app_model_and_streams_back() {
    let h = harness(Scenario::Text, None).await;
    h.mock.set_chat_script(ChatScript {
        reasoning: vec!["pensando".into()],
        content: vec!["Olá".into(), " do mock".into()],
        prompt_tokens: 5,
        completion_tokens: 3,
    });
    let url = served(&h).await;
    let body = json!({
        "model": "outro-modelo",
        "stream": true,
        "reasoning_effort": "high",
        "tools": [{ "type": "function", "function": { "name": "run_javascript" } }],
        "tool_choice": "auto",
        "messages": [
            { "role": "user", "content": "calcule" },
            { "role": "assistant", "content": "", "tool_calls": [{ "id": "1" }] },
            { "role": "tool", "tool_call_id": "1", "content": "4" },
            { "role": "assistant", "content": "deu 4" },
            { "role": "user", "content": "oi" }
        ]
    });
    let reply = post(&url, "/v1/chat/completions", &body)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 200);
    assert!(
        reply.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/event-stream")
    );
    // a página fica sabendo que as ferramentas (a pesquisa na web) saíram do pedido
    assert_eq!(reply.headers()[super::chat_ui::TOOLS_DROPPED_HEADER], "1");
    let text = reply.text().await.unwrap();
    assert!(text.contains("Olá") && text.contains(" do mock"), "{text}");
    assert!(
        text.contains("reasoning_content"),
        "o raciocínio chega como o llama-server manda"
    );

    let sent = h
        .mock
        .recorded()
        .into_iter()
        .rev()
        .find(|r| r.path == "/v1/chat/completions")
        .unwrap();
    assert_eq!(sent.body["model"], "mock-agent", "sempre o modelo do app");
    // o mock não tem ferramentas qualificadas: o pedido segue sem elas
    assert!(sent.body.get("tools").is_none());
    assert!(sent.body.get("tool_choice").is_none());
    assert!(sent.body.get("reasoning_effort").is_none());
    let roles: Vec<_> = sent.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["role"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(roles, ["user", "assistant", "user"]);
    let header = |name: &str| {
        sent.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(
        header("authorization").as_deref(),
        Some("Bearer segredo-de-teste")
    );
    assert!(header("x-cia-context").is_some());
    // a vaga foi devolvida no fim da resposta
    assert!(h.backend.inner().arbiter.snapshot().active.is_none());
}

#[tokio::test]
async fn the_chat_waits_for_the_single_slot() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    let arbiter = &h.backend.inner().arbiter;
    let agent = arbiter
        .acquire(arbiter.enqueue(Mode::Agent, "agente do teste"))
        .await
        .unwrap();
    let body = json!({ "stream": true, "messages": [{ "role": "user", "content": "oi" }] });
    let pending = tokio::spawn(post(&url, "/v1/chat/completions", &body).send());
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(!pending.is_finished(), "o chat esperou o agente");
    assert!(
        !h.mock
            .recorded()
            .iter()
            .any(|r| r.path == "/v1/chat/completions"),
        "nada chegou ao servidor enquanto o agente segurava a vaga"
    );
    drop(agent);
    let reply = tokio::time::timeout(Duration::from_secs(10), pending)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(reply.status(), 200);
    reply.text().await.unwrap();
}

#[tokio::test]
async fn the_server_down_is_said_before_any_wait() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    h.gate.set_down(true);
    let body = json!({ "messages": [{ "role": "user", "content": "oi" }] });
    let reply = post(&url, "/v1/chat/completions", &body)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 503);
    let error: Value = reply.json().await.unwrap();
    assert!(error["error"]["message"].as_str().unwrap().len() > 3);
}

#[tokio::test]
async fn other_addresses_and_other_pages_are_refused() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    // DNS rebinding: o mesmo socket, outro nome
    let rebound = http()
        .get(format!("{url}/props"))
        .header("host", "exemplo.com")
        .send()
        .await
        .unwrap();
    assert_eq!(rebound.status(), 421);
    let body = json!({ "messages": [{ "role": "user", "content": "oi" }] });
    let no_origin = http()
        .post(format!("{url}/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(no_origin.status(), 403);
    let other_page = http()
        .post(format!("{url}/ia-sh/conversas"))
        .header("origin", "https://exemplo.com")
        .json(&json!({ "conversas": [] }))
        .send()
        .await
        .unwrap();
    assert_eq!(other_page.status(), 403);
    assert!(
        !h.mock
            .recorded()
            .iter()
            .any(|r| r.path == "/v1/chat/completions")
    );
}

fn copy(id: &str, title: &str, falas: &[(&str, &str)]) -> Value {
    json!({
        "id": id, "titulo": title, "modelo": "mock-agent", "criadaEm": 1000, "atualizadaEm": 2000,
        "falas": falas.iter().enumerate().map(|(i, (role, content))| json!({
            "role": role, "content": content, "createdAt": 1000 + i
        })).collect::<Vec<_>>()
    })
}

#[tokio::test]
async fn llama_chat_conversations_are_copied_to_conversas_db() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    let body = json!({
        "conversas": [
            copy("4b1d-9", "Receita de bolo", &[("user", "como faço bolo?"), ("assistant", "assim"), ("tool", "x")]),
            copy("../fora", "Ruim", &[("user", "x")]),
            copy("vazia", "Nada", &[]),
        ]
    });
    let saved: Value = post(&url, "/ia-sh/conversas", &body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        saved["gravadas"], 1,
        "o id estranho e a conversa vazia ficam de fora"
    );
    // as cópias não entram nos Recentes do app
    assert!(
        h.backend
            .conversation_list(None, None)
            .await
            .unwrap()
            .is_empty()
    );
    let detail = h
        .backend
        .conversation_get("llama-4b1d-9".into())
        .await
        .unwrap();
    assert_eq!(detail.conversation.title, "Receita de bolo");
    assert_eq!(detail.conversation.mode, RunMode::Chat);
    assert_eq!(detail.messages.len(), 2);
    assert_eq!(detail.messages[1].role, HistoryRole::Assistant);

    // a conversa mudou no Llama Chat: a cópia acompanha
    let body = json!({ "conversas": [copy("4b1d-9", "Bolo", &[("user", "como faço bolo?"), ("assistant", "de outro jeito")])] });
    post(&url, "/ia-sh/conversas", &body).send().await.unwrap();
    let detail = h
        .backend
        .conversation_get("llama-4b1d-9".into())
        .await
        .unwrap();
    assert_eq!(detail.conversation.title, "Bolo");
    assert_eq!(detail.messages[1].content, "de outro jeito");

    // apagada no Llama Chat: sai daqui também
    post(&url, "/ia-sh/conversas", &json!({ "apagadas": ["4b1d-9"] }))
        .send()
        .await
        .unwrap();
    assert!(
        h.backend
            .conversation_get("llama-4b1d-9".into())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_conversation_deleted_in_the_app_does_not_come_back_by_the_copy() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    let body = json!({ "conversas": [copy("abc", "T", &[("user", "oi"), ("assistant", "olá")])] });
    post(&url, "/ia-sh/conversas", &body).send().await.unwrap();
    h.backend
        .conversation_delete("llama-abc".into())
        .await
        .unwrap();
    post(&url, "/ia-sh/conversas", &body).send().await.unwrap();
    assert!(
        h.backend
            .conversation_get("llama-abc".into())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn the_custom_interface_does_not_continue_a_llama_chat_conversation() {
    let h = harness(Scenario::Text, None).await;
    let mut req = request("r1", RunMode::Chat, "continuar");
    req.conversation_id = "llama-abc".into();
    let events = Events::default();
    h.backend.chat_send(req, events.sink()).await.unwrap();
    assert!(events.error().unwrap().contains("Llama Chat"));
    assert!(
        !h.mock
            .recorded()
            .iter()
            .any(|r| r.path == "/v1/chat/completions")
    );
}

#[tokio::test]
async fn a_busy_port_is_reported_and_the_chat_falls_back() {
    let h = harness(Scenario::Text, None).await;
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    assert!(h.backend.bind_chat_ui(port).is_err());
    let info = h.backend.chat_ui().await.unwrap();
    assert!(info.url.is_none());
    assert!(info.reason.unwrap().contains(&port.to_string()));
    assert!(
        h.backend
            .notices_take()
            .await
            .unwrap()
            .iter()
            .any(|n| n.contains("Llama Chat"))
    );
}

/// Um modelo com dois degraus (32k e 64k); o automático pede o de 64k.
async fn with_tiers(h: &Harness) {
    h.mock.set_model_cia(
        "mock-agent",
        Some(mock_llm::example_cia(&[("32k", 32768), ("64k", 65536)])),
    );
    h.backend.models_list().await.unwrap();
}

async fn get_props(url: &str) -> Value {
    http()
        .get(format!("{url}/props"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

fn props_reads(h: &Harness) -> usize {
    h.mock
        .recorded()
        .iter()
        .filter(|r| r.path == "/v1/models/mock-agent/props")
        .count()
}

#[tokio::test]
async fn props_carry_the_sampling_defaults_of_the_chosen_model_and_the_owners_overrides() {
    let h = harness(Scenario::Text, None).await;
    with_tiers(&h).await;
    let url = served(&h).await;
    let props = get_props(&url).await;
    let params = &props["default_generation_settings"]["params"];
    // raciocínio ligado: o conjunto "sampling" do perfil
    assert_eq!(params["temperature"], 1.0);
    assert_eq!(params["top_p"], 0.95);
    assert_eq!(params["top_k"], 20);
    assert_eq!(params["min_p"], 0.0);
    assert_eq!(params["repeat_penalty"], 1.0);
    assert_eq!(params["presence_penalty"], 0.0);
    assert_eq!(params["max_tokens"], 8192);
    assert_eq!(props["default_generation_settings"]["n_ctx"], 65536);
    assert_eq!(props["ia_sh"]["pularRaciocinio"], false);

    // o que o dono escolheu para o modelo vale por cima; raciocínio desligado troca o conjunto
    h.backend
        .model_prefs_save(
            "mock-agent".into(),
            RunMode::Chat,
            serde_json::from_value(json!({ "thinking": "off", "topK": 40, "maxTokens": 1000 }))
                .unwrap(),
        )
        .await
        .unwrap();
    let props = get_props(&url).await;
    let params = &props["default_generation_settings"]["params"];
    assert_eq!(params["temperature"], 0.7, "o conjunto sem raciocínio");
    assert_eq!(params["presence_penalty"], 1.5);
    assert_eq!(params["top_k"], 40, "a escolha do dono");
    assert_eq!(params["max_tokens"], 1000);
    assert_eq!(params["n_predict"], 1000);
}

#[tokio::test]
async fn props_take_the_real_fields_of_the_edge_when_it_has_them_and_fail_closed_when_not() {
    let h = harness(Scenario::Text, None).await;
    with_tiers(&h).await;
    let url = served(&h).await;

    // edge antigo (404): o /props do app, sem erro
    let old = get_props(&url).await;
    assert!(old.get("chat_template").is_none());
    assert_eq!(old["model_alias"], "mock-agent");
    assert_eq!(props_reads(&h), 1);

    // modelo parado (409): idem
    h.mock
        .set_model_props("mock-agent", Some(mock_llm::PropsAnswer::NotLoaded));
    // dentro do cache curto, o edge não é consultado de novo
    get_props(&url).await;
    get_props(&url).await;
    assert_eq!(props_reads(&h), 1, "uma consulta por vez, nunca em laço");
}

#[tokio::test]
async fn props_from_the_edge_fill_the_template_but_the_apps_fields_stay_on_top() {
    let h = harness(Scenario::Text, None).await;
    with_tiers(&h).await;
    h.mock.set_model_props(
        "mock-agent",
        Some(mock_llm::PropsAnswer::Props(json!({
            "chat_template": "{{ mensagens }}",
            "chat_template_caps": { "supports_reasoning_effort": true },
            "bos_token": "<s>",
            "model_path": "C:\\modelos\\mock.gguf",
            "modalities": { "vision": false, "audio": true },
            "endpoint_props": true,
            "ui_settings": { "theme": "x" },
            "default_generation_settings": {
                "n_ctx": 4096,
                "params": { "temperature": 0.1, "frequency_penalty": 0.0, "seed": -1 }
            }
        }))),
    );
    let url = served(&h).await;
    let props = get_props(&url).await;
    assert_eq!(props["chat_template"], "{{ mensagens }}");
    assert_eq!(
        props["chat_template_caps"]["supports_reasoning_effort"],
        true
    );
    assert_eq!(props["bos_token"], "<s>");
    // o que a interface liga e desliga é do app
    assert_eq!(props["endpoint_props"], false);
    assert_eq!(props["ui_settings"], json!({}));
    assert_eq!(
        props["model_path"], "Mock Agent",
        "nunca o caminho do arquivo"
    );
    assert_eq!(props["modalities"]["audio"], false);
    // a janela do degrau é a do app; a amostragem do app vale; o resto do servidor fica
    let settings = &props["default_generation_settings"];
    assert_eq!(settings["n_ctx"], 65536);
    assert_eq!(settings["params"]["temperature"], 1.0);
    assert_eq!(settings["params"]["frequency_penalty"], 0.0);
    assert_eq!(settings["params"]["seed"], -1);
    // a leitura vai autenticada, como o resto
    let read = h
        .mock
        .recorded()
        .into_iter()
        .find(|r| r.path == "/v1/models/mock-agent/props")
        .unwrap();
    assert!(
        read.headers
            .iter()
            .any(|(k, v)| k == "authorization" && v == "Bearer segredo-de-teste")
    );
}

fn reasoning_capabilities(h: &Harness) {
    h.mock.set_model_capabilities(
        "mock-agent",
        Some(json!({ "streaming": true, "reasoning": true, "reasoning_control": true })),
    );
    let _ = h;
}

fn control_requests(h: &Harness) -> Vec<mock_llm::Recorded> {
    h.mock
        .recorded()
        .into_iter()
        .filter(|r| r.path == "/v1/chat/completions/control")
        .collect()
}

#[tokio::test]
async fn skipping_the_reasoning_goes_to_the_edge_only_during_a_llama_chat_answer() {
    let h = harness(Scenario::Text, None).await;
    reasoning_capabilities(&h);
    h.mock
        .set_reasoning_control(Some(mock_llm::ReasoningControl::Done));
    h.backend.models_list().await.unwrap();
    let url = served(&h).await;
    let skip = json!({ "action": "reasoning_end", "id": "chatcmpl-1", "model": "outro" });

    // o modelo oferece, mas não há resposta em andamento: nada vai ao edge
    assert_eq!(estado(&url).await["pularRaciocinio"], true);
    assert_eq!(get_props(&url).await["ia_sh"]["pularRaciocinio"], true);
    let idle = post(&url, "/v1/chat/completions/control", &skip)
        .send()
        .await
        .unwrap();
    assert_eq!(idle.status(), 409);
    assert!(control_requests(&h).is_empty());

    // com a resposta em andamento, vai com o modelo do app, sem pedir a vaga de novo
    h.mock.set_token_delay(Duration::from_millis(700));
    let chat_body = json!({ "stream": true, "messages": [{ "role": "user", "content": "oi" }] });
    let pending = tokio::spawn(post(&url, "/v1/chat/completions", &chat_body).send());
    wait_estado(&url, |e| e["ativo"] == true && e["fila"].is_null()).await;
    let queue_before = h.backend.inner().arbiter.snapshot().queue.len();
    let done = post(&url, "/v1/chat/completions/control", &skip)
        .send()
        .await
        .unwrap();
    assert_eq!(done.status(), 200);
    assert_eq!(
        done.json::<Value>().await.unwrap(),
        json!({ "success": true })
    );
    assert_eq!(
        h.backend.inner().arbiter.snapshot().queue.len(),
        queue_before
    );
    let sent = control_requests(&h);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].body,
        json!({ "action": "reasoning_end", "id": "chatcmpl-1", "model": "mock-agent" })
    );
    assert!(
        sent[0]
            .headers
            .iter()
            .any(|(k, v)| k == "authorization" && v == "Bearer segredo-de-teste")
    );

    // ação ou id inválidos nem chegam ao edge
    for bad in [
        json!({ "action": "outra", "id": "x" }),
        json!({ "action": "reasoning_end" }),
        json!({ "action": "reasoning_end", "id": "" }),
    ] {
        let reply = post(&url, "/v1/chat/completions/control", &bad)
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status(), 400, "{bad}");
    }
    assert_eq!(control_requests(&h).len(), 1);

    let reply = tokio::time::timeout(Duration::from_secs(20), pending)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    reply.text().await.unwrap();
    // a resposta acabou: o pedido de controle volta a ser recusado
    wait_estado(&url, |e| e["ativo"] == false).await;
    let after = post(&url, "/v1/chat/completions/control", &skip)
        .send()
        .await
        .unwrap();
    assert_eq!(after.status(), 409);
}

#[tokio::test]
async fn skipping_the_reasoning_fails_closed_with_an_old_edge_or_a_stopped_model() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    h.mock.set_token_delay(Duration::from_millis(600));
    let skip = json!({ "action": "reasoning_end", "id": "chatcmpl-1" });
    let chat_body = json!({ "stream": true, "messages": [{ "role": "user", "content": "oi" }] });

    // edge antigo: sem `reasoning_control`, o botão não aparece e o app nem pergunta
    assert_eq!(estado(&url).await["pularRaciocinio"], false);
    assert_eq!(get_props(&url).await["ia_sh"]["pularRaciocinio"], false);
    let pending = tokio::spawn(post(&url, "/v1/chat/completions", &chat_body).send());
    wait_estado(&url, |e| e["ativo"] == true && e["fila"].is_null()).await;
    let old = post(&url, "/v1/chat/completions/control", &skip)
        .send()
        .await
        .unwrap();
    assert_eq!(old.status(), 404);
    assert!(control_requests(&h).is_empty());
    pending.await.unwrap().unwrap().text().await.unwrap();

    // o modelo anuncia, mas o edge diz que ele não está rodando (409): o texto dele passa
    reasoning_capabilities(&h);
    h.mock
        .set_reasoning_control(Some(mock_llm::ReasoningControl::NotRunning));
    h.backend.models_list().await.unwrap();
    let pending = tokio::spawn(post(&url, "/v1/chat/completions", &chat_body).send());
    wait_estado(&url, |e| e["ativo"] == true && e["fila"].is_null()).await;
    let stopped = post(&url, "/v1/chat/completions/control", &skip)
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), 409);
    let error: Value = stopped.json().await.unwrap();
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("não está rodando")
    );
    pending.await.unwrap().unwrap().text().await.unwrap();

    // o edge que não tem a rota (404) vira 404 para a página, sem quebrar a resposta
    h.mock.set_reasoning_control(None);
    let pending = tokio::spawn(post(&url, "/v1/chat/completions", &chat_body).send());
    wait_estado(&url, |e| e["ativo"] == true && e["fila"].is_null()).await;
    let missing = post(&url, "/v1/chat/completions/control", &skip)
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), 404);
    let text = pending.await.unwrap().unwrap().text().await.unwrap();
    assert!(text.contains("Teste do motor"), "a resposta seguiu: {text}");
}

#[tokio::test]
async fn the_reasoning_control_flag_of_the_page_request_reaches_the_edge() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    let body = json!({
        "stream": true, "reasoning_control": true,
        "messages": [{ "role": "user", "content": "oi" }]
    });
    post(&url, "/v1/chat/completions", &body)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let sent = h
        .mock
        .recorded()
        .into_iter()
        .rfind(|r| r.path == "/v1/chat/completions")
        .unwrap();
    assert_eq!(sent.body["reasoning_control"], true);
}

#[tokio::test]
async fn a_refusal_that_has_a_tier_that_fits_offers_it_and_the_retry_applies_only_to_one_request() {
    let h = harness(Scenario::Text, None).await;
    with_tiers(&h).await;
    h.mock.set_capacity_refusal(Some(mock_llm::CapacityRefusal {
        model: "mock-agent".into(),
        message: "Não há VRAM livre para o modelo mock-agent agora.".into(),
        fits: Some("32k".into()),
    }));
    let url = served(&h).await;
    let body = json!({ "stream": true, "messages": [{ "role": "user", "content": "oi" }] });
    let sent_context = |h: &Harness| {
        h.mock
            .recorded()
            .into_iter()
            .rfind(|r| r.path == "/v1/chat/completions")
            .and_then(|r| {
                r.headers
                    .into_iter()
                    .find(|(k, _)| k == "x-cia-context")
                    .map(|(_, v)| v)
            })
    };

    let refused = post(&url, "/v1/chat/completions", &body)
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), 503);
    assert_eq!(refused.headers()[super::chat_ui::FITS_HEADER], "32k");
    let error: Value = refused.json().await.unwrap();
    let message = error["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("Não cabe agora. Não há VRAM livre"),
        "{message}"
    );
    assert!(
        !message.contains("Escolha um contexto menor"),
        "o botão faz isso: {message}"
    );
    assert_eq!(sent_context(&h).as_deref(), Some("auto"));
    assert!(h.backend.inner().arbiter.snapshot().active.is_none());

    // um degrau que não é degrau não vale
    for bad in ["auto", "abc", "0k", "32k, 64k"] {
        let again = post(&url, "/v1/chat/completions", &body)
            .header(super::chat_ui::TIER_HEADER, bad)
            .send()
            .await
            .unwrap();
        assert_eq!(again.status(), 503, "{bad}");
        assert_eq!(sent_context(&h).as_deref(), Some("auto"), "{bad}");
    }

    // "Tentar com 32k": só este pedido leva o degrau, e o que o dono guardou não muda
    let retry = post(&url, "/v1/chat/completions", &body)
        .header(super::chat_ui::TIER_HEADER, "32k")
        .send()
        .await
        .unwrap();
    assert_eq!(retry.status(), 200);
    retry.text().await.unwrap();
    assert_eq!(sent_context(&h).as_deref(), Some("32k"));
    assert_eq!(
        h.backend
            .model_prefs_get("mock-agent".into())
            .await
            .unwrap()
            .chat
            .context,
        None
    );
    let next = post(&url, "/v1/chat/completions", &body)
        .send()
        .await
        .unwrap();
    assert_eq!(
        next.status(),
        503,
        "o degrau não ficou para o pedido seguinte"
    );
}

#[tokio::test]
async fn the_status_says_when_the_server_raises_the_context_tier() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    h.mock.set_context_headers(Some(mock_llm::ContextHeaders {
        tier: "128k".into(),
        window: 131_072,
        event: "grow".into(),
    }));
    // pelo cabeçalho da resposta, até o texto chegar
    h.mock.set_chat_script(ChatScript {
        reasoning: vec!["pensando".into()],
        content: vec!["Olá".into()],
        prompt_tokens: 5,
        completion_tokens: 3,
    });
    h.mock.set_token_delay(Duration::from_millis(900));
    let body = json!({ "stream": true, "messages": [{ "role": "user", "content": "oi" }] });
    let pending = tokio::spawn(post(&url, "/v1/chat/completions", &body).send());
    let growing = wait_estado(&url, |e| e["contexto"] == "128k").await;
    assert_eq!(growing["ativo"], true);
    // o texto chegou: o aviso sai (o raciocínio ainda não o tira)
    let cleared = wait_estado(&url, |e| e["ativo"] == true && e["contexto"].is_null()).await;
    assert!(cleared["contexto"].is_null());
    pending.await.unwrap().unwrap().text().await.unwrap();
    wait_estado(&url, |e| e["ativo"] == false).await;

    // sem o cabeçalho de "grow" (um degrau já carregado), nada a dizer
    h.mock.set_context_headers(Some(mock_llm::ContextHeaders {
        tier: "64k".into(),
        window: 65_536,
        event: "none".into(),
    }));
    h.mock.set_token_delay(Duration::from_millis(500));
    let pending = tokio::spawn(post(&url, "/v1/chat/completions", &body).send());
    let active = wait_estado(&url, |e| e["ativo"] == true && e["fila"].is_null()).await;
    assert!(active["contexto"].is_null());
    pending.await.unwrap().unwrap().text().await.unwrap();
}

#[tokio::test]
async fn the_status_follows_the_servers_reload_only_when_it_is_growing_the_context() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    h.mock.set_token_delay(Duration::from_millis(1500));
    let body = json!({ "stream": true, "messages": [{ "role": "user", "content": "oi" }] });
    h.mock.set_reloading(Some(mock_llm::MockReloading {
        model: "mock-agent".into(),
        tier: "256k".into(),
        reason: "cold".into(),
        since_ms: 0,
    }));
    let pending = tokio::spawn(post(&url, "/v1/chat/completions", &body).send());
    let active = wait_estado(&url, |e| e["ativo"] == true && e["fila"].is_null()).await;
    assert!(active["contexto"].is_null(), "carga a frio não é ampliar");
    h.mock.set_reloading(Some(mock_llm::MockReloading {
        model: "mock-agent".into(),
        tier: "256k".into(),
        reason: "grow".into(),
        since_ms: 0,
    }));
    let growing = wait_estado(&url, |e| e["contexto"] == "256k").await;
    assert_eq!(growing["ativo"], true);
    h.mock.set_reloading(None);
    pending.await.unwrap().unwrap().text().await.unwrap();
    // sem pedido do Llama Chat, a recarga é de outro assunto
    h.mock.set_reloading(Some(mock_llm::MockReloading {
        model: "mock-agent".into(),
        tier: "256k".into(),
        reason: "grow".into(),
        since_ms: 0,
    }));
    assert!(estado(&url).await["contexto"].is_null());
}

/// Prévia para olhar a interface sem o servidor real: o Llama Chat contra o `mock-llm` numa porta
/// fixa, por alguns minutos. Abra `painel.html?chatui=http://127.0.0.1:18197` na prévia da
/// interface (`python -I -m http.server 8766 --bind 127.0.0.1 --directory apps/desktop/ui`).
///
/// `cargo test -p desktop chat_ui_preview -- --ignored --nocapture`; `IA_SH_CHAT_PREVIEW_SECS`
/// muda o tempo (padrão 600).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "prévia manual: segura a porta 18197 por minutos"]
async fn chat_ui_preview() {
    let h = harness(Scenario::Text, None).await;
    h.mock.set_chat_script(ChatScript {
        reasoning: vec!["Pensando no ".into(), "pedido…".into()],
        content: vec![
            "Resposta ".into(),
            "do mock-llm, ".into(),
            "pelo Llama Chat do app.".into(),
        ],
        prompt_tokens: 12,
        completion_tokens: 9,
    });
    h.mock.set_token_delay(Duration::from_millis(120));
    // IA_SH_CHAT_PREVIEW_RESPOSTA=<arquivo>: a resposta vem do arquivo (Markdown, UTF-8), em pedaços de
    // poucas palavras, para as capturas do README mostrarem uma resposta de exemplo
    if let Some(path) = std::env::var_os("IA_SH_CHAT_PREVIEW_RESPOSTA") {
        let text = std::fs::read_to_string(&path).expect("arquivo da resposta");
        let content: Vec<String> = text
            .split_inclusive(' ')
            .collect::<Vec<_>>()
            .chunks(3)
            .map(|piece| piece.concat())
            .collect();
        let completion_tokens = u32::try_from(content.len() * 3).unwrap_or(u32::MAX);
        h.mock.set_chat_script(ChatScript {
            reasoning: vec!["Pensando no ".into(), "pedido…".into()],
            content,
            prompt_tokens: 48,
            completion_tokens,
        });
        h.mock.set_token_delay(Duration::from_millis(15));
    }
    // IA_SH_CHAT_PREVIEW_CARGA=1: o servidor fica "carregando o modelo", para ver a linha de estado
    if std::env::var_os("IA_SH_CHAT_PREVIEW_CARGA").is_some() {
        let env = &h.backend.inner().env;
        let mut settings = env.settings();
        settings.monitor_url = Some(h.mock.root_url());
        env.set_settings(settings);
        h.mock.set_monitor_snapshot(Some(json!({
            "edge": { "reachable": true,
                      "status": { "gate": { "active": 1, "queued": 0, "active_client": "ia-sh" } } },
            "activity": { "phase": "loading", "progress": { "model": "mock-chat", "ratio": 0.42 } }
        })));
        h.mock.set_token_delay(Duration::from_millis(900));
    }
    // IA_SH_CHAT_PREVIEW_RECUSA=1: o servidor recusa o degrau automático (64k) por memória e diz que
    // o de 32k cabe, para ver o "Tentar com 32k"
    if std::env::var_os("IA_SH_CHAT_PREVIEW_RECUSA").is_some() {
        h.mock.set_model_cia(
            "mock-agent",
            Some(mock_llm::example_cia(&[("32k", 32768), ("64k", 65536)])),
        );
        h.backend.models_list().await.unwrap();
        h.mock.set_capacity_refusal(Some(mock_llm::CapacityRefusal {
            model: "mock-agent".into(),
            message: "Não há VRAM livre para o modelo mock-agent agora. Faltam 3,3 GiB.".into(),
            fits: Some("32k".into()),
        }));
    }
    // IA_SH_CHAT_PREVIEW_PULAR=1: o servidor sabe pular o raciocínio (o botão aparece) e o raciocínio
    // é longo, para dar tempo de clicar
    if std::env::var_os("IA_SH_CHAT_PREVIEW_PULAR").is_some() {
        h.mock.set_model_capabilities(
            "mock-agent",
            Some(json!({ "streaming": true, "reasoning": true, "reasoning_control": true })),
        );
        h.mock
            .set_reasoning_control(Some(mock_llm::ReasoningControl::Done));
        h.backend.models_list().await.unwrap();
        h.mock.set_chat_script(ChatScript {
            reasoning: (1..=20).map(|n| format!("passo {n}; ")).collect(),
            content: vec!["Resposta ".into(), "depois de pensar.".into()],
            prompt_tokens: 12,
            completion_tokens: 9,
        });
        h.mock.set_token_delay(Duration::from_millis(700));
    }
    // IA_SH_CHAT_PREVIEW_AMPLIAR=1: o servidor sobe o degrau de contexto para 128k antes de responder
    if std::env::var_os("IA_SH_CHAT_PREVIEW_AMPLIAR").is_some() {
        h.mock.set_context_headers(Some(mock_llm::ContextHeaders {
            tier: "128k".into(),
            window: 131_072,
            event: "grow".into(),
        }));
        h.mock.set_reloading(Some(mock_llm::MockReloading {
            model: "mock-agent".into(),
            tier: "128k".into(),
            reason: "grow".into(),
            since_ms: 0,
        }));
        h.mock.set_token_delay(Duration::from_millis(2500));
    }
    let port = std::env::var("IA_SH_CHAT_PREVIEW_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(18197);
    let listener = h.backend.bind_chat_ui(port).unwrap();
    let backend = h.backend.clone();
    tokio::spawn(async move { backend.serve_chat_ui(listener).await.unwrap() });
    let secs = std::env::var("IA_SH_CHAT_PREVIEW_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(600);
    println!(
        "Llama Chat da prévia em http://127.0.0.1:{port} por {secs} s; o banco fica em {}",
        h.dir.path().display()
    );
    tokio::time::sleep(Duration::from_secs(secs)).await;
    let list = h.backend.conversation_list(None, None).await.unwrap();
    println!(
        "conversas no conversas.db: {:?}",
        list.iter().map(|c| (&c.id, &c.title)).collect::<Vec<_>>()
    );
}

#[test]
fn every_translation_finds_its_text() {
    let missing = super::chat_ui::missing_translations();
    assert!(
        missing.is_empty(),
        "textos que o Llama Chat não tem mais: {missing:?}"
    );
}

#[tokio::test]
async fn the_main_module_is_served_in_portuguese() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    let main = http()
        .get(format!("{url}/_app/immutable/chunks/TtCsTxBZ.js"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(main.contains("`Nova conversa`"));
    assert!(main.contains(">Olá</h1>"));
    assert!(!main.contains("`New chat`"));
    assert!(main.contains("label:`Enviar com Enter`"));
    assert!(main.contains("A primeira mensagem define como o modelo deve se comportar."));
    assert!(!main.contains("label:`Show thought in progress`"));
    // as teclas com o mesmo nome ficam como estão
    assert!(main.contains("n.key==`Delete`"), "a tecla Delete não muda");
    // o menu da conversa: o "Edit" dele renomeia, e o "Editar" das mensagens fica
    assert!(main.contains("label:t.conversation.pinned?`Desafixar`:`Fixar`"));
    assert!(main.contains("label:`Renomear`,onclick:l(()=>oV.openConversationRename"));
    assert!(main.contains("tooltip:`Editar`"));
    for gone in [
        "`Move to group`",
        "label:`Export`",
        "label:`Select`",
        "`New group`",
    ] {
        assert!(!main.contains(gone), "ficou em inglês: {gone}");
    }
    assert!(main.contains("`Apagar ${G(s)??``} conversa${G(c)??``}`"));
    // as janelas de mensagem, importar e exportar, os avisos e os erros
    for gone in [
        "title:`Delete Message`",
        "title:`Fork Conversation`",
        "IMPORT:`Import`",
        "label:`Everything`",
        "Xe(`Import settings?`)",
        "`Untitled conversation`",
        "Xw.success(`Settings exported`)",
        "`TCP Timeout`:`Server Error`",
        "UNREACHABLE:`Server is not running or unreachable`",
        "Xe(`File Upload Error`)",
    ] {
        assert!(!main.contains(gone), "ficou em inglês: {gone}");
    }
    // os ajustes, nesta parte, são "Ajustes", não "Configurações"
    assert!(main.contains("label:`Ajustes`,value:Tm.SETTINGS"));
    assert!(main.contains("t=`Copiado`,n=`Não foi possível copiar`"));
}

#[tokio::test]
async fn sharing_to_hugging_face_is_gone() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    let main = http()
        .get(format!("{url}/_app/immutable/chunks/TtCsTxBZ.js"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    // nem o botão e o menu da resposta, nem o menu da conversa, nem o diálogo
    assert!(main.contains("share:void 0,get showDeleteDialog"));
    assert!(!main.contains("share:A,"));
    assert!(!main.contains("{...Ag,onclick:l(()=>oV.openConversationShare"));
    assert!(main.contains("openConversationShare(e){}"));
    assert!(!main.contains("this.conversationShare=e}open"));
}

#[tokio::test]
async fn a_refusal_for_memory_comes_with_the_apps_text() {
    let h = harness(Scenario::Text, None).await;
    h.mock.set_capacity_refusal(Some(mock_llm::CapacityRefusal {
        model: "mock-agent".into(),
        message: "Faltam 3,3 GiB de VRAM.".into(),
        fits: None,
    }));
    let url = served(&h).await;
    let body = json!({ "stream": true, "messages": [{ "role": "user", "content": "oi" }] });
    let reply = post(&url, "/v1/chat/completions", &body)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 503);
    let no_fit_header = reply.headers().get(super::chat_ui::FITS_HEADER).is_none();
    let error: Value = reply.json().await.unwrap();
    let message = error["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("Não cabe agora."), "{message}");
    assert!(message.contains("Faltam 3,3 GiB de VRAM."), "{message}");
    // nenhum degrau cabe: sem o botão, o texto manda escolher um contexto menor
    assert!(message.contains("Escolha um contexto menor"), "{message}");
    assert!(no_fit_header);
    // a vaga foi devolvida
    assert!(h.backend.inner().arbiter.snapshot().active.is_none());
}

#[test]
fn qualified_tools_go_as_they_came() {
    let mut body = json!({
        "model": "x", "reasoning_effort": "high",
        "tools": [{ "type": "function" }],
        "messages": [{ "role": "tool", "content": "4" }]
    })
    .as_object()
    .unwrap()
    .clone();
    assert!(!shape_request(&mut body, "qwen", true), "nada saiu");
    assert_eq!(body["model"], "qwen");
    assert!(body.contains_key("tools"));
    assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    assert!(!body.contains_key("reasoning_effort"));
}

#[test]
fn only_a_request_that_offered_tools_reports_them_dropped() {
    let shaped = |body: Value| {
        let mut body = body.as_object().unwrap().clone();
        shape_request(&mut body, "gemma", false)
    };
    assert!(shaped(
        json!({ "tools": [{ "type": "function" }], "messages": [] })
    ));
    assert!(!shaped(json!({ "tools": [], "messages": [] })));
    assert!(!shaped(
        json!({ "messages": [{ "role": "user", "content": "oi" }] })
    ));
}

async fn estado(url: &str) -> Value {
    http()
        .get(format!("{url}/ia-sh/estado"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

/// Espera até `estado` satisfazer `ok` (no máximo 10 s) e devolve o último retrato.
async fn wait_estado(url: &str, ok: impl Fn(&Value) -> bool) -> Value {
    let mut last = Value::Null;
    for _ in 0..100 {
        last = estado(url).await;
        if ok(&last) {
            return last;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("o estado não chegou: {last}");
}

#[tokio::test]
async fn the_status_line_says_the_queue_and_the_model_loading_then_goes_away() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    assert_eq!(
        estado(&url).await,
        json!({ "ativo": false, "fila": null, "linha": null, "contexto": null, "pularRaciocinio": false })
    );

    // o agente segura a vaga: o pedido do Llama Chat espera na fila do app
    let arbiter = &h.backend.inner().arbiter;
    let agent = arbiter
        .acquire(arbiter.enqueue(Mode::Agent, "agente do teste"))
        .await
        .unwrap();
    // e, quando a vaga vier, o servidor estará carregando o modelo
    let env = &h.backend.inner().env;
    let mut settings = env.settings();
    settings.monitor_url = Some(h.mock.root_url());
    env.set_settings(settings);
    h.mock.set_monitor_snapshot(Some(json!({
        "edge": { "reachable": true,
                  "status": { "gate": { "active": 1, "queued": 0, "active_client": "ia-sh" } } },
        "activity": { "phase": "loading", "progress": { "model": "mock-chat", "ratio": 0.42 } }
    })));
    h.mock.set_token_delay(Duration::from_millis(1100));
    let body = json!({ "stream": true, "messages": [{ "role": "user", "content": "oi" }] });
    let pending = tokio::spawn(post(&url, "/v1/chat/completions", &body).send());

    let queued = wait_estado(&url, |e| e["fila"].is_number()).await;
    assert_eq!(queued["ativo"], true);
    assert_eq!(queued["fila"], 1);
    assert!(queued["linha"].is_null());

    drop(agent);
    let loading = wait_estado(&url, |e| e["linha"]["phase"] == "loading").await;
    assert_eq!(loading["ativo"], true);
    assert!(loading["fila"].is_null());
    assert_eq!(loading["linha"]["type"], "status");
    assert_eq!(loading["linha"]["progress"], 0.42);

    let reply = tokio::time::timeout(Duration::from_secs(20), pending)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    reply.text().await.unwrap();
    let done = wait_estado(&url, |e| e["ativo"] == false).await;
    assert!(done["linha"].is_null());
    assert!(h.backend.inner().arbiter.snapshot().active.is_none());
}

/// O corpo do último pedido de chat que o mock recebeu.
fn last_chat_body(h: &Harness) -> Value {
    h.mock
        .recorded()
        .into_iter()
        .rev()
        .find(|r| r.path == "/v1/chat/completions")
        .expect("o edge recebeu um pedido de chat")
        .body
}

async fn ask(url: &str) {
    let body = json!({
        "stream": true,
        "messages": [
            { "role": "system", "content": "Seja breve." },
            { "role": "user", "content": "oi" }
        ]
    });
    let reply = post(url, "/v1/chat/completions", &body)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 200);
    let _ = reply.text().await.unwrap();
}

#[tokio::test]
async fn the_profile_goes_first_in_the_llama_chat_system_message_and_the_switch_turns_it_off() {
    let h = harness(Scenario::Text, None).await;
    for (key, value) in [("nome", "Ana"), ("cidade", "Recife")] {
        h.backend
            .profile_set(ProfileFact {
                key: key.into(),
                value: value.into(),
            })
            .await
            .unwrap();
    }
    let url = served(&h).await;

    ask(&url).await;
    let body = last_chat_body(&h);
    let first = &body["messages"][0];
    assert_eq!(first["role"], "system");
    let text = first["content"].as_str().unwrap();
    assert!(
        text.starts_with(
            "Sobre a pessoa com quem você conversa (ela escreveu isto em Personalização):\n- Como chamar: Ana\n- cidade: Recife"
        ),
        "{text}"
    );
    assert!(
        text.ends_with("\n\nSeja breve."),
        "o do Llama Chat vem depois: {text}"
    );

    let mut settings = h.backend.settings_get().await.unwrap();
    settings.personalize_chat = false;
    h.backend.settings_save(settings).await.unwrap();
    ask(&url).await;
    assert_eq!(last_chat_body(&h)["messages"][0]["content"], "Seja breve.");
}

#[tokio::test]
async fn heavy_llama_chat_use_does_not_push_the_apps_conversations_out_of_the_recents() {
    let h = harness(Scenario::Text, None).await;
    let url = served(&h).await;
    let mut app_request = request("r1", RunMode::Chat, "oi");
    app_request.conversation_id = "app-1".into();
    h.backend
        .chat_send(app_request, Events::default().sink())
        .await
        .unwrap();
    // cópias do Llama Chat bem mais novas que a conversa do app
    let copies: Vec<_> = (0..6)
        .map(|i| {
            let mut c = copy(
                &format!("l{i}"),
                "Llama",
                &[("user", "x"), ("assistant", "y")],
            );
            c["atualizadaEm"] = json!(9_000_000_000_000_i64 + i);
            c
        })
        .collect();
    post(&url, "/ia-sh/conversas", &json!({ "conversas": copies }))
        .send()
        .await
        .unwrap();
    assert!(h.backend.conversation_get("llama-l5".into()).await.is_ok());
    let list = h.backend.conversation_list(Some(2), None).await.unwrap();
    let ids: Vec<_> = list.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["app-1"]);
}
