//! Perfis de modelo: vocabulário do contrato (`docs/CONTRATO-PERFIS.md`), o que o servidor
//! declara no bloco `cia` e a resolução entre esse perfil e as escolhas do usuário.
//!
//! O app só envia **sobrescritas** do usuário. Os padrões (inclusive os de amostragem com o
//! raciocínio desligado) são trabalho do servidor, que os aplica quando o cabeçalho não diz nada.
//! Um valor fora da faixa nunca chega ao servidor: é descartado aqui, com um aviso.

use std::fmt;

use crate::arbiter::Mode;

/// Versão da gramática do cabeçalho `X-CIA-Sampling` (a chave `v`).
pub const SAMPLING_HEADER_VERSION: u32 = 1;

/// Esforço de raciocínio, do menor para o maior (a ordem dos níveis vale para comparar).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EffortLevel {
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl EffortLevel {
    pub const ALL: [Self; 5] = [Self::Low, Self::Medium, Self::High, Self::XHigh, Self::Max];

    /// Nome no contrato e no TOML.
    pub fn id(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }

    /// Rótulo na interface.
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "baixo",
            Self::Medium => "médio",
            Self::High => "alto",
            Self::XHigh => "muito alto",
            Self::Max => "máximo",
        }
    }

    /// Lê o nome do contrato (sem diferenciar maiúsculas). Um nível desconhecido dá `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|l| l.id() == text)
    }
}

impl fmt::Display for EffortLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Raciocínio ligado ou desligado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Thinking {
    On,
    Off,
}

impl Thinking {
    pub fn id(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "on" => Some(Self::On),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

impl fmt::Display for Thinking {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Contexto pedido: `auto` ou o nome de um degrau (`32k`, `64k`, `128k`, `256k`, `1024k`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum ContextChoice {
    #[default]
    Auto,
    Tier(String),
}

impl ContextChoice {
    /// Lê `auto` ou um nome de degrau (`<n>k`, `n` inteiro positivo). Outra coisa dá `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        if text == "auto" {
            return Some(Self::Auto);
        }
        let digits = text.strip_suffix('k')?;
        let valid = !digits.is_empty()
            && !digits.starts_with('0')
            && digits.bytes().all(|b| b.is_ascii_digit())
            && digits.len() <= 6;
        valid.then_some(Self::Tier(text))
    }

    /// Valor do cabeçalho `X-CIA-Context`.
    pub fn header_value(&self) -> &str {
        match self {
            Self::Auto => "auto",
            Self::Tier(name) => name,
        }
    }
}

impl fmt::Display for ContextChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.header_value())
    }
}

/// Nome do degrau para uma janela em tokens (`131072` vira `128k`).
pub fn tier_name(tokens: u32) -> String {
    format!("{}k", tokens / 1024)
}

/// Os campos de amostragem do contrato mais `max_tokens`. `None` quer dizer "sem valor".
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SamplingFields {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub top_k: Option<u32>,
    pub min_p: Option<f64>,
    pub presence_penalty: Option<f64>,
    pub repeat_penalty: Option<f64>,
    pub max_tokens: Option<u32>,
}

impl SamplingFields {
    /// Nenhum campo definido.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Descarta os valores fora da faixa do contrato, anotando um aviso para cada um. `scope`
    /// identifica a origem na mensagem (por exemplo `model."x".chat`).
    pub fn sanitize(&mut self, scope: &str, warnings: &mut Vec<String>) {
        let ok = |name: &str, v: f64, good: bool, range: &str, w: &mut Vec<String>| {
            if !good {
                w.push(format!(
                    "{scope}.{name} = {v} está fora da faixa ({range}) e foi descartado."
                ));
            }
            good
        };
        let keep = |slot: &mut Option<f64>,
                    name: &str,
                    range: &str,
                    test: fn(f64) -> bool,
                    w: &mut Vec<String>| {
            if let Some(v) = *slot
                && !ok(name, v, v.is_finite() && test(v), range, w)
            {
                *slot = None;
            }
        };
        keep(
            &mut self.temperature,
            "temperature",
            "0 a 2",
            |v| (0.0..=2.0).contains(&v),
            warnings,
        );
        keep(
            &mut self.top_p,
            "top_p",
            "maior que 0, até 1",
            |v| v > 0.0 && v <= 1.0,
            warnings,
        );
        keep(
            &mut self.min_p,
            "min_p",
            "0 a 1",
            |v| (0.0..=1.0).contains(&v),
            warnings,
        );
        keep(
            &mut self.presence_penalty,
            "presence_penalty",
            "-2 a 2",
            |v| (-2.0..=2.0).contains(&v),
            warnings,
        );
        keep(
            &mut self.repeat_penalty,
            "repeat_penalty",
            "0,5 a 2",
            |v| (0.5..=2.0).contains(&v),
            warnings,
        );
        if let Some(v) = self.top_k
            && !ok("top_k", f64::from(v), v <= 200, "0 a 200", warnings)
        {
            self.top_k = None;
        }
        if let Some(v) = self.max_tokens
            && !ok("max_tokens", f64::from(v), v >= 1, "pelo menos 1", warnings)
        {
            self.max_tokens = None;
        }
    }
}

