//! Lançamento isolado dos quatro motores, apontados para um endpoint de modelo.
//!
//! Cada motor recebe uma "casa" própria dentro de `home`, de modo que nenhum lê a
//! configuração, as credenciais, as skills ou os hooks do usuário:
//! - OpenCode: `XDG_*` + `OPENCODE_CONFIG_CONTENT` (ver [`crate::opencode`]);
//! - Claude Agent: `CLAUDE_CONFIG_DIR` + `ANTHROPIC_BASE_URL` / `ANTHROPIC_AUTH_TOKEN` (o edge só
//!   aceita `Authorization: Bearer`; a `ANTHROPIC_API_KEY` viraria `x-api-key` e um 401);
//! - Codex: `CODEX_HOME` com um `config.toml` de provedor próprio (Responses API);
//! - Hermes: `HERMES_HOME` com um `config.yaml` de provedor `custom`.

use std::path::Path;

use anyhow::Context;

use crate::acp::AcpCommand;
use crate::catalog::{EngineKind, launch_command};
use crate::claude_user::{self, ClaudeUserConfig};
use crate::codex_catalog::{CODEX_CATALOG_FILE, codex_model_catalog_json};
use crate::opencode::{self, ProviderModel};
use crate::permission::PermissionMode;

/// Para onde o motor manda as chamadas de modelo.
#[derive(Clone, Debug, Default)]
pub struct ModelEndpoint {
    /// URL OpenAI-compatível terminada em `/v1` (OpenCode, Codex, Hermes).
    pub openai_base_url: String,
    /// URL raiz para o formato Anthropic (o SDK acrescenta `/v1/messages`).
    pub anthropic_base_url: String,
    pub api_key: String,
    pub model_id: String,
    pub context_tokens: u64,
    pub output_tokens: u64,
    /// Esforço de raciocínio (`low`, `medium` ou `high`). `None` não manda nada.
    pub effort: Option<String>,
    /// Cabeçalhos extras em toda chamada de modelo (`X-CIA-Context`, `X-CIA-Sampling`).
    /// Veja `docs/CONTRATO-PERFIS.md`. Os valores nunca vão para log.
    pub extra_headers: Vec<(String, String)>,
    /// Onde o motor deve compactar o histórico (o `compact_threshold_tokens` do degrau).
    pub compact_tokens: Option<u64>,
    /// Orçamento de raciocínio para motores que o aceitam (Claude: `MAX_THINKING_TOKENS`).
    /// `Some(0)` desliga o raciocínio; `None` não manda nada.
    pub thinking_budget: Option<u64>,
}

/// `settings.json` do Claude isolado: modo de permissão Manual ("sempre perguntar"). O modo da
/// sessão (`PermissionMode`) vem por cima, no `session/set_mode`.
pub const CLAUDE_SETTINGS: &str = r#"{ "permissions": { "defaultMode": "default" } }"#;

/// Nome da variável que leva a chave do modelo para o Codex.
pub const CODEX_KEY_ENV: &str = "IA_SH_MODEL_KEY";
pub const CODEX_PROVIDER_ID: &str = "ia-sh-2";

/// Cabeçalho que o edge usa para saber quem está chamando (o mesmo do `edge-client`).
pub const CLIENT_HEADER: &str = "X-CIA-Client";
/// Rótulo do app nesse cabeçalho (o `clientCentralApp` que o servidor conhece).
pub const CLIENT_LABEL: &str = "ia-sh";

/// Nome do cabeçalho de amostragem. O valor nunca vai para log (veja [`crate::acp::redact`]).
pub const SAMPLING_HEADER: &str = "X-CIA-Sampling";

/// Um nome de cabeçalho HTTP válido (`token` da RFC 9110).
fn valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// Um valor seguro de embutir numa linha de env ou numa string TOML: só ASCII visível,
/// espaço e tabulação (nada de quebra de linha).
fn valid_header_value(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b == b'\t' || (0x20..0x7f).contains(&b))
}

