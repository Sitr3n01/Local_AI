//! O diagnóstico (Configurações → Modelos e agentes) e a abertura com o Windows: o que o app
//! precisa no computador, o que falta e o conserto de cada item. Os fatos do Windows vêm de
//! [`crate::system::System`]; o servidor, do retrato do painel; as chaves, das credenciais do
//! backend (sem nunca mostrar o valor).

use std::path::Path;
use std::sync::Arc;

use super::Inner;
use crate::backend::{DiagnosticFix, DiagnosticItem};
use crate::server_control::{Installation, ServerAction};
use crate::server_view::ServerView;
use crate::system::{Facts, NODE_MIN_MAJOR, StartupState, node_major};

/// Tudo o que o diagnóstico olha.
pub(super) struct Inputs<'a> {
    pub facts: &'a Facts,
    pub view: &'a ServerView,
    /// A chave de inferência e a do gateway do Claude existem.
    pub keys: [bool; 2],
    pub central_mcp: Option<&'a Path>,
    pub workdir: Option<&'a Path>,
}

fn item(id: &str, label: &str, ok: bool, detail: String, agent_only: bool) -> DiagnosticItem {
    DiagnosticItem {
        id: id.into(),
        label: label.into(),
        ok,
        detail,
        agent_only,
        fix: None,
        missing: Vec::new(),
    }
}

/// O pacote do OpenCode em `ferramentas/package.json`.
const OPENCODE_PACKAGE: &str = "opencode-ai";

/// O nome do motor de um pacote preso, para o diagnóstico.
fn engine_name(package: &str) -> &str {
    match package {
        OPENCODE_PACKAGE => "OpenCode",
        "@agentclientprotocol/claude-agent-acp" => "Claude",
        "@agentclientprotocol/codex-acp" => "Codex",
        other => other.rsplit('/').next().unwrap_or(other),
    }
}

