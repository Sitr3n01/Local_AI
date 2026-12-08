//! Os modos de permissão do agente e o que cada motor entende por eles.
//!
//! O dono escolhe um dos quatro modos (decisão de 04/12); o padrão é perguntar. O modo vale para
//! a sessão inteira: mudá-lo troca a sessão. As concessões de memória não dependem dele, porque
//! a ponte `central-mcp` as pede a cada leitura em qualquer modo.
//!
//! | Modo | Claude (`session_mode`) | Codex (`session_mode`) | OpenCode (`permission`) |
//! |---|---|---|---|
//! | `Ask` | `default` | `read-only` | edit ask, bash ask |
//! | `Edits` | `acceptEdits` | `workspace-write` | edit allow, bash ask |
//! | `Plan` | `plan` | `read-only` | edit deny, bash ask |
//! | `Full` | `bypassPermissions` | `agent-full-access` | edit allow, bash allow, webfetch allow |
//!
//! No Codex o modo `agent` (Auto review, em que o próprio Codex aprova) não entra. Se o motor
//! não oferecer o modo pedido, a sessão não abre (veja `AcpCommand::session_mode`).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::catalog::EngineKind;

/// Quanto o agente pode fazer sem perguntar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionMode {
    /// Pergunta antes de editar ou rodar comandos (o padrão).
    #[default]
    Ask,
    /// Aceita as edições de arquivos da pasta de trabalho; o resto pergunta.
    Edits,
    /// Só planeja: edições são negadas.
    Plan,
    /// Sem perguntas: edita, roda comandos e usa a rede.
    Full,
}

impl PermissionMode {
    pub const ALL: [PermissionMode; 4] = [Self::Ask, Self::Edits, Self::Plan, Self::Full];

    /// O nome no JSON e no `settings.toml`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Edits => "edits",
            Self::Plan => "plan",
            Self::Full => "full",
        }
    }

    /// O nome que o dono lê na interface.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Perguntar",
            Self::Edits => "Aceitar edições",
            Self::Plan => "Planejar",
            Self::Full => "Controle total",
        }
    }

    /// O modo de sessão ACP que o motor deve ter, ou `None` quando o motor não o usa para isso
    /// (o OpenCode lê as permissões da configuração: veja [`PermissionMode::opencode_permissions`]).
    ///
    /// Se o motor não oferecer o modo, a sessão falha ao abrir.
    pub fn session_mode(self, kind: EngineKind) -> Option<&'static str> {
        match (kind, self) {
            (EngineKind::Claude, Self::Ask) => Some("default"),
            (EngineKind::Claude, Self::Edits) => Some("acceptEdits"),
            (EngineKind::Claude, Self::Plan) => Some("plan"),
            (EngineKind::Claude, Self::Full) => Some("bypassPermissions"),
            // "plan" no Codex é a leitura apenas: o app nega sozinho os pedidos de edição.
            (EngineKind::Codex, Self::Ask | Self::Plan) => Some("read-only"),
            (EngineKind::Codex, Self::Edits) => Some("workspace-write"),
            (EngineKind::Codex, Self::Full) => Some("agent-full-access"),
            (EngineKind::OpenCode | EngineKind::Hermes, _) => None,
        }
    }

    /// A seção `permission` da configuração do OpenCode. A busca na web só abre no controle total.
    pub fn opencode_permissions(self) -> Value {
        let (edit, bash, webfetch) = match self {
            Self::Ask => ("ask", "ask", "deny"),
            Self::Edits => ("allow", "ask", "deny"),
            Self::Plan => ("deny", "ask", "deny"),
            Self::Full => ("allow", "allow", "allow"),
        };
        json!({ "edit": edit, "bash": bash, "webfetch": webfetch })
    }

    /// No modo planejar, o app nega sozinho um pedido de edição que o motor faça mesmo assim.
    pub fn denies_edits(self) -> bool {
        self == Self::Plan
    }
}

/// O pedido de permissão é de uma edição (o `kind` da ferramenta no ACP: `edit`, `delete`, `move`).
pub fn is_edit_kind(kind: Option<&str>) -> bool {
    matches!(kind, Some("edit" | "delete" | "move"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_to_ask() {
        assert_eq!(PermissionMode::default(), PermissionMode::Ask);
    }

    #[test]
    fn the_json_names_are_the_ids() {
        for mode in PermissionMode::ALL {
            let json = serde_json::to_string(&mode).unwrap();
            assert_eq!(json, format!("\"{}\"", mode.id()));
            assert_eq!(serde_json::from_str::<PermissionMode>(&json).unwrap(), mode);
        }
        assert!(serde_json::from_str::<PermissionMode>("\"auto\"").is_err());
    }

    #[test]
    fn claude_maps_to_its_four_modes() {
        let ids: Vec<_> = PermissionMode::ALL
            .map(|m| m.session_mode(EngineKind::Claude))
            .into();
        assert_eq!(
            ids,
            [
                Some("default"),
                Some("acceptEdits"),
                Some("plan"),
                Some("bypassPermissions")
            ]
        );
    }

    #[test]
    fn codex_maps_without_the_auto_review_mode() {
        let ids: Vec<_> = PermissionMode::ALL
            .map(|m| m.session_mode(EngineKind::Codex))
            .into();
        assert_eq!(
            ids,
            [
                Some("read-only"),
                Some("workspace-write"),
                Some("read-only"),
                Some("agent-full-access")
            ]
        );
        // o `agent` (Auto review) deixaria o próprio Codex aprovar
        assert!(!ids.contains(&Some("agent")));
    }

    #[test]
    fn opencode_takes_its_permissions_from_the_config() {
        for mode in PermissionMode::ALL {
            assert_eq!(mode.session_mode(EngineKind::OpenCode), None);
        }
        let p = |m: PermissionMode| m.opencode_permissions();
        assert_eq!(
            p(PermissionMode::Ask),
            json!({ "edit": "ask", "bash": "ask", "webfetch": "deny" })
        );
        assert_eq!(
            p(PermissionMode::Edits),
            json!({ "edit": "allow", "bash": "ask", "webfetch": "deny" })
        );
        assert_eq!(
            p(PermissionMode::Plan),
            json!({ "edit": "deny", "bash": "ask", "webfetch": "deny" })
        );
        assert_eq!(
            p(PermissionMode::Full),
            json!({ "edit": "allow", "bash": "allow", "webfetch": "allow" })
        );
    }

    #[test]
    fn only_the_plan_mode_denies_edits_by_itself() {
        let denying: Vec<_> = PermissionMode::ALL
            .into_iter()
            .filter(|m| m.denies_edits())
            .collect();
        assert_eq!(denying, [PermissionMode::Plan]);
        assert!(is_edit_kind(Some("edit")));
        assert!(is_edit_kind(Some("delete")));
        assert!(!is_edit_kind(Some("execute")));
        assert!(!is_edit_kind(None));
    }
}
