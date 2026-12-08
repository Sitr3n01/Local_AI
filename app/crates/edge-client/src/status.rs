//! Estado do edge (`GET /api/v1/status`, no plano de controle, sem credencial).

use serde::Deserialize;
use serde_json::Value;

/// Fila de admissão do edge (`gate`, nomes iguais aos do servidor). Os campos nomeados
/// (`active_client` em diante) só existem em servidores novos e ficam `None` nos antigos.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(from = "RawGate")]
pub struct GateStatus {
    /// Requisições segurando a vaga de inferência.
    pub active: u32,
    /// Requisições esperando vaga.
    pub queued: u32,
    pub max_active: Option<u32>,
    pub max_queue: Option<u32>,
    pub wait_timeout_seconds: Option<u32>,
    /// Espera máxima na fila dos clientes de agente.
    pub agent_wait_timeout_seconds: Option<u32>,
    /// Pedidos recusados desde que o servidor subiu.
    pub rejected_total: Option<u64>,
    /// Pedidos que esgotaram a espera na fila.
    pub timed_out_total: Option<u64>,
    /// Rótulo do cliente que segura a vaga (`X-CIA-Client`).
    pub active_client: Option<String>,
    /// Modelo da requisição ativa.
    pub active_model: Option<String>,
    /// Há quanto tempo (ms) o cliente ativo segura a vaga.
    pub active_for_ms: Option<u64>,
    /// Há quanto tempo (ms) espera o primeiro da fila; zero sem fila.
    pub oldest_wait_ms: Option<u64>,
    /// Tempo médio (ms) que as últimas requisições seguraram a vaga.
    pub mean_service_ms: Option<u64>,
    /// Recarga de contexto em andamento (`gate.reloading`); `None` quando não há.
    pub reloading: Option<Reloading>,
}

/// Recarga do modelo em andamento: o app mostra "ampliando o contexto".
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Reloading {
    pub model: String,
    pub tier: String,
    /// `cold`, `switch`, `grow` ou `retry-grow`.
    pub reason: String,
    pub since_ms: u64,
}

/// Forma do `gate` no fio. Também aceita `oldest_wait_seconds` (servidores e mocks antigos).
#[derive(Default, Deserialize)]
#[serde(default)]
struct RawGate {
    active: u32,
    #[serde(alias = "waiting")]
    queued: u32,
    max_active: Option<u32>,
    max_queue: Option<u32>,
    wait_timeout_seconds: Option<u32>,
    agent_wait_timeout_seconds: Option<u32>,
    rejected_total: Option<u64>,
    timed_out_total: Option<u64>,
    active_client: Option<String>,
    active_model: Option<String>,
    active_for_ms: Option<u64>,
    oldest_wait_ms: Option<u64>,
    oldest_wait_seconds: Option<f64>,
    mean_service_ms: Option<u64>,
    reloading: Option<Reloading>,
}

impl From<RawGate> for GateStatus {
    fn from(r: RawGate) -> Self {
        Self {
            active: r.active,
            queued: r.queued,
            max_active: r.max_active,
            max_queue: r.max_queue,
            wait_timeout_seconds: r.wait_timeout_seconds,
            agent_wait_timeout_seconds: r.agent_wait_timeout_seconds,
            rejected_total: r.rejected_total,
            timed_out_total: r.timed_out_total,
            active_client: r.active_client,
            active_model: r.active_model,
            active_for_ms: r.active_for_ms,
            oldest_wait_ms: r.oldest_wait_ms.or_else(|| {
                r.oldest_wait_seconds
                    .filter(|s| s.is_finite() && *s >= 0.0)
                    .map(|s| (s * 1000.0).round() as u64)
            }),
            mean_service_ms: r.mean_service_ms,
            reloading: r.reloading,
        }
    }
}

