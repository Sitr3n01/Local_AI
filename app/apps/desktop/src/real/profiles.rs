//! Perfis dos modelos no backend real: preferências por modelo e modo, resolução do perfil de
//! cada rodada e a recarga do servidor.

use std::time::{Duration, Instant};

use app_core::arbiter::Mode;
use app_core::profiles::{ContextChoice, EffortLevel, ModelProfileInfo, ResolvedProfile, resolve};

use super::profile_map::profile_info;
use super::{Inner, lock};
use crate::backend::{
    ChatEvent, EventSink, Prefs, PrefsSaved, PrefsView, Reloading, RunMode, apply_prefs,
};

/// Por quanto tempo vale a última leitura de `gate.reloading` do status.
const RELOADING_TTL: Duration = Duration::from_millis(1000);

impl Inner {
    /// O perfil de `model` num modo, com as escolhas guardadas e o interruptor de esforço
    /// experimental de agora. Um modelo que a lista não traz fica sem degraus (janela
    /// desconhecida). `context` é um degrau só desta rodada no lugar do guardado (o "Tentar com
    /// 512k" de uma recusa); um valor que não é degrau é ignorado.
    pub(super) fn resolve_profile(
        &self,
        model: &str,
        mode: Mode,
        context: Option<&str>,
    ) -> ResolvedProfile {
        let info = self
            .model_info(model)
            .map_or_else(profile_info_unknown, |m| profile_info(&m));
        let mut prefs = lock(&self.prefs).get(model, mode);
        if let Some(choice) = context.and_then(ContextChoice::parse) {
            prefs.context = Some(choice);
        }
        let experimental = self.env.settings().experimental_effort;
        let mut resolved = resolve(&info, &prefs, mode, experimental);
        if info.tiers.is_empty() {
            // Sem janela conhecida não há teto a declarar; isso não é aviso para o usuário.
            resolved.warnings.retain(|w| !w.contains("teto automático"));
        }
        resolved
    }

    /// Esforço de um modelo sem `cia` (servidor antigo), que só entende `low`, `medium` e `high`:
    /// a escolha guardada do modelo ou, sem ela, o esforço global de antes. Nunca vem do pedido.
    pub(super) fn legacy_effort(&self, model: &str, mode: Mode) -> &'static str {
        let level = lock(&self.prefs)
            .get(model, mode)
            .effort
            .unwrap_or_else(|| self.env.settings().effort.into());
        match level {
            EffortLevel::Low => "low",
            EffortLevel::Medium => "medium",
            _ => "high",
        }
    }

    /// Mostra cada aviso do perfil uma vez só (até as escolhas do modelo mudarem).
    pub(super) fn announce(
        &self,
        sink: &EventSink,
        model: &str,
        mode: Mode,
        warnings: &[String],
    ) -> Result<(), String> {
        for warning in warnings {
            let key = format!("{model}\u{1f}{}\u{1f}{warning}", mode.id());
            if lock(&self.announced).insert(key) {
                super::sink::emit(
                    sink,
                    ChatEvent::Notice {
                        message: warning.clone(),
                    },
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn prefs_view(&self, model: &str) -> PrefsView {
        PrefsView::of(&lock(&self.prefs), model)
    }

    /// Valida, guarda no arquivo e devolve como ficou. `None` apaga as escolhas do modo.
    pub(super) fn prefs_write(
        &self,
        model: &str,
        mode: RunMode,
        prefs: Option<&Prefs>,
    ) -> Result<PrefsSaved, String> {
        let model = model.trim();
        if model.is_empty() {
            return Err("Escolha um modelo antes de mudar as preferências.".into());
        }
        let info = self.model_info(model).map(|m| profile_info(&m));
        let experimental = self.env.settings().experimental_effort;
        let mut data = lock(&self.prefs);
        let mut next = data.clone();
        let warnings = apply_prefs(&mut next, model, mode, prefs, info.as_ref(), experimental);
        self.prefs_store
            .save(&next)
            .map_err(|e| format!("Não foi possível gravar as preferências do modelo: {e:#}"))?;
        *data = next;
        let saved = PrefsSaved {
            prefs: PrefsView::of(&data, model),
            warnings,
        };
        drop(data);
        // Um aviso que o usuário acabou de ver (ou resolver) pode valer de novo.
        let prefix = format!("{model}\u{1f}");
        lock(&self.announced).retain(|k| !k.starts_with(&prefix));
        Ok(saved)
    }

    /// A recarga do modelo que o status do servidor mostra (`gate.reloading`), com cache curto.
    /// Qualquer falha ao olhar o status vale como "sem recarga".
    pub(super) async fn reloading(&self) -> Option<Reloading> {
        if let Some((at, value)) = lock(&self.reloading_cache).clone()
            && at.elapsed() < RELOADING_TTL
        {
            return value;
        }
        let value = match self.env.client() {
            Ok(client) => client.status().await.ok().and_then(|s| {
                s.gate.reloading.map(|r| Reloading {
                    model: r.model,
                    tier: Some(r.tier).filter(|t| !t.is_empty()),
                    reason: r.reason,
                })
            }),
            Err(_) => None,
        };
        *lock(&self.reloading_cache) = Some((Instant::now(), value.clone()));
        value
    }
}

/// Perfil de um modelo que a lista do servidor não traz.
fn profile_info_unknown() -> ModelProfileInfo {
    let mut info = ModelProfileInfo::fixed(0);
    info.tiers.clear();
    info.auto_ceiling.clear();
    info
}
