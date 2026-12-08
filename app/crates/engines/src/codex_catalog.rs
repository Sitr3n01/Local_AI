//! Catálogo de modelos do Codex, escrito na casa isolada.
//!
//! O Codex só conhece os modelos da OpenAI. Para qualquer outro id ele avisa, no texto de toda
//! resposta, "Model metadata for `<id>` not found", usa metadados genéricos e não sabe qual
//! ferramenta de edição o modelo aceita. O `model_catalog_json` da configuração aponta para um
//! arquivo no mesmo formato do `codex-model-catalog.json` que o servidor gera
//! (`New-V2ClientCatalogs.ps1`): aqui ele leva só o modelo da sessão, montado a partir do
//! [`ModelEndpoint`].

use serde_json::{Value, json};

use crate::launch::ModelEndpoint;

/// Nome do arquivo do catálogo dentro do `CODEX_HOME` isolado.
pub const CODEX_CATALOG_FILE: &str = "model-catalog.json";

/// Percentual da janela em que o Codex compacta quando o degrau não informa o limiar
/// (o mesmo padrão do catálogo do servidor).
const DEFAULT_COMPACT_PERCENT: u64 = 85;

/// Instruções do modelo (as mesmas do catálogo do servidor). O Codex 0.172 só conhece o
/// `apply_patch` em formato livre (`custom`), que o edge recusa (400, `unsupported_feature`):
/// por isso o catálogo não liga o `apply_patch_tool_type` e a edição passa pelo shell.
const INSTRUCTIONS: &str = "You are Codex using an explicitly selected local model. Keep tool arguments exact, use shell_command for file edits and verification, and report capability limitations instead of inventing a cloud fallback. The apply_patch custom tool is intentionally unavailable because this local runtime accepts standard function tools only.";

/// Onde o Codex compacta, em % da janela: o `compact_tokens` do degrau arredondado para baixo
/// (arredondar para cima passaria do limiar e perderia a reserva de saída). Sem limiar, ou com
/// um que nunca dispararia, vale o padrão.
fn compact_percent(endpoint: &ModelEndpoint) -> u64 {
    match endpoint.compact_tokens {
        Some(compact) if endpoint.context_tokens > 0 && compact < endpoint.context_tokens => {
            (compact * 100 / endpoint.context_tokens).max(1)
        }
        _ => DEFAULT_COMPACT_PERCENT,
    }
}

/// O catálogo com o modelo da sessão (`{ "models": [ ... ] }`).
///
/// - `slug`, `display_name`, `comp_hash`: o `model_id`;
/// - `context_window` e `max_context_window`: `context_tokens` (omitidos sem janela);
/// - `effective_context_window_percent`: `compact_tokens` sobre a janela (padrão 85);
/// - `supported_reasoning_levels` e `default_reasoning_level`: o `effort` da sessão; sem
///   esforço, nenhum nível e padrão `none` (o edge recusa raciocínio a modelo sem a capacidade);
/// - `shell_type = "shell_command"` e o resto: os valores do catálogo do servidor. Não há
///   `apply_patch_tool_type`: o único valor que o Codex 0.172 aceita é `freeform`.
///
/// A saída máxima (`output_tokens`) não tem campo no Codex: ele não a lê.
pub fn codex_model_catalog(endpoint: &ModelEndpoint) -> Value {
    let (levels, default_level) = match endpoint.effort.as_deref() {
        Some(effort) => (
            vec![json!({ "effort": effort, "description": "Selected in the app" })],
            effort,
        ),
        None => (Vec::new(), "none"),
    };
    let mut model = json!({
        "slug": endpoint.model_id,
        "display_name": endpoint.model_id,
        "description": "Explicit local-only model served from this machine. No cloud fallback.",
        "default_reasoning_level": default_level,
        "supported_reasoning_levels": levels,
        "shell_type": "shell_command",
        "visibility": "list",
        "supported_in_api": true,
        "priority": 1,
        "additional_speed_tiers": [],
        "service_tiers": [],
        "availability_nux": null,
        "upgrade": null,
        "base_instructions": INSTRUCTIONS,
        "model_messages": {
            "instructions_template": INSTRUCTIONS,
            "instructions_variables": null,
            "approvals": null,
            "auto_review": null,
            "permissions": null
        },
        "include_skills_usage_instructions": false,
        "default_reasoning_summary": "none",
        "support_verbosity": true,
        "default_verbosity": "low",
                "web_search_tool_type": "text_and_image",
        "truncation_policy": { "mode": "tokens", "limit": 10000 },
        "supports_parallel_tool_calls": true,
        "supports_image_detail_original": false,
        "comp_hash": format!("ia-sh-2-{}", endpoint.model_id),
        "effective_context_window_percent": compact_percent(endpoint),
        "experimental_supported_tools": [],
        "input_modalities": ["text"],
        "supports_search_tool": false,
        "use_responses_lite": false
    });
    if endpoint.context_tokens > 0 {
        model["context_window"] = json!(endpoint.context_tokens);
        model["max_context_window"] = json!(endpoint.context_tokens);
    }
    json!({ "models": [model] })
}