/// Um degrau de contexto do modelo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierInfo {
    pub name: String,
    pub tokens: u32,
    pub max_output: Option<u32>,
    pub compact: Option<u32>,
    pub experimental: bool,
    pub admissible: bool,
}

/// Esforço de um modo: padrão, níveis livres e níveis experimentais.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EffortInfo {
    pub default: Option<EffortLevel>,
    pub selectable: Vec<EffortLevel>,
    pub experimental: Vec<EffortLevel>,
}

/// Padrões do servidor para um modo.
#[derive(Clone, Debug, PartialEq)]
pub struct ModeInfo {
    pub thinking: Thinking,
    pub effort: EffortInfo,
    pub sampling: SamplingFields,
    pub sampling_when_thinking_off: SamplingFields,
    pub max_tokens: Option<u32>,
}

impl Default for ModeInfo {
    fn default() -> Self {
        Self {
            thinking: Thinking::Off,
            effort: EffortInfo::default(),
            sampling: SamplingFields::default(),
            sampling_when_thinking_off: SamplingFields::default(),
            max_tokens: None,
        }
    }
}

/// O que o app precisa do bloco `cia` de um modelo.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelProfileInfo {
    /// `true` quando o servidor não mandou `cia` (veja [`ModelProfileInfo::fixed`]).
    pub fixed: bool,
    pub tiers: Vec<TierInfo>,
    /// Nome do degrau que o modo automático usa como teto.
    pub auto_ceiling: String,
    pub reasoning_qualified: bool,
    pub thinking_toggle: bool,
    /// `None` quando o modelo não atende o modo.
    pub chat: Option<ModeInfo>,
    pub agent: Option<ModeInfo>,
}

impl ModelProfileInfo {
    /// Modelo de um servidor sem `cia`: um degrau só, sem padrões e sem raciocínio configurável.
    pub fn fixed(context_length: u32) -> Self {
        let name = tier_name(context_length);
        Self {
            fixed: true,
            tiers: vec![TierInfo {
                name: name.clone(),
                tokens: context_length,
                max_output: None,
                compact: None,
                experimental: false,
                admissible: true,
            }],
            auto_ceiling: name,
            reasoning_qualified: false,
            thinking_toggle: false,
            chat: None,
            agent: None,
        }
    }

    pub fn mode(&self, mode: Mode) -> Option<&ModeInfo> {
        match mode {
            Mode::Chat => self.chat.as_ref(),
            Mode::Agent => self.agent.as_ref(),
        }
    }

    pub fn tier(&self, name: &str) -> Option<&TierInfo> {
        self.tiers
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// O degrau que o modo automático usa. Se o teto declarado não existe, cai no maior degrau
    /// não experimental (ou, sem ele, no maior).
    fn auto_tier(&self, warnings: &mut Vec<String>) -> Option<&TierInfo> {
        if let Some(t) = self.tier(&self.auto_ceiling) {
            return Some(t);
        }
        let fallback = self
            .tiers
            .iter()
            .filter(|t| !t.experimental)
            .max_by_key(|t| t.tokens)
            .or_else(|| self.tiers.iter().max_by_key(|t| t.tokens));
        warnings.push(format!(
            "O teto automático \"{}\" não existe entre os degraus do modelo.",
            self.auto_ceiling
        ));
        fallback
    }
}

/// Escolhas do usuário para um modelo num modo. Só o que ele mudou.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModePrefs {
    pub context: Option<ContextChoice>,
    pub thinking: Option<Thinking>,
    pub effort: Option<EffortLevel>,
    /// Inclui `max_tokens`.
    pub sampling: SamplingFields,
}

