//! Lançador do OpenCode como motor ACP (`opencode acp`), isolado da configuração do usuário.
//!
//! O isolamento usa uma "casa" temporária (XDG_CONFIG_HOME, XDG_DATA_HOME e XDG_STATE_HOME)
//! e a configuração inteira em `OPENCODE_CONFIG_CONTENT`. Também desliga a leitura de
//! `~/.claude` (CLAUDE.md e skills), skills externas, config de projeto, plugins,
//! atualização automática e downloads de modelos e LSP.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::acp::AcpCommand;
use crate::launch::{CLIENT_HEADER, CLIENT_LABEL};
use crate::permission::PermissionMode;

pub const PROVIDER_ID: &str = "ia-sh-2";

/// Onde procurar o executável nativo, nesta ordem: a variável `IA_SH_OPENCODE`, a versão presa
/// na pasta de ferramentas do app (`tools_dir\node_modules\opencode-ai\bin\opencode.exe`), o
/// PATH (`opencode.exe`) e o pacote global do npm
/// (`%APPDATA%\npm\node_modules\opencode-ai\bin\opencode.exe`).
pub fn locate_opencode(tools_dir: &Path) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("IA_SH_OPENCODE").map(PathBuf::from)
        && p.is_file()
    {
        return Some(p);
    }
    // a versão presa que o app instala (ferramentas/package.json), antes de qualquer outra
    let pinned = tools_dir.join(if cfg!(windows) {
        r"node_modules\opencode-ai\bin\opencode.exe"
    } else {
        "node_modules/opencode-ai/bin/opencode"
    });
    if pinned.is_file() {
        return Some(pinned);
    }
    let exe = if cfg!(windows) {
        "opencode.exe"
    } else {
        "opencode"
    };
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let candidate =
            PathBuf::from(appdata).join(r"npm\node_modules\opencode-ai\bin\opencode.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Reserva que o OpenCode deixa entre o limite de entrada e a compactação (a sua padrão é
/// `min(20000, saída)`).
const RESERVE_MAX: u64 = 20_000;

/// Modelo que o OpenCode vai usar, num provedor OpenAI-compatível.
#[derive(Clone, Debug, Default)]
pub struct ProviderModel {
    pub base_url: String,
    pub api_key: String,
    pub model_id: String,
    pub display_name: String,
    pub context_tokens: u64,
    pub output_tokens: u64,
    /// Esforço de raciocínio (`low`, `medium` ou `high`); `None` não manda nada.
    pub effort: Option<String>,
    /// Cabeçalhos em toda chamada de modelo, além do `X-CIA-Client` (que o app fixa).
    /// Os valores nunca vão para log.
    pub extra_headers: Vec<(String, String)>,
    /// Onde compactar o histórico (tokens); `None` deixa o padrão do OpenCode.
    pub compact_tokens: Option<u64>,
}

/// Configuração mínima do OpenCode: um único provedor e um único modelo, com edição e
/// shell pedindo permissão e acesso à web negado (o modo padrão, perguntar). Toda requisição leva `X-CIA-Client` e os
/// cabeçalhos extras (`X-CIA-Context`, `X-CIA-Sampling`).
///
/// O OpenCode não manda `temperature` nem `top_p`: o modelo é declarado sem `temperature`
/// (o OpenCode só a envia quando o modelo a declara), e a amostragem viaja em `X-CIA-Sampling`.
///
/// Compactação: o OpenCode compacta quando o total de tokens passa de `limit.input - reserved`
/// (o `compaction.auto` fica ligado). Para compactar em `compact_tokens`, o `limit.input` vira
/// `compact_tokens + reserved`, nunca acima de `limit.context`.
pub fn config_for(model: &ProviderModel) -> Value {
    config_for_mode(model, PermissionMode::Ask)
}

/// Como [`config_for`], com as permissões do modo escolhido (`permission` do OpenCode).
pub fn config_for_mode(model: &ProviderModel, mode: PermissionMode) -> Value {
    let mut headers = serde_json::Map::new();
    headers.insert(CLIENT_HEADER.into(), json!(CLIENT_LABEL));
    for (name, value) in &model.extra_headers {
        if !name.eq_ignore_ascii_case(CLIENT_HEADER) {
            headers.insert(name.clone(), json!(value));
        }
    }
    let mut config = json!({
        "$schema": "https://opencode.ai/config.json",
        "autoupdate": false,
        "share": "disabled",
        "enabled_providers": [PROVIDER_ID],
        "model": format!("{PROVIDER_ID}/{}", model.model_id),
        "small_model": format!("{PROVIDER_ID}/{}", model.model_id),
        "provider": {
            PROVIDER_ID: {
                "npm": "@ai-sdk/openai-compatible",
                "name": "Local AI",
                "options": {
                    "baseURL": model.base_url,
                    "apiKey": model.api_key,
                    "headers": headers
                },
                "models": {
                    model.model_id.clone(): {
                        "name": model.display_name,
                        "tool_call": true,
                        "reasoning": false,
                        "attachment": false,
                        "temperature": false,
                        "limit": { "context": model.context_tokens, "output": model.output_tokens }
                    }
                }
            }
        },
        "permission": mode.opencode_permissions(),
        "mcp": {}
    });
    if let Some(effort) = &model.effort {
        let entry = &mut config["provider"][PROVIDER_ID]["models"][&model.model_id];
        entry["options"] = json!({ "reasoningEffort": effort });
    }
    if let Some(compact) = model.compact_tokens {
        let reserved = model.output_tokens.min(RESERVE_MAX);
        let input = (compact + reserved).min(model.context_tokens);
        config["provider"][PROVIDER_ID]["models"][&model.model_id]["limit"]["input"] = json!(input);
        config["compaction"] = json!({ "auto": true, "reserved": reserved });
    }
    config
}

/// Monta o comando `opencode acp --cwd <cwd>` com o ambiente isolado em `home`.
pub fn acp_command(binary: &Path, home: &Path, cwd: &Path, config: &Value) -> AcpCommand {
    let mut env = BTreeMap::new();
    env.insert("OPENCODE_CONFIG_CONTENT".into(), config.to_string());
    for (var, sub) in [
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
    ] {
        env.insert(var.into(), home.join(sub).to_string_lossy().into_owned());
    }
    for flag in [
        "OPENCODE_DISABLE_CLAUDE_CODE",
        "OPENCODE_DISABLE_EXTERNAL_SKILLS",
        "OPENCODE_DISABLE_PROJECT_CONFIG",
        "OPENCODE_DISABLE_AUTOUPDATE",
        "OPENCODE_DISABLE_MODELS_FETCH",
        "OPENCODE_DISABLE_LSP_DOWNLOAD",
        "OPENCODE_DISABLE_SHARE",
        "OPENCODE_DISABLE_DEFAULT_PLUGINS",
        "OPENCODE_PURE",
    ] {
        env.insert(flag.into(), "1".into());
    }
    AcpCommand {
        program: binary.to_path_buf(),
        args: vec![
            "acp".into(),
            "--cwd".into(),
            cwd.to_string_lossy().into_owned(),
        ],
        env,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> ProviderModel {
        ProviderModel {
            base_url: "http://127.0.0.1:1/v1".into(),
            api_key: "k".into(),
            model_id: "m".into(),
            display_name: "M".into(),
            context_tokens: 1000,
            output_tokens: 100,
            ..Default::default()
        }
    }

    #[test]
    fn config_tem_um_provedor_e_permissoes_restritas() {
        let c = config_for(&model());
        assert_eq!(c["model"], "ia-sh-2/m");
        assert_eq!(c["enabled_providers"], json!(["ia-sh-2"]));
        assert_eq!(
            c["provider"]["ia-sh-2"]["options"]["baseURL"],
            "http://127.0.0.1:1/v1"
        );
        assert_eq!(c["permission"]["edit"], "ask");
        assert_eq!(c["permission"]["bash"], "ask");
        assert_eq!(c["permission"]["webfetch"], "deny");
    }

    #[test]
    fn config_leva_as_permissoes_do_modo() {
        let ask = config_for(&model());
        assert_eq!(
            ask["permission"],
            config_for_mode(&model(), PermissionMode::Ask)["permission"]
        );
        let edits = config_for_mode(&model(), PermissionMode::Edits);
        assert_eq!(edits["permission"]["edit"], "allow");
        assert_eq!(edits["permission"]["bash"], "ask");
        assert_eq!(edits["permission"]["webfetch"], "deny");
        let plan = config_for_mode(&model(), PermissionMode::Plan);
        assert_eq!(plan["permission"]["edit"], "deny");
        assert_eq!(plan["permission"]["bash"], "ask");
        let full = config_for_mode(&model(), PermissionMode::Full);
        assert_eq!(full["permission"]["edit"], "allow");
        assert_eq!(full["permission"]["bash"], "allow");
        assert_eq!(full["permission"]["webfetch"], "allow");
        // o resto da configuração não muda com o modo
        let mut a = ask.clone();
        let mut b = full.clone();
        a["permission"] = Value::Null;
        b["permission"] = Value::Null;
        assert_eq!(a, b);
    }

    #[test]
    fn config_sem_esforco_nao_tem_opcoes_de_raciocinio() {
        let c = config_for(&model());
        let entry = &c["provider"]["ia-sh-2"]["models"]["m"];
        assert!(entry.get("options").is_none());
        assert_eq!(entry["reasoning"], false);
    }

    #[test]
    fn config_com_esforco_poe_reasoning_effort_nas_opcoes_do_modelo() {
        let c = config_for(&ProviderModel {
            effort: Some("high".into()),
            ..model()
        });
        let entry = &c["provider"]["ia-sh-2"]["models"]["m"];
        assert_eq!(entry["options"], json!({ "reasoningEffort": "high" }));
        // `reasoning: true` faria o OpenCode gerar variantes e escolher "low" por padrão.
        assert_eq!(entry["reasoning"], false);
    }

    #[test]
    fn config_rotula_o_cliente() {
        let c = config_for(&model());
        assert_eq!(
            c["provider"]["ia-sh-2"]["options"]["headers"],
            json!({ "X-CIA-Client": "ia-sh" })
        );
    }

    #[test]
    fn config_poe_cabecalhos_extras_ao_lado_do_rotulo() {
        let c = config_for(&ProviderModel {
            extra_headers: vec![
                ("X-CIA-Context".into(), "64k".into()),
                ("X-CIA-Sampling".into(), "v=1, mode=agent, top_k=20".into()),
                // O rótulo é do app: um extra com o mesmo nome não o troca.
                ("x-cia-client".into(), "outro".into()),
            ],
            ..model()
        });
        assert_eq!(
            c["provider"]["ia-sh-2"]["options"]["headers"],
            json!({
                "X-CIA-Client": "ia-sh",
                "X-CIA-Context": "64k",
                "X-CIA-Sampling": "v=1, mode=agent, top_k=20"
            })
        );
    }

    #[test]
    fn config_leva_os_limites_e_nao_declara_temperatura() {
        let c = config_for(&model());
        let entry = &c["provider"]["ia-sh-2"]["models"]["m"];
        assert_eq!(entry["limit"], json!({ "context": 1000, "output": 100 }));
        assert_eq!(entry["temperature"], false);
        assert!(c.get("compaction").is_none());
    }

    #[test]
    fn config_com_limiar_de_compactacao_ajusta_entrada_e_reserva() {
        let c = config_for(&ProviderModel {
            context_tokens: 65_536,
            output_tokens: 8_192,
            compact_tokens: Some(53_248),
            ..model()
        });
        let limit = &c["provider"]["ia-sh-2"]["models"]["m"]["limit"];
        assert_eq!(limit["context"], 65_536);
        // entrada - reserva = limiar de compactação
        assert_eq!(limit["input"], 53_248 + 8_192);
        assert_eq!(c["compaction"], json!({ "auto": true, "reserved": 8_192 }));
    }

    #[test]
    fn limite_de_entrada_nunca_passa_da_janela() {
        let c = config_for(&ProviderModel {
            context_tokens: 1000,
            output_tokens: 100,
            compact_tokens: Some(990),
            ..model()
        });
        assert_eq!(
            c["provider"]["ia-sh-2"]["models"]["m"]["limit"]["input"],
            1000
        );
    }

    #[test]
    fn comando_isola_config_e_desliga_claude() {
        let cmd = acp_command(
            Path::new("oc.exe"),
            Path::new("H"),
            Path::new("W"),
            &json!({"a": 1}),
        );
        assert_eq!(cmd.args, vec!["acp", "--cwd", "W"]);
        assert_eq!(cmd.env["OPENCODE_CONFIG_CONTENT"], "{\"a\":1}");
        assert!(cmd.env["XDG_CONFIG_HOME"].starts_with('H'));
        assert_eq!(cmd.env["OPENCODE_DISABLE_CLAUDE_CODE"], "1");
        assert_eq!(cmd.env["OPENCODE_PURE"], "1");
    }
}
