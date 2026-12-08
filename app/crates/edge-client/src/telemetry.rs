//! Telemetria: as requisições do edge (`GET /api/v1/inference`, no plano de controle) e o
//! snapshot do monitor do servidor (`cia-monitor`, `GET /api/snapshot`).
//!
//! Os dois só leem: nenhum carrega modelo nem pede inferência.

use std::time::Duration;

use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{EdgeError, Result, check, is_loopback, join, parse_url};

/// Uma requisição segurando a vaga agora (`live[]`).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct LiveRequest {
    pub model: String,
    /// `prompt` até o primeiro token (leitura do prompt ou carga do modelo); `generating` depois.
    pub phase: String,
    /// Tokens gerados até agora.
    pub output_tokens: u32,
    /// Velocidade da geração, quando o edge já mediu.
    pub tokens_per_second: Option<f64>,
    /// Teto de saída do perfil.
    pub max_output_tokens: Option<u32>,
    pub elapsed_ms: u64,
}

/// Uma requisição terminada (`recent[]`).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct FinishedRequest {
    pub model: String,
    pub started_at: String,
    /// Tokens do prompt, como o runtime contou.
    pub prompt_tokens: Option<u32>,
    /// Parte do prompt que veio do cache.
    pub cached_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    /// Velocidade da leitura do prompt.
    pub prompt_tokens_per_second: Option<f64>,
    /// Velocidade da geração (decode).
    pub decode_tokens_per_second: Option<f64>,
    /// Código HTTP da resposta.
    pub status: Option<u16>,
    pub duration_ms: Option<u64>,
}

/// Resposta de `GET /api/v1/inference`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Inference {
    pub live: Vec<LiveRequest>,
    /// Da mais nova para a mais antiga.
    pub recent: Vec<FinishedRequest>,
}

impl Inference {
    /// Lê o JSON do edge; campos ausentes ficam vazios.
    pub fn from_json(raw: &Value) -> Self {
        serde_json::from_value(raw.clone()).unwrap_or_default()
    }
}

/// Cliente do monitor do servidor (`cia-monitor`): estado da máquina e do edge num só JSON.
///
/// O monitor só responde em loopback e não tem credencial.
#[derive(Clone, Debug)]
pub struct MonitorClient {
    http: Client,
    base_url: Url,
}

/// Prazo curto: o monitor é local, e o painel tenta de novo em seguida.
const MONITOR_TIMEOUT: Duration = Duration::from_millis(1500);
/// O monitor fica 5 portas acima do edge (canary 18090 → 18095; final 8090 → 8095).
const MONITOR_PORT_OFFSET: u16 = 5;

impl MonitorClient {
    /// Cria o cliente com a raiz do monitor (ex.: `http://127.0.0.1:18095`).
    pub fn new(base_url: &str) -> Result<Self> {
        let base_url = parse_url(base_url)?;
        let mut builder = Client::builder().connect_timeout(Duration::from_millis(800));
        if is_loopback(&base_url) {
            builder = builder.no_proxy();
        }
        Ok(Self {
            http: builder.build()?,
            base_url,
        })
    }

    /// O monitor que acompanha o edge em `edge_base_url` (a porta 5 acima).
    pub fn for_edge(edge_base_url: &str) -> Result<Self> {
        let mut url = parse_url(edge_base_url)?;
        if let Some(port) = url.port_or_known_default() {
            let _ = url.set_port(Some(port.saturating_add(MONITOR_PORT_OFFSET)));
        }
        Self::new(url.as_str())
    }

    /// Raiz do monitor.
    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// O snapshot atual (`GET /api/snapshot`), como o monitor o publica.
    pub async fn snapshot(&self) -> Result<Value> {
        let resp = self
            .http
            .get(join(&self.base_url, "/api/snapshot"))
            .timeout(MONITOR_TIMEOUT)
            .send()
            .await?;
        check(resp)
            .await?
            .json()
            .await
            .map_err(|e| EdgeError::Protocol(format!("snapshot do monitor ilegível: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn inference_reads_live_and_recent() {
        let raw = json!({
            "gate": { "active": 1 },
            "live": [{ "model": "qwen", "phase": "generating", "output_tokens": 120,
                       "tokens_per_second": 41.5, "max_output_tokens": 8192, "elapsed_ms": 3000,
                       "context_tokens": 131072, "route": "chat" }],
            "recent": [{ "model": "qwen", "prompt_tokens": 9000, "cached_tokens": 8000,
                         "output_tokens": 300, "decode_tokens_per_second": 40.0, "status": 200 }]
        });
        let inf = Inference::from_json(&raw);
        assert_eq!(inf.live[0].phase, "generating");
        assert_eq!(inf.live[0].tokens_per_second, Some(41.5));
        assert_eq!(inf.recent[0].prompt_tokens, Some(9000));
        assert_eq!(inf.recent[0].decode_tokens_per_second, Some(40.0));
        assert_eq!(Inference::from_json(&json!("x")), Inference::default());
    }

    #[test]
    fn the_monitor_sits_five_ports_above_the_edge() {
        let canary = MonitorClient::for_edge("http://127.0.0.1:18090").unwrap();
        assert_eq!(canary.base_url().as_str(), "http://127.0.0.1:18095/");
        let final_ = MonitorClient::for_edge("http://127.0.0.1:8090").unwrap();
        assert_eq!(final_.base_url().port(), Some(8095));
    }
}