impl ModePrefs {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// O perfil final de um modelo num modo, pronto para a requisição e para o motor.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedProfile {
    pub mode: Mode,
    /// O que vai em `X-CIA-Context`.
    pub context: ContextChoice,
    /// Degrau que define a janela: o teto no automático, o escolhido no manual.
    pub tier: Option<String>,
    /// Janela do motor, em tokens (0 se o modelo não declara degraus).
    pub window_tokens: u32,
    pub compact_threshold: Option<u32>,
    pub max_output: Option<u32>,
    /// Saída máxima efetiva: a sobrescrita ou o padrão do modo, limitada à saída do degrau.
    pub max_tokens: Option<u32>,
    pub thinking: Thinking,
    /// O modelo não tem raciocínio qualificado: ligado não é possível.
    pub thinking_forced_off: bool,
    /// Esforço efetivo; `None` com o raciocínio desligado ou sem esforço declarado.
    pub effort: Option<EffortLevel>,
    /// As sobrescritas de amostragem válidas (as que vão no cabeçalho).
    pub sampling_overrides: SamplingFields,
    /// Valor do cabeçalho `X-CIA-Sampling`.
    pub sampling_header: String,
    /// O modelo veio sem `cia`: `thinking` e `effort` não valem, o app mantém o comportamento antigo.
    pub fixed: bool,
    pub warnings: Vec<String>,
}

impl ResolvedProfile {
    /// Valor do cabeçalho `X-CIA-Context`.
    pub fn context_header(&self) -> &str {
        self.context.header_value()
    }
}

/// Combina o perfil do servidor com as escolhas do usuário para um modo.
///
/// `experimental_effort` libera os níveis que o servidor marca como experimentais. Nada aqui
/// falha: o que não serve vira o padrão do servidor, com um aviso em `warnings`.
pub fn resolve(
    info: &ModelProfileInfo,
    prefs: &ModePrefs,
    mode: Mode,
    experimental_effort: bool,
) -> ResolvedProfile {
    let mut warnings = Vec::new();
    let no_mode = ModeInfo::default();
    let mode_info = info.mode(mode).unwrap_or(&no_mode);

    // Contexto: um degrau manual que não existe volta ao automático.
    let manual = match &prefs.context {
        Some(ContextChoice::Tier(name)) => {
            let found = info.tier(name);
            if found.is_none() {
                warnings.push(format!(
                    "O degrau de contexto \"{name}\" não existe neste modelo; usando o automático."
                ));
            }
            found
        }
        _ => None,
    };
    let (context, tier) = match manual {
        Some(t) => (ContextChoice::Tier(t.name.clone()), Some(t)),
        None => (ContextChoice::Auto, info.auto_tier(&mut warnings)),
    };
    let max_output = tier.and_then(|t| t.max_output);

    // Amostragem: só as sobrescritas, dentro das faixas e da saída do degrau.
    let mut sampling = prefs.sampling;
    sampling.sanitize(mode.id(), &mut warnings);
    if let (Some(v), Some(cap)) = (sampling.max_tokens, max_output)
        && v > cap
    {
        warnings.push(format!(
            "max_tokens = {v} passa da saída máxima do degrau ({cap}) e foi descartado."
        ));
        sampling.max_tokens = None;
    }
    let max_tokens = sampling
        .max_tokens
        .or(mode_info.max_tokens)
        .map(|v| max_output.map_or(v, |cap| v.min(cap)));

    // Raciocínio.
    let default_thinking = mode_info.thinking;
    let forced_off = !info.reasoning_qualified;
    let mut thinking_override = None;
    let thinking = if forced_off {
        if prefs.thinking == Some(Thinking::On) {
            warnings.push(
                "Este modelo não tem raciocínio qualificado; o raciocínio fica desligado.".into(),
            );
        }
        if !info.fixed {
            thinking_override = Some(Thinking::Off);
        }
        Thinking::Off
    } else {
        match prefs.thinking {
            Some(t) if info.thinking_toggle || t == default_thinking => {
                thinking_override = Some(t);
                t
            }
            Some(_) => {
                warnings.push(
                    "Este modelo não permite ligar ou desligar o raciocínio; usando o padrão."
                        .into(),
                );
                default_thinking
            }
            None => default_thinking,
        }
    };

    // Esforço: a escolha vale se for livre, ou experimental com o interruptor ligado.
    let mut effort_override = None;
    let effort = if thinking == Thinking::Off {
        None
    } else {
        match prefs.effort {
            Some(level) => {
                let allowed = mode_info.effort.default == Some(level)
                    || mode_info.effort.selectable.contains(&level)
                    || (experimental_effort && mode_info.effort.experimental.contains(&level));
                if allowed {
                    effort_override = Some(level);
                    Some(level)
                } else {
                    warnings.push(format!(
                        "O esforço \"{level}\" não está liberado para este modelo; usando o padrão."
                    ));
                    mode_info.effort.default
                }
            }
            None => mode_info.effort.default,
        }
    };

    let sampling_header = sampling_header(mode, thinking_override, effort_override, &sampling);
    ResolvedProfile {
        mode,
        context,
        tier: tier.map(|t| t.name.clone()),
        window_tokens: tier.map_or(0, |t| t.tokens),
        compact_threshold: tier.and_then(|t| t.compact),
        max_output,
        max_tokens,
        thinking,
        thinking_forced_off: forced_off,
        effort,
        sampling_overrides: sampling,
        sampling_header,
        fixed: info.fixed,
        warnings,
    }
}

