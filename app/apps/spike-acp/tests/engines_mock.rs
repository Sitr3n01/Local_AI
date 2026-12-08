//! Testes de ponta a ponta: cada motor real via ACP contra o LLM falso (sem GPU).
//! Um motor não instalado faz o teste pular, com aviso.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use engines::{EngineEvent, EngineKind, PermissionPolicy};
use mock_llm::Scenario;

fn tools_dir() -> PathBuf {
    std::env::var_os("IA_SH_TOOLS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tools"))
}

async fn run(
    kind: EngineKind,
    scenario: Scenario,
    policy: PermissionPolicy,
) -> Option<spike_acp::ScenarioOutcome> {
    if !kind.enabled() {
        eprintln!(
            "{} desativado ({}): teste pulado; reative com {}=1",
            kind.id(),
            kind.disabled_reason().unwrap_or(""),
            kind.enable_var()
        );
        return None;
    }
    if engines::launch_command(kind, &tools_dir()).is_none() {
        eprintln!("{} não instalado: teste pulado", kind.id());
        return None;
    }
    let tmp = tempfile::Builder::new()
        .prefix("ia_sh_2-test-")
        .tempdir()
        .unwrap();
    let sink = Arc::new(|_: &EngineEvent| {});
    let outcome = spike_acp::run_engine_mock(
        kind,
        &tools_dir(),
        scenario,
        policy,
        tmp.path(),
        Duration::from_secs(150),
        sink,
    )
    .await
    .unwrap_or_else(|e| panic!("{}: a rodada falhou: {e}", kind.id()));
    Some(outcome)
}

async fn check_text(kind: EngineKind) {
    let Some(o) = run(kind, Scenario::Text, PermissionPolicy::AllowOnce).await else {
        return;
    };
    assert!(o.passed(), "{}: falhas: {:?}", kind.id(), o.failures);
    let w = o.weight.expect("o motor deveria mandar ferramentas");
    assert!(w.tool_count > 0, "{}: nenhuma ferramenta", kind.id());
}

async fn check_write(kind: EngineKind, policy: PermissionPolicy) {
    let Some(o) = run(kind, Scenario::WriteFile, policy).await else {
        return;
    };
    assert!(o.passed(), "{}: falhas: {:?}", kind.id(), o.failures);
    assert!(
        !o.report.permissions.is_empty(),
        "{}: sem pedido de permissão",
        kind.id()
    );
}

macro_rules! engine_tests {
    ($module:ident, $kind:expr) => {
        mod $module {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn responde_texto() {
                check_text($kind).await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn pede_permissao_e_escreve_quando_aprovado() {
                check_write($kind, PermissionPolicy::AllowOnce).await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn nao_escreve_quando_negado() {
                check_write($kind, PermissionPolicy::Reject).await;
            }
        }
    };
}

engine_tests!(opencode, EngineKind::OpenCode);
engine_tests!(claude, EngineKind::Claude);
engine_tests!(codex, EngineKind::Codex);

/// Hermes: desativado por padrão (ver `EngineKind::disabled_reason`); estes testes só rodam
/// com `IA_SH_ENABLE_HERMES=1`.
mod hermes {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn responde_texto() {
        check_text(EngineKind::Hermes).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn nao_escreve_quando_negado() {
        check_write(EngineKind::Hermes, PermissionPolicy::Reject).await;
    }

    /// Problema aberto: no Windows, depois da aprovação, o Hermes trava ao criar o ambiente
    /// local da ferramenta de arquivo (`tools/environments/local.py`, sessão de bash).
    /// Veja docs/RESULTADOS-SPIKE-02.md.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "Hermes trava no Windows ao executar a escrita aprovada (problema aberto)"]
    async fn pede_permissao_e_escreve_quando_aprovado() {
        check_write(EngineKind::Hermes, PermissionPolicy::AllowOnce).await;
    }
}
