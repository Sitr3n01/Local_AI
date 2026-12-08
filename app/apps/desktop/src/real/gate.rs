//! O servidor visto pelo árbitro: o status do edge diz se outro app segura a vaga.

use std::sync::{Arc, Mutex, PoisonError};

use app_core::arbiter::ServerGate;
use app_core::settings::Settings;
use async_trait::async_trait;
use edge_client::{CredentialSource, EdgeClient, EdgeError};

/// Fonte de chave que pode ser compartilhada entre tarefas.
pub type SharedCredential = Arc<dyn CredentialSource + Send + Sync>;

/// Configurações e chave de inferência: o necessário para montar um [`EdgeClient`] na hora.
pub struct EdgeEnv {
    settings: Mutex<Settings>,
    inference: SharedCredential,
}

impl EdgeEnv {
    pub fn new(settings: Settings, inference: SharedCredential) -> Self {
        Self {
            settings: Mutex::new(settings),
            inference,
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn set_settings(&self, settings: Settings) {
        *self.settings.lock().unwrap_or_else(PoisonError::into_inner) = settings;
    }

    /// Cliente com o endereço e a chave de agora (a chave é lida a cada chamada).
    pub fn client(&self) -> Result<EdgeClient, EdgeError> {
        let settings = self.settings();
        let client = EdgeClient::new(&settings.edge_base_url, self.inference.api_key()?)?;
        match settings.edge_status_url.as_deref().map(str::trim) {
            Some(url) if !url.is_empty() => client.with_status_url(url),
            _ => Ok(client),
        }
    }
}

/// Gate de produção: lê `GET /api/v1/status`.
///
/// Só é consultado pelo árbitro quando o app não segura a vaga, então a requisição ativa
/// que o servidor mostra é sempre de outro cliente.
pub struct EdgeGate {
    env: Arc<EdgeEnv>,
}

impl EdgeGate {
    pub fn new(env: Arc<EdgeEnv>) -> Self {
        Self { env }
    }
}

#[async_trait]
impl ServerGate for EdgeGate {
    async fn external_busy(&self) -> anyhow::Result<Option<String>> {
        let status = self.env.client()?.status().await?;
        if let Some(reason) = status.busy_reason() {
            return Ok(Some(reason));
        }
        // Gente na fila sem ninguém ativo: o servidor está trocando de vez; também é ocupado.
        Ok((status.gate.queued > 0).then(|| "O servidor local tem pedidos na fila.".to_owned()))
    }
}

/// Resultado de olhar o servidor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe {
    Free,
    Busy(String),
    Down(String),
}

impl Probe {
    pub fn from_gate(answer: anyhow::Result<Option<String>>) -> Self {
        match answer {
            Ok(None) => Self::Free,
            Ok(Some(reason)) => Self::Busy(reason),
            Err(e) => match e.downcast_ref::<EdgeError>() {
                Some(edge) => Self::Down(edge.to_string()),
                None => Self::Down(format!("Não foi possível verificar o servidor: {e}")),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_names_the_server_down_state() {
        let down = Probe::from_gate(Err(anyhow::Error::new(EdgeError::NotRunning)));
        assert_eq!(
            down,
            Probe::Down("O servidor local não está rodando.".into())
        );
        let other = Probe::from_gate(Err(anyhow::anyhow!("x")));
        assert!(matches!(other, Probe::Down(m) if m.contains("Não foi possível verificar")));
        assert_eq!(Probe::from_gate(Ok(None)), Probe::Free);
        assert_eq!(
            Probe::from_gate(Ok(Some("ocupado".into()))),
            Probe::Busy("ocupado".into())
        );
    }
}