/// Monta o `X-CIA-Sampling`: `v`, `mode` e `apply`, depois os campos em ordem alfabética.
fn sampling_header(
    mode: Mode,
    thinking: Option<Thinking>,
    effort: Option<EffortLevel>,
    s: &SamplingFields,
) -> String {
    let mut parts = vec![
        format!("v={SAMPLING_HEADER_VERSION}"),
        format!("mode={}", mode.id()),
        "apply=override".to_owned(),
    ];
    let mut fields: Vec<(&str, String)> = Vec::new();
    let num = |v: Option<f64>| v.map(number);
    fields.push((
        "effort",
        effort.map(|e| e.id().to_owned()).unwrap_or_default(),
    ));
    fields.push((
        "max_tokens",
        s.max_tokens.map(|v| v.to_string()).unwrap_or_default(),
    ));
    fields.push(("min_p", num(s.min_p).unwrap_or_default()));
    fields.push((
        "presence_penalty",
        num(s.presence_penalty).unwrap_or_default(),
    ));
    fields.push(("repeat_penalty", num(s.repeat_penalty).unwrap_or_default()));
    fields.push(("temperature", num(s.temperature).unwrap_or_default()));
    fields.push((
        "thinking",
        thinking.map(|t| t.id().to_owned()).unwrap_or_default(),
    ));
    fields.push(("top_k", s.top_k.map(|v| v.to_string()).unwrap_or_default()));
    fields.push(("top_p", num(s.top_p).unwrap_or_default()));
    parts.extend(
        fields
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("{k}={v}")),
    );
    parts.join(", ")
}