/// Confere os cabeçalhos extras do endpoint. O erro cita só o nome, nunca o valor.
pub fn validate_headers(endpoint: &ModelEndpoint) -> anyhow::Result<()> {
    for (name, value) in &endpoint.extra_headers {
        if !valid_header_name(name) {
            anyhow::bail!("nome de cabeçalho inválido: {name:?}");
        }
        if !valid_header_value(value) {
            anyhow::bail!(
                "o cabeçalho {name} tem um valor inválido (só ASCII visível, em uma linha)"
            );
        }
    }
    Ok(())
}

/// Todos os cabeçalhos que o motor manda em cada chamada de modelo: o rótulo do app
/// (`X-CIA-Client`, que o app fixa) e depois os `extra_headers`. Os inválidos e as repetições
/// do rótulo são descartados (o [`validate_headers`] recusa os inválidos antes).
pub fn model_headers(endpoint: &ModelEndpoint) -> Vec<(String, String)> {
    let mut headers = vec![(CLIENT_HEADER.to_owned(), CLIENT_LABEL.to_owned())];
    for (name, value) in &endpoint.extra_headers {
        if valid_header_name(name)
            && valid_header_value(value)
            && !name.eq_ignore_ascii_case(CLIENT_HEADER)
        {
            headers.push((name.clone(), value.clone()));
        }
    }
    headers
}

/// Escapa uma string TOML básica (a que vai entre aspas duplas).
fn toml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// A tabela inline TOML do `http_headers` do provedor do Codex.
fn toml_http_headers(headers: &[(String, String)]) -> String {
    let pairs: Vec<String> = headers
        .iter()
        .map(|(k, v)| format!("\"{}\" = \"{}\"", toml_escape(k), toml_escape(v)))
        .collect();
    format!("{{ {} }}", pairs.join(", "))
}

/// Piso do `CLAUDE_CODE_AUTO_COMPACT_WINDOW` (abaixo dele o Claude usa 100k).
const CLAUDE_COMPACT_WINDOW_FLOOR: u64 = 100_000;
/// Folga fixa que o Claude subtrai da janela antes de disparar a compactação.
const CLAUDE_COMPACT_BUFFER: u64 = 13_000;
/// Teto da reserva de saída que o Claude subtrai da janela.
const CLAUDE_OUTPUT_RESERVE_MAX: u64 = 20_000;

/// Valor de `CLAUDE_CODE_AUTO_COMPACT_WINDOW` que faz o Claude compactar em `compact` tokens.
///
/// A variável é um tamanho de janela, não um limiar: o Claude dispara a compactação em
/// `janela - min(saída, 20000) - 13000`, com a janela limitada ao piso de 100k e à janela do
/// modelo. Por isso o valor é `compact + reserva de saída + 13000`. Devolve `None` quando a
/// variável não teria efeito (valor abaixo do piso, ou na janela do modelo ou além dela):
/// nesses degraus a janela do modelo (`CLAUDE_CODE_MAX_CONTEXT_TOKENS`) é quem manda.
pub fn claude_compact_window(compact: u64, context: u64, output: u64) -> Option<u64> {
    let window = compact + output.min(CLAUDE_OUTPUT_RESERVE_MAX) + CLAUDE_COMPACT_BUFFER;
    (window >= CLAUDE_COMPACT_WINDOW_FLOOR && window < context).then_some(window)
}

/// A configuração do Codex sem catálogo de modelos (o Codex avisa que não conhece o modelo).
pub fn codex_config_toml(endpoint: &ModelEndpoint, cwd: &Path) -> String {
    codex_config_toml_with_catalog(endpoint, cwd, None)
}

