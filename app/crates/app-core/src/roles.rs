//! Papéis dos modelos: quais servem ao chat, quais ao agente.
//!
//! O catálogo é uma lista ordenada de regras (`pattern` é um trecho do id do modelo no servidor,
//! sem diferenciar maiúsculas). A primeira regra que casa vale. Um id sem regra é só de chat:
//! o modo agente nunca oferece um modelo sem classificação.

use std::fmt;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// Para que um modelo serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Chat,
    Agent,
    Both,
}

impl Role {
    pub fn allows_chat(self) -> bool {
        matches!(self, Self::Chat | Self::Both)
    }

    pub fn allows_agent(self) -> bool {
        matches!(self, Self::Agent | Self::Both)
    }
}

/// Uma regra do catálogo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleRule {
    pub pattern: String,
    pub role: Role,
    #[serde(default)]
    pub note: String,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    rule: Vec<RoleRule>,
}

/// Regras em ordem; a primeira que casa vale.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoleCatalog {
    rules: Vec<RoleRule>,
}

impl RoleCatalog {
    pub fn new(rules: Vec<RoleRule>) -> Result<Self> {
        if let Some(bad) = rules.iter().find(|r| r.pattern.trim().is_empty()) {
            bail!(
                "Regra de modelo com padrão vazio (papel \"{:?}\").",
                bad.role
            );
        }
        Ok(Self { rules })
    }

    /// Lê um arquivo `modelos.toml` (`[[rule]]` com `pattern`, `role` e `note`).
    pub fn from_toml(text: &str) -> Result<Self> {
        let file: File = toml::from_str(text).context("modelos.toml inválido")?;
        Self::new(file.rule)
    }

    /// Lê o arquivo do usuário, se existir. `Ok(None)` quando não existe.
    pub fn from_file(path: &Path) -> Result<Option<Self>> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml(&text)
                .with_context(|| path.display().to_string())
                .map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("Não foi possível ler {}.", path.display())),
        }
    }

    /// O papel do modelo: a primeira regra que casa, senão só chat.
    pub fn role_of(&self, model_id: &str) -> Role {
        let id = model_id.to_lowercase();
        self.rules
            .iter()
            .find(|r| id.contains(&r.pattern.trim().to_lowercase()))
            .map_or(Role::Chat, |r| r.role)
    }

    pub fn rules(&self) -> &[RoleRule] {
        &self.rules
    }
}

