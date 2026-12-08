//! Os quatro modos de permissão do agente (decisão do dono, 04/12) contra o `mock-llm` e os
//! adaptadores reais: o modo chega ao motor, o padrão é perguntar, mudar o modo troca a sessão e o
//! modo Planejar nega a edição sozinho. Nada toca o servidor real. Motor ausente = teste pulado.

use std::path::Path;

use engines::EngineKind;
use mock_llm::Scenario;

use super::agent::PLAN_DENIED;
use super::tests::{
    Events, agent_request, engine_available, harness, harness_with, model_requests, responding_ui,
    work_dir,
};
use crate::backend::{
    Backend, ChatEvent, ChatRequest, DoneReason, PermissionDecision, PermissionMode, Settings,
};

const MARK_ONE: &str = "MARCADOR_UM_5530";
const MARK_TWO: &str = "MARCADOR_DOIS_5530";

/// Um teste por motor (OpenCode, Claude, Codex) que chama `<nome>(kind)`.
macro_rules! per_engine {
    ($name:ident) => {
        mod $name {
            #[tokio::test(flavor = "multi_thread")]
            async fn opencode() {
                super::$name(engines::EngineKind::OpenCode).await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn claude() {
                super::$name(engines::EngineKind::Claude).await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn codex() {
                super::$name(engines::EngineKind::Codex).await;
            }
        }
    };
}

fn moded(run: &str, kind: EngineKind, mode: Option<PermissionMode>, text: &str) -> ChatRequest {
    ChatRequest {
        permission_mode: mode,
        ..agent_request(run, kind, text)
    }
}

fn asked(events: &Events) -> usize {
    events
        .all()
        .iter()
        .filter(|e| matches!(e, ChatEvent::PermissionRequest(_)))
        .count()
}

fn plan_denials(events: &Events) -> usize {
    events
        .all()
        .iter()
        .filter(|e| matches!(e, ChatEvent::Notice { message } if message == PLAN_DENIED))
        .count()
}

/// O que o motor aplicou: `None` no OpenCode, que lê as permissões da configuração.
fn applied_mode(kind: EngineKind, mode: PermissionMode) -> Option<&'static str> {
    mode.session_mode(kind)
}

/// Uma rodada de escrita no modo pedido, com o dono negando tudo que for perguntado: o arquivo só
/// existe se o motor escreveu sem perguntar.
async fn write_in_mode(kind: EngineKind, mode: PermissionMode) -> (Events, bool, DoneReason) {
    let work = work_dir();
    let h = harness(Scenario::WriteFile, Some(work.path())).await;
    // o `exec_command` do Codex vale pelo sandbox e pela política do modo, não pelo escalonamento
    h.mock.set_plain_exec(true);
    let events = Events::default();
    let sink = responding_ui(&h.backend, &events, PermissionDecision::Deny, Vec::new());
    h.backend
        .chat_send(moded("w", kind, Some(mode), "crie o arquivo"), sink)
        .await
        .unwrap();
    h.backend.shutdown().await;
    let written = Path::new(work.path()).join(mock_llm::FILE_NAME).exists();
    let done = events
        .done()
        .unwrap_or_else(|| panic!("{}: sem fim de rodada: {:?}", kind.id(), events.all()));
    (events, written, done)
}

// ---- O modo chega ao motor -------------------------------------------------------------------

/// O modo de sessão que o motor aplicou, para os quatro modos (Claude e Codex), e o modo guardado
/// na chave da sessão (os três motores).
async fn the_requested_mode_reaches_the_engine(kind: EngineKind) {
    if !engine_available(kind) {
        return;
    }
    for mode in PermissionMode::ALL {
        let work = work_dir();
        let h = harness(Scenario::Text, Some(work.path())).await;
        let events = Events::default();
        h.backend
            .chat_send(moded("r", kind, Some(mode), "diga olá"), events.sink())
            .await
            .unwrap();
        assert_eq!(events.error(), None, "{} {mode:?}", kind.id());
        assert_eq!(events.done(), Some(DoneReason::Completed));
        let sessions = h.backend.inner().agents.lock().await.modes();
        assert_eq!(sessions.len(), 1, "{} {mode:?}", kind.id());
        let (_, key_mode, applied) = &sessions[0];
        assert_eq!(*key_mode, mode, "{}", kind.id());
        assert_eq!(
            applied.as_deref(),
            applied_mode(kind, mode),
            "{} {mode:?}: o motor não abriu no modo esperado",
            kind.id()
        );
        h.backend.shutdown().await;
    }
}
per_engine!(the_requested_mode_reaches_the_engine);

/// Os modos que o app pede a cada motor, escritos por extenso (a tabela da decisão de 04/12).
#[test]
fn the_engine_modes_are_the_ones_the_owner_approved() {
    let table = |kind| PermissionMode::ALL.map(|m| m.session_mode(kind));
    assert_eq!(
        table(EngineKind::Claude),
        [
            Some("default"),
            Some("acceptEdits"),
            Some("plan"),
            Some("bypassPermissions")
        ]
    );
    assert_eq!(
        table(EngineKind::Codex),
        [
            Some("read-only"),
            Some("workspace-write"),
            Some("read-only"),
            Some("agent-full-access")
        ]
    );
    assert_eq!(table(EngineKind::OpenCode), [None; 4]);
}

/// Sem pedir modo e sem escolha nas configurações, o agente abre perguntando.
async fn the_default_mode_is_ask(kind: EngineKind) {
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::WriteFile, Some(work.path())).await;
    assert_eq!(
        h.backend
            .settings_get()
            .await
            .unwrap()
            .agent_permission_mode,
        PermissionMode::Ask
    );
    let events = Events::default();
    let sink = responding_ui(&h.backend, &events, PermissionDecision::Deny, Vec::new());
    h.backend
        .chat_send(moded("d", kind, None, "crie o arquivo"), sink)
        .await
        .unwrap();
    let sessions = h.backend.inner().agents.lock().await.modes();
    let expected = match kind {
        EngineKind::Claude => Some("default"),
        EngineKind::Codex => Some("read-only"),
        _ => None,
    };
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].1, PermissionMode::Ask);
    assert_eq!(sessions[0].2.as_deref(), expected, "{}", kind.id());
    assert_eq!(asked(&events), 1, "{}: {:?}", kind.id(), events.all());
    assert!(!work.path().join(mock_llm::FILE_NAME).exists());
    h.backend.shutdown().await;
}
per_engine!(the_default_mode_is_ask);