pub(super) fn items(input: &Inputs<'_>) -> Vec<DiagnosticItem> {
    let Inputs {
        facts, view, keys, ..
    } = input;
    let mut out = Vec::new();

    // ---- O servidor (o app inteiro precisa dele)
    match &facts.server {
        Some((root, environment)) => {
            let state = if view.online { "respondendo" } else { "parado" };
            out.push(item(
                "server",
                "Servidor de IA",
                true,
                format!(
                    "Instalado em {}, ambiente {environment}, {state}.",
                    root.display()
                ),
                false,
            ));
            out.push(item(
                "tasks",
                "Tarefas do Windows",
                facts.tasks_missing.is_empty(),
                if facts.tasks_missing.is_empty() {
                    "Roteador e edge registrados.".into()
                } else {
                    format!(
                        "Faltam: {}. Rode a instalação do servidor de novo.",
                        facts.tasks_missing.join(", ")
                    )
                },
                false,
            ));
            out.push(item(
                "monitor",
                "Monitor do servidor",
                view.monitor || !view.online,
                if view.monitor {
                    "Respondendo; o painel do servidor lê dele.".into()
                } else if view.online {
                    "Fora do ar. O app tenta abrir ele sozinho a cada minuto.".into()
                } else {
                    "Sobe junto com o servidor.".into()
                },
                false,
            ));
        }
        None => out.push(item(
            "server",
            "Servidor de IA",
            false,
            format!(
                "Não encontrado em {}. O guia de instalação do Local AI mostra como instalar o servidor.",
                Installation::DEFAULT_ROOT
            ),
            false,
        )),
    }
    let missing: Vec<&str> = [(keys[0], "a de inferência"), (keys[1], "a do Claude")]
        .into_iter()
        .filter(|(ok, _)| !ok)
        .map(|(_, name)| name)
        .collect();
    out.push(item(
        "keys",
        "Chaves do servidor",
        missing.is_empty(),
        if missing.is_empty() {
            "Inferência e Claude no Gerenciador de Credenciais.".into()
        } else {
            format!(
                "Falta {} no Gerenciador de Credenciais (alvo CIA Local AI).",
                missing.join(" e ")
            )
        },
        false,
    ));

    // ---- O modo agente
    let node_ok = facts
        .node
        .as_deref()
        .and_then(node_major)
        .is_some_and(|major| major >= NODE_MIN_MAJOR);
    out.push(item(
        "node",
        "Node.js",
        node_ok,
        match facts.node.as_deref() {
            Some(version) if node_ok => {
                format!("Versão {}, no PATH.", version.trim_start_matches('v'))
            }
            Some(version) => format!(
                "Versão {}: os adaptadores pedem a {NODE_MIN_MAJOR} ou mais nova.",
                version.trim_start_matches('v')
            ),
            None => {
                format!("Não encontrado no PATH. Instale o Node.js {NODE_MIN_MAJOR} ou mais novo.")
            }
        },
        true,
    ));
    // O OpenCode vale de onde vier (a versão presa, o PATH ou o npm global); os adaptadores do
    // Claude e do Codex, só na pasta de ferramentas e na versão presa.
    let off: Vec<String> = facts
        .adapters
        .iter()
        .filter(|a| {
            if a.package == OPENCODE_PACKAGE {
                // O da pasta do app tem de estar na versão presa, senão uma atualização só do
                // OpenCode passaria despercebida; um de fora (IA_SH_OPENCODE, PATH) basta existir.
                facts.opencode.is_none() || a.found.as_deref().is_some_and(|v| v != a.pinned)
            } else {
                a.found.as_deref() != Some(a.pinned.as_str())
            }
        })
        .map(|a| {
            let name = engine_name(&a.package);
            match &a.found {
                Some(found) => format!("{name} {found} (a presa é {})", a.pinned),
                None => format!("{name} {}", a.pinned),
            }
        })
        .collect();
    let mut engines = item(
        "engines",
        "Motores do agente",
        off.is_empty() && !facts.adapters.is_empty(),
        if off.is_empty() {
            let versions: Vec<String> = facts
                .adapters
                .iter()
                .map(|a| format!("{} {}", engine_name(&a.package), a.pinned))
                .collect();
            format!("{}, nas versões presas.", versions.join(", "))
        } else if node_ok {
            format!(
                "Faltam ou estão em outra versão: {}. Instalar baixa as versões presas do npm.",
                off.join("; ")
            )
        } else {
            format!(
                "Faltam: {}. Instale o Node.js primeiro; depois, os motores se instalam por aqui.",
                off.join("; ")
            )
        },
        true,
    );
    if !engines.ok && node_ok {
        engines.fix = Some(DiagnosticFix::InstallEngines);
    }
    // Os que não rodam: o OpenCode sem nenhum executável achado; os adaptadores do Claude e do
    // Codex sem instalação, ou sem o Node.js que os roda. Outra versão ainda roda.
    engines.missing = facts
        .adapters
        .iter()
        .filter(|a| {
            if a.package == OPENCODE_PACKAGE {
                facts.opencode.is_none()
            } else {
                a.found.is_none() || !node_ok
            }
        })
        .map(|a| engine_name(&a.package).to_string())
        .collect();
    out.push(engines);
    out.push(item(
        "bridge",
        "Ponte de memória",
        input.central_mcp.is_some(),
        match input.central_mcp {
            Some(path) => format!(
                "{} ao lado do app.",
                path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned()
                )
            ),
            None => "O central-mcp.exe não está ao lado do app: o agente não lê a memória.".into(),
        },
        true,
    ));
    // Sem pasta padrão nada falta: na primeira rodada sem projeto, o app pergunta onde trabalhar.
    // Só uma pasta escolhida que sumiu precisa de conserto.
    let workdir_ok = input.workdir.is_none_or(Path::is_dir);
    let mut workdir = item(
        "workdir",
        "Pasta de trabalho do agente",
        workdir_ok,
        match input.workdir {
            Some(path) if workdir_ok => format!("{}.", path.display()),
            Some(path) => format!("{} não existe mais. Escolha outra.", path.display()),
            None => "Nenhuma pasta padrão: na primeira rodada fora de um projeto, o app pergunta onde o agente trabalha."
                .into(),
        },
        true,
    );
    if !workdir_ok {
        workdir.fix = Some(DiagnosticFix::PickWorkdir);
    }
    out.push(workdir);
    out
}

/// Ao abrir o app: o servidor sobe se a opção está ligada, ele está instalado e não responde.
pub(super) fn should_start(start_server: bool, installed: bool, online: bool) -> bool {
    start_server && installed && !online
}

impl Inner {
    fn installation(&self) -> Option<Installation> {
        Installation::for_control_url(&self.control_url())
    }

