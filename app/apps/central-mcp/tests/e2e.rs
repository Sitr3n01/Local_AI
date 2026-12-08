//! Ponta a ponta: o binário real falando MCP por stdio, com um app falso do outro lado do pipe.

#![cfg(windows)]

use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use memory::broker::{Broker, Decision, GrantDecider, GrantQuery, SessionRegistry, pipe_path};
use memory::{MemoryStore, NewMemory, Scope};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

const DENIED: &str = "Acesso negado pelo usuário.";
static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct FakeApp {
    decision: Mutex<Decision>,
    seen: Mutex<Vec<GrantQuery>>,
}

impl FakeApp {
    fn new(d: Decision) -> Arc<Self> {
        Arc::new(Self {
            decision: Mutex::new(d),
            seen: Mutex::new(Vec::new()),
        })
    }
    fn set(&self, d: Decision) {
        *self.decision.lock().unwrap() = d;
    }
    fn seen(&self) -> Vec<GrantQuery> {
        self.seen.lock().unwrap().clone()
    }
}

impl GrantDecider for FakeApp {
    async fn decide(&self, q: &GrantQuery) -> Decision {
        self.seen.lock().unwrap().push(q.clone());
        *self.decision.lock().unwrap()
    }
}

struct Env {
    _dir: tempfile::TempDir,
    db: std::path::PathBuf,
    pipe: String,
    registry: SessionRegistry,
    store: Arc<MemoryStore>,
    app: Arc<FakeApp>,
    broker: tokio::task::JoinHandle<std::io::Result<()>>,
}

impl Drop for Env {
    fn drop(&mut self) {
        self.broker.abort();
    }
}

fn setup(decision: Decision) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("memoria.db");
    let store = Arc::new(MemoryStore::open(&db).unwrap());
    store.set_profile("nome", "Ana Segredo").unwrap();
    store
        .add_project("Casa nova", "reforma da cozinha")
        .unwrap();
    store
        .add_memory(&NewMemory {
            title: "Receita de bolo".into(),
            body: "farinha, ovos e açúcar".into(),
            ..NewMemory::default()
        })
        .unwrap();

    let pipe = pipe_path(&format!(
        "ia-sh-e2e-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let registry = SessionRegistry::new();
    let app = FakeApp::new(decision);
    let broker = Broker::bind(
        &pipe,
        registry.clone(),
        Arc::clone(&app),
        Arc::clone(&store),
        Duration::from_secs(5),
    )
    .unwrap();
    Env {
        _dir: dir,
        db,
        pipe,
        registry,
        store,
        app,
        broker: tokio::spawn(broker.run()),
    }
}

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Mcp {
    fn command(env: &Env, session: &str, token: &str, pipe: &str) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_central-mcp"));
        cmd.env("IA_SH_MEMORY_DB", &env.db)
            .env("IA_SH_PIPE", pipe)
            .env("IA_SH_TOKEN", token)
            .env("IA_SH_SESSION", session)
            .env("IA_SH_SUBJECT", "opencode/qwen")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        cmd
    }

    async fn start(cmd: &mut Command) -> Self {
        let mut child = cmd.spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut mcp = Self {
            child,
            stdin,
            stdout,
            next_id: 1,
        };
        let init = mcp
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-11-25",
                    "capabilities": {},
                    "clientInfo": {"name": "teste", "version": "0"}
                }),
            )
            .await;
        assert!(
            init["result"]["capabilities"]["tools"].is_object(),
            "{init}"
        );
        mcp.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await;
        mcp
    }

    async fn send(&mut self, v: Value) {
        let mut line = serde_json::to_vec(&v).unwrap();
        line.push(b'\n');
        self.stdin.write_all(&line).await.unwrap();
        self.stdin.flush().await.unwrap();
    }

    /// Envia um pedido e devolve a resposta com o mesmo id. Todo o stdout precisa ser JSON.
    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        loop {
            let mut line = String::new();
            let n = tokio::time::timeout(Duration::from_secs(20), self.stdout.read_line(&mut line))
                .await
                .expect("tempo esgotado esperando o servidor MCP")
                .unwrap();
            assert!(n > 0, "o servidor MCP fechou o stdout");
            let v: Value = serde_json::from_str(&line)
                .unwrap_or_else(|_| panic!("stdout com algo que não é quadro MCP: {line:?}"));
            if v["id"] == json!(id) {
                return v;
            }
        }
    }

    async fn call(&mut self, tool: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name": tool, "arguments": args}))
            .await
    }

    async fn finish(mut self) {
        drop(self.stdin);
        let _ = tokio::time::timeout(Duration::from_secs(10), self.child.wait()).await;
    }
}

fn text(resp: &Value) -> &str {
    resp["result"]["content"][0]["text"].as_str().unwrap_or("")
}

fn is_error(resp: &Value) -> bool {
    resp["result"]["isError"] == json!(true)
}

#[tokio::test]
async fn lists_the_four_tools_in_portuguese() {
    let env = setup(Decision::AllowOnce);
    let token = env.registry.register("s1");
    let mut mcp = Mcp::start(&mut Mcp::command(&env, "s1", &token, &env.pipe)).await;
    let list = mcp.request("tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "memoria_buscar",
            "memoria_ler",
            "perfil_ler",
            "projetos_listar"
        ]
    );
    assert!(
        tools
            .iter()
            .all(|t| t["description"].as_str().unwrap().contains("autorização"))
    );
    // listar ferramentas não pede nada ao usuário
    assert!(env.app.seen().is_empty());
    mcp.finish().await;
}

