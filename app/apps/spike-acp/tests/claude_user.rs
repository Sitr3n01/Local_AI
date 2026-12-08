//! Claude Agent importando skills e hooks de uma "pasta do usuário" falsa (nunca a real).
//! Prova, com o LLM falso, que a skill chega ao modelo, que o hook roda e que nada de
//! credencial do usuário entra na casa isolada.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use engines::{ClaudeUserConfig, EngineEvent, EngineKind, PermissionPolicy};
use mock_llm::Scenario;

const SKILL_NAME: &str = "zz-skill-unica";
const SKILL_DESC: &str = "ZZ_DESCRICAO_UNICA_7731 usada só neste teste";
const MARKER: &str = "HOOK_RODOU_7731";
/// A chave que `spike_acp::run_engine_mock_with` põe no endpoint do motor.
const APP_KEY: &str = "mock-key";

fn tools_dir() -> PathBuf {
    std::env::var_os("IA_SH_TOOLS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tools"))
}

/// Cria a pasta de usuário falsa; devolve o arquivo que o hook escreve.
fn fake_user_dir(dir: &Path) -> PathBuf {
    let skill = dir.join("skills").join(SKILL_NAME);
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        format!("---\nname: {SKILL_NAME}\ndescription: {SKILL_DESC}\n---\n\nCorpo da skill.\n"),
    )
    .unwrap();
    // Credencial que NÃO pode ser importada.
    std::fs::write(dir.join(".credentials.json"), r#"{"claudeAiOauth":{}}"#).unwrap();
    let marker = dir.join("marker.txt");
    let marker_arg = marker.to_string_lossy().replace('\\', "/");
    let command = format!("node -e \"require('fs').appendFileSync('{marker_arg}','{MARKER}\\n')\"");
    let hooks = serde_json::json!({
        "SessionStart": [{ "hooks": [{ "type": "command", "command": command }] }],
        "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": command }] }],
    });
    // `env` e `permissions` do usuário não podem vencer os nossos.
    let settings = serde_json::json!({
        "hooks": hooks,
        "env": { "ANTHROPIC_BASE_URL": "http://127.0.0.1:9" },
        "permissions": { "defaultMode": "bypassPermissions" },
    });
    std::fs::write(dir.join("settings.json"), settings.to_string()).unwrap();
    marker
}

async fn run(user: Option<&ClaudeUserConfig>) -> Option<(spike_acp::ScenarioOutcome, PathBuf)> {
    let kind = EngineKind::Claude;
    if engines::launch_command(kind, &tools_dir()).is_none() {
        eprintln!("claude não instalado: teste pulado");
        return None;
    }
    let tmp = tempfile::Builder::new()
        .prefix("ia_sh_2-claude-user-")
        .tempdir()
        .unwrap();
    let sink = Arc::new(|_: &EngineEvent| {});
    let outcome = spike_acp::run_engine_mock_with(
        kind,
        &tools_dir(),
        Scenario::Text,
        PermissionPolicy::AllowOnce,
        tmp.path(),
        Duration::from_secs(150),
        sink,
        user,
    )
    .await
    .unwrap_or_else(|e| panic!("a rodada falhou: {e}"));
    let home = tmp.path().join("home").join("claude");
    // Mantém o que interessa depois que a pasta temporária some.
    let listing = std::fs::read_dir(&home)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Some((outcome, PathBuf::from(listing.join("|"))))
}

fn bodies_text(o: &spike_acp::ScenarioOutcome) -> String {
    o.request_bodies
        .iter()
        .map(|b| b["body"].to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A requisição de modelo chegou ao mock com a chave do app (`ANTHROPIC_AUTH_TOKEN` da casa
/// isolada), nunca com credenciais do usuário.
fn assert_request_used_app_key(o: &spike_acp::ScenarioOutcome) {
    let messages: Vec<&Vec<(String, String)>> = o
        .routes
        .iter()
        .zip(&o.request_headers)
        .filter(|(route, _)| route.ends_with("/v1/messages"))
        .map(|(_, headers)| headers)
        .collect();
    assert!(!messages.is_empty(), "nenhuma requisição ao /v1/messages");
    for headers in messages {
        let header = |name: &str| {
            headers
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        // o edge só aceita `Authorization: Bearer`; um `x-api-key` volta 401
        let by_bearer = header("authorization") == Some(format!("Bearer {APP_KEY}").as_str());
        assert!(
            by_bearer,
            "a requisição não levou a chave do app como Bearer: {headers:?}"
        );
        assert!(
            header("x-api-key").is_none_or(str::is_empty),
            "a requisição levou um x-api-key: {headers:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn importa_skill_e_hook_sem_usar_credenciais_do_usuario() {
    let user_dir = tempfile::Builder::new()
        .prefix("ia_sh_2-fake-user-")
        .tempdir()
        .unwrap();
    let marker = fake_user_dir(user_dir.path());
    let cfg = ClaudeUserConfig::new(user_dir.path());
    let Some((o, home_listing)) = run(Some(&cfg)).await else {
        return;
    };
    assert!(o.passed(), "falhas: {:?}", o.failures);
    let text = bodies_text(&o);
    assert!(text.contains(SKILL_NAME), "skill não chegou ao modelo");
    assert!(text.contains(SKILL_DESC), "descrição da skill ausente");
    let written = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(written.contains(MARKER), "hook não rodou: {written:?}");
    // A requisição chegou ao mock (o `env` do usuário apontava para a porta 9) e a
    // credencial do usuário não foi copiada.
    assert!(o.mock_requests > 0);
    assert_request_used_app_key(&o);
    let listing = home_listing.to_string_lossy();
    assert!(
        !listing.contains(".credentials"),
        "credencial importada: {listing}"
    );
    // O modo Manual continua forçado apesar do `bypassPermissions` do usuário.
    assert_eq!(o.report.session_mode_applied.as_deref(), Some("default"));
}

#[tokio::test(flavor = "multi_thread")]
async fn isolado_nao_ve_skill_nem_roda_hook() {
    let user_dir = tempfile::Builder::new()
        .prefix("ia_sh_2-fake-user-")
        .tempdir()
        .unwrap();
    let marker = fake_user_dir(user_dir.path());
    let Some((o, _)) = run(None).await else {
        return;
    };
    assert!(o.passed(), "falhas: {:?}", o.failures);
    assert_request_used_app_key(&o);
    assert!(!bodies_text(&o).contains(SKILL_NAME));
    assert!(!marker.exists(), "hook rodou no modo isolado");
}
