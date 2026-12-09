//! Chave de API guardada no Gerenciador de Credenciais do Windows (`CredReadW`).
//!
//! O servidor local grava as credenciais com o `cia-credential.exe`, como credenciais genéricas
//! no alvo `CIA Local AI/<nome>`. Este módulo só lê; o segredo nunca é impresso nem registrado.

use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
use windows_sys::Win32::Security::Credentials::{
    CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
};

use crate::credential::CredentialSource;
use crate::error::{EdgeError, Result};

/// Alvo da chave das rotas OpenAI-compatíveis (`/v1/chat/completions`, `/v1/models`).
pub const INFERENCE_TARGET: &str = "CIA Local AI/inference";
/// Alvo do token do gateway Claude (rota Anthropic `/v1/messages`).
pub const CLAUDE_GATEWAY_TARGET: &str = "CIA Local AI/claude-gateway";

/// Lê a chave de um alvo do Gerenciador de Credenciais.
#[derive(Clone, PartialEq, Eq)]
pub struct WindowsCredential {
    target: String,
}

impl WindowsCredential {
    /// Lê o alvo informado (por exemplo `CIA Local AI/inference`).
    pub fn new(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
        }
    }

    /// Chave de inferência (rotas OpenAI-compatíveis).
    pub fn inference() -> Self {
        Self::new(INFERENCE_TARGET)
    }

    /// Token do gateway Claude (rota Anthropic).
    pub fn claude_gateway() -> Self {
        Self::new(CLAUDE_GATEWAY_TARGET)
    }

    /// O alvo lido (não é segredo).
    pub fn target(&self) -> &str {
        &self.target
    }
}

impl std::fmt::Debug for WindowsCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowsCredential")
            .field("target", &self.target)
            .finish()
    }
}

impl CredentialSource for WindowsCredential {
    fn api_key(&self) -> Result<Option<String>> {
        let target: Vec<u16> = self.target.encode_utf16().chain(Some(0)).collect();
        let mut raw: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `target` termina em zero e vive durante a chamada; `raw` é uma saída válida.
        let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) };
        if ok == 0 {
            // SAFETY: sem argumentos; lê o último erro da própria thread.
            let code = unsafe { GetLastError() };
            return if code == ERROR_NOT_FOUND {
                Ok(None)
            } else {
                Err(EdgeError::CredentialStore { code })
            };
        }
        if raw.is_null() {
            return Ok(None);
        }
        // SAFETY: `CredReadW` teve sucesso e `raw` não é nulo, então aponta para uma CREDENTIALW
        // válida cujo blob tem `CredentialBlobSize` bytes. O segredo é copiado dentro deste bloco;
        // nenhuma referência ao buffer sai dele.
        let secret = unsafe {
            let cred = &*raw;
            let bytes = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                &[][..]
            } else {
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
            };
            String::from_utf8_lossy(bytes).trim().to_owned()
        };
        // SAFETY: `raw` veio do `CredReadW` e não é mais lido depois daqui.
        unsafe { CredFree(raw.cast()) };
        Ok((!secret.is_empty()).then_some(secret))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_match_the_server_naming() {
        assert_eq!(
            WindowsCredential::inference().target(),
            "CIA Local AI/inference"
        );
        assert_eq!(
            WindowsCredential::claude_gateway().target(),
            "CIA Local AI/claude-gateway"
        );
    }

    #[test]
    fn missing_target_is_none_and_debug_hides_nothing_secret() {
        // Alvo que não existe: nunca toca nas credenciais reais.
        let source = WindowsCredential::new("IA_SH_2 test/does-not-exist-7f3a");
        assert_eq!(source.api_key().unwrap(), None);
        assert!(format!("{source:?}").contains("does-not-exist"));
    }
}
