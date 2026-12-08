//! Os modos de permissão do agente (decisão do dono, 04/12) com os adaptadores reais contra o LLM
//! falso, sem GPU: cada motor abre no modo pedido, e a sessão falha, em vez de seguir num modo mais
//! permissivo, quando o motor não oferece o modo. Motor não instalado = teste pulado.

mod common;

use std::sync::Arc;

use common::{RejectAll, rig_in_mode};
use engines::{AgentSession, EngineKind, ModeUnavailable, PermissionMode};
use mock_llm::Scenario;

async fn opens_in_the_requested_mode(kind: EngineKind) {
    for mode in PermissionMode::ALL {
        let Some(rig) = rig_in_mode(kind, Scenario::Text, mode, |_| {}).await else {
            return;
        };
        let session = rig.start(Arc::new(RejectAll), Vec::new()).await;
        let info = session.info();
        assert_eq!(
            info.session_mode_applied.as_deref(),
            mode.session_mode(kind),
            "{} {mode:?}",
            kind.id()
        );
        if let Some(wanted) = mode.session_mode(kind) {
            // o motor ofereceu o modo (senão a sessão nem abriria)
            let offered = info.session_modes.as_ref().unwrap()["availableModes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["id"] == wanted);
            assert!(offered, "{} {mode:?}: {:?}", kind.id(), info.session_modes);
        }
        session.close().await.unwrap();
    }
}
per_engine!(opens_in_the_requested_mode);

/// O adaptador do Claude esconde `bypassPermissions` quando as configurações do usuário o desligam
/// (`permissions.disableBypassPermissionsMode`): o controle total falha ao abrir, com o erro tipado.
#[tokio::test(flavor = "multi_thread")]
async fn claude_without_bypass_refuses_full_access_instead_of_opening_more_permissive() {
    let kind = EngineKind::Claude;
    let Some(rig) = rig_in_mode(kind, Scenario::Text, PermissionMode::Full, |_| {}).await else {
        return;
    };
    std::fs::write(
        rig.home.join("claude").join("settings.json"),
        r#"{ "permissions": { "defaultMode": "default", "disableBypassPermissionsMode": "disable" } }"#,
    )
    .unwrap();
    let error = match AgentSession::start(rig.config(Arc::new(RejectAll), Vec::new())).await {
        Ok(_) => panic!("o controle total abriu apesar do bypass desligado"),
        Err(error) => error,
    };
    let missing = error
        .downcast_ref::<ModeUnavailable>()
        .unwrap_or_else(|| panic!("o erro não é ModeUnavailable: {error}"));
    assert_eq!(missing.wanted, "bypassPermissions");
    assert!(missing.offered.iter().any(|m| m == "default"));
    assert!(!missing.offered.iter().any(|m| m == "bypassPermissions"));
    assert!(error.to_string().contains("não oferece o modo de sessão"));
}

/// Um modo que o motor não conhece nunca abre numa alternativa (aqui, o Codex sem o `agent`).
#[tokio::test(flavor = "multi_thread")]
async fn codex_refuses_a_mode_it_does_not_offer() {
    let kind = EngineKind::Codex;
    let Some(mut rig) = rig_in_mode(kind, Scenario::Text, PermissionMode::Ask, |_| {}).await else {
        return;
    };
    rig.command.session_mode = Some("modo-que-nao-existe".into());
    let error = match AgentSession::start(rig.config(Arc::new(RejectAll), Vec::new())).await {
        Ok(_) => panic!("a sessão abriu num modo que o motor não oferece"),
        Err(error) => error,
    };
    let missing = error.downcast_ref::<ModeUnavailable>().expect("tipado");
    assert_eq!(missing.wanted, "modo-que-nao-existe");
    // os quatro modos que o app usa existem; o Auto review (`agent`) fica de fora do app
    for mode in PermissionMode::ALL {
        let id = mode.session_mode(kind).unwrap();
        assert!(missing.offered.iter().any(|m| m == id), "{id}");
    }
}