#[tokio::test]
async fn allow_returns_data_and_deny_returns_nothing() {
    let env = setup(Decision::AllowOnce);
    let token = env.registry.register("s1");
    let mut mcp = Mcp::start(&mut Mcp::command(&env, "s1", &token, &env.pipe)).await;

    // permitido
    let r = mcp.call("perfil_ler", json!({})).await;
    assert!(!is_error(&r), "{r}");
    assert!(text(&r).contains("Ana Segredo"));
    let r = mcp.call("projetos_listar", json!({})).await;
    assert!(text(&r).contains("Casa nova"));
    let r = mcp
        .call("memoria_buscar", json!({"consulta": "acucar"}))
        .await;
    assert!(!is_error(&r), "{r}");
    assert!(text(&r).contains("Receita de bolo"));
    let r = mcp.call("memoria_ler", json!({"id": 1})).await;
    assert!(text(&r).contains("farinha"));
    let r = mcp.call("memoria_ler", json!({"id": 999})).await;
    assert!(is_error(&r));

    // negado: erro de ferramenta, texto exato, nenhum dado no quadro inteiro
    env.app.set(Decision::Deny);
    for (tool, args) in [
        ("perfil_ler", json!({})),
        ("projetos_listar", json!({})),
        ("memoria_buscar", json!({"consulta": "bolo"})),
        ("memoria_ler", json!({"id": 1})),
    ] {
        let r = mcp.call(tool, args).await;
        assert!(is_error(&r), "{tool}: {r}");
        assert_eq!(text(&r), DENIED, "{tool}");
        let raw = r.to_string();
        for secret in ["Ana Segredo", "Casa nova", "bolo", "farinha"] {
            assert!(!raw.contains(secret), "{tool} vazou {secret}: {raw}");
        }
    }

    // o app viu os escopos certos, com sessão e sujeito
    let seen = env.app.seen();
    let scopes: Vec<Scope> = seen.iter().map(|q| q.scope).collect();
    assert_eq!(
        scopes,
        [
            Scope::Profile,
            Scope::Projects,
            Scope::Memories,
            Scope::Memories,
            Scope::Memories,
            Scope::Profile,
            Scope::Projects,
            Scope::Memories,
            Scope::Memories
        ]
    );
    assert!(
        seen.iter()
            .all(|q| q.session_id == "s1" && q.subject == "opencode/qwen")
    );
    assert_eq!(seen[2].action, "memoria_buscar");
    assert_eq!(seen[2].query, "acucar");
    assert_eq!(seen[3].query, "1");

    // e tudo foi auditado
    let audit = env.store.audit_recent(50).unwrap();
    assert_eq!(audit.len(), 9);
    assert_eq!(audit.iter().filter(|a| a.decision == "deny").count(), 4);
    assert_eq!(
        audit.iter().filter(|a| a.decision == "allow_once").count(),
        5
    );
    mcp.finish().await;
}

#[tokio::test]
async fn wrong_token_is_denied_without_asking_the_user() {
    let env = setup(Decision::AllowOnce);
    let _real = env.registry.register("s1");
    let mut mcp = Mcp::start(&mut Mcp::command(&env, "s1", "token-errado", &env.pipe)).await;
    let r = mcp.call("perfil_ler", json!({})).await;
    assert!(is_error(&r));
    assert_eq!(text(&r), DENIED);
    assert!(env.app.seen().is_empty());
    assert_eq!(
        env.store.audit_recent(5).unwrap()[0].decision,
        "deny_bad_token"
    );
    mcp.finish().await;
}

#[tokio::test]
async fn revoked_session_is_denied() {
    let env = setup(Decision::AllowSession);
    let token = env.registry.register("s1");
    let mut mcp = Mcp::start(&mut Mcp::command(&env, "s1", &token, &env.pipe)).await;
    assert!(!is_error(&mcp.call("perfil_ler", json!({})).await));
    // segunda chamada vem do cache da sessão
    assert!(!is_error(&mcp.call("perfil_ler", json!({})).await));
    assert_eq!(env.app.seen().len(), 1);
    env.registry.revoke("s1");
    let r = mcp.call("perfil_ler", json!({})).await;
    assert!(is_error(&r));
    assert_eq!(text(&r), DENIED);
    mcp.finish().await;
}

#[tokio::test]
async fn missing_app_pipe_is_denied() {
    let env = setup(Decision::AllowOnce);
    let token = env.registry.register("s1");
    let dead = pipe_path("ia-sh-e2e-nao-existe");
    let mut mcp = Mcp::start(&mut Mcp::command(&env, "s1", &token, &dead)).await;
    let r = mcp
        .call("memoria_buscar", json!({"consulta": "bolo"}))
        .await;
    assert!(is_error(&r));
    assert_eq!(text(&r), DENIED);
    mcp.finish().await;
}

#[tokio::test]
async fn refuses_to_start_without_config() {
    let env = setup(Decision::AllowOnce);
    let mut cmd = Mcp::command(&env, "s1", "t", &env.pipe);
    cmd.env_remove("IA_SH_TOKEN");
    let out = cmd.output().await.unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty(), "nada no stdout além de quadros MCP");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("IA_SH_TOKEN"), "{err}");
}

#[tokio::test]
async fn refuses_to_start_when_database_is_missing() {
    let env = setup(Decision::AllowOnce);
    let mut cmd = Mcp::command(&env, "s1", "t", &env.pipe);
    cmd.env("IA_SH_MEMORY_DB", env.db.with_file_name("nao-existe.db"));
    let out = cmd.output().await.unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("banco de memória"));
}