/// O catálogo já serializado, pronto para gravar.
pub fn codex_model_catalog_json(endpoint: &ModelEndpoint) -> String {
    let mut text = serde_json::to_string_pretty(&codex_model_catalog(endpoint))
        .expect("o catálogo é um valor JSON válido");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint() -> ModelEndpoint {
        ModelEndpoint {
            model_id: "gemma4-12b".into(),
            context_tokens: 262_144,
            output_tokens: 8_192,
            compact_tokens: Some(229_376),
            effort: Some("high".into()),
            ..Default::default()
        }
    }

    fn model(endpoint: &ModelEndpoint) -> Value {
        codex_model_catalog(endpoint)["models"][0].clone()
    }

    #[test]
    fn leva_o_modelo_a_janela_e_o_limiar() {
        let m = model(&endpoint());
        assert_eq!(m["slug"], "gemma4-12b");
        assert_eq!(m["context_window"], 262_144);
        assert_eq!(m["max_context_window"], 262_144);
        // 229376 / 262144 = 87,5%: arredonda para baixo
        assert_eq!(m["effective_context_window_percent"], 87);
        assert_eq!(
            codex_model_catalog(&endpoint())["models"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn nao_liga_o_apply_patch_livre_que_o_edge_recusa() {
        let m = model(&endpoint());
        assert!(m.get("apply_patch_tool_type").is_none());
        assert_eq!(m["shell_type"], "shell_command");
        assert!(
            m["base_instructions"]
                .as_str()
                .unwrap()
                .contains("shell_command")
        );
        assert_eq!(
            m["model_messages"]["instructions_template"],
            m["base_instructions"]
        );
    }

    #[test]
    fn esforco_define_o_nivel_suportado() {
        let m = model(&endpoint());
        assert_eq!(m["default_reasoning_level"], "high");
        assert_eq!(m["supported_reasoning_levels"][0]["effort"], "high");
        let sem = model(&ModelEndpoint {
            effort: None,
            ..endpoint()
        });
        assert_eq!(sem["default_reasoning_level"], "none");
        assert!(
            sem["supported_reasoning_levels"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn sem_limiar_ou_com_limiar_inalcancavel_vale_o_padrao() {
        for compact in [None, Some(262_144), Some(300_000)] {
            let m = model(&ModelEndpoint {
                compact_tokens: compact,
                ..endpoint()
            });
            assert_eq!(m["effective_context_window_percent"], 85, "{compact:?}");
        }
    }

    #[test]
    fn sem_janela_omite_os_campos_da_janela() {
        let m = model(&ModelEndpoint {
            context_tokens: 0,
            compact_tokens: None,
            ..endpoint()
        });
        assert!(m.get("context_window").is_none());
        assert!(m.get("max_context_window").is_none());
    }

    #[test]
    fn o_json_serializado_le_de_volta() {
        let text = codex_model_catalog_json(&endpoint());
        let back: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back, codex_model_catalog(&endpoint()));
        assert!(text.ends_with('\n'));
    }
}