/// Recusa escolhas que o papel não permite (`chat_model` só de agente; `agent_model` sem agente).
pub fn validate_models(
    catalog: &RoleCatalog,
    chat_model: Option<&str>,
    agent_model: Option<&str>,
) -> Result<()> {
    if let Some(id) = chat_model.filter(|m| !m.is_empty())
        && !catalog.role_of(id).allows_chat()
    {
        bail!("O modelo \"{id}\" é só para o modo agente; escolha outro para o chat.");
    }
    if let Some(id) = agent_model.filter(|m| !m.is_empty())
        && !catalog.role_of(id).allows_agent()
    {
        bail!("O modelo \"{id}\" não está liberado para o modo agente; escolha outro.");
    }
    Ok(())
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Chat => "chat",
            Self::Agent => "agent",
            Self::Both => "both",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> RoleCatalog {
        RoleCatalog::from_toml(
            r#"
            [[rule]]
            pattern = "Uncensored"
            role = "chat"
            [[rule]]
            pattern = "qwen"
            role = "both"
            note = "geral"
            [[rule]]
            pattern = "coder"
            role = "agent"
            "#,
        )
        .unwrap()
    }

    #[test]
    fn the_first_matching_rule_wins_ignoring_case() {
        let c = catalog();
        assert_eq!(c.role_of("qwen36-uncensored"), Role::Chat);
        assert_eq!(c.role_of("QWEN36"), Role::Both);
        assert_eq!(c.role_of("my-coder"), Role::Agent);
        assert_eq!(c.rules()[1].note, "geral");
    }

    #[test]
    fn an_unclassified_model_is_chat_only() {
        let c = catalog();
        assert_eq!(c.role_of("desconhecido"), Role::Chat);
        assert!(!c.role_of("desconhecido").allows_agent());
        assert_eq!(RoleCatalog::default().role_of("qualquer"), Role::Chat);
    }

    #[test]
    fn validation_refuses_the_wrong_role() {
        let c = catalog();
        assert!(validate_models(&c, Some("qwen36"), Some("qwen36")).is_ok());
        assert!(validate_models(&c, None, None).is_ok());
        let err = validate_models(&c, Some("my-coder"), None).unwrap_err();
        assert!(err.to_string().contains("só para o modo agente"), "{err}");
        let err = validate_models(&c, None, Some("x-uncensored")).unwrap_err();
        assert!(err.to_string().contains("não está liberado"), "{err}");
        assert!(validate_models(&c, None, Some("sem-regra")).is_err());
    }

    #[test]
    fn bad_files_are_rejected_and_a_missing_file_is_none() {
        assert!(RoleCatalog::from_toml("[[rule]]\npattern = \"\"\nrole = \"chat\"").is_err());
        assert!(RoleCatalog::from_toml("[[rule]]\npattern = \"a\"\nrole = \"x\"").is_err());
        assert_eq!(RoleCatalog::from_toml("").unwrap().rules().len(), 0);
        let dir = tempfile::tempdir().unwrap();
        assert!(
            RoleCatalog::from_file(&dir.path().join("nao.toml"))
                .unwrap()
                .is_none()
        );
        let p = dir.path().join("modelos.toml");
        std::fs::write(&p, "[[rule]]\npattern = \"a\"\nrole = \"both\"\n").unwrap();
        assert_eq!(
            RoleCatalog::from_file(&p).unwrap().unwrap().role_of("xax"),
            Role::Both
        );
    }

    fn shipped() -> RoleCatalog {
        RoleCatalog::from_toml(include_str!("../../../apps/desktop/modelos.toml")).unwrap()
    }

    #[test]
    fn shipped_catalog_classifies_the_real_server_ids() {
        let c = shipped();
        for (id, role) in [
            ("gptoss-20b-mxfp4-128k", Role::Both),
            ("gpt-oss-20b", Role::Both),
            ("gemma4-12b-qat-256k", Role::Both),
            ("qwen4-35b-a3b-iq3xxs-512k", Role::Both),
            ("qwen4-35b-a3b-iq1m-512k", Role::Both),
            // os modelos que saíram em 03/12 ficam sem regra: só chat
            ("gemma4-26b-a4b-128k", Role::Chat),
            ("qwen36-35b-a3b-huge-256k", Role::Chat),
            // e os aposentados em 09/12
            ("gemma4-12b-coding-monkey-q4km", Role::Chat),
            // o Uncensored do elenco: chat e agente a pedido do dono (10/12); o agente só o usa com as
            // ferramentas ligadas no servidor
            ("gemma4-12b-uncensored-q4km-256k", Role::Both),
            ("modelo-novo-sem-regra", Role::Chat),
        ] {
            assert_eq!(c.role_of(id), role, "{id}");
        }
    }

    #[test]
    fn shipped_catalog_keeps_restrictive_rules_before_broad_ones() {
        let c = shipped();
        for id in [
            "gptoss-20b-uncensored-128k",
            "qwen4-35b-hauhaucs-aggressive",
            "qwen4-35b-a3b-uncensored",
            "gemma4-12b-qat-uncensored",
            "gemma4-12b-coding-monkey-uncensored",
        ] {
            assert_eq!(c.role_of(id), Role::Chat, "{id}");
        }
        let pos = |p: &str| c.rules().iter().position(|r| r.pattern == p).unwrap();
        // a exceção do Uncensored do elenco vem antes da regra geral, e só casa com ele
        assert!(pos("gemma4-12b-uncensored-q4km") < pos("uncensored"));
        for broad in ["gptoss", "gpt-oss", "qwen4", "gemma4-12b-qat"] {
            assert!(
                pos("hauhaucs") < pos(broad) && pos("uncensored") < pos(broad),
                "{broad}"
            );
        }
    }
}