/// Número compacto para o cabeçalho: `1` em vez de `1.0`, `0.6` como está.
fn number(v: f64) -> String {
    if v == 0.0 {
        "0".to_owned()
    } else {
        v.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tier(name: &str, tokens: u32, experimental: bool) -> TierInfo {
        TierInfo {
            name: name.into(),
            tokens,
            max_output: Some(8192),
            compact: Some(tokens / 8 * 7),
            experimental,
            admissible: true,
        }
    }

    fn mode_info(
        default: EffortLevel,
        selectable: &[EffortLevel],
        exp: &[EffortLevel],
    ) -> ModeInfo {
        ModeInfo {
            thinking: Thinking::On,
            effort: EffortInfo {
                default: Some(default),
                selectable: selectable.to_vec(),
                experimental: exp.to_vec(),
            },
            sampling: SamplingFields {
                temperature: Some(1.0),
                top_p: Some(0.95),
                top_k: Some(20),
                ..SamplingFields::default()
            },
            sampling_when_thinking_off: SamplingFields::default(),
            max_tokens: Some(8192),
        }
    }

    /// Modelo pesado: o esforço livre é um só; o resto é experimental.
    fn heavy() -> ModelProfileInfo {
        use EffortLevel::*;
        ModelProfileInfo {
            fixed: false,
            tiers: vec![
                tier("32k", 32768, false),
                tier("64k", 65536, false),
                tier("128k", 131072, false),
                tier("256k", 262144, true),
            ],
            auto_ceiling: "128k".into(),
            reasoning_qualified: true,
            thinking_toggle: true,
            chat: Some(mode_info(Low, &[Low], &[Medium, XHigh])),
            agent: Some(mode_info(Medium, &[Medium], &[XHigh])),
        }
    }

    fn resolve_chat(info: &ModelProfileInfo, prefs: &ModePrefs, exp: bool) -> ResolvedProfile {
        resolve(info, prefs, Mode::Chat, exp)
    }

    #[test]
    fn vocabulary_round_trips() {
        for level in EffortLevel::ALL {
            assert_eq!(EffortLevel::parse(level.id()), Some(level));
        }
        assert!(EffortLevel::Low < EffortLevel::Medium && EffortLevel::XHigh < EffortLevel::Max);
        assert_eq!(EffortLevel::parse(" XHigh "), Some(EffortLevel::XHigh));
        assert_eq!(EffortLevel::parse("enorme"), None);
        assert_eq!(EffortLevel::XHigh.label(), "muito alto");
        assert_eq!(Thinking::parse("OFF"), Some(Thinking::Off));
        assert_eq!(Thinking::parse("talvez"), None);
        assert_eq!(ContextChoice::parse("auto"), Some(ContextChoice::Auto));
        assert_eq!(
            ContextChoice::parse("128K"),
            Some(ContextChoice::Tier("128k".into()))
        );
        for bad in [
            "", "k", "0k", "012k", "128", "1.5k", "-1k", "grande", "128kb",
        ] {
            assert_eq!(ContextChoice::parse(bad), None, "{bad}");
        }
        assert_eq!(tier_name(131072), "128k");
        assert_eq!(tier_name(524_288), "512k");
        assert_eq!(tier_name(1_048_576), "1024k");
        assert_eq!(
            ContextChoice::parse("1024K"),
            Some(ContextChoice::Tier("1024k".into()))
        );
    }

    #[test]
    fn sampling_ranges_drop_only_the_bad_field() {
        let mut s = SamplingFields {
            temperature: Some(2.5),
            top_p: Some(0.0),
            top_k: Some(201),
            min_p: Some(1.0),
            presence_penalty: Some(-2.0),
            repeat_penalty: Some(0.4),
            max_tokens: Some(0),
        };
        let mut warnings = Vec::new();
        s.sanitize("chat", &mut warnings);
        assert_eq!(s.temperature, None);
        assert_eq!(s.top_p, None);
        assert_eq!(s.top_k, None);
        assert_eq!(s.min_p, Some(1.0));
        assert_eq!(s.presence_penalty, Some(-2.0));
        assert_eq!(s.repeat_penalty, None);
        assert_eq!(s.max_tokens, None);
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("temperature = 2.5")));
        let mut nan = SamplingFields {
            temperature: Some(f64::NAN),
            ..SamplingFields::default()
        };
        nan.sanitize("chat", &mut Vec::new());
        assert!(nan.is_empty());
    }

    #[test]
    fn auto_uses_the_ceiling_and_manual_uses_the_chosen_tier() {
        let info = heavy();
        let auto = resolve_chat(&info, &ModePrefs::default(), false);
        assert_eq!(auto.context, ContextChoice::Auto);
        assert_eq!(auto.context_header(), "auto");
        assert_eq!(auto.tier.as_deref(), Some("128k"));
        assert_eq!(auto.window_tokens, 131072);
        assert_eq!(auto.compact_threshold, Some(114688));
        assert_eq!(auto.max_output, Some(8192));
        assert!(auto.warnings.is_empty());

        let manual = resolve_chat(
            &info,
            &ModePrefs {
                context: Some(ContextChoice::Tier("64k".into())),
                ..ModePrefs::default()
            },
            false,
        );
        assert_eq!(manual.context_header(), "64k");
        assert_eq!(manual.window_tokens, 65536);
        assert_eq!(manual.compact_threshold, Some(57344));
        assert!(manual.warnings.is_empty());
    }

    #[test]
    fn a_missing_manual_tier_falls_back_to_auto_with_a_warning() {
        let r = resolve_chat(
            &heavy(),
            &ModePrefs {
                context: Some(ContextChoice::Tier("512k".into())),
                ..ModePrefs::default()
            },
            false,
        );
        assert_eq!(r.context, ContextChoice::Auto);
        assert_eq!(r.window_tokens, 131072);
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].contains("512k"), "{:?}", r.warnings);
    }

    #[test]
    fn an_experimental_tier_is_used_only_when_chosen() {
        let info = heavy();
        let auto = resolve_chat(&info, &ModePrefs::default(), true);
        assert_eq!(
            auto.tier.as_deref(),
            Some("128k"),
            "auto nunca escolhe o experimental"
        );
        let chosen = resolve_chat(
            &info,
            &ModePrefs {
                context: Some(ContextChoice::Tier("256k".into())),
                ..ModePrefs::default()
            },
            false,
        );
        assert_eq!(chosen.context_header(), "256k");
        assert_eq!(chosen.window_tokens, 262144);
    }

    #[test]
    fn an_unknown_ceiling_falls_back_to_the_largest_stable_tier() {
        let mut info = heavy();
        info.auto_ceiling = "999k".into();
        let r = resolve_chat(&info, &ModePrefs::default(), false);
        assert_eq!(r.tier.as_deref(), Some("128k"));
        assert_eq!(r.warnings.len(), 1);
    }

    #[test]
    fn heavy_effort_is_locked_without_the_toggle_and_free_with_it() {
        let info = heavy();
        let pick = |level, exp| {
            resolve_chat(
                &info,
                &ModePrefs {
                    effort: Some(level),
                    ..ModePrefs::default()
                },
                exp,
            )
        };
        let locked = pick(EffortLevel::XHigh, false);
        assert_eq!(
            locked.effort,
            Some(EffortLevel::Low),
            "volta ao padrão do modo"
        );
        assert_eq!(locked.warnings.len(), 1);
        assert!(
            !locked.sampling_header.contains("effort"),
            "{}",
            locked.sampling_header
        );

        let unlocked = pick(EffortLevel::XHigh, true);
        assert_eq!(unlocked.effort, Some(EffortLevel::XHigh));
        assert!(unlocked.warnings.is_empty());
        assert!(unlocked.sampling_header.contains("effort=xhigh"));

        // Um nível fora de qualquer lista segue barrado mesmo com o interruptor.
        let never = pick(EffortLevel::Max, true);
        assert_eq!(never.effort, Some(EffortLevel::Low));
        assert_eq!(never.warnings.len(), 1);
        // O nível livre sempre vale.
        let free = pick(EffortLevel::Low, false);
        assert!(free.warnings.is_empty());
        assert!(free.sampling_header.contains("effort=low"));
    }

    #[test]
    fn unqualified_reasoning_forces_thinking_off() {
        let mut info = heavy();
        info.reasoning_qualified = false;
        let r = resolve_chat(
            &info,
            &ModePrefs {
                thinking: Some(Thinking::On),
                effort: Some(EffortLevel::Low),
                ..ModePrefs::default()
            },
            true,
        );
        assert_eq!(r.thinking, Thinking::Off);
        assert!(r.thinking_forced_off);
        assert_eq!(r.effort, None);
        assert_eq!(
            r.sampling_header,
            "v=1, mode=chat, apply=override, thinking=off"
        );
        assert_eq!(r.warnings.len(), 1);
    }

    #[test]
    fn thinking_off_drops_the_effort_and_a_missing_toggle_keeps_the_default() {
        let info = heavy();
        let off = resolve_chat(
            &info,
            &ModePrefs {
                thinking: Some(Thinking::Off),
                effort: Some(EffortLevel::Low),
                ..ModePrefs::default()
            },
            false,
        );
        assert_eq!(off.thinking, Thinking::Off);
        assert_eq!(off.effort, None);
        assert_eq!(
            off.sampling_header,
            "v=1, mode=chat, apply=override, thinking=off"
        );

        let mut no_toggle = heavy();
        no_toggle.thinking_toggle = false;
        let r = resolve_chat(
            &no_toggle,
            &ModePrefs {
                thinking: Some(Thinking::Off),
                ..ModePrefs::default()
            },
            false,
        );
        assert_eq!(r.thinking, Thinking::On);
        assert_eq!(r.warnings.len(), 1);
    }

    #[test]
    fn fixed_models_are_one_tier_with_no_thinking_header() {
        let info = ModelProfileInfo::fixed(32768);
        let r = resolve(&info, &ModePrefs::default(), Mode::Agent, true);
        assert!(r.fixed && r.thinking_forced_off);
        assert_eq!(r.context, ContextChoice::Auto);
        assert_eq!(r.tier.as_deref(), Some("32k"));
        assert_eq!(r.window_tokens, 32768);
        assert_eq!(r.compact_threshold, None);
        assert_eq!(r.max_output, None);
        assert_eq!(r.sampling_header, "v=1, mode=agent, apply=override");
        assert!(r.warnings.is_empty());
    }

    #[test]
    fn max_tokens_is_capped_by_the_tier_output() {
        let info = heavy();
        let over = resolve_chat(
            &info,
            &ModePrefs {
                sampling: SamplingFields {
                    max_tokens: Some(16384),
                    ..SamplingFields::default()
                },
                ..ModePrefs::default()
            },
            false,
        );
        assert_eq!(over.sampling_overrides.max_tokens, None);
        assert_eq!(over.max_tokens, Some(8192));
        assert_eq!(over.warnings.len(), 1);
        let ok = resolve_chat(
            &info,
            &ModePrefs {
                sampling: SamplingFields {
                    max_tokens: Some(4096),
                    ..SamplingFields::default()
                },
                ..ModePrefs::default()
            },
            false,
        );
        assert_eq!(ok.max_tokens, Some(4096));
        assert!(ok.sampling_header.ends_with("max_tokens=4096"));
    }

    #[test]
    fn out_of_range_overrides_never_reach_the_header() {
        let r = resolve_chat(
            &heavy(),
            &ModePrefs {
                sampling: SamplingFields {
                    temperature: Some(9.0),
                    top_k: Some(40),
                    ..SamplingFields::default()
                },
                ..ModePrefs::default()
            },
            false,
        );
        assert_eq!(
            r.sampling_header,
            "v=1, mode=chat, apply=override, top_k=40"
        );
        assert_eq!(r.warnings.len(), 1);
    }

    #[test]
    fn the_sampling_header_is_stable_and_alphabetical() {
        let prefs = ModePrefs {
            thinking: Some(Thinking::On),
            effort: Some(EffortLevel::Medium),
            sampling: SamplingFields {
                temperature: Some(0.6),
                top_p: Some(0.95),
                top_k: Some(20),
                min_p: Some(0.0),
                presence_penalty: Some(-0.5),
                repeat_penalty: Some(1.1),
                max_tokens: Some(4096),
            },
            ..ModePrefs::default()
        };
        let r = resolve(&heavy(), &prefs, Mode::Agent, false);
        assert_eq!(
            r.sampling_header,
            "v=1, mode=agent, apply=override, effort=medium, max_tokens=4096, min_p=0, \
             presence_penalty=-0.5, repeat_penalty=1.1, temperature=0.6, thinking=on, \
             top_k=20, top_p=0.95"
        );
        let whole = ModePrefs {
            sampling: SamplingFields {
                temperature: Some(1.0),
                ..SamplingFields::default()
            },
            ..ModePrefs::default()
        };
        assert_eq!(
            resolve_chat(&heavy(), &whole, false).sampling_header,
            "v=1, mode=chat, apply=override, temperature=1"
        );
        assert_eq!(
            resolve_chat(&heavy(), &ModePrefs::default(), false).sampling_header,
            "v=1, mode=chat, apply=override"
        );
        assert!(r.sampling_header.len() <= 512);
    }

    #[test]
    fn a_missing_mode_resolves_to_empty_defaults() {
        let mut info = heavy();
        info.agent = None;
        let r = resolve(&info, &ModePrefs::default(), Mode::Agent, false);
        assert_eq!(r.thinking, Thinking::Off);
        assert_eq!(r.effort, None);
        assert_eq!(r.max_tokens, None);
        assert_eq!(r.sampling_header, "v=1, mode=agent, apply=override");
    }
}