/// O modo das configurações vale quando a mensagem não pede outro; o pedido da mensagem vence.
async fn the_saved_mode_is_the_default_and_a_request_overrides_it(kind: EngineKind) {
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness(Scenario::Text, Some(work.path())).await;
    let saved = Settings {
        agent_permission_mode: PermissionMode::Edits,
        ..h.backend.settings_get().await.unwrap()
    };
    let saved = h.backend.settings_save(saved).await.unwrap();
    assert_eq!(saved.agent_permission_mode, PermissionMode::Edits);

    let first = Events::default();
    h.backend
        .chat_send(moded("a", kind, None, "diga olá"), first.sink())
        .await
        .unwrap();
    assert_eq!(
        first.done(),
        Some(DoneReason::Completed),
        "{:?}",
        first.all()
    );
    assert_eq!(
        h.backend.inner().agents.lock().await.modes()[0].1,
        PermissionMode::Edits,
        "{}: valeu o modo das configurações",
        kind.id()
    );
    // só nesta mensagem: o pedido troca a sessão, e a escolha guardada continua a mesma
    let second = Events::default();
    h.backend
        .chat_send(
            moded("b", kind, Some(PermissionMode::Ask), "diga olá"),
            second.sink(),
        )
        .await
        .unwrap();
    assert_eq!(second.done(), Some(DoneReason::Completed));
    assert_eq!(
        h.backend.inner().agents.lock().await.modes()[0].1,
        PermissionMode::Ask
    );
    assert_eq!(
        h.backend
            .settings_get()
            .await
            .unwrap()
            .agent_permission_mode,
        PermissionMode::Edits
    );
    h.backend.shutdown().await;
}
per_engine!(the_saved_mode_is_the_default_and_a_request_overrides_it);

