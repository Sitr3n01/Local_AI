//! Os três motores e como lançar cada um como agente ACP.
//!
//! - OpenCode: `opencode acp` (nativo).
//! - Claude: `@agentclientprotocol/claude-agent-acp` (Node; traz o `claude.exe` do Agent SDK).
//! - Codex: `@agentclientprotocol/codex-acp` (Node).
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
}

impl EngineKind {
    pub const ALL: [EngineKind; 3] = [Self::OpenCode, Self::Claude, Self::Codex];

    pub fn id(self) -> &'static str {
        match self {
            Self::OpenCode => "opencode",
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }
}

/// Para os testes que precisam de um motor instalado: sem ele, o teste é pulado com um aviso.
/// Com `IA_SH_REQUIRE_ENGINES=1` (o CI, que instala os motores presos), a falta é uma falha:
/// assim um teste de motor nunca passa verde sem ter rodado.
pub fn missing_engine(what: &str) {
    if std::env::var_os("IA_SH_REQUIRE_ENGINES").is_some_and(|v| v == "1") {
        panic!("{what} não instalado, e IA_SH_REQUIRE_ENGINES=1 exige os motores");
    }
    eprintln!("{what} não instalado: teste pulado");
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

/// Comando para lançar o motor, sem isolamento nem modelo configurado (serve para sondar).
/// `None` quando o motor não está instalado.
pub fn launch_command(kind: EngineKind, tools_dir: &Path) -> Option<AcpCommand> {
    match kind {
        EngineKind::OpenCode => {
            crate::opencode::locate_opencode(tools_dir).map(|binary| AcpCommand {
                program: binary,
                args: vec!["acp".into()],
                env: BTreeMap::new(),
                ..Default::default()
            })
        }
        EngineKind::Claude => node_adapter(tools_dir, "@agentclientprotocol/claude-agent-acp"),
        EngineKind::Codex => node_adapter(tools_dir, "@agentclientprotocol/codex-acp"),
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
    fn adaptador_node_ausente_da_none() {
        let tmp = std::env::temp_dir().join("ia_sh_2-nao-existe");
        assert!(launch_command(EngineKind::Claude, &tmp).is_none());
    }
}
