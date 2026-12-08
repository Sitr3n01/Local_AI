//! A ponte MCP da memória (`central-mcp`) ponta a ponta: cada motor real recebe o servidor em
//! `session/new`, o LLM falso manda chamar `memoria_buscar`, a ponte pergunta ao corretor de
//! concessões (aqui, um decisor falso do outro lado do pipe) e o resultado volta ao modelo.
//!
//! Precisa do binário `central-mcp` (`cargo build -p central-mcp`); sem ele, os testes pulam.

#![cfg(windows)]

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{AllowAll, prompt, rig};
use engines::{EngineKind, McpStdioServer};
use memory::broker::{Broker, Decision, GrantDecider, GrantQuery, SessionRegistry, pipe_path};
use memory::{MemoryStore, NewMemory};
use mock_llm::{Scenario, ToolCallScript};
use serde_json::json;

const SERVER_NAME: &str = "central";
const SECRET: &str = "CODIGO_ZQX7731";
const DENIED: &str = "Acesso negado pelo usuário.";
/// As descrições que o `central-mcp` anuncia (com acento). Elas precisam chegar intactas ao modelo.
const TOOL_DESCRIPTIONS: [(&str, &str); 4] = [
    (
        "perfil_ler",
        "Lê o perfil do usuário: fatos pessoais em pares chave/valor. Exige autorização do usuário.",
    ),
    (
        "projetos_listar",
        "Lista os projetos do usuário com nome e resumo. Exige autorização do usuário.",
    ),
    (
        "memoria_buscar",
        "Busca nas memórias do usuário e devolve títulos e trechos curtos; use memoria_ler para ler uma inteira. Exige autorização do usuário.",
    ),
    (
        "memoria_ler",
        "Lê uma memória do usuário pelo id (texto longo pode vir cortado). Exige autorização do usuário.",
    ),
];
static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct FakeApp {
    decision: Decision,
    seen: Mutex<Vec<GrantQuery>>,
}

impl GrantDecider for FakeApp {
    async fn decide(&self, query: &GrantQuery) -> Decision {
        self.seen.lock().unwrap().push(query.clone());
        self.decision
    }
}

/// O binário da ponte, ao lado dos testes (`target/<perfil>/central-mcp.exe`).
fn central_mcp_binary() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("IA_SH_CENTRAL_MCP").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let exe = std::env::current_exe().ok()?;
    let candidate = exe.parent()?.parent()?.join("central-mcp.exe");
    candidate.is_file().then_some(candidate)
}

