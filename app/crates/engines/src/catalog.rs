//! Os quatro motores e como lançar cada um como agente ACP.
//!
//! - OpenCode: `opencode acp` (nativo).
//! - Claude: `@agentclientprotocol/claude-agent-acp` (Node; traz o `claude.exe` do Agent SDK).
//! - Codex: `@agentclientprotocol/codex-acp` (Node).
//! - Hermes Agent (Nous Research): `hermes-acp` do venv dele.
//!
//! Os adaptadores Node ficam em `<repo>/.tools/node_modules` (fora do git).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::acp::AcpCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineKind {
    OpenCode,
    Claude,
    Codex,
    Hermes,
}

impl EngineKind {
    pub const ALL: [EngineKind; 4] = [Self::OpenCode, Self::Claude, Self::Codex, Self::Hermes];

    pub fn id(self) -> &'static str {
        match self {
            Self::OpenCode => "opencode",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Hermes => "hermes",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Por que o motor está desativado por padrão, se estiver.
    pub fn disabled_reason(self) -> Option<&'static str> {
        match self {
            Self::Hermes => Some(
                "trava no Windows ao executar uma escrita aprovada \
                 (docs/RESULTADOS-SPIKE-02.md, achado 4)",
            ),
            _ => None,
        }
    }

    /// Variável que reativa um motor desativado (`IA_SH_ENABLE_HERMES=1`).
    pub fn enable_var(self) -> String {
        format!("IA_SH_ENABLE_{}", self.id().to_uppercase())
    }

    /// O motor pode ser usado? Os desativados só voltam com a variável de [`Self::enable_var`].
    pub fn enabled(self) -> bool {
        self.disabled_reason().is_none()
            || std::env::var_os(self.enable_var()).is_some_and(|v| v == "1")
    }
}

fn node_adapter(tools_dir: &Path, package: &str) -> Option<AcpCommand> {
    let script = tools_dir
        .join("node_modules")
        .join(package)
        .join("dist")
        .join("index.js");
    script.is_file().then(|| AcpCommand {
        program: PathBuf::from("node"),
        args: vec![script.to_string_lossy().into_owned()],
        env: BTreeMap::new(),
        ..Default::default()
    })
}

fn hermes_acp() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("IA_SH_HERMES_ACP").map(PathBuf::from)
        && p.is_file()
    {
        return Some(p);
    }
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let candidate = local.join(r"hermes\hermes-agent\venv\Scripts\hermes-acp.exe");
    candidate.is_file().then_some(candidate)
}

/// Comando para lançar o motor, sem isolamento nem modelo configurado (serve para sondar).
/// `None` quando o motor não está instalado.
pub fn launch_command(kind: EngineKind, tools_dir: &Path) -> Option<AcpCommand> {
    match kind {
        EngineKind::OpenCode => crate::opencode::locate_opencode().map(|binary| AcpCommand {
            program: binary,
            args: vec!["acp".into()],
            env: BTreeMap::new(),
            ..Default::default()
        }),
        EngineKind::Claude => node_adapter(tools_dir, "@agentclientprotocol/claude-agent-acp"),
        EngineKind::Codex => node_adapter(tools_dir, "@agentclientprotocol/codex-acp"),
        EngineKind::Hermes => hermes_acp().map(|program| AcpCommand {
            program,
            args: Vec::new(),
            env: BTreeMap::new(),
            ..Default::default()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_vao_e_voltam() {
        for kind in EngineKind::ALL {
            assert_eq!(EngineKind::parse(kind.id()), Some(kind));
        }
        assert_eq!(EngineKind::parse("x"), None);
    }

    #[test]
    fn hermes_desativado_por_padrao() {
        assert!(EngineKind::Hermes.disabled_reason().is_some());
        assert_eq!(EngineKind::Hermes.enable_var(), "IA_SH_ENABLE_HERMES");
        for kind in [EngineKind::OpenCode, EngineKind::Claude, EngineKind::Codex] {
            assert!(kind.enabled(), "{} deveria estar ativo", kind.id());
        }
        if std::env::var_os("IA_SH_ENABLE_HERMES").is_none() {
            assert!(!EngineKind::Hermes.enabled());
        }
    }

    #[test]
    fn adaptador_node_ausente_da_none() {
        let tmp = std::env::temp_dir().join("ia_sh_2-nao-existe");
        assert!(launch_command(EngineKind::Claude, &tmp).is_none());
    }
}
