//! Tela de memória: o backend real contra um banco temporário e o `mock-llm`.
//!
//! Cada teste usa a mesma entrada que a interface usa (os métodos do `Backend`, que os comandos
//! Tauri só repassam). Nada aqui toca o `%APPDATA%` do usuário, a GPU ou o servidor real.

use std::time::Duration;

use engines::EngineKind;
use memory::Scope;
use memory::broker::{Decision, GrantClient, GrantRequest};
use mock_llm::{Scenario, ToolCallScript};

use super::tests::{
    Events, agent_request, engine_available, harness, harness_with, request, responding_ui,
    work_dir,
};
use crate::backend::{
    Backend, DoneReason, MemoryDraft, MemoryScope, PermissionDecision, ProfileFact, ProjectDraft,
    RunMode, limits,
};

const SECRET: &str = "CODIGO_TELA_5512";

fn draft(title: &str, body: &str, tags: &str) -> MemoryDraft {
    MemoryDraft {
        id: None,
        project_id: None,
        title: title.into(),
        body: body.into(),
        tags: tags.into(),
    }
}

fn fact(key: &str, value: &str) -> ProfileFact {
    ProfileFact {
        key: key.into(),
        value: value.into(),
    }
}

fn project(name: &str, summary: &str) -> ProjectDraft {
    ProjectDraft {
        id: None,
        name: name.into(),
        summary: summary.into(),
    }
}

// ---- Memórias ------------------------------------------------------------------------------

#[tokio::test]
async fn a_memory_is_created_edited_listed_and_deleted() {
    let h = harness(Scenario::Text, None).await;
    let b = &h.backend;
    assert!(b.memory_list().await.unwrap().is_empty());

    let made = b
        .memory_save(draft(
            "  Receita de bolo ",
            "farinha e ovos",
            "cozinha\n  doce",
        ))
        .await
        .unwrap();
    assert_eq!(made.title, "Receita de bolo", "sem espaços nas pontas");
    assert_eq!(
        made.tags, "cozinha doce",
        "etiquetas separadas por um espaço"
    );
    assert_eq!(made.project_id, None);
    assert!(made.created_at.ends_with('Z') && made.created_at == made.updated_at);

    let other = b.memory_save(draft("Outra", "texto", "")).await.unwrap();
    let listed = b.memory_list().await.unwrap();
    assert_eq!(
        listed.iter().map(|m| m.id).collect::<Vec<_>>(),
        [other.id, made.id],
        "a mais recente primeiro"
    );

    // editar: o mesmo id, o texto novo, a data de criação intacta
    let edited = b
        .memory_save(MemoryDraft {
            id: Some(made.id),
            ..draft("Bolo de limão", "raspas de limão", "")
        })
        .await
        .unwrap();
    assert_eq!(edited.id, made.id);
    assert_eq!(edited.title, "Bolo de limão");
    assert_eq!(edited.created_at, made.created_at);
    assert_eq!(
        b.memory_list().await.unwrap().len(),
        2,
        "editar não duplica"
    );

    // a busca do banco (a que o agente usa) acompanha a edição
    let store = b.inner().memory.clone().unwrap();
    assert_eq!(store.search(Scope::Memories, "limao", 5).unwrap().len(), 1);
    assert!(
        store
            .search(Scope::Memories, "farinha", 5)
            .unwrap()
            .is_empty()
    );

    // apagar
    b.memory_delete(made.id).await.unwrap();
    let left = b.memory_list().await.unwrap();
    assert_eq!(left.iter().map(|m| m.id).collect::<Vec<_>>(), [other.id]);
    assert!(
        store
            .search(Scope::Memories, "limao", 5)
            .unwrap()
            .is_empty()
    );
    b.memory_delete(made.id).await.unwrap();
    b.memory_delete(9999).await.unwrap();

    // editar o que já foi apagado avisa e não recria
    let err = b
        .memory_save(MemoryDraft {
            id: Some(made.id),
            ..draft("De volta", "x", "")
        })
        .await
        .unwrap_err();
    assert!(err.contains("não existe mais"), "{err}");
    assert_eq!(b.memory_list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn invalid_memories_are_refused_without_writing() {
    let h = harness(Scenario::Text, None).await;
    let b = &h.backend;
    let long = |n: usize| "a".repeat(n);
    let cases = [
        (draft("   ", "x", ""), "título"),
        (draft(&long(limits::TITLE + 1), "x", ""), "limite"),
        (draft("t", &long(limits::BODY + 1), ""), "limite"),
        (draft("t", "x", &long(limits::TAGS + 1)), "limite"),
        (draft("t\u{0}", "x", ""), "caracteres"),
        (draft("t", "x\u{7}y", ""), "caracteres"),
        (
            MemoryDraft {
                project_id: Some(404),
                ..draft("t", "x", "")
            },
            "projeto",
        ),
    ];
    for (bad, expected) in cases {
        let err = b.memory_save(bad.clone()).await.unwrap_err();
        assert!(err.to_lowercase().contains(expected), "{bad:?}: {err}");
    }
    assert!(b.memory_list().await.unwrap().is_empty());
    // o corpo no limite exato e com quebras de linha é aceito inteiro
    let body = format!("linha 1\r\nlinha 2\n\t{}", long(limits::BODY - 20));
    let saved = b.memory_save(draft("limite", &body, "")).await.unwrap();
    assert_eq!(saved.body, body);
}

#[tokio::test]
async fn a_memory_can_belong_to_a_project_and_outlives_it() {
    let h = harness(Scenario::Text, None).await;
    let b = &h.backend;
    let horta = b.project_save(project(" Horta ", "varanda")).await.unwrap();
    assert_eq!(horta.name, "Horta");
    let note = b
        .memory_save(MemoryDraft {
            project_id: Some(horta.id),
            ..draft("Mudas", "manjericão", "")
        })
        .await
        .unwrap();
    assert_eq!(note.project_id, Some(horta.id));

    // editar o projeto
    let renamed = b
        .project_save(ProjectDraft {
            id: Some(horta.id),
            ..project("Horta urbana", "canteiros")
        })
        .await
        .unwrap();
    assert_eq!(
        (renamed.id, renamed.name.as_str()),
        (horta.id, "Horta urbana")
    );
    assert_eq!(b.project_list().await.unwrap().len(), 1);
    let err = b
        .project_save(ProjectDraft {
            id: Some(777),
            ..project("x", "")
        })
        .await
        .unwrap_err();
    assert!(err.contains("não existe mais"), "{err}");
    assert!(b.project_save(project("  ", "")).await.is_err());

    // apagar o projeto deixa a memória sem projeto
    b.project_delete(horta.id).await.unwrap();
    b.project_delete(horta.id).await.unwrap();
    assert!(b.project_list().await.unwrap().is_empty());
    let kept = b.memory_list().await.unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].project_id, None);
}