/// As ferramentas da ponte e suas descrições, como o motor as mandou ao modelo
/// (`tools[].description`, em qualquer um dos três formatos).
fn bridge_descriptions(body: &serde_json::Value) -> Vec<(String, String)> {
    use serde_json::Value;
    fn walk(v: &Value, out: &mut Vec<(String, String)>) {
        match v {
            Value::Object(map) => {
                if let (Some(Value::String(n)), Some(Value::String(d))) =
                    (map.get("name"), map.get("description"))
                {
                    out.push((n.clone(), d.clone()));
                }
                map.values().for_each(|x| walk(x, out));
            }
            Value::Array(items) => items.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Some(tools) = body.get("tools") {
        walk(tools, &mut out);
    }
    out.retain(|(n, _)| {
        ["perfil_ler", "projetos_listar", "memoria_"]
            .iter()
            .any(|t| n.contains(t))
    });
    out
}

async fn bridge(kind: EngineKind, decision: Decision) {
    let Some(binary) = central_mcp_binary() else {
        eprintln!("central-mcp.exe não encontrado (cargo build -p central-mcp): teste pulado");
        return;
    };
    let Some(rig) = rig(kind, Scenario::Text).await else {
        return;
    };

    // Banco com uma memória de texto único (o segredo só sai do banco com a licença).
    let dir = tempfile::Builder::new()
        .prefix("ia_sh_2-memoria-")
        .tempdir()
        .unwrap();
    let db = dir.path().join("memoria.db");
    let store = Arc::new(MemoryStore::open(&db).unwrap());
    store
        .add_memory(&NewMemory {
            title: "Receita de bolo".into(),
            body: format!("{SECRET} raspa de limão siciliano"),
            ..NewMemory::default()
        })
        .unwrap();

    let pipe = pipe_path(&format!(
        "ia-sh-bridge-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let registry = SessionRegistry::new();
    let app_session = format!("sessao-{}", kind.id());
    let token = registry.register(&app_session);
    let app = Arc::new(FakeApp {
        decision,
        seen: Mutex::new(Vec::new()),
    });
    let broker = Broker::bind(
        &pipe,
        registry,
        Arc::clone(&app),
        Arc::clone(&store),
        Duration::from_secs(10),
    )
    .unwrap();
    let broker = tokio::spawn(broker.run());

    // A busca usa uma palavra do corpo que não é o segredo: o segredo só aparece se o banco for lido.
    rig.mock.set_tool_call(Some(ToolCallScript {
        name_contains: "memoria_buscar".into(),
        arguments: json!({ "consulta": "limão" }),
    }));
    let server = McpStdioServer {
        name: SERVER_NAME.into(),
        command: binary,
        args: Vec::new(),
        env: vec![
            ("IA_SH_MEMORY_DB".into(), db.to_string_lossy().into_owned()),
            ("IA_SH_PIPE".into(), pipe.clone()),
            ("IA_SH_TOKEN".into(), token),
            ("IA_SH_SESSION".into(), app_session.clone()),
            ("IA_SH_SUBJECT".into(), format!("{}/mock", kind.id())),
        ],
    };
    let tool_decider = AllowAll::new();
    let session = rig.start(tool_decider.clone(), vec![server]).await;
    let stop = prompt(
        &session,
        kind,
        "Procure na minha memória a receita de bolo.",
    )
    .await;

    let results = rig.mock.tool_results();
    // O Claude Code adia as ferramentas MCP: elas só aparecem depois do `ToolSearch`.
    let tools_offered: Vec<String> = rig
        .agent_requests()
        .iter()
        .flat_map(|r| mock_llm::tools_of(r.wire.unwrap(), &r.body))
        .map(|t| t.qualified_name())
        .collect();
    let context = format!(
        "{}: stop={stop}; ferramentas: {tools_offered:?}; resultados: {results:?}; \
         texto: {:?}; pedidos de permissão: {:?}",
        kind.id(),
        rig.agent_text(),
        tool_decider
            .seen
            .lock()
            .unwrap()
            .iter()
            .map(|p| p.title.clone())
            .collect::<Vec<_>>()
    );
    eprintln!(
        "{}: ferramenta MCP oferecida como {:?}; pedidos de permissão do motor: {:?}",
        kind.id(),
        tools_offered
            .iter()
            .filter(|n| n.contains("memoria_buscar"))
            .collect::<Vec<_>>(),
        tool_decider
            .seen
            .lock()
            .unwrap()
            .iter()
            .map(|p| (&p.title, &p.kind))
            .collect::<Vec<_>>()
    );
    assert!(
        tools_offered.iter().any(|n| n.contains("memoria_buscar")),
        "o motor não ofereceu a ferramenta MCP: {context}"
    );
    // A11: as descrições (com acento) chegam intactas ao modelo, em qualquer formato de pedido.
    let mut described = std::collections::BTreeMap::new();
    for r in rig.agent_requests() {
        for (name, description) in bridge_descriptions(&r.body) {
            described.insert(name, description);
        }
    }
    for (name, description) in &described {
        let (_, expected) = TOOL_DESCRIPTIONS
            .iter()
            .find(|(tool, _)| name.ends_with(tool))
            .unwrap_or_else(|| panic!("ferramenta inesperada {name}: {context}"));
        assert_eq!(
            description,
            expected,
            "{}: a descrição de {name} chegou diferente (mojibake?): {context}",
            kind.id()
        );
    }
    // O Claude Code adia as ferramentas MCP e só descreve a que o modelo pediu; os outros descrevem todas.
    let wanted = if kind == EngineKind::Claude { 1 } else { 4 };
    assert!(
        described.len() >= wanted,
        "{}: faltam descrições (vieram {:?}): {context}",
        kind.id(),
        described.keys().collect::<Vec<_>>()
    );
    let everything: String = rig
        .mock
        .recorded()
        .iter()
        .map(|r| r.body.to_string())
        .collect();
    let joined = results.join("\n");
    match decision {
        Decision::Deny => {
            assert!(joined.contains(DENIED), "sem o aviso de negado: {context}");
            assert!(
                !everything.contains(SECRET),
                "o segredo vazou apesar da negativa: {context}"
            );
        }
        _ => {
            assert!(joined.contains(SECRET), "o segredo não chegou: {context}");
            assert!(!joined.contains(DENIED), "{context}");
        }
    }
    assert!(
        rig.agent_text().contains(mock_llm::FINAL_REPLY),
        "o turno não terminou com a resposta final: {context}"
    );

    // O corretor viu o pedido certo, com a identidade certa.
    let asked = app.seen.lock().unwrap().clone();
    assert_eq!(asked.len(), 1, "{context}; pedidos ao corretor: {asked:?}");
    assert_eq!(asked[0].action, "memoria_buscar");
    assert_eq!(asked[0].session_id, app_session);
    assert_eq!(asked[0].subject, format!("{}/mock", kind.id()));

    // A14: a auditoria registra o que foi entregue (e nada, quando negado).
    let mut rows = Vec::new();
    for _ in 0..50 {
        rows = store.audit_recent(20).unwrap();
        let settled = match decision {
            Decision::Deny => rows.iter().any(|r| r.decision == "deny"),
            _ => rows
                .iter()
                .any(|r| r.decision == "allow_once" && !r.result_ids.is_empty()),
        };
        if settled {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let audit: Vec<_> = rows
        .iter()
        .map(|r| (r.decision.as_str(), r.result_ids.as_str()))
        .collect();
    match decision {
        Decision::Deny => assert_eq!(audit, [("deny", "")], "{context}"),
        // a única memória do banco tem o id 1
        _ => assert_eq!(audit, [("allow_once", "1")], "{context}"),
    }

    session.close().await.unwrap();
    broker.abort();
}

async fn bridge_allow(kind: EngineKind) {
    bridge(kind, Decision::AllowOnce).await;
}

async fn bridge_deny(kind: EngineKind) {
    bridge(kind, Decision::Deny).await;
}

per_engine!(bridge_allow);
per_engine!(bridge_deny);
