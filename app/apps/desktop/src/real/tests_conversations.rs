//! Conversas guardadas: o backend real contra um `data_dir` temporário e o `mock-llm`.
//!
//! Nada aqui toca o `%APPDATA%` do usuário, o `~/.claude`, a GPU ou o servidor real.

use engines::EngineKind;
use mock_llm::{Rejection, Scenario};

use super::RealBackend;
use super::tests::{
    Events, Harness, agent_request, deps, engine_available, harness, model_requests, request,
    script, spawn_run, work_dir,
};
use crate::backend::{Backend, ChatRequest, DoneReason, HistoryRole, RunMode, limits};

fn req(run: &str, conversation: &str, mode: RunMode, text: &str) -> ChatRequest {
    ChatRequest {
        conversation_id: conversation.into(),
        ..request(run, mode, text)
    }
}

async fn send(b: &RealBackend, req: ChatRequest) -> Events {
    let events = Events::default();
    b.chat_send(req, events.sink()).await.unwrap();
    events
}

/// Um segundo backend sobre o mesmo `data_dir` (o app aberto de novo).
async fn reopen(h: &Harness) -> RealBackend {
    let (deps, _) = deps(h.dir.path(), &h.gate);
    let again = RealBackend::new(deps);
    again.models_list().await.unwrap();
    again
}