/// A configuração do Codex; com `catalog`, `model_catalog_json` aponta para o catálogo de
/// modelos (veja [`crate::codex_catalog`]), e o aviso "Model metadata … not found" some.
pub fn codex_config_toml_with_catalog(
    endpoint: &ModelEndpoint,
    cwd: &Path,
    catalog: Option<&Path>,
) -> String {
    let cwd = cwd.to_string_lossy();
    let catalog = catalog
        .map(|p| {
            format!(
                "model_catalog_json = \"{}\"\n",
                toml_escape(&p.to_string_lossy())
            )
        })
        .unwrap_or_default();
    // Para um modelo que não conhece, o Codex manda `reasoning.effort = "medium"` por conta
    // própria, e o edge recusa (400) qualquer esforço diferente de "none" a modelo sem a
    // capacidade `reasoning`. Sem esforço, portanto, pedimos "none" de forma explícita.
    let effort = endpoint.effort.as_deref().unwrap_or("none");
    // Casa isolada, sem internet própria: o Codex clonava o repositório de plugins ("curated
    // plugins", `plugins-clone-*` em `.tmp/`) a cada sessão, e um `git` órfão chegou a segurar a
    // saída dos testes. Desligamos plugins, plugins remotos, o compartilhamento, os apps
    // (conectores) e a checagem de atualização (`codex features list` na versão presa, 0.172.0).
    // A busca na web do Codex vai como uma ferramenta `web_search` hospedada, e o edge só aceita
    // ferramentas `function` (e `namespace`): com ela, toda chamada volta 400 e o modelo nem vê o
    // pedido (achado do teste ao vivo de 03/12). O app não oferece busca na web ao agente.
    format!(
        r#"model = "{model}"
model_provider = "{provider}"
{catalog}web_search = "disabled"
check_for_update_on_startup = false
approval_policy = "on-request"
sandbox_mode = "read-only"
approvals_reviewer = "user"
model_context_window = {context}
{compact}model_reasoning_effort = "{effort}"

[features]
plugins = false
remote_plugin = false
plugin_sharing = false
apps = false

[model_providers.{provider}]
name = "Local AI"
base_url = "{base}"
env_key = "{key_env}"
wire_api = "responses"
http_headers = {headers}

[projects.'{cwd}']
trust_level = "trusted"
"#,
        model = endpoint.model_id,
        provider = CODEX_PROVIDER_ID,
        context = endpoint.context_tokens,
        compact = endpoint
            .compact_tokens
            .map(|t| format!("model_auto_compact_token_limit = {t}\n"))
            .unwrap_or_default(),
        base = endpoint.openai_base_url,
        key_env = CODEX_KEY_ENV,
        headers = toml_http_headers(&model_headers(endpoint)),
    )
}

pub fn hermes_config_yaml(endpoint: &ModelEndpoint) -> String {
    format!(
        "model:\n  default: \"{model}\"\n  provider: \"custom\"\n  base_url: \"{base}\"\n  api_key: \"{key}\"\n",
        model = endpoint.model_id,
        base = endpoint.openai_base_url,
        key = endpoint.api_key,
    )
}

/// Monta o comando ACP do motor, já isolado em `home` e apontado para `endpoint`
/// (Claude sem importar nada da configuração do usuário).
pub fn isolated_command(
    kind: EngineKind,
    tools_dir: &Path,
    home: &Path,
    cwd: &Path,
    endpoint: &ModelEndpoint,
) -> anyhow::Result<AcpCommand> {
    isolated_command_with(kind, tools_dir, home, cwd, endpoint, None)
}

/// Como [`isolated_command`], mas o Claude importa skills/hooks/CLAUDE.md conforme `user`
/// (`None` = isolado por completo). Os outros motores ignoram `user`.
pub fn isolated_command_with(
    kind: EngineKind,
    tools_dir: &Path,
    home: &Path,
    cwd: &Path,
    endpoint: &ModelEndpoint,
    user: Option<&ClaudeUserConfig>,
) -> anyhow::Result<AcpCommand> {
    isolated_command_for(
        kind,
        tools_dir,
        home,
        cwd,
        endpoint,
        user,
        PermissionMode::Ask,
    )
}

