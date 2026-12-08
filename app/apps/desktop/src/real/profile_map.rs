//! Do bloco `cia` do edge (`edge_client::CiaProfile`) para o perfil que o `app-core` resolve.

use app_core::profiles::{
    EffortInfo, EffortLevel, ModeInfo, ModelProfileInfo, SamplingFields, Thinking, TierInfo,
};
use edge_client::{CiaProfile, ContextTier, ModeProfile, ModelInfo, SamplingSet};

/// Perfil do modelo. Sem `cia` (servidor antigo), é um degrau fixo com `context_length`; sem
/// nem isso, um perfil sem degraus (a janela fica desconhecida).
pub fn profile_info(model: &ModelInfo) -> ModelProfileInfo {
    let fixed = || match model.context_length.filter(|n| *n > 0) {
        Some(tokens) => ModelProfileInfo::fixed(tokens),
        None => {
            let mut info = ModelProfileInfo::fixed(0);
            info.tiers.clear();
            info.auto_ceiling.clear();
            info
        }
    };
    let Some(cia) = &model.cia else {
        return fixed();
    };
    let mut info = from_cia(cia);
    if info.tiers.is_empty() {
        // Bloco sem degraus: a janela vem de `context_length`, como num servidor antigo.
        let base = fixed();
        info.tiers = base.tiers;
        info.auto_ceiling = base.auto_ceiling;
    }
    info
}

fn from_cia(cia: &CiaProfile) -> ModelProfileInfo {
    let tiers: Vec<TierInfo> = cia.context.tiers.iter().map(tier).collect();
    let auto_ceiling = cia
        .context
        .auto_ceiling
        .clone()
        .filter(|name| tiers.iter().any(|t| &t.name == name))
        .or_else(|| {
            tiers
                .iter()
                .filter(|t| !t.experimental)
                .max_by_key(|t| t.tokens)
                .map(|t| t.name.clone())
        })
        .unwrap_or_default();
    ModelProfileInfo {
        fixed: false,
        tiers,
        auto_ceiling,
        reasoning_qualified: cia.reasoning.qualified,
        thinking_toggle: cia.reasoning.thinking_toggle,
        chat: cia.modes.chat.as_ref().map(mode),
        agent: cia.modes.agent.as_ref().map(mode),
    }
}

fn tier(t: &ContextTier) -> TierInfo {
    TierInfo {
        name: t.name.clone(),
        tokens: t.tokens,
        max_output: Some(t.max_output_tokens).filter(|n| *n > 0),
        compact: Some(t.compact_threshold_tokens).filter(|n| *n > 0),
        experimental: t.experimental,
        admissible: t.admissible,
    }
}

fn mode(m: &ModeProfile) -> ModeInfo {
    let levels = |names: &[String]| -> Vec<EffortLevel> {
        names.iter().filter_map(|n| EffortLevel::parse(n)).collect()
    };
    ModeInfo {
        thinking: m
            .thinking
            .as_deref()
            .and_then(Thinking::parse)
            .unwrap_or(Thinking::Off),
        effort: EffortInfo {
            default: m.effort.default.as_deref().and_then(EffortLevel::parse),
            selectable: levels(&m.effort.selectable),
            experimental: levels(&m.effort.experimental),
        },
        sampling: sampling(&m.sampling),
        sampling_when_thinking_off: m
            .sampling_when_thinking_off
            .as_ref()
            .map(sampling)
            .unwrap_or_default(),
        max_tokens: m.max_tokens,
    }
}

fn sampling(s: &SamplingSet) -> SamplingFields {
    SamplingFields {
        temperature: s.temperature,
        top_p: s.top_p,
        top_k: s.top_k,
        min_p: s.min_p,
        presence_penalty: s.presence_penalty,
        repeat_penalty: s.repeat_penalty,
        max_tokens: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(cia: Option<serde_json::Value>, context_length: Option<u32>) -> ModelInfo {
        serde_json::from_value(serde_json::json!({
            "id": "m", "context_length": context_length, "cia": cia,
        }))
        .unwrap()
    }

    #[test]
    fn a_model_without_cia_is_one_fixed_tier() {
        let info = profile_info(&model(None, Some(65536)));
        assert!(info.fixed && info.chat.is_none() && info.agent.is_none());
        assert_eq!(info.tiers.len(), 1);
        assert_eq!(
            (info.tiers[0].name.as_str(), info.tiers[0].tokens),
            ("64k", 65536)
        );
        assert_eq!(info.auto_ceiling, "64k");
    }

    #[test]
    fn a_model_without_a_window_has_no_tiers() {
        let info = profile_info(&model(None, None));
        assert!(info.fixed && info.tiers.is_empty() && info.auto_ceiling.is_empty());
    }

    #[test]
    fn the_cia_block_maps_tiers_modes_and_effort() {
        let cia = mock_llm::example_cia(&[("32k", 32768), ("64k", 65536), ("128k", 131072)]);
        let info = profile_info(&model(Some(cia), Some(131072)));
        assert!(!info.fixed && info.reasoning_qualified && info.thinking_toggle);
        assert_eq!(info.auto_ceiling, "128k");
        let names: Vec<_> = info.tiers.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["32k", "64k", "128k"]);
        assert_eq!(info.tiers[1].max_output, Some(8192));
        assert_eq!(info.tiers[1].compact, Some(49152));
        let chat = info.chat.as_ref().unwrap();
        assert_eq!(chat.thinking, Thinking::On);
        assert_eq!(chat.effort.default, Some(EffortLevel::Medium));
        assert_eq!(chat.effort.experimental, [EffortLevel::XHigh]);
        assert_eq!(chat.sampling.top_k, Some(20));
        assert_eq!(chat.sampling_when_thinking_off.temperature, Some(0.7));
        assert_eq!(chat.max_tokens, Some(8192));
        assert!(info.agent.is_some());
    }

    #[test]
    fn an_absent_mode_and_a_missing_ceiling_are_tolerated() {
        let cia = serde_json::json!({
            "v": 1,
            "context": { "tiers": [
                { "name": "32k", "tokens": 32768 },
                { "name": "256k", "tokens": 262144, "experimental": true },
            ]},
            "reasoning": { "qualified": false },
            "modes": { "chat": { "thinking": "off" } },
        });
        let info = profile_info(&model(Some(cia), None));
        assert_eq!(info.auto_ceiling, "32k", "o experimental nunca é o teto");
        assert!(info.agent.is_none() && info.chat.is_some());
        assert_eq!(info.tiers[0].max_output, None);
    }

    #[test]
    fn a_block_without_tiers_falls_back_to_the_context_length() {
        let cia = serde_json::json!({ "v": 1, "reasoning": { "qualified": true } });
        let info = profile_info(&model(Some(cia), Some(131072)));
        assert!(!info.fixed && info.reasoning_qualified);
        assert_eq!(info.auto_ceiling, "128k");
        assert_eq!(info.tiers.len(), 1);
    }
}