/// As mensagens que o chat mandou ao modelo na última requisição: (papel, texto).
fn last_chat_messages(h: &Harness) -> Vec<(String, String)> {
    let sent = h
        .mock
        .recorded()
        .into_iter()
        .rfind(|r| r.path.ends_with("/chat/completions"))
        .expect("nenhuma requisição de chat");
    sent.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["role"].as_str().unwrap().to_owned(),
                m["content"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn a_chat_turn_is_saved_with_both_messages() {
    let h = harness(Scenario::Text, None).await;
    script(3, 0, &h.mock);
    let events = send(
        &h.backend,
        req("r1", "conv-a", RunMode::Chat, "  Primeira\n pergunta  "),
    )
    .await;
    assert_eq!(events.done(), Some(DoneReason::Completed));

    let got = h.backend.conversation_get("conv-a".into()).await.unwrap();
    assert_eq!(got.conversation.title, "Primeira pergunta");
    assert_eq!(got.conversation.mode, RunMode::Chat);
    assert_eq!(got.conversation.model.as_deref(), Some("mock-agent"));
    assert_eq!(got.conversation.engine, None, "o chat não tem motor");
    let seen: Vec<_> = got
        .messages
        .iter()
        .map(|m| (m.role, m.content.as_str()))
        .collect();
    // o raciocínio ("pensando") e os eventos de uso não entram: só o texto da resposta
    assert_eq!(
        seen,
        [
            (HistoryRole::User, "  Primeira\n pergunta  "),
            (HistoryRole::Assistant, "t0 t1 t2 ")
        ]
    );
}

#[tokio::test]
async fn a_long_first_message_becomes_a_short_title() {
    let h = harness(Scenario::Text, None).await;
    script(1, 0, &h.mock);
    let long = format!("{} fim", "palavra ".repeat(30));
    send(&h.backend, req("r1", "conv-long", RunMode::Chat, &long)).await;
    let list = h.backend.conversation_list(None, None).await.unwrap();
    let title = &list[0].title;
    assert!(title.ends_with('…'), "{title}");
    assert_eq!(title.chars().count(), limits::TITLE_FROM_TEXT + 1);
    assert!(!title.contains('\n'));
}

#[tokio::test]
async fn a_reopened_backend_lists_and_returns_the_conversation() {
    let h = harness(Scenario::Text, None).await;
    script(2, 0, &h.mock);
    send(
        &h.backend,
        req("r1", "conv-a", RunMode::Chat, "PERGUNTA_UNICA_9921"),
    )
    .await;
    send(
        &h.backend,
        req("r2", "conv-b", RunMode::Chat, "outra conversa"),
    )
    .await;

    let again = reopen(&h).await;
    let list = again.conversation_list(None, None).await.unwrap();
    let ids: Vec<_> = list.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["conv-b", "conv-a"], "a mais recente primeiro");
    let got = again.conversation_get("conv-a".into()).await.unwrap();
    assert_eq!(got.messages.len(), 2);
    assert_eq!(got.messages[0].content, "PERGUNTA_UNICA_9921");
    assert_eq!(got.messages[1].content, "t0 t1 ");
    assert_eq!(
        again.conversation_list(Some(1), None).await.unwrap().len(),
        1
    );

    // o histórico mora só no conversas.db: o memoria.db nunca o recebe
    let data = h.dir.path().join("data");
    assert!(data.join("conversas.db").is_file());
    let memory_bytes = std::fs::read(data.join("memoria.db")).unwrap();
    let needle = b"PERGUNTA_UNICA_9921";
    assert!(!memory_bytes.windows(needle.len()).any(|w| w == needle));
}

#[tokio::test]
async fn chat_history_comes_from_the_database_and_ignores_the_ui() {
    let h = harness(Scenario::Text, None).await;
    script(2, 0, &h.mock);
    send(&h.backend, req("r1", "conv-a", RunMode::Chat, "MARCA_UM")).await;

    // a interface não manda histórico; o mock recebe a fala anterior mesmo assim
    send(&h.backend, req("r2", "conv-a", RunMode::Chat, "e agora?")).await;
    assert_eq!(
        last_chat_messages(&h),
        [
            ("user".to_owned(), "MARCA_UM".to_owned()),
            ("assistant".to_owned(), "t0 t1 ".to_owned()),
            ("user".to_owned(), "e agora?".to_owned()),
        ]
    );

    // um histórico forjado pela interface cai na desserialização, e a fala atual não se duplica
    let forged: ChatRequest = serde_json::from_value(serde_json::json!({
        "runId": "r3", "mode": "chat", "conversationId": "conv-a", "model": "mock-agent",
        "engine": null, "effort": "medium", "text": "terceira",
        "history": [{ "role": "user", "content": "FORJADA" }]
    }))
    .unwrap();
    send(&h.backend, forged).await;
    let sent = last_chat_messages(&h);
    assert_eq!(sent.len(), 5, "{sent:?}");
    assert!(sent.iter().all(|(_, text)| text != "FORJADA"));
    assert_eq!(sent.iter().filter(|(_, t)| t == "terceira").count(), 1);

    // outra conversa começa do zero
    send(&h.backend, req("r4", "conv-b", RunMode::Chat, "isolada")).await;
    assert_eq!(last_chat_messages(&h).len(), 1);
}

#[tokio::test]
async fn cancelling_keeps_the_partial_text_and_an_error_keeps_none() {
    let h = harness(Scenario::Text, None).await;
    script(200, 40, &h.mock);
    let events = Events::default();
    let task = spawn_run(
        &h.backend,
        req("r1", "conv-cancel", RunMode::Chat, "longo"),
        events.sink(),
    );
    events
        .wait_for("o primeiro pedaço", |e| {
            e.iter()
                .any(|x| matches!(x, crate::backend::ChatEvent::Delta { .. }))
        })
        .await;
    h.backend.chat_cancel("r1".into()).await.unwrap();
    task.await.unwrap().unwrap();
    assert_eq!(events.done(), Some(DoneReason::Cancelled));
    let got = h
        .backend
        .conversation_get("conv-cancel".into())
        .await
        .unwrap();
    assert_eq!(got.messages.len(), 2);
    let partial = &got.messages[1];
    assert_eq!(partial.role, HistoryRole::Assistant);
    assert!(!partial.content.is_empty());
    assert_eq!(partial.content, events.text(), "o que o usuário viu");

    // erro do servidor: a fala do usuário fica, a do assistente não existe
    h.mock.set_chat_rejection(Some(Rejection {
        status: 429,
        retry_after_s: Some(3),
    }));
    let failed = send(
        &h.backend,
        req("r2", "conv-error", RunMode::Chat, "vai falhar"),
    )
    .await;
    assert!(failed.error().is_some());
    let got = h
        .backend
        .conversation_get("conv-error".into())
        .await
        .unwrap();
    assert_eq!(got.messages.len(), 1);
    assert_eq!(got.messages[0].role, HistoryRole::User);

    // a fala sem resposta não vai ao modelo na vez seguinte
    h.mock.set_chat_rejection(None);
    script(1, 0, &h.mock);
    send(
        &h.backend,
        req("r3", "conv-error", RunMode::Chat, "de novo"),
    )
    .await;
    assert_eq!(
        last_chat_messages(&h),
        [("user".to_owned(), "de novo".to_owned())]
    );
    let got = h
        .backend
        .conversation_get("conv-error".into())
        .await
        .unwrap();
    assert_eq!(got.messages.len(), 3);
}

#[tokio::test]
async fn a_conversation_keeps_its_mode() {
    let h = harness(Scenario::Text, None).await;
    script(1, 0, &h.mock);
    send(&h.backend, req("r1", "conv-a", RunMode::Chat, "oi")).await;
    let events = send(&h.backend, req_agent("r2", "conv-a", "agora como agente")).await;
    let error = events.error().expect("o outro modo é recusado");
    assert!(error.contains("modo chat"), "{error}");
    let got = h.backend.conversation_get("conv-a".into()).await.unwrap();
    assert_eq!(got.messages.len(), 2, "a recusa não grava nada");
    assert!(
        h.mock
            .recorded()
            .iter()
            .all(|r| !r.path.ends_with("/responses"))
    );
}

#[tokio::test]
async fn rename_trims_validates_and_persists() {
    let h = harness(Scenario::Text, None).await;
    script(1, 0, &h.mock);
    send(&h.backend, req("r1", "conv-a", RunMode::Chat, "oi")).await;

    let title = h
        .backend
        .conversation_rename("conv-a".into(), "  Meu título \n".into())
        .await
        .unwrap();
    assert_eq!(title, "Meu título");
    let again = reopen(&h).await;
    assert_eq!(
        again
            .conversation_get("conv-a".into())
            .await
            .unwrap()
            .conversation
            .title,
        "Meu título"
    );
    assert!(
        h.backend
            .conversation_rename("conv-a".into(), "   ".into())
            .await
            .is_err()
    );
    let long = "x".repeat(limits::CONVERSATION_TITLE + 1);
    assert!(
        h.backend
            .conversation_rename("conv-a".into(), long)
            .await
            .is_err()
    );
    assert!(
        h.backend
            .conversation_rename("nada".into(), "x".into())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn delete_removes_the_conversation_and_is_idempotent() {
    let h = harness(Scenario::Text, None).await;
    script(1, 0, &h.mock);
    send(&h.backend, req("r1", "conv-a", RunMode::Chat, "oi")).await;
    send(&h.backend, req("r2", "conv-b", RunMode::Chat, "olá")).await;

    h.backend
        .conversation_delete("conv-a".into())
        .await
        .unwrap();
    h.backend
        .conversation_delete("conv-a".into())
        .await
        .unwrap();
    assert!(h.backend.conversation_get("conv-a".into()).await.is_err());
    let list = h.backend.conversation_list(None, None).await.unwrap();
    assert_eq!(
        list.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["conv-b"]
    );
    assert!(
        reopen(&h)
            .await
            .conversation_get("conv-a".into())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn invalid_ids_and_blank_text_are_refused() {
    // id vazio, id grande demais e texto em branco viram erro de tela, não pânico
    let h = harness(Scenario::Text, None).await;
    let events = send(&h.backend, req("r1", "", RunMode::Chat, "oi")).await;
    assert!(events.error().is_some());
    let big = "x".repeat(300);
    let events = send(&h.backend, req("r2", &big, RunMode::Chat, "oi")).await;
    assert!(events.error().is_some());
    let blank = send(&h.backend, req("r3", "conv-a", RunMode::Chat, "   ")).await;
    assert!(blank.error().is_some());
    assert!(
        h.backend
            .conversation_list(None, None)
            .await
            .unwrap()
            .is_empty()
    );
}

// ---- Agente (OpenCode, quando instalado) ----------------------------------------------------

const MARK_ONE: &str = "MARCADOR_UM_8841";
const MARK_TWO: &str = "MARCADOR_DOIS_8841";
const MARK_THREE: &str = "MARCADOR_TRES_8841";
const CONTEXT_HEADER: &str = "Contexto desta conversa até aqui:";

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_turn_is_saved_and_deleting_closes_its_session() {
    let kind = EngineKind::OpenCode;
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    let events = send(
        &h.backend,
        req_agent("r1", "conv-agent", &format!("diga olá {MARK_ONE}")),
    )
    .await;
    assert_eq!(events.error(), None, "{:?}", events.all());
    assert_eq!(events.done(), Some(DoneReason::Completed));

    let got = h
        .backend
        .conversation_get("conv-agent".into())
        .await
        .unwrap();
    assert_eq!(got.conversation.mode, RunMode::Agent);
    assert_eq!(got.conversation.engine.as_deref(), Some("opencode"));
    assert_eq!(got.messages.len(), 2);
    assert_eq!(got.messages[1].content, events.text());
    assert!(got.messages[1].content.contains(mock_llm::TEXT_REPLY));
    assert_eq!(h.backend.inner().agents.lock().await.len(), 1);

    h.backend
        .conversation_delete("conv-agent".into())
        .await
        .unwrap();
    assert_eq!(
        h.backend.inner().agents.lock().await.len(),
        0,
        "a sessão foi fechada"
    );
    assert!(
        h.backend
            .conversation_get("conv-agent".into())
            .await
            .is_err()
    );
    assert!(
        h.backend
            .conversation_list(None, None)
            .await
            .unwrap()
            .is_empty()
    );
    h.backend.shutdown().await;
}

fn req_agent(run: &str, conversation: &str, text: &str) -> ChatRequest {
    ChatRequest {
        conversation_id: conversation.into(),
        ..agent_request(run, EngineKind::OpenCode, text)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_old_agent_conversation_gets_its_context_once_in_the_new_session() {
    let kind = EngineKind::OpenCode;
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    let first = send(
        &h.backend,
        req_agent("r1", "conv-agent", &format!("diga olá {MARK_ONE}")),
    )
    .await;
    assert_eq!(first.error(), None, "{:?}", first.all());
    let before = model_requests(&h.mock).len();
    let first_body = model_requests(&h.mock).last().unwrap().body.to_string();
    assert!(
        !first_body.contains(CONTEXT_HEADER),
        "conversa nova: sem contexto"
    );
    // o app fecha: a sessão do motor não sobrevive
    h.backend.shutdown().await;

    // o app abre de novo e a conversa continua
    let again = reopen(&h).await;
    let second = send(
        &again,
        req_agent("r2", "conv-agent", &format!("de novo {MARK_TWO}")),
    )
    .await;
    assert_eq!(second.error(), None, "{:?}", second.all());
    let sent = model_requests(&h.mock);
    assert!(sent.len() > before);
    let body = sent.last().unwrap().body.to_string();
    assert_eq!(body.matches(CONTEXT_HEADER).count(), 1, "{body}");
    assert!(body.contains("Nova mensagem:"));
    assert!(body.contains(MARK_ONE), "o contexto leva a fala anterior");
    assert!(body.contains(mock_llm::TEXT_REPLY), "e a resposta anterior");
    assert!(body.contains(MARK_TWO));

    // o segundo prompt da mesma sessão não repete o bloco
    let third = send(
        &again,
        req_agent("r3", "conv-agent", &format!("mais uma {MARK_THREE}")),
    )
    .await;
    assert_eq!(third.error(), None, "{:?}", third.all());
    let body = model_requests(&h.mock).last().unwrap().body.to_string();
    assert!(body.contains(MARK_THREE));
    assert_eq!(
        body.matches(CONTEXT_HEADER).count(),
        1,
        "o bloco entra só no primeiro prompt da sessão nova"
    );
    assert_eq!(body.matches("Nova mensagem:").count(), 1);

    let got = again.conversation_get("conv-agent".into()).await.unwrap();
    assert_eq!(got.messages.len(), 6);
    again.shutdown().await;
}

// ---- Projetos --------------------------------------------------------------------------------

/// Uma conversa nasce num projeto, aparece só na lista dele, muda de projeto e fica sem projeto
/// quando ele é apagado. Nada do projeto entra no que o modelo recebe.
#[tokio::test]
async fn a_conversation_belongs_to_a_project_moves_and_outlives_it() {
    let h = harness(Scenario::Text, None).await;
    let b = &h.backend;
    let project = |name: &str| crate::backend::ProjectDraft {
        id: None,
        name: name.into(),
        summary: "descrição secreta do projeto".into(),
    };
    let horta = b.project_save(project("Horta")).await.unwrap();
    let casa = b.project_save(project("Casa")).await.unwrap();

    script(2, 0, &h.mock);
    let in_horta = ChatRequest {
        project_id: Some(horta.id),
        ..req("r1", "conv-horta", RunMode::Chat, "regar quando?")
    };
    assert_eq!(send(b, in_horta).await.done(), Some(DoneReason::Completed));
    script(2, 0, &h.mock);
    send(b, req("r2", "conv-solta", RunMode::Chat, "outra coisa")).await;
    // o projeto não vai ao modelo: um agente só lê a memória com a concessão do dono
    assert!(
        !last_chat_messages(&h)
            .iter()
            .any(|(_, text)| text.contains("secreta")),
        "o projeto vazou para o modelo"
    );

    let ids = |list: Vec<crate::backend::ConversationSummary>| {
        list.into_iter().map(|c| c.id).collect::<Vec<_>>()
    };
    assert_eq!(
        ids(b.conversation_list(None, Some(horta.id)).await.unwrap()),
        ["conv-horta"]
    );
    assert!(
        b.conversation_list(None, Some(casa.id))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(b.conversation_list(None, None).await.unwrap().len(), 2);
    let got = b.conversation_get("conv-horta".into()).await.unwrap();
    assert_eq!(got.conversation.project_id, Some(horta.id));

    // mover para outro projeto, tirar do projeto, e os erros
    let moved = b
        .conversation_move("conv-solta".into(), Some(casa.id))
        .await
        .unwrap();
    assert_eq!(moved.project_id, Some(casa.id));
    assert_eq!(
        ids(b.conversation_list(None, Some(casa.id)).await.unwrap()),
        ["conv-solta"]
    );
    assert_eq!(
        b.conversation_move("conv-solta".into(), None)
            .await
            .unwrap()
            .project_id,
        None
    );
    let err = b
        .conversation_move("conv-solta".into(), Some(9999))
        .await
        .unwrap_err();
    assert!(err.contains("projeto"), "{err}");
    assert!(
        b.conversation_move("nada".into(), Some(casa.id))
            .await
            .is_err()
    );

    // uma conversa nova num projeto que não existe não começa
    let ghost = ChatRequest {
        project_id: Some(9999),
        ..req("r3", "conv-fantasma", RunMode::Chat, "oi")
    };
    let events = send(b, ghost).await;
    assert!(events.error().is_some_and(|e| e.contains("projeto")));
    assert!(b.conversation_get("conv-fantasma".into()).await.is_err());

    // apagar o projeto deixa a conversa sem projeto, com as mensagens
    b.project_delete(horta.id).await.unwrap();
    let got = b.conversation_get("conv-horta".into()).await.unwrap();
    assert_eq!(got.conversation.project_id, None);
    assert_eq!(got.messages.len(), 2);
    assert!(
        b.conversation_list(None, Some(horta.id))
            .await
            .unwrap()
            .is_empty()
    );
}

/// A pasta de trabalho do projeto: só uma pasta que existe, vale para as conversas dele (a que
/// nasce nele e a que é movida para ele) e some quando o projeto é apagado.
#[tokio::test]
async fn a_project_folder_is_where_its_agent_conversations_work() {
    let h = harness(Scenario::Text, None).await;
    let b = &h.backend;
    let site = b
        .project_save(crate::backend::ProjectDraft {
            id: None,
            name: "Site".into(),
            summary: String::new(),
        })
        .await
        .unwrap();
    assert_eq!(b.project_workdir_get(site.id).await.unwrap(), None);

    // uma pasta que não existe, um caminho relativo e um projeto apagado são recusados
    let missing = h.dir.path().join("nao-existe").display().to_string();
    assert!(b.project_workdir_set(site.id, Some(missing)).await.is_err());
    assert!(
        b.project_workdir_set(site.id, Some("relativa".into()))
            .await
            .is_err()
    );
    assert!(b.project_workdir_get(999_999).await.is_err());

    let folder = h.dir.path().join("site");
    std::fs::create_dir_all(&folder).unwrap();
    let saved = b
        .project_workdir_set(site.id, Some(folder.display().to_string()))
        .await
        .unwrap();
    assert_eq!(
        saved.as_deref(),
        Some(folder.display().to_string().as_str())
    );

    // a conversa que nasce no projeto usa a pasta dele; uma solta, não
    let born = ChatRequest {
        project_id: Some(site.id),
        ..req("r1", "conv-site", RunMode::Agent, "oi")
    };
    assert_eq!(
        b.inner().project_folder_of(&born).await,
        Some(folder.clone())
    );
    let loose = req("r2", "conv-solta", RunMode::Agent, "oi");
    assert_eq!(b.inner().project_folder_of(&loose).await, None);

    // uma conversa movida para o projeto passa a usar a pasta dele
    script(2, 0, &h.mock);
    send(b, req("r3", "conv-movida", RunMode::Chat, "oi")).await;
    b.conversation_move("conv-movida".into(), Some(site.id))
        .await
        .unwrap();
    let moved = req("r4", "conv-movida", RunMode::Agent, "oi");
    assert_eq!(
        b.inner().project_folder_of(&moved).await,
        Some(folder.clone())
    );

    // apagar o projeto esquece a pasta
    b.project_delete(site.id).await.unwrap();
    assert_eq!(b.inner().project_folder_of(&moved).await, None);
}