    async fn facts(&self) -> Facts {
        let system = Arc::clone(&self.system);
        let tools = self.tools_dir.clone();
        let install = self.installation();
        tokio::task::spawn_blocking(move || system.facts(&tools, install.as_ref()))
            .await
            .unwrap_or_default()
    }

    pub(super) async fn diagnostics(&self) -> Vec<DiagnosticItem> {
        let facts = self.facts().await;
        let view = self.server_view().await;
        let has = |key: &super::gate::SharedCredential| key.api_key().is_ok_and(|k| k.is_some());
        let settings = self.env.settings();
        items(&Inputs {
            facts: &facts,
            view: &view,
            keys: [has(&self.inference_key), has(&self.claude_key)],
            central_mcp: self.central_mcp.as_deref(),
            workdir: settings.agent_workdir.as_deref(),
        })
    }

    /// Instala os motores do agente na pasta de ferramentas (veja [`crate::system::System`]).
    pub(super) async fn install_engines(&self) -> Result<(), String> {
        let system = Arc::clone(&self.system);
        let tools = self.tools_dir.clone();
        tokio::task::spawn_blocking(move || system.install_engines(&tools))
            .await
            .map_err(|_| "A instalação dos motores não terminou.".to_owned())?
    }

    pub(super) async fn startup_state(&self) -> StartupState {
        let system = Arc::clone(&self.system);
        let install = self.installation();
        tokio::task::spawn_blocking(move || system.startup(install.as_ref()))
            .await
            .unwrap_or_default()
    }

    pub(super) async fn startup_switch(&self, on: bool) -> Result<StartupState, String> {
        let system = Arc::clone(&self.system);
        let install = self.installation();
        tokio::task::spawn_blocking(move || system.set_startup(install.as_ref(), on))
            .await
            .map_err(|_| "A mudança na inicialização do Windows não terminou.".to_owned())?
    }

