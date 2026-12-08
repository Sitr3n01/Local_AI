//! Origem da chave de API do edge.

use crate::error::Result;

/// Nome da variável de ambiente lida por [`EnvCredential`].
pub const ENV_VAR: &str = "IA_SH_EDGE_KEY";

/// Quem sabe entregar a chave de API do edge.
///
/// A chave nunca deve aparecer em logs nem na interface. `Ok(None)` significa "sem chave":
/// o servidor responderá 401 e o cliente devolverá [`EdgeError::Credential`](crate::EdgeError::Credential).
pub trait CredentialSource {
    /// Devolve a chave atual, se houver.
    fn api_key(&self) -> Result<Option<String>>;
}

/// Lê a chave da variável de ambiente `IA_SH_EDGE_KEY`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EnvCredential;

impl CredentialSource for EnvCredential {
    fn api_key(&self) -> Result<Option<String>> {
        Ok(std::env::var(ENV_VAR).ok().filter(|k| !k.trim().is_empty()))
    }
}