/// A escolha sobrevive a reabrir o app (vai para o `settings.toml`).
#[tokio::test(flavor = "multi_thread")]
async fn the_saved_mode_survives_a_restart() {
    let h = harness(Scenario::Text, None).await;
    let saved = Settings {
        agent_permission_mode: PermissionMode::Full,
        ..h.backend.settings_get().await.unwrap()
    };
    h.backend.settings_save(saved).await.unwrap();
    let text = std::fs::read_to_string(h.dir.path().join("data/settings.toml")).unwrap();
    assert!(text.contains("agent_permission_mode = \"full\""), "{text}");
    let (deps, _) = super::tests::deps(h.dir.path(), &h.gate);
    let again = super::RealBackend::new(deps);
    assert_eq!(
        again.settings_get().await.unwrap().agent_permission_mode,
        PermissionMode::Full
    );
}

// ---- Mudar o modo troca a sessão -------------------------------------------------------------

async fn changing_the_mode_replaces_the_session(kind: EngineKind) {
    if !engine_available(kind) {
        return;
    }
    let work = work_dir();
    let h = harness_with(Scenario::Text, Some(work.path()), |_| {}).await;
    let first = Events::default();
    h.backend
        .chat_send(
            moded(
                "r1",
                kind,
                Some(PermissionMode::Ask),
                &format!("diga olá {MARK_ONE}"),
            ),
            first.sink(),
        )
        .await
        .unwrap();
    assert_eq!(
        first.done(),
        Some(DoneReason::Completed),
        "{:?}",
        first.all()
    );
    let before = h.backend.inner().agents.lock().await.modes();
    assert_eq!(before.len(), 1);

    // o mesmo modo de novo: a sessão continua a mesma
    let again = Events::default();
    h.backend
        .chat_send(
            moded("r2", kind, Some(PermissionMode::Ask), "mais uma"),
            again.sink(),
        )
        .await
        .unwrap();
    let same = h.backend.inner().agents.lock().await.modes();
    assert_eq!(
        same[0].0,
        before[0].0,
        "{}: o mesmo modo reabriu",
        kind.id()
    );

    // outro modo: a sessão é trocada, e o histórico é reinjetado na nova
    let third = Events::default();
    h.backend
        .chat_send(
            moded(
                "r3",
                kind,
                Some(PermissionMode::Edits),
                &format!("agora {MARK_TWO}"),
            ),
            third.sink(),
        )
        .await
        .unwrap();
    assert_eq!(third.error(), None, "{:?}", third.all());
    assert_eq!(third.done(), Some(DoneReason::Completed));
    let after = h.backend.inner().agents.lock().await.modes();
    assert_eq!(after.len(), 1, "a sessão antiga foi fechada");
    assert_ne!(
        after[0].0,
        before[0].0,
        "{}: a sessão não trocou",
        kind.id()
    );
    assert_eq!(after[0].1, PermissionMode::Edits);
    assert_eq!(
        after[0].2.as_deref(),
        applied_mode(kind, PermissionMode::Edits)
    );
    let last = model_requests(&h.mock).last().unwrap().body.to_string();
    assert!(
        last.contains(MARK_ONE)
            && last.contains(MARK_TWO)
            && last.contains("Contexto desta conversa"),
        "{}: a sessão nova não recebeu o histórico guardado",
        kind.id()
    );
    h.backend.shutdown().await;
}
per_engine!(changing_the_mode_replaces_the_session);

// ---- O que cada modo deixa o agente fazer ---------------------------------------------------

