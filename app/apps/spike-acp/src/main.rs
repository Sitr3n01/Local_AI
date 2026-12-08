//! spike-acp: dirige o OpenCode via ACP contra o LLM falso e mostra o que aconteceu.
//!
//! Exemplos:
//!   cargo run -p spike-acp -- --scenario write
//!   cargo run -p spike-acp -- --scenario write --policy reject
//!   cargo run -p spike-acp -- --scenario text --keep

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, ValueEnum};
use engines::{EngineEvent, EngineKind, PermissionPolicy};
use mock_llm::Scenario;

#[derive(Clone, Copy, ValueEnum)]
enum ScenarioArg {
    Text,
    Write,
}

#[derive(Clone, Copy, ValueEnum)]
enum PolicyArg {
    Allow,
    Reject,
}

#[derive(Parser)]
#[command(about = "Teste dos motores via ACP com um LLM falso (sem GPU)")]
struct Cli {
    /// Motor: opencode, claude, codex ou hermes.
    #[arg(long, default_value = "opencode")]
    engine: String,
    #[arg(long, value_enum, default_value = "write")]
    scenario: ScenarioArg,
    #[arg(long, value_enum, default_value = "allow")]
    policy: PolicyArg,
    /// Caminho do opencode.exe (padrão: IA_SH_OPENCODE, PATH ou o pacote global do npm).
    #[arg(long)]
    opencode: Option<PathBuf>,
    /// Mantém a pasta temporária (workspace e casa isolada) para inspeção.
    #[arg(long)]
    keep: bool,
    /// Grava os corpos das requisições recebidas pelo mock neste arquivo JSONL.
    #[arg(long)]
    dump_requests: Option<PathBuf>,
    #[arg(long, default_value_t = 180)]
    timeout_secs: u64,
    /// Claude: importa skills e hooks de uma pasta `.claude` (padrão: nada, isolado).
    /// Use `--user-config <pasta>`; com `--user-config default`, usa %USERPROFILE%\.claude
    /// (CUIDADO: os hooks reais do usuário vão rodar).
    #[arg(long)]
    user_config: Option<String>,
    /// Com `--user-config`: não importa as skills.
    #[arg(long)]
    no_skills: bool,
    /// Com `--user-config`: não importa os hooks.
    #[arg(long)]
    no_hooks: bool,
    /// Com `--user-config`: importa também o CLAUDE.md do usuário.
    #[arg(long)]
    claude_md: bool,
    /// Só sonda o motor com `initialize` (opencode, claude, codex, hermes ou all) e sai.
    #[arg(long)]
    probe: Option<String>,
}

/// Pasta dos adaptadores Node: `<repo>/.tools`, ou IA_SH_TOOLS.
fn tools_dir() -> PathBuf {
    std::env::var_os("IA_SH_TOOLS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tools"))
}

async fn probe(target: &str, timeout: Duration) -> anyhow::Result<bool> {
    let kinds: Vec<EngineKind> = if target == "all" {
        EngineKind::ALL.to_vec()
    } else {
        vec![
            EngineKind::parse(target)
                .ok_or_else(|| anyhow::anyhow!("motor desconhecido: {target}"))?,
        ]
    };
    let mut all_ok = true;
    let mut results = serde_json::Map::new();
    for kind in kinds {
        if !kind.enabled() {
            results.insert(
                kind.id().into(),
                serde_json::json!({
                    "desativado": kind.disabled_reason(),
                    "reativar_com": format!("{}=1", kind.enable_var()),
                }),
            );
            continue;
        }
        let value = match engines::launch_command(kind, &tools_dir()) {
            None => serde_json::json!({ "ok": false, "erro": "não instalado" }),
            Some(cmd) => match tokio::time::timeout(timeout, engines::probe_initialize(&cmd)).await
            {
                Ok(Ok(init)) => serde_json::json!({
                    "ok": true,
                    "agente": init.get("agentInfo"),
                    "protocolo": init.get("protocolVersion"),
                    "capacidades": init.get("agentCapabilities"),
                    "autenticacao": init.get("authMethods"),
                }),
                Ok(Err(e)) => serde_json::json!({ "ok": false, "erro": e.to_string() }),
                Err(_) => {
                    serde_json::json!({ "ok": false, "erro": format!("tempo esgotado após {timeout:?}") })
                }
            },
        };
        all_ok &= value["ok"].as_bool().unwrap_or(false);
        results.insert(kind.id().into(), value);
    }
    println!("{}", serde_json::to_string_pretty(&results)?);
    Ok(all_ok)
}

