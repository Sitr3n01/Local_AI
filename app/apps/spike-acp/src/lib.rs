//! Cenários de teste dos motores via ACP contra o LLM falso (sem GPU).

use std::path::{Path, PathBuf};
use std::time::Duration;

use engines::{
    ClaudeUserConfig, EngineKind, EventSink, ModelEndpoint, PermissionPolicy, RunReport,
    run_single_prompt,
};
use mock_llm::{MockConfig, RequestWeight, Scenario};

pub struct ScenarioOutcome {
    pub engine: EngineKind,
    pub report: RunReport,
    pub workspace: PathBuf,
    pub file_content: Option<String>,
    pub mock_requests: usize,
    /// Rotas do mock chamadas pelo motor (método + caminho), na ordem.
    pub routes: Vec<String>,
    /// Corpo de cada requisição recebida pelo mock (para diagnóstico).
    pub request_bodies: Vec<serde_json::Value>,
    /// Cabeçalhos de cada requisição recebida pelo mock (nomes em minúsculas), na mesma ordem
    /// de `request_bodies`.
    pub request_headers: Vec<Vec<(String, String)>>,
    /// Peso da primeira requisição com ferramentas (instruções + esquemas).
    pub weight: Option<RequestWeight>,
    pub failures: Vec<String>,
}

impl ScenarioOutcome {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

pub fn prompt_for(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Text => "Responda apenas com a palavra de teste.",
        Scenario::WriteFile => {
            "Crie o arquivo ola.txt no diretório de trabalho com o conteúdo 'olá do IA_SH_2'."
        }
    }
}

/// Roda um cenário completo com um motor: sobe o LLM falso, lança o motor isolado em `base`,
/// manda um prompt e confere o resultado.
pub async fn run_engine_mock(
    kind: EngineKind,
    tools_dir: &Path,
    scenario: Scenario,
    policy: PermissionPolicy,
    base: &Path,
    timeout: Duration,
    on_event: EventSink,
) -> anyhow::Result<ScenarioOutcome> {
    run_engine_mock_with(
        kind, tools_dir, scenario, policy, base, timeout, on_event, None,
    )
    .await
}

/// Como [`run_engine_mock`], com a importação da configuração do usuário no Claude
/// (`None` = isolado por completo).
#[allow(clippy::too_many_arguments)]
pub async fn run_engine_mock_with(
    kind: EngineKind,
    tools_dir: &Path,
    scenario: Scenario,
    policy: PermissionPolicy,
    base: &Path,
    timeout: Duration,
    on_event: EventSink,
    user: Option<&ClaudeUserConfig>,
) -> anyhow::Result<ScenarioOutcome> {
    let workspace = base.join("ws");
    let home = base.join("home");
    std::fs::create_dir_all(&workspace)?;
    std::fs::create_dir_all(&home)?;

    let mock = mock_llm::start(MockConfig {
        workspace: workspace.clone(),
        scenario,
    })
    .await?;
    let endpoint = ModelEndpoint {
        openai_base_url: mock.base_url(),
        anthropic_base_url: mock.root_url(),
        api_key: "mock-key".into(),
        model_id: mock_llm::MODEL_ID.into(),
        // Janela grande de propósito: o Claude escala o orçamento da lista de skills pela janela
        // (`CLAUDE_CODE_MAX_CONTEXT_TOKENS`) e, numa janela de 200k ou menos, corta as descrições.
        context_tokens: 1_048_576,
        output_tokens: 4_096,
        effort: None,
        ..Default::default()
    };
    let command =
        engines::isolated_command_with(kind, tools_dir, &home, &workspace, &endpoint, user)?;

    let result = tokio::time::timeout(
        timeout,
        run_single_prompt(&command, &workspace, prompt_for(scenario), policy, on_event),
    )
    .await;
    let recorded = mock.recorded();
    let routes: Vec<String> = recorded
        .iter()
        .map(|r| format!("{} {}", r.method, r.path))
        .collect();
    let report = match result {
        Err(_) => anyhow::bail!(
            "tempo esgotado após {timeout:?}; rotas chamadas: {}",
            routes.join(", ")
        ),
        Ok(Err(e)) => anyhow::bail!("{e}\nrotas chamadas: {}", routes.join(", ")),
        Ok(Ok(report)) => report,
    };

    let file_content = std::fs::read_to_string(workspace.join(mock_llm::FILE_NAME)).ok();
    let weight = mock_llm::first_agent_weight(&recorded);

    let mut failures = Vec::new();
    // Ao recusar, o Codex encerra o turno como `Cancelled` (espera nova orientação); os
    // outros seguem e terminam em `EndTurn`. As duas coisas são aceitáveis numa recusa.
    let accepted: &[&str] = match policy {
        PermissionPolicy::AllowOnce => &["EndTurn"],
        PermissionPolicy::Reject => &["EndTurn", "Cancelled"],
    };
    if !accepted.contains(&report.stop_reason.as_str()) {
        failures.push(format!(
            "stop_reason = {}, esperado {}",
            report.stop_reason,
            accepted.join(" ou ")
        ));
    }
    match (scenario, policy) {
        (Scenario::Text, _) => {
            if !report.agent_text().contains(mock_llm::TEXT_REPLY) {
                failures.push(format!(
                    "resposta sem {}: {:?}",
                    mock_llm::TEXT_REPLY,
                    report.agent_text()
                ));
            }
        }
        (Scenario::WriteFile, PermissionPolicy::AllowOnce) => {
            if report.permissions.is_empty() {
                failures.push("nenhum pedido de permissão chegou ao cliente".into());
            }
            if file_content.as_deref() != Some(mock_llm::FILE_CONTENT) {
                failures.push(format!(
                    "arquivo esperado não criado: {file_content:?}; resposta: {:?}",
                    report.agent_text()
                ));
            }
        }
        (Scenario::WriteFile, PermissionPolicy::Reject) => {
            if report.permissions.is_empty() {
                failures.push("nenhum pedido de permissão chegou ao cliente".into());
            }
            if file_content.is_some() {
                failures.push("arquivo criado apesar da permissão negada".into());
            }
        }
    }

    Ok(ScenarioOutcome {
        engine: kind,
        report,
        workspace,
        file_content,
        mock_requests: recorded.len(),
        routes,
        request_bodies: recorded
            .iter()
            .map(|r| serde_json::json!({ "method": r.method, "path": r.path, "body": r.body }))
            .collect(),
        request_headers: recorded.iter().map(|r| r.headers.clone()).collect(),
        weight,
        failures,
    })
}