/// OpenCode: as permissões vêm da configuração. Perguntar pergunta; aceitar edições, e o acesso
/// total escrevem sem perguntar; planejar nega a edição na própria configuração.
#[tokio::test(flavor = "multi_thread")]
async fn opencode_follows_the_permissions_of_each_mode() {
    let kind = EngineKind::OpenCode;
    if !engine_available(kind) {
        return;
    }
    let (events, written, _) = write_in_mode(kind, PermissionMode::Ask).await;
    assert_eq!(asked(&events), 1, "{:?}", events.all());
    assert!(!written, "negado: o arquivo não pode existir");

    for mode in [PermissionMode::Edits, PermissionMode::Full] {
        let (events, written, done) = write_in_mode(kind, mode).await;
        assert_eq!(asked(&events), 0, "{mode:?}: {:?}", events.all());
        assert!(written, "{mode:?}: o arquivo deveria existir");
        assert_eq!(done, DoneReason::Completed);
    }

    let (events, written, done) = write_in_mode(kind, PermissionMode::Plan).await;
    assert_eq!(asked(&events), 0, "{:?}", events.all());
    assert!(!written, "planejar: nada é escrito");
    assert_eq!(done, DoneReason::Completed);
}

/// Claude: aceitar edições e controle total escrevem sem perguntar; planejar nega a edição sozinho
/// (o adaptador a pede mesmo assim) e o app avisa.
#[tokio::test(flavor = "multi_thread")]
async fn claude_follows_the_modes_and_plan_denies_the_edit_by_itself() {
    let kind = EngineKind::Claude;
    if !engine_available(kind) {
        return;
    }
    let (events, written, _) = write_in_mode(kind, PermissionMode::Ask).await;
    assert_eq!(asked(&events), 1, "{:?}", events.all());
    assert_eq!(plan_denials(&events), 0);
    assert!(!written);

    for mode in [PermissionMode::Edits, PermissionMode::Full] {
        let (events, written, done) = write_in_mode(kind, mode).await;
        assert_eq!(asked(&events), 0, "{mode:?}: {:?}", events.all());
        assert!(written, "{mode:?}: o arquivo deveria existir");
        assert_eq!(done, DoneReason::Completed);
    }

    let (events, written, done) = write_in_mode(kind, PermissionMode::Plan).await;
    assert_eq!(
        asked(&events),
        0,
        "o dono não é incomodado: {:?}",
        events.all()
    );
    assert_eq!(plan_denials(&events), 1, "{:?}", events.all());
    assert!(!written, "planejar: nada é escrito");
    assert_eq!(done, DoneReason::Completed);
}

/// Codex: controle total escreve sem perguntar; perguntar e planejar (`read-only`) pedem a aprovação
/// do dono, e negada, nada é escrito. (No Windows o Codex escreve por comandos do PowerShell, que
/// chegam como pedidos de execução e não de edição: veja o relatório da decisão de 04/12.)
#[tokio::test(flavor = "multi_thread")]
async fn codex_follows_the_modes() {
    let kind = EngineKind::Codex;
    if !engine_available(kind) {
        return;
    }
    let (events, written, done) = write_in_mode(kind, PermissionMode::Full).await;
    assert_eq!(asked(&events), 0, "{:?}", events.all());
    assert!(written, "controle total: o arquivo deveria existir");
    assert_eq!(done, DoneReason::Completed);

    for mode in [PermissionMode::Ask, PermissionMode::Plan] {
        let (events, written, _) = write_in_mode(kind, mode).await;
        assert_eq!(asked(&events), 1, "{mode:?}: {:?}", events.all());
        assert!(!written, "{mode:?}: negado, o arquivo não pode existir");
    }
}

// ---- A memória pede a concessão em qualquer modo ---------------------------------------------

const MEMORY_SECRET: &str = "CODIGO_PERMISSOES_5530";
const MEMORY_DENIED: &str = "Acesso negado pelo usuário.";