fn describe(event: &EngineEvent) -> String {
    if let Some(text) = event.text() {
        return text.replace('\n', " ");
    }
    for key in ["title", "status"] {
        if let Some(v) = event.payload.get(key).and_then(|v| v.as_str()) {
            return format!("{key}={v}");
        }
    }
    String::new()
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if let Some(target) = cli.probe.as_deref() {
        let ok = probe(target, Duration::from_secs(cli.timeout_secs.min(90))).await?;
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Some(path) = &cli.opencode {
        // SAFETY: ainda não há outras threads lendo o ambiente neste ponto.
        unsafe { std::env::set_var("IA_SH_OPENCODE", path) };
    }
    let kind = EngineKind::parse(&cli.engine)
        .ok_or_else(|| anyhow::anyhow!("motor desconhecido: {}", cli.engine))?;
    let scenario = match cli.scenario {
        ScenarioArg::Text => Scenario::Text,
        ScenarioArg::Write => Scenario::WriteFile,
    };
    let policy = match cli.policy {
        PolicyArg::Allow => PermissionPolicy::AllowOnce,
        PolicyArg::Reject => PermissionPolicy::Reject,
    };
    let tmp = tempfile::Builder::new()
        .prefix("ia_sh_2-spike-")
        .tempdir()?;
    eprintln!("motor: {}", kind.id());
    eprintln!("pasta: {}", tmp.path().display());

    let sink = Arc::new(|e: &EngineEvent| {
        let text = describe(e);
        if e.kind != "agent_message_chunk" || !text.is_empty() {
            eprintln!("[{:>6} ms] {:<24} {}", e.at_ms, e.kind, text);
        }
    });
    let user = match cli.user_config.as_deref() {
        None => None,
        Some(dir) => {
            let source = if dir == "default" {
                engines::ClaudeUserConfig::default_source_dir()
                    .ok_or_else(|| anyhow::anyhow!("perfil do usuário desconhecido"))?
            } else {
                PathBuf::from(dir)
            };
            let mut cfg = engines::ClaudeUserConfig::new(source);
            cfg.skills = !cli.no_skills;
            cfg.hooks = !cli.no_hooks;
            cfg.claude_md = cli.claude_md;
            eprintln!("importando de {}: {cfg:?}", cfg.source_dir.display());
            Some(cfg)
        }
    };
    let outcome = spike_acp::run_engine_mock_with(
        kind,
        &tools_dir(),
        scenario,
        policy,
        tmp.path(),
        Duration::from_secs(cli.timeout_secs),
        sink,
        user.as_ref(),
    )
    .await?;

    let r = &outcome.report;
    let mut event_counts = std::collections::BTreeMap::<String, usize>::new();
    for e in &r.events {
        *event_counts.entry(e.kind.clone()).or_default() += 1;
    }
    let summary = serde_json::json!({
        "passou": outcome.passed(),
        "falhas": outcome.failures,
        "agente": r.agent_info,
        "stop_reason": r.stop_reason,
        "modo_aplicado": r.session_mode_applied,
        "modo_inicial": r.session_modes.as_ref().and_then(|m| m.get("currentModeId")).cloned(),
        "tempo_ms": r.elapsed_ms,
        "eventos": r.events.len(),
        "tool_calls": r.count("tool_call"),
        "permissoes": r.permissions.iter().map(|p| serde_json::json!({
            "titulo": p.title, "opcoes": p.options, "escolhida": p.chosen
        })).collect::<Vec<_>>(),
        "resposta": r.agent_text(),
        "arquivo": outcome.file_content,
        "requisicoes_ao_llm": outcome.mock_requests,
        "rotas": outcome.routes,
        "eventos_por_tipo": event_counts,
        "peso_da_requisicao": outcome.weight.as_ref().map(|w| serde_json::json!({
            "chars_sistema": w.system_chars,
            "ferramentas": w.tool_count,
            "chars_esquemas": w.tool_schema_chars,
            "tokens_aprox": w.approx_tokens(),
        })),
    });
    println!("{}", serde_json::to_string_pretty(&summary)?);
    if let Some(path) = &cli.dump_requests {
        let lines: Vec<String> = outcome
            .request_bodies
            .iter()
            .map(|b| b.to_string())
            .collect();
        std::fs::write(path, lines.join("\n"))?;
        eprintln!("requisições gravadas em {}", path.display());
    }
    if cli.keep {
        let kept = tmp.keep();
        eprintln!("pasta mantida: {}", kept.display());
    }
    if !outcome.passed() {
        std::process::exit(1);
    }
    Ok(())
}