    /// Sobe o servidor na abertura do app, se for o caso (veja [`should_start`]).
    pub(super) async fn launch_server(&self) -> Result<bool, String> {
        let start = self.env.settings().start_server;
        if !start {
            return Ok(false);
        }
        let installed = self.facts().await.server.is_some();
        let online = self.server_view().await.online;
        if !should_start(start, installed, online) {
            return Ok(false);
        }
        self.server_action(ServerAction::Start).await.map(|()| true)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::system::Adapter;

    fn facts() -> Facts {
        Facts {
            server: Some((PathBuf::from(r"C:\IA\local-ai-v2"), "canary")),
            tasks_missing: Vec::new(),
            node: Some("v22.14.0".into()),
            opencode: Some(PathBuf::from(r"C:\npm\opencode.exe")),
            adapters: vec![
                Adapter {
                    package: "@agentclientprotocol/claude-agent-acp".into(),
                    pinned: "0.113.0".into(),
                    found: Some("0.113.0".into()),
                },
                Adapter {
                    package: "@agentclientprotocol/codex-acp".into(),
                    pinned: "2.12.1".into(),
                    found: None,
                },
                Adapter {
                    package: "opencode-ai".into(),
                    pinned: "1.18.4".into(),
                    found: None,
                },
            ],
        }
    }

    fn online(monitor: bool) -> ServerView {
        ServerView {
            online: true,
            monitor,
            ..ServerView::default()
        }
    }

    #[test]
    fn each_missing_piece_says_what_is_wrong_and_how_to_fix_it() {
        let facts = facts();
        let view = online(true);
        let list = items(&Inputs {
            facts: &facts,
            view: &view,
            keys: [true, false],
            central_mcp: Some(Path::new(r"C:\app\central-mcp.exe")),
            workdir: Some(Path::new(r"C:\nao\existe\mais")),
        });
        let ids: Vec<_> = list.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "server", "tasks", "monitor", "keys", "node", "engines", "bridge", "workdir"
            ]
        );
        let get = |id: &str| list.iter().find(|i| i.id == id).unwrap();
        assert!(get("server").ok && get("server").detail.contains("respondendo"));
        assert!(!get("keys").ok && get("keys").detail.contains("a do Claude"));
        assert!(!get("keys").agent_only, "sem chave, nem o chat funciona");
        let engines = get("engines");
        assert!(!engines.ok && engines.agent_only);
        assert!(
            engines.detail.contains("Codex 2.12.1"),
            "{}",
            engines.detail
        );
        assert!(
            !engines.detail.contains("OpenCode"),
            "o OpenCode do npm global vale: {}",
            engines.detail
        );
        assert_eq!(engines.fix, Some(DiagnosticFix::InstallEngines));
        assert_eq!(
            engines.missing,
            ["Codex"],
            "só o Codex não está instalado; o OpenCode do npm global roda"
        );
        assert!(!get("workdir").ok, "a pasta escolhida sumiu");
        assert_eq!(get("workdir").fix, Some(DiagnosticFix::PickWorkdir));
        assert!(get("node").ok && get("node").detail.contains("22.14.0"));
    }

    #[test]
    fn an_opencode_in_the_app_folder_must_be_the_pinned_version() {
        let mut facts = facts();
        for adapter in &mut facts.adapters {
            adapter.found = Some(adapter.pinned.clone());
        }
        let opencode = facts
            .adapters
            .iter_mut()
            .find(|a| a.package == "opencode-ai")
            .unwrap();
        opencode.found = Some("1.18.0".into());
        let view = online(true);
        let list = items(&Inputs {
            facts: &facts,
            view: &view,
            keys: [true, true],
            central_mcp: Some(Path::new(r"C:\app\central-mcp.exe")),
            workdir: None,
        });
        let engines = list.iter().find(|i| i.id == "engines").unwrap();
        assert!(
            !engines.ok,
            "um OpenCode antigo na pasta do app: {engines:?}"
        );
        assert!(
            engines
                .detail
                .contains("OpenCode 1.18.0 (a presa é 1.18.4)"),
            "{}",
            engines.detail
        );
        assert_eq!(engines.fix, Some(DiagnosticFix::InstallEngines));
    }

    #[test]
    fn no_default_folder_is_not_a_missing_piece() {
        let mut facts = facts();
        for adapter in &mut facts.adapters {
            adapter.found = Some(adapter.pinned.clone());
        }
        let view = online(true);
        let list = items(&Inputs {
            facts: &facts,
            view: &view,
            keys: [true, true],
            central_mcp: Some(Path::new(r"C:\app\central-mcp.exe")),
            workdir: None,
        });
        assert!(
            list.iter().all(|i| i.ok),
            "uma instalação completa e sem pasta padrão está pronta: {list:?}"
        );
        let workdir = list.iter().find(|i| i.id == "workdir").unwrap();
        assert!(workdir.fix.is_none() && workdir.detail.contains("pergunta"));
        let engines = list.iter().find(|i| i.id == "engines").unwrap();
        assert!(
            engines.detail.contains("OpenCode 1.18.4") && engines.fix.is_none(),
            "{}",
            engines.detail
        );
    }

    #[test]
    fn without_the_server_the_app_says_where_it_looked() {
        let dir = tempfile::tempdir().unwrap();
        let facts = Facts {
            node: Some("v20.11.0".into()),
            ..Facts::default()
        };
        let view = ServerView::default();
        let list = items(&Inputs {
            facts: &facts,
            view: &view,
            keys: [true, true],
            central_mcp: None,
            workdir: Some(dir.path()),
        });
        let server = list.iter().find(|i| i.id == "server").unwrap();
        assert!(!server.ok && server.detail.contains(Installation::DEFAULT_ROOT));
        assert!(
            server.detail.contains("guia de instalação"),
            "{}",
            server.detail
        );
        assert!(
            list.iter().all(|i| i.id != "tasks"),
            "sem instalação, não há tarefas a conferir"
        );
        let node = list.iter().find(|i| i.id == "node").unwrap();
        assert!(!node.ok && node.detail.contains("20.11.0"));
        assert!(list.iter().find(|i| i.id == "workdir").unwrap().ok);
        let engines = list.iter().find(|i| i.id == "engines").unwrap();
        assert!(
            !engines.ok && engines.fix.is_none(),
            "sem o Node, instalar falharia: {engines:?}"
        );
    }

    #[test]
    fn the_server_starts_with_the_app_only_when_installed_stopped_and_allowed() {
        assert!(should_start(true, true, false));
        assert!(!should_start(false, true, false), "opção desligada");
        assert!(!should_start(true, false, false), "sem instalação");
        assert!(!should_start(true, true, true), "já está no ar");
    }
}
