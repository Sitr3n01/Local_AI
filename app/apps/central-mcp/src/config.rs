//! Configuração vinda do ambiente (o app define as variáveis ao lançar o motor).

use std::path::PathBuf;

/// Configuração da ponte.
#[derive(Clone)]
pub struct Config {
    /// Arquivo do banco de memória (aberto só para leitura).
    pub db: PathBuf,
    /// Caminho completo do pipe do app.
    pub pipe: String,
    /// Segredo da sessão.
    pub token: String,
    /// Identificador da sessão.
    pub session: String,
    /// Quem está usando (motor/modelo), para o aviso e a auditoria.
    pub subject: String,
}

const VARS: [&str; 5] = [
    "IA_SH_MEMORY_DB",
    "IA_SH_PIPE",
    "IA_SH_TOKEN",
    "IA_SH_SESSION",
    "IA_SH_SUBJECT",
];

impl Config {
    /// Lê as cinco variáveis. Falta de qualquer uma (ou valor vazio) é erro.
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let values: Vec<Option<String>> = VARS
            .iter()
            .map(|k| get(k).filter(|v| !v.trim().is_empty()))
            .collect();
        let missing: Vec<&str> = VARS
            .iter()
            .zip(&values)
            .filter(|(_, v)| v.is_none())
            .map(|(k, _)| *k)
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "central-mcp: configuração incompleta, faltam: {}",
                missing.join(", ")
            ));
        }
        let mut it = values.into_iter().map(Option::unwrap_or_default);
        Ok(Self {
            db: PathBuf::from(it.next().unwrap_or_default()),
            pipe: it.next().unwrap_or_default(),
            token: it.next().unwrap_or_default(),
            session: it.next().unwrap_or_default(),
            subject: it.next().unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_every_variable() {
        let err = Config::from_lookup(|k| (k == "IA_SH_PIPE").then(|| "p".to_owned()))
            .err()
            .unwrap();
        assert!(err.contains("IA_SH_MEMORY_DB") && err.contains("IA_SH_TOKEN"));
        assert!(!err.contains("IA_SH_PIPE"));
        let blank = Config::from_lookup(|_| Some("  ".into())).err().unwrap();
        assert!(blank.contains("IA_SH_SUBJECT"));
        assert!(Config::from_lookup(|k| Some(format!("v-{k}"))).is_ok());
    }
}
