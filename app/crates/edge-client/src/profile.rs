//! Bloco `cia` de `GET /v1/models`: degraus de contexto, raciocínio e padrões por modo.
//!
//! O formato é o de `docs/CONTRATO-PERFIS.md`. Um servidor antigo não envia o bloco, e o
//! modelo vira um degrau fixo ([`ModelInfo::fixed_tier`](crate::ModelInfo::fixed_tier)).

use serde::Deserialize;

/// Perfil do modelo (`cia`). Campos ausentes ficam com o valor neutro.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CiaProfile {
    /// Versão do formato (`1`).
    pub v: u32,
    /// `light` ou `heavy`; informativa.
    pub weight_class: Option<String>,
    pub context: CiaContext,
    pub reasoning: CiaReasoning,
    pub modes: CiaModes,
}

/// Degraus de contexto do modelo.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct CiaContext {
    /// Contexto pedido por padrão (`auto` ou o nome de um degrau).
    pub default: String,
    /// Maior degrau não experimental que a admissão aceita agora.
    pub auto_ceiling: Option<String>,
    pub tiers: Vec<ContextTier>,
}

impl Default for CiaContext {
    fn default() -> Self {
        Self {
            default: "auto".into(),
            auto_ceiling: None,
            tiers: Vec::new(),
        }
    }
}

impl CiaContext {
    /// O degrau com este nome.
    pub fn tier(&self, name: &str) -> Option<&ContextTier> {
        self.tiers.iter().find(|t| t.name == name)
    }

    /// O degrau do teto do modo automático.
    pub fn auto_ceiling_tier(&self) -> Option<&ContextTier> {
        self.auto_ceiling.as_deref().and_then(|n| self.tier(n))
    }
}

/// Um degrau de contexto (`32k`, `64k`, `128k`, `256k`, `1024k`).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ContextTier {
    pub name: String,
    pub tokens: u32,
    #[serde(default)]
    pub max_output_tokens: u32,
    /// A partir de quantos tokens de histórico convém compactar.
    #[serde(default)]
    pub compact_threshold_tokens: u32,
    /// Só é usado quando pedido pelo nome; o modo automático nunca o escolhe.
    #[serde(default)]
    pub experimental: bool,
    /// O degrau cabe agora, pela admissão estática.
    #[serde(default = "yes")]
    pub admissible: bool,
}

fn yes() -> bool {
    true
}

/// Nome do degrau para uma janela: `tokens / 1024` seguido de `k` (`65536` vira `64k`).
pub fn tier_name(tokens: u32) -> String {
    format!("{}k", tokens / 1024)
}

/// Raciocínio do modelo.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CiaReasoning {
    /// O raciocínio foi qualificado para este modelo.
    pub qualified: bool,
    /// O servidor aceita ligar e desligar o raciocínio.
    pub thinking_toggle: bool,
    /// Níveis de esforço que o modelo suporta, do menor para o maior.
    pub effort_levels: Vec<String>,
}

/// Padrões por modo; um modo que o modelo não atende vem ausente.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CiaModes {
    pub chat: Option<ModeProfile>,
    pub agent: Option<ModeProfile>,
}

/// Padrões de um modo (`chat` ou `agent`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ModeProfile {
    /// `on` ou `off`.
    pub thinking: Option<String>,
    pub effort: ModeEffort,
    /// Nome do conjunto de amostragem com o raciocínio ligado.
    pub set: Option<String>,
    pub sampling: SamplingSet,
    /// Nome do conjunto quando o raciocínio está desligado.
    pub set_when_thinking_off: Option<String>,
    pub sampling_when_thinking_off: Option<SamplingSet>,
    pub max_tokens: Option<u32>,
}

/// Esforço de um modo: o padrão, os níveis livres e os experimentais.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ModeEffort {
    pub default: Option<String>,
    pub selectable: Vec<String>,
    pub experimental: Vec<String>,
}

/// Campos de amostragem; um campo ausente quer dizer "padrão do runtime".
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SamplingSet {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub top_k: Option<u32>,
    pub min_p: Option<f64>,
    pub presence_penalty: Option<f64>,
    pub repeat_penalty: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_do_degrau() {
        assert_eq!(tier_name(32768), "32k");
        assert_eq!(tier_name(1_048_576), "1024k");
    }

    #[test]
    fn bloco_minimo_usa_valores_neutros() {
        let p: CiaProfile = serde_json::from_value(serde_json::json!({ "v": 1 })).unwrap();
        assert_eq!(p.context.default, "auto");
        assert!(p.context.tiers.is_empty() && p.modes.chat.is_none());
    }
}