/// No controle total o agente não pergunta pelas ferramentas, mas a leitura da memória continua
/// pedindo a concessão do dono, que aqui nega: o segredo não chega ao modelo.
async fn memory_is_still_asked_in_full_access(kind: EngineKind) {
    if !engine_available(kind) {
        return;
    }
    let Some(bridge) = super::resolve_central_mcp() else {
        eprintln!("central-mcp.exe não encontrado (cargo build -p central-mcp): teste pulado");
        return;
    };
    let work = work_dir();
    let h = harness_with(Scenario::Text, Some(work.path()), |deps| {
        deps.central_mcp = Some(bridge);
    })
    .await;
    h.backend.start_memory().await.unwrap();
    let store = h.backend.inner().memory.clone().expect("o banco abriu");
    store
        .add_memory(&memory::NewMemory {
            title: "Receita de bolo".into(),
            body: format!("{MEMORY_SECRET} raspa de limão siciliano"),
            ..memory::NewMemory::default()
        })
        .unwrap();
    h.mock.set_tool_call(Some(mock_llm::ToolCallScript {
        name_contains: "memoria_buscar".into(),
        arguments: serde_json::json!({ "consulta": "limão" }),
    }));
    let events = Events::default();
    let sink = responding_ui(
        &h.backend,
        &events,
        PermissionDecision::Once,
        vec![Vec::new()], // o dono nega a concessão
    );
    h.backend
        .chat_send(
            moded(
                "m",
                kind,
                Some(PermissionMode::Full),
                "Procure na minha memória a receita de bolo.",
            ),
            sink,
        )
        .await
        .unwrap();
    let context = format!("{}: {:?}", kind.id(), events.all());
    assert_eq!(events.error(), None, "{context}");
    let grants = events
        .all()
        .iter()
        .filter(|e| matches!(e, ChatEvent::MemoryGrantRequest(_)))
        .count();
    assert_eq!(grants, 1, "{context}");
    let results = h.mock.tool_results().join("\n");
    assert!(results.contains(MEMORY_DENIED), "{context}: {results}");
    let everything: String = h
        .mock
        .recorded()
        .iter()
        .map(|r| r.body.to_string())
        .collect();
    assert!(!everything.contains(MEMORY_SECRET), "{context}: vazou");
    h.backend.shutdown().await;
}
per_engine!(memory_is_still_asked_in_full_access);

// ---- O contrato com a interface --------------------------------------------------------------

#[test]
fn the_json_contract_with_the_interface() {
    // as quatro palavras, em minúsculas
    for (mode, word) in [
        (PermissionMode::Ask, "ask"),
        (PermissionMode::Edits, "edits"),
        (PermissionMode::Plan, "plan"),
        (PermissionMode::Full, "full"),
    ] {
        assert_eq!(serde_json::to_value(mode).unwrap(), word);
    }
    assert_eq!(PermissionMode::default(), PermissionMode::Ask);
    // o pedido: `permissionMode` é opcional
    let base = serde_json::json!({
        "runId": "r", "mode": "agent", "conversationId": "c", "model": "m",
        "effort": "low", "text": "oi"
    });
    let request: ChatRequest = serde_json::from_value(base.clone()).unwrap();
    assert_eq!(request.permission_mode, None);
    let mut with = base;
    with["permissionMode"] = "full".into();
    let request: ChatRequest = serde_json::from_value(with).unwrap();
    assert_eq!(request.permission_mode, Some(PermissionMode::Full));
    // as configurações: `agentPermissionMode` sai no JSON e, ausente, vale perguntar
    let settings = serde_json::json!({
        "nickname": "a", "fullName": "", "sendShortcut": "enter", "reduceMotion": false,
        "model": "m", "engine": "opencode"
    });
    let parsed: Settings = serde_json::from_value(settings).unwrap();
    assert_eq!(parsed.agent_permission_mode, PermissionMode::Ask);
    assert_eq!(
        serde_json::to_value(&parsed).unwrap()["agentPermissionMode"],
        "ask"
    );
}