/// Resumo tipado do status, mais o JSON cru.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeStatus {
    /// O edge está pronto para atender.
    pub ready: bool,
    pub version: Option<String>,
    pub uptime_seconds: Option<u64>,
    /// Modelo carregado (vazio no servidor vira `None`).
    pub active_model: Option<String>,
    pub upstream_reachable: Option<bool>,
    /// O edge está em manutenção (drenando).
    pub draining: bool,
    pub gate: GateStatus,
    /// Degrau carregado de cada modelo (`models[i].loaded_tier`), só dos que o status lista.
    pub models: Vec<ModelStatus>,
    /// O JSON completo, para quem precisar de mais campos.
    pub raw: Value,
}

/// Um modelo listado em `models` do status.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelStatus {
    pub id: Option<String>,
    /// Nome do degrau carregado, ou `None` quando o modelo não está carregado.
    pub loaded_tier: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Wire {
    ready: bool,
    version: Option<String>,
    uptime_seconds: Option<u64>,
    active_model: Option<String>,
    upstream: Upstream,
    maintenance: Maintenance,
    gate: GateStatus,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Upstream {
    reachable: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Maintenance {
    draining: bool,
}

impl EdgeStatus {
    /// Monta o status a partir do JSON; campos ausentes ficam com o valor neutro.
    pub fn from_json(raw: Value) -> Result<Self, serde_json::Error> {
        let w: Wire = serde_json::from_value(raw.clone())?;
        Ok(Self {
            ready: w.ready,
            version: w.version,
            uptime_seconds: w.uptime_seconds,
            active_model: w.active_model.filter(|m| !m.is_empty()),
            upstream_reachable: w.upstream.reachable,
            draining: w.maintenance.draining,
            gate: w.gate,
            models: models_of(&raw),
            raw,
        })
    }

    /// Degrau carregado do modelo `id`, se o status o informa.
    pub fn loaded_tier(&self, id: &str) -> Option<&str> {
        self.models
            .iter()
            .find(|m| m.id.as_deref() == Some(id))
            .and_then(|m| m.loaded_tier.as_deref())
    }

    /// Motivo, em português, de o servidor estar ocupado com outro app; `None` se livre.
    ///
    /// Serve ao árbitro do app: antes de mandar um pedido, ele mostra "ocupado por X"
    /// em vez de receber 429. Cuidado: uma requisição do próprio app também conta como
    /// ativa; quem chama deve ignorar este motivo enquanto ele mesmo segura a vaga.
    pub fn busy_reason(&self) -> Option<String> {
        if self.draining {
            return Some("O servidor local está em manutenção.".into());
        }
        if self.gate.active == 0 {
            return None;
        }
        let mut text = match self.gate.active_client.as_deref().filter(|c| !c.is_empty()) {
            Some(client) => format!("O servidor local está ocupado com {client}"),
            None => "O servidor local está ocupado com outro app".to_string(),
        };
        if let Some(model) = self.gate.active_model.as_deref().filter(|m| !m.is_empty()) {
            text.push_str(&format!(" (modelo {model})"));
        }
        if self.gate.queued > 0 {
            text.push_str(&format!(", com {} na fila", self.gate.queued));
            if let Some(ms) = self.gate.oldest_wait_ms.filter(|ms| *ms > 0) {
                text.push_str(&format!(
                    " (o mais antigo espera {:.0} s)",
                    ms as f64 / 1000.0
                ));
            }
        }
        text.push('.');
        Some(text)
    }
}

/// Lê `models[i].{id, loaded_tier}` sem exigir a forma: um `models` que não é lista é ignorado.
fn models_of(raw: &Value) -> Vec<ModelStatus> {
    let text = |m: &Value, k: &str| {
        m.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    raw.get("models")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter(|m| m.is_object())
                .map(|m| ModelStatus {
                    id: text(m, "id"),
                    loaded_tier: text(m, "loaded_tier"),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn livre_nao_tem_motivo() {
        let s = EdgeStatus::from_json(json!({ "ready": true, "gate": { "active": 0 } })).unwrap();
        assert!(s.ready);
        assert_eq!(s.busy_reason(), None);
    }

    #[test]
    fn json_vazio_e_aceito() {
        let s = EdgeStatus::from_json(json!({})).unwrap();
        assert!(!s.ready);
        assert_eq!(s.busy_reason(), None);
    }

    #[test]
    fn ocupado_com_rotulo_modelo_e_fila() {
        let s = EdgeStatus::from_json(json!({
            "gate": { "active": 1, "queued": 2, "active_client": "Claude Local",
                      "active_model": "qwen", "oldest_wait_ms": 12400 }
        }))
        .unwrap();
        assert_eq!(
            s.busy_reason().unwrap(),
            "O servidor local está ocupado com Claude Local (modelo qwen), com 2 na fila (o mais antigo espera 12 s)."
        );
    }

    #[test]
    fn campos_novos_do_gate_e_nome_antigo_em_segundos() {
        let s = EdgeStatus::from_json(json!({
            "gate": { "active": 1, "queued": 1, "max_active": 1, "max_queue": 8,
                      "wait_timeout_seconds": 60, "agent_wait_timeout_seconds": 600,
                      "rejected_total": 3, "timed_out_total": 2, "active_client": "ia-sh-2",
                      "active_model": "qwen", "active_for_ms": 4500, "oldest_wait_ms": 1500,
                      "mean_service_ms": 9000 }
        }))
        .unwrap();
        let g = &s.gate;
        assert_eq!(g.agent_wait_timeout_seconds, Some(600));
        assert_eq!((g.rejected_total, g.timed_out_total), (Some(3), Some(2)));
        assert_eq!(
            (g.active_for_ms, g.mean_service_ms),
            (Some(4500), Some(9000))
        );
        assert_eq!(g.oldest_wait_ms, Some(1500));
        let old = EdgeStatus::from_json(json!({
            "gate": { "active": 1, "queued": 1, "oldest_wait_seconds": 5.0 }
        }))
        .unwrap();
        assert_eq!(old.gate.oldest_wait_ms, Some(5000));
        let idle = EdgeStatus::from_json(json!({ "gate": { "active": 0 } })).unwrap();
        assert_eq!(idle.gate.oldest_wait_ms, None);
        assert_eq!(idle.gate.active_client, None);
    }

    #[test]
    fn ocupado_sem_rotulo() {
        let s = EdgeStatus::from_json(json!({ "gate": { "active": 1 } })).unwrap();
        assert_eq!(
            s.busy_reason().unwrap(),
            "O servidor local está ocupado com outro app."
        );
    }

    #[test]
    fn manutencao_e_modelo_vazio() {
        let s = EdgeStatus::from_json(json!({
            "active_model": "", "maintenance": { "draining": true }
        }))
        .unwrap();
        assert_eq!(s.active_model, None);
        assert!(s.busy_reason().unwrap().contains("manutenção"));
    }

    #[test]
    fn degrau_carregado_e_recarga() {
        let s = EdgeStatus::from_json(json!({
            "models": [{ "id": "a", "loaded_tier": "64k" }, { "id": "b", "loaded_tier": null }],
            "gate": { "active": 1, "reloading": {
                "model": "a", "tier": "128k", "reason": "grow", "since_ms": 900 } }
        }))
        .unwrap();
        assert_eq!(s.loaded_tier("a"), Some("64k"));
        assert_eq!(s.loaded_tier("b"), None);
        let r = s.gate.reloading.unwrap();
        assert_eq!(
            (r.model.as_str(), r.reason.as_str(), r.since_ms),
            ("a", "grow", 900)
        );
        let old =
            EdgeStatus::from_json(json!({ "models": "x", "gate": { "reloading": null } })).unwrap();
        assert!(old.models.is_empty() && old.gate.reloading.is_none());
    }
}