// ---- Perfil --------------------------------------------------------------------------------

#[tokio::test]
async fn the_profile_is_edited_and_facts_are_removed() {
    let h = harness(Scenario::Text, None).await;
    let b = &h.backend;
    assert!(b.profile_get().await.unwrap().is_empty());

    b.profile_set(fact("nome", "Ana")).await.unwrap();
    b.profile_set(fact(" cidade ", " Recife ")).await.unwrap();
    let all = b.profile_get().await.unwrap();
    assert_eq!(
        all,
        [fact("cidade", "Recife"), fact("nome", "Ana")],
        "ordenado pela chave, sem espaços nas pontas"
    );

    // editar a mesma chave troca o valor, sem duplicar
    let edited = b.profile_set(fact("nome", "Ana Souza")).await.unwrap();
    assert_eq!(edited, fact("nome", "Ana Souza"));
    let all = b.profile_get().await.unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].value, "Ana Souza");

    // o agente lê o que a tela gravou
    let store = b.inner().memory.clone().unwrap();
    assert_eq!(
        store.search(Scope::Profile, "recife", 5).unwrap()[0].title,
        "cidade"
    );

    // entradas inválidas não gravam nada
    for bad in [
        fact("", "x"),
        fact("k", "   "),
        fact(&"k".repeat(limits::PROFILE_KEY + 1), "x"),
        fact("k", &"v".repeat(limits::PROFILE_VALUE + 1)),
        fact("k\u{0}", "x"),
    ] {
        assert!(b.profile_set(bad.clone()).await.is_err(), "{bad:?}");
    }
    assert_eq!(b.profile_get().await.unwrap().len(), 2);

    // apagar
    b.profile_delete("cidade".into()).await.unwrap();
    b.profile_delete("cidade".into()).await.unwrap();
    assert_eq!(b.profile_get().await.unwrap(), [fact("nome", "Ana Souza")]);
    assert!(
        store
            .search(Scope::Profile, "recife", 5)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_full_profile_refuses_new_keys_but_still_edits_old_ones() {
    let h = harness(Scenario::Text, None).await;
    let b = &h.backend;
    for i in 0..limits::PROFILE_ENTRIES {
        b.profile_set(fact(&format!("chave{i:03}"), "v"))
            .await
            .unwrap();
    }
    let err = b.profile_set(fact("a-mais", "v")).await.unwrap_err();
    assert!(err.contains("200"), "{err}");
    b.profile_set(fact("chave000", "novo")).await.unwrap();
    let all = b.profile_get().await.unwrap();
    assert_eq!(all.len(), limits::PROFILE_ENTRIES);
    assert_eq!(all[0], fact("chave000", "novo"));
    b.profile_delete("chave001".into()).await.unwrap();
    b.profile_set(fact("a-mais", "v")).await.unwrap();
}

// ---- Auditoria -----------------------------------------------------------------------------

#[tokio::test]
async fn the_audit_lists_who_read_what_and_shows_ids_as_a_list_without_tokens() {
    let h = harness(Scenario::Text, None).await;
    let b = &h.backend;
    b.start_memory().await.unwrap();
    let inner = b.inner();
    let events = Events::default();
    // 1º pedido: libera as memórias; 2º: o usuário nega.
    inner.active.set(responding_ui(
        b,
        &events,
        PermissionDecision::Deny,
        vec![vec![MemoryScope::Memories], vec![]],
    ));
    let token = inner.registry.register("sessao-auditoria");
    let mut client = GrantClient::connect(&h.pipe).await.unwrap();
    let allowed = GrantRequest::new(
        &token,
        "sessao-auditoria",
        "opencode/qwen",
        Scope::Memories,
        "memoria_buscar",
        "bolo",
    )
    .with_delivery_notice();
    let reply = client.ask(&allowed).await;
    assert_eq!(reply.decision, Decision::AllowSession);
    let ids = ["7".to_owned(), "a,b".to_owned()];
    assert!(
        client
            .delivered(&allowed, reply.audit_id.unwrap(), &ids)
            .await
    );
    let denied = GrantRequest::new(
        &token,
        "sessao-auditoria",
        "opencode/qwen",
        Scope::Profile,
        "perfil_ler",
        "",
    );
    assert_eq!(client.ask(&denied).await.decision, Decision::Deny);

    let rows = b.audit_recent(None).await.unwrap();
    assert_eq!(rows.len(), 2);
    // a mais nova primeiro: o pedido negado, sem nada entregue
    assert_eq!(rows[0].decision, "deny");
    assert_eq!(rows[0].scope, "profile");
    assert_eq!(rows[0].action, "perfil_ler");
    assert!(rows[0].result_ids.is_empty());
    // a leitura permitida: quem, o quê, quando e a lista do que foi entregue
    assert_eq!(rows[1].decision, "allow_session");
    assert_eq!(rows[1].subject, "opencode/qwen");
    assert_eq!(rows[1].scope, "memories");
    assert_eq!(rows[1].action, "memoria_buscar");
    assert_eq!(rows[1].query, "bolo");
    assert_eq!(rows[1].result_ids, ["7", "a_b"], "uma lista, não um texto");
    assert!(rows[1].at.ends_with('Z') && rows[1].at.contains('T'));
    assert!(rows[1].id < rows[0].id);

    // o limite pedido vale (e nunca é zero)
    assert_eq!(b.audit_recent(Some(1)).await.unwrap().len(), 1);
    assert_eq!(b.audit_recent(Some(0)).await.unwrap().len(), 1);

    // nada do que a tela recebe leva o token nem o id da sessão do motor
    let json = serde_json::to_string(&rows).unwrap();
    assert!(!json.contains(&token), "o token apareceu: {json}");
    assert!(!json.contains("sessao-auditoria"), "{json}");
    assert!(!json.to_lowercase().contains("token"), "{json}");
    assert!(json.contains("\"resultIds\":[\"7\",\"a_b\"]"), "{json}");
    b.shutdown().await;
}

/// A auditoria só se lê: nenhum comando registrado a edita ou apaga, e cada comando tem permissão.
#[test]
fn every_command_has_a_permission_and_the_audit_has_only_a_reader() {
    let build = include_str!("../../build.rs");
    let region = build
        .split("const COMMANDS")
        .nth(1)
        .and_then(|rest| rest.split("];").next())
        .expect("a lista de comandos do build.rs");
    let commands: Vec<&str> = region
        .lines()
        .filter_map(|line| line.trim().strip_prefix('"')?.strip_suffix("\","))
        .collect();
    assert!(commands.contains(&"memory_save") && commands.contains(&"audit_recent"));

    let read = |text: &str| -> Vec<String> {
        let capability: serde_json::Value = serde_json::from_str(text).unwrap();
        capability["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p.as_str().map(str::to_owned))
            .collect()
    };
    let main = read(include_str!("../../capabilities/main.json"));
    let tray = read(include_str!("../../capabilities/bandeja.json"));
    for command in &commands {
        let permission = format!("allow-{}", command.replace('_', "-"));
        assert!(
            main.contains(&permission) || tray.contains(&permission),
            "falta {permission}"
        );
    }
    let audit: Vec<_> = commands.iter().filter(|c| c.contains("audit")).collect();
    assert_eq!(audit, [&"audit_recent"], "só existe leitura da auditoria");
    // A janela principal tira o modelo da memória (o botão de ejetar do painel, 10/12) por um
    // comando só dele; carregar, trocar, iniciar e encerrar seguem só da bandeja.
    assert!(main.contains(&"allow-server-unload".to_owned()));
    assert!(!tray.contains(&"allow-server-unload".to_owned()));
    // As ações no servidor (carregar, encerrar, Claude Desktop) são só da janela da bandeja, e ela
    // só lê o servidor e age nele: nada de memória, conversas ou configurações.
    let tray_only = [
        "allow-server-action",
        "allow-server-claude",
        "allow-tray-open",
        "allow-tray-hide",
    ];
    for permission in tray_only {
        assert!(
            !main.contains(&permission.to_owned()),
            "{permission} na janela principal"
        );
        assert!(
            tray.contains(&permission.to_owned()),
            "falta {permission} na bandeja"
        );
    }
    assert!(
        tray.iter().all(|p| p == "core:default"
            || p == "allow-server-snapshot"
            || tray_only.contains(&p.as_str())),
        "a bandeja pediu mais do que precisa: {tray:?}"
    );
    // e nada de permissões genéricas de plugin além do núcleo
    assert!(
        main.iter()
            .chain(&tray)
            .all(|p| p.starts_with("allow-") || p == "core:default")
    );
}

// ---- Agente com concessão encontra o que a tela cadastrou ----------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_with_a_grant_finds_a_memory_made_on_the_screen_and_the_audit_shows_it() {
    let kind = EngineKind::OpenCode;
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
    let b = &h.backend;
    b.start_memory().await.unwrap();

    // cadastrada como a tela faz, pelo mesmo comando
    let saved = b
        .memory_save(draft(
            "Receita de bolo",
            &format!("{SECRET} raspa de limão siciliano"),
            "cozinha",
        ))
        .await
        .unwrap();
    h.mock.set_tool_call(Some(ToolCallScript {
        name_contains: "memoria_buscar".into(),
        arguments: serde_json::json!({ "consulta": "limão" }),
    }));

    let events = Events::default();
    let sink = responding_ui(
        b,
        &events,
        PermissionDecision::Once,
        vec![vec![MemoryScope::Memories]],
    );
    b.chat_send(
        agent_request("tela", kind, "Procure na minha memória a receita de bolo."),
        sink,
    )
    .await
    .unwrap();
    let context = format!("{:?}", events.all());
    assert_eq!(events.error(), None, "{context}");
    assert_eq!(events.done(), Some(DoneReason::Completed), "{context}");
    let results = h.mock.tool_results().join("\n");
    assert!(
        results.contains(SECRET),
        "o agente não achou a memória: {results}"
    );

    // a auditoria mostra a leitura, com o id entregue como lista
    let mut found = None;
    for _ in 0..50 {
        found = b
            .audit_recent(Some(10))
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.action == "memoria_buscar" && !r.result_ids.is_empty());
        if found.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let row = found.expect("a leitura aparece na auditoria com o que foi entregue");
    assert_eq!(row.result_ids, [saved.id.to_string()]);
    assert_eq!(row.scope, "memories");
    assert_eq!(row.decision, "allow_session");
    assert_eq!(row.subject, "opencode/mock-agent");
    assert_eq!(row.query, "limão");
    b.shutdown().await;
}

#[tokio::test]
async fn the_app_chat_sends_the_profile_as_the_first_system_message_when_the_switch_is_on() {
    let h = harness(Scenario::Text, None).await;
    h.backend.profile_set(fact("nome", "Ana")).await.unwrap();
    let send = |id: &'static str| {
        let h = &h;
        async move {
            let events = Events::default();
            let mut req = request(id, RunMode::Chat, "oi");
            req.conversation_id = id.into();
            h.backend.chat_send(req, events.sink()).await.unwrap();
            assert_eq!(events.error(), None);
            h.mock
                .recorded()
                .into_iter()
                .rev()
                .find(|r| r.path == "/v1/chat/completions")
                .unwrap()
                .body
        }
    };
    let body = send("c1").await;
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "system");
    assert!(
        messages[0]["content"]
            .as_str()
            .unwrap()
            .ends_with("- Como chamar: Ana")
    );
    assert_eq!(messages.last().unwrap()["content"], "oi");

    let mut settings = h.backend.settings_get().await.unwrap();
    settings.personalize_chat = false;
    h.backend.settings_save(settings).await.unwrap();
    let body = send("c2").await;
    assert_eq!(body["messages"][0]["role"], "user");
}