/// Como [`isolated_command_with`], no modo de permissão pedido (veja [`PermissionMode`]). O
/// Claude e o Codex abrem a sessão nesse modo, e a sessão falha se o motor não o oferecer; o
/// OpenCode recebe as permissões na configuração.
pub fn isolated_command_for(
    kind: EngineKind,
    tools_dir: &Path,
    home: &Path,
    cwd: &Path,
    endpoint: &ModelEndpoint,
    user: Option<&ClaudeUserConfig>,
    mode: PermissionMode,
) -> anyhow::Result<AcpCommand> {
    if !kind.enabled() {
        anyhow::bail!(
            "motor {} desativado: {}; para reativar, defina {}=1",
            kind.id(),
            kind.disabled_reason().unwrap_or("sem motivo registrado"),
            kind.enable_var()
        );
    }
    validate_headers(endpoint)?;
    let mut command = launch_command(kind, tools_dir)
        .with_context(|| format!("motor {} não instalado", kind.id()))?;
    match kind {
        EngineKind::OpenCode => {
            let model = ProviderModel {
                base_url: endpoint.openai_base_url.clone(),
                api_key: endpoint.api_key.clone(),
                model_id: endpoint.model_id.clone(),
                display_name: endpoint.model_id.clone(),
                context_tokens: endpoint.context_tokens,
                output_tokens: endpoint.output_tokens,
                effort: endpoint.effort.clone(),
                extra_headers: endpoint.extra_headers.clone(),
                compact_tokens: endpoint.compact_tokens,
            };
            let home = home.join("opencode");
            std::fs::create_dir_all(&home)?;
            command = opencode::acp_command(
                &command.program,
                &home,
                cwd,
                &opencode::config_for_mode(&model, mode),
            );
        }
        EngineKind::Claude => {
            let dir = home.join("claude");
            std::fs::create_dir_all(&dir)?;
            // Sem `defaultMode`, o adaptador abre a sessão em `auto` (o próprio Claude decide as
            // permissões) e escreve arquivos sem perguntar. O app abre no modo que o dono
            // escolheu (o padrão é o Manual, `default`).
            let isolated = ClaudeUserConfig::isolated();
            claude_user::prepare_config_dir(&dir, user.unwrap_or(&isolated))?;
            command.session_mode = mode.session_mode(kind).map(str::to_owned);
            let env = &mut command.env;
            env.insert(
                "CLAUDE_CONFIG_DIR".into(),
                dir.to_string_lossy().into_owned(),
            );
            env.insert(
                "ANTHROPIC_BASE_URL".into(),
                endpoint.anthropic_base_url.clone(),
            );
            // O edge só aceita a chave em `Authorization: Bearer` (`authorized` em
            // internal/edge/server.go): o CLI manda assim com `ANTHROPIC_AUTH_TOKEN`. Com a
            // `ANTHROPIC_API_KEY` ele manda `x-api-key`, e toda chamada volta 401 (achado do
            // teste ao vivo de 03/12). As outras credenciais ficam vazias, como o próprio
            // adaptador faz num gateway, para nada herdado do ambiente (uma chave da Anthropic
            // ou o login do claude.ai) ir junto.
            env.insert("ANTHROPIC_AUTH_TOKEN".into(), endpoint.api_key.clone());
            env.insert("ANTHROPIC_API_KEY".into(), String::new());
            env.insert("CLAUDE_CODE_OAUTH_TOKEN".into(), String::new());
            // O SDK divide a variável em `\r?\n` e separa nome e valor no primeiro `:`.
            env.insert(
                "ANTHROPIC_CUSTOM_HEADERS".into(),
                model_headers(endpoint)
                    .iter()
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            // O modelo local é desconhecido do Claude: a janela vem destas variáveis.
            if endpoint.context_tokens > 0 {
                env.insert(
                    "CLAUDE_CODE_MAX_CONTEXT_TOKENS".into(),
                    endpoint.context_tokens.to_string(),
                );
            }
            if endpoint.output_tokens > 0 {
                env.insert(
                    "CLAUDE_CODE_MAX_OUTPUT_TOKENS".into(),
                    endpoint.output_tokens.to_string(),
                );
            }
            if let Some(compact) = endpoint.compact_tokens
                && let Some(window) =
                    claude_compact_window(compact, endpoint.context_tokens, endpoint.output_tokens)
            {
                env.insert("CLAUDE_CODE_AUTO_COMPACT_WINDOW".into(), window.to_string());
            }
            if let Some(budget) = endpoint.thinking_budget {
                env.insert("MAX_THINKING_TOKENS".into(), budget.to_string());
            }
            if let Some(effort) = &endpoint.effort {
                env.insert("CLAUDE_CODE_EFFORT_LEVEL".into(), effort.clone());
            }
            for var in [
                "ANTHROPIC_MODEL",
                "ANTHROPIC_DEFAULT_OPUS_MODEL",
                "ANTHROPIC_DEFAULT_SONNET_MODEL",
                "ANTHROPIC_DEFAULT_HAIKU_MODEL",
                "ANTHROPIC_SMALL_FAST_MODEL",
            ] {
                env.insert(var.into(), endpoint.model_id.clone());
            }
            for flag in [
                "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
                "DISABLE_AUTOUPDATER",
                "DISABLE_TELEMETRY",
                "DISABLE_ERROR_REPORTING",
            ] {
                env.insert(flag.into(), "1".into());
            }
        }
        EngineKind::Codex => {
            let dir = home.join("codex");
            std::fs::create_dir_all(&dir)?;
            // Sem o catálogo, o Codex não conhece o modelo local: avisa em toda resposta e
            // manda o `apply_patch` pelo shell. O catálogo leva o modelo da sessão.
            let catalog = std::path::absolute(dir.join(CODEX_CATALOG_FILE))?;
            std::fs::write(&catalog, codex_model_catalog_json(endpoint))?;
            std::fs::write(
                dir.join("config.toml"),
                codex_config_toml_with_catalog(endpoint, cwd, Some(&catalog)),
            )?;
            // O adaptador abre em "agent" (Auto review: o próprio Codex aprova), que o app nunca
            // usa. O padrão, "read-only", manda toda escrita e todo acesso à rede para a
            // aprovação do usuário.
            command.session_mode = mode.session_mode(kind).map(str::to_owned);
            let env = &mut command.env;
            env.insert("CODEX_HOME".into(), dir.to_string_lossy().into_owned());
            env.insert(CODEX_KEY_ENV.into(), endpoint.api_key.clone());
            env.insert("MODEL_PROVIDER".into(), CODEX_PROVIDER_ID.into());
            env.insert("NO_BROWSER".into(), "1".into());
        }
        EngineKind::Hermes => {
            let dir = home.join("hermes");
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("config.yaml"), hermes_config_yaml(endpoint))?;
            command
                .env
                .insert("HERMES_HOME".into(), dir.to_string_lossy().into_owned());
        }
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint() -> ModelEndpoint {
        ModelEndpoint {
            openai_base_url: "http://127.0.0.1:9/v1".into(),
            anthropic_base_url: "http://127.0.0.1:9".into(),
            api_key: "k".into(),
            model_id: "m".into(),
            context_tokens: 1000,
            output_tokens: 100,
            effort: None,
            ..Default::default()
        }
    }

    #[test]
    fn codex_toml_aponta_para_o_endpoint() {
        let toml = codex_config_toml(&endpoint(), Path::new(r"C:\ws"));
        assert!(toml.contains("model_provider = \"ia-sh-2\""));
        assert!(toml.contains("base_url = \"http://127.0.0.1:9/v1\""));
        assert!(toml.contains("wire_api = \"responses\""));
        assert!(toml.contains(r"[projects.'C:\ws']"));
        // o edge recusa a ferramenta hospedada de busca na web
        assert!(toml.contains("\nweb_search = \"disabled\"\n"));
    }

    fn with_effort(effort: &str) -> ModelEndpoint {
        ModelEndpoint {
            effort: Some(effort.into()),
            ..endpoint()
        }
    }

    #[test]
    fn codex_toml_leva_o_esforco_e_o_rotulo() {
        let toml = codex_config_toml(&with_effort("high"), Path::new(r"C:\ws"));
        assert!(toml.contains("model_reasoning_effort = \"high\"\n"));
        assert!(toml.contains("http_headers = { \"X-CIA-Client\" = \"ia-sh\" }"));
        // A chave de topo vem antes de qualquer tabela, senão o TOML a atribuiria à tabela.
        assert!(
            toml.find("model_reasoning_effort").unwrap() < toml.find("[model_providers").unwrap()
        );
    }

    #[test]
    fn codex_toml_sem_esforco_pede_none() {
        let toml = codex_config_toml(&endpoint(), Path::new(r"C:\ws"));
        assert!(toml.contains("model_reasoning_effort = \"none\"\n"));
    }

    fn profiled() -> ModelEndpoint {
        ModelEndpoint {
            context_tokens: 131_072,
            output_tokens: 8_192,
            compact_tokens: Some(114_688),
            extra_headers: vec![
                ("X-CIA-Context".into(), "128k".into()),
                (
                    "X-CIA-Sampling".into(),
                    "v=1, mode=agent, apply=override, temperature=0.6, top_k=20".into(),
                ),
            ],
            ..endpoint()
        }
    }

    #[test]
    fn rotulo_do_app_e_o_que_o_servidor_conhece() {
        assert_eq!(CLIENT_LABEL, "ia-sh");
    }

    #[test]
    fn codex_toml_leva_cabecalhos_janela_e_limiar() {
        let toml = codex_config_toml(&profiled(), Path::new(r"C:\ws"));
        let parsed: toml::Table = toml.parse().expect("TOML válido");
        assert_eq!(parsed["model_context_window"].as_integer(), Some(131_072));
        assert_eq!(
            parsed["model_auto_compact_token_limit"].as_integer(),
            Some(114_688)
        );
        // A saída máxima não é lida pelo Codex: a chave não é mais escrita.
        assert!(!toml.contains("model_max_output_tokens"));
        let headers = parsed["model_providers"][CODEX_PROVIDER_ID]["http_headers"]
            .as_table()
            .unwrap();
        assert_eq!(headers["X-CIA-Client"].as_str(), Some("ia-sh"));
        assert_eq!(headers["X-CIA-Context"].as_str(), Some("128k"));
        assert_eq!(
            headers["X-CIA-Sampling"].as_str(),
            Some("v=1, mode=agent, apply=override, temperature=0.6, top_k=20")
        );
        // As chaves de topo vêm antes da primeira tabela.
        assert!(
            toml.find("model_auto_compact_token_limit").unwrap()
                < toml.find("[model_providers").unwrap()
        );
    }

    #[test]
    fn codex_toml_com_catalogo_aponta_para_ele_antes_das_tabelas() {
        let catalog = Path::new(r"C:\casa\codex\model-catalog.json");
        let toml = codex_config_toml_with_catalog(&profiled(), Path::new(r"C:\ws"), Some(catalog));
        let parsed: toml::Table = toml.parse().expect("TOML válido");
        assert_eq!(
            parsed["model_catalog_json"].as_str(),
            Some(r"C:\casa\codex\model-catalog.json")
        );
        assert!(toml.find("model_catalog_json").unwrap() < toml.find("[model_providers").unwrap());
        // sem catálogo, a chave não existe
        let sem = codex_config_toml(&profiled(), Path::new(r"C:\ws"));
        assert!(!sem.contains("model_catalog_json"));
    }

    #[test]
    fn codex_isolado_grava_o_catalogo_e_a_config_aponta_para_ele() {
        let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tools");
        if crate::catalog::launch_command(EngineKind::Codex, &tools).is_none() {
            eprintln!("codex-acp não instalado: teste pulado");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        isolated_command(
            EngineKind::Codex,
            &tools,
            tmp.path(),
            tmp.path(),
            &profiled(),
        )
        .unwrap();
        let dir = tmp.path().join("codex");
        let config: toml::Table = std::fs::read_to_string(dir.join("config.toml"))
            .unwrap()
            .parse()
            .unwrap();
        let catalog = Path::new(config["model_catalog_json"].as_str().unwrap());
        assert!(catalog.is_absolute());
        assert_eq!(catalog.file_name().unwrap(), "model-catalog.json");
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(catalog).unwrap()).unwrap();
        assert_eq!(json["models"][0]["slug"], "m");
        assert_eq!(json["models"][0]["context_window"], 131_072);
    }

    #[test]
    fn codex_toml_sem_limiar_nao_escreve_a_chave() {
        let toml = codex_config_toml(&endpoint(), Path::new(r"C:\ws"));
        assert!(!toml.contains("model_auto_compact_token_limit"));
    }

    #[test]
    fn codex_toml_escapa_aspas_virgulas_e_barras() {
        let value = "a\"b, c=\\d\te";
        let ep = ModelEndpoint {
            extra_headers: vec![("X-Teste".into(), value.into())],
            ..endpoint()
        };
        let toml = codex_config_toml(&ep, Path::new(r"C:\ws"));
        let parsed: toml::Table = toml.parse().expect("TOML válido");
        let headers = parsed["model_providers"][CODEX_PROVIDER_ID]["http_headers"]
            .as_table()
            .unwrap();
        assert_eq!(headers["X-Teste"].as_str(), Some(value));
        assert_eq!(headers.len(), 2);
    }

    #[test]
    fn extra_com_o_nome_do_rotulo_nao_o_substitui() {
        let ep = ModelEndpoint {
            extra_headers: vec![("x-cia-client".into(), "outro".into())],
            ..endpoint()
        };
        assert_eq!(
            model_headers(&ep),
            vec![(CLIENT_HEADER.to_owned(), CLIENT_LABEL.to_owned())]
        );
    }

    #[test]
    fn cabecalho_invalido_e_recusado_sem_citar_o_valor() {
        for (name, value) in [
            ("X-A", "linha1\nX-B: injetado"),
            ("X-A", "nao-ascii-\u{e9}-injetado"),
            ("X A", "injetado"),
            ("", "injetado"),
            ("X-A:", "injetado"),
        ] {
            let ep = ModelEndpoint {
                extra_headers: vec![(name.into(), value.into())],
                ..endpoint()
            };
            let err = validate_headers(&ep).unwrap_err().to_string();
            assert!(!err.contains("injetado"), "o erro vazou o valor: {err}");
        }
        assert!(validate_headers(&profiled()).is_ok());
    }

    #[test]
    fn janela_de_compactacao_do_claude_e_um_tamanho_de_janela() {
        // 256k: compacta em 224k => janela = 224k + 8192 + 13000.
        assert_eq!(
            claude_compact_window(229_376, 262_144, 8_192),
            Some(229_376 + 8_192 + 13_000)
        );
        // A reserva de saída tem teto de 20k.
        assert_eq!(
            claude_compact_window(200_000, 1_048_576, 65_536),
            Some(233_000)
        );
        // Abaixo do piso de 100k, ou na janela do modelo ou além: a variável não ajuda.
        assert_eq!(claude_compact_window(24_576, 32_768, 8_192), None);
        assert_eq!(claude_compact_window(53_248, 65_536, 8_192), None);
        assert_eq!(claude_compact_window(114_688, 131_072, 8_192), None);
    }

    /// Variáveis que `isolated_command` põe no Claude, sem lançar nada.
    fn claude_env(endpoint: &ModelEndpoint) -> Option<std::collections::BTreeMap<String, String>> {
        let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tools");
        crate::catalog::launch_command(EngineKind::Claude, &tools)?;
        let tmp = tempfile::tempdir().unwrap();
        let cmd =
            isolated_command(EngineKind::Claude, &tools, tmp.path(), tmp.path(), endpoint).unwrap();
        Some(cmd.env)
    }

    #[test]
    fn claude_env_leva_cabecalhos_janela_saida_e_raciocinio() {
        let Some(env) = claude_env(&ModelEndpoint {
            context_tokens: 262_144,
            output_tokens: 8_192,
            compact_tokens: Some(229_376),
            thinking_budget: Some(0),
            effort: Some("medium".into()),
            ..profiled()
        }) else {
            eprintln!("claude-agent-acp não instalado: teste pulado");
            return;
        };
        assert_eq!(
            env["ANTHROPIC_CUSTOM_HEADERS"],
            "X-CIA-Client: ia-sh\nX-CIA-Context: 128k\nX-CIA-Sampling: v=1, mode=agent, apply=override, temperature=0.6, top_k=20"
        );
        assert_eq!(env["CLAUDE_CODE_MAX_CONTEXT_TOKENS"], "262144");
        assert_eq!(env["CLAUDE_CODE_MAX_OUTPUT_TOKENS"], "8192");
        assert_eq!(env["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], "250568");
        assert_eq!(env["MAX_THINKING_TOKENS"], "0");
        assert_eq!(env["CLAUDE_CODE_EFFORT_LEVEL"], "medium");
    }

    #[test]
    fn claude_env_sem_perfil_so_leva_o_rotulo() {
        let Some(env) = claude_env(&endpoint()) else {
            eprintln!("claude-agent-acp não instalado: teste pulado");
            return;
        };
        assert_eq!(env["ANTHROPIC_CUSTOM_HEADERS"], "X-CIA-Client: ia-sh");
        // a chave vai como Bearer; nenhuma credencial herdada passa
        assert_eq!(env["ANTHROPIC_AUTH_TOKEN"], endpoint().api_key);
        assert_eq!(env["ANTHROPIC_API_KEY"], "");
        assert_eq!(env["CLAUDE_CODE_OAUTH_TOKEN"], "");
        assert!(!env.contains_key("CLAUDE_CODE_AUTO_COMPACT_WINDOW"));
        assert!(!env.contains_key("MAX_THINKING_TOKENS"));
        assert!(!env.contains_key("CLAUDE_CODE_EFFORT_LEVEL"));
    }

    /// O comando isolado de cada motor no modo pedido, sem lançar nada.
    fn command_in(kind: EngineKind, mode: PermissionMode) -> Option<AcpCommand> {
        let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tools");
        crate::catalog::launch_command(kind, &tools)?;
        let tmp = tempfile::tempdir().unwrap();
        Some(
            isolated_command_for(
                kind,
                &tools,
                tmp.path(),
                tmp.path(),
                &endpoint(),
                None,
                mode,
            )
            .unwrap(),
        )
    }

    #[test]
    fn claude_e_codex_abrem_no_modo_pedido_e_o_padrao_e_perguntar() {
        for kind in [EngineKind::Claude, EngineKind::Codex] {
            for mode in PermissionMode::ALL {
                let Some(cmd) = command_in(kind, mode) else {
                    eprintln!("{} não instalado: teste pulado", kind.id());
                    break;
                };
                assert_eq!(
                    cmd.session_mode.as_deref(),
                    mode.session_mode(kind),
                    "{} {mode:?}",
                    kind.id()
                );
            }
        }
        // `isolated_command` e `isolated_command_with` não mudam: abrem perguntando
        let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tools");
        for (kind, ask) in [
            (EngineKind::Claude, "default"),
            (EngineKind::Codex, "read-only"),
        ] {
            if crate::catalog::launch_command(kind, &tools).is_none() {
                continue;
            }
            let tmp = tempfile::tempdir().unwrap();
            let cmd = isolated_command(kind, &tools, tmp.path(), tmp.path(), &endpoint()).unwrap();
            assert_eq!(cmd.session_mode.as_deref(), Some(ask));
        }
    }

    #[test]
    fn opencode_leva_as_permissoes_do_modo_na_configuracao() {
        for mode in PermissionMode::ALL {
            let Some(cmd) = command_in(EngineKind::OpenCode, mode) else {
                eprintln!("opencode não instalado: teste pulado");
                return;
            };
            assert_eq!(cmd.session_mode, None, "o OpenCode não usa modo de sessão");
            let config: serde_json::Value =
                serde_json::from_str(&cmd.env["OPENCODE_CONFIG_CONTENT"]).unwrap();
            assert_eq!(
                config["permission"],
                mode.opencode_permissions(),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn hermes_yaml_usa_provedor_custom() {
        let yaml = hermes_config_yaml(&endpoint());
        assert!(yaml.contains("provider: \"custom\""));
        assert!(yaml.contains("base_url: \"http://127.0.0.1:9/v1\""));
    }
}
