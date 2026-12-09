//! O que o app lê e muda no Windows fora do servidor: o que o diagnóstico confere (a instalação
//! do servidor e as tarefas dela, o Node, o OpenCode e os adaptadores) e a abertura com o
//! Windows. Em produção é [`WindowsSystem`]; os testes usam um falso, porque o real leria e
//! mudaria o registro do dono.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::server_control::{Installation, run_process};

/// As versões presas dos adaptadores (`ferramentas/package.json`), conferidas no diagnóstico.
const PINNED: &str = include_str!("../../../ferramentas/package.json");
/// O lock das versões presas, com o hash de cada pacote: o `npm ci` instala exatamente isto.
const PINNED_LOCK: &str = include_str!("../../../ferramentas/package-lock.json");
/// Quanto a instalação dos motores pode levar (o download dos adaptadores passa de 1 GB).
const INSTALL_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// O Node mais antigo que os adaptadores aceitam.
pub const NODE_MIN_MAJOR: u32 = 22;
/// O nome do app na chave `Run` do usuário.
const RUN_VALUE: &str = "Local AI";
/// O nome que a versão 1.0 gravava. Ligar ou desligar a opção apaga o valor antigo, para o app
/// antigo não abrir com o Windows junto com este.
const LEGACY_RUN_VALUE: &str = "IA_SH_2";
/// O argumento com que o Windows abre o app: direto na bandeja, sem a janela.
pub const TRAY_ARG: &str = "--bandeja";
/// O argumento com que o desinstalador chama o app (installer/ganchos.nsh): desliga a abertura
/// com o Windows e devolve a bandeja antiga do servidor, e sai sem abrir janela.
pub const UNINSTALL_ARG: &str = "--desinstalar";

/// O que o diagnóstico leu do computador.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// A instalação do servidor, quando o `cia-edge.exe` está no lugar: a pasta e o ambiente.
    pub server: Option<(PathBuf, &'static str)>,
    /// As tarefas agendadas do servidor que faltam.
    pub tasks_missing: Vec<String>,
    /// A versão do Node no PATH (`v22.14.0`).
    pub node: Option<String>,
    pub opencode: Option<PathBuf>,
    pub adapters: Vec<Adapter>,
}

/// Um adaptador Node: a versão presa e a que está na pasta `.tools`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub package: String,
    pub pinned: String,
    pub found: Option<String>,
}

/// A abertura com o Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupState {
    /// O app abre com o Windows, na bandeja.
    pub with_windows: bool,
    /// A bandeja antiga do servidor (`cia-tray`) também abre com o Windows.
    pub old_tray: bool,
}

/// Quem lê e muda o Windows. As chamadas bloqueiam (processos e registro): o backend as roda
/// fora do executor assíncrono.
pub trait System: Send + Sync {
    /// O que o diagnóstico confere. `install` é a instalação do plano de controle em uso.
    fn facts(&self, tools_dir: &Path, install: Option<&Installation>) -> Facts;
    /// Como está a abertura com o Windows.
    fn startup(&self, install: Option<&Installation>) -> StartupState;
    /// Liga (ou desliga) a abertura do app com o Windows. Ligada, a bandeja antiga do servidor
    /// deixa de abrir sozinha, porque o app faz o papel dela; desligada, ela volta como estava.
    fn set_startup(&self, install: Option<&Installation>, on: bool)
    -> Result<StartupState, String>;
    /// Instala os motores do agente nas versões presas, em `tools_dir`: grava o `package.json`
    /// e o lock que o app leva e roda `npm ci` (baixa do npm).
    fn install_engines(&self, tools_dir: &Path) -> Result<(), String>;
}

/// Os adaptadores presos: (pacote, versão).
pub fn pinned_adapters() -> Vec<(String, String)> {
    serde_json::from_str::<serde_json::Value>(PINNED)
        .ok()
        .and_then(|v| v.get("dependencies").and_then(|d| d.as_object()).cloned())
        .map(|deps| {
            deps.into_iter()
                .filter_map(|(name, version)| Some((name, version.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

/// O número principal de uma versão do Node (`v22.14.0` → 22).
pub fn node_major(version: &str) -> Option<u32> {
    version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// A versão do pacote Node instalado em `tools_dir`, lida do `package.json` dele.
fn installed_version(tools_dir: &Path, package: &str) -> Option<String> {
    let manifest = tools_dir
        .join("node_modules")
        .join(package)
        .join("package.json");
    let text = std::fs::read_to_string(manifest).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(value.get("version")?.as_str()?.to_owned())
}

/// O Windows de verdade.
pub struct WindowsSystem;

impl System for WindowsSystem {
    fn facts(&self, tools_dir: &Path, install: Option<&Installation>) -> Facts {
        let server = install
            .filter(|i| i.edge_exe().is_file())
            .map(|i| (i.root().to_path_buf(), i.environment()));
        let tasks_missing = match install.filter(|_| server.is_some()) {
            Some(install) => install
                .tasks()
                .into_iter()
                .filter(|task| !task_exists(task))
                .collect(),
            None => Vec::new(),
        };
        let node = run_process(Path::new("node"), &["--version"], Duration::from_secs(8))
            .ok()
            .filter(|out| out.success)
            .map(|out| out.stdout.trim().to_owned())
            .filter(|v| !v.is_empty());
        let adapters = pinned_adapters()
            .into_iter()
            .map(|(package, pinned)| Adapter {
                found: installed_version(tools_dir, &package),
                package,
                pinned,
            })
            .collect();
        Facts {
            server,
            tasks_missing,
            node,
            opencode: engines::opencode::locate_opencode(tools_dir),
            adapters,
        }
    }

    fn startup(&self, install: Option<&Installation>) -> StartupState {
        StartupState {
            with_windows: registry::run_value(RUN_VALUE)
                .is_some_and(|command| registry::points_to(&command, &current_exe())),
            old_tray: install.is_some_and(|i| {
                let name = i.tray_run_value();
                registry::run_value(&name).is_some() && registry::approved(&name)
            }),
        }
    }

    fn set_startup(
        &self,
        install: Option<&Installation>,
        on: bool,
    ) -> Result<StartupState, String> {
        let tray = install
            .map(Installation::tray_run_value)
            .filter(|name| registry::run_value(name).is_some());
        if on {
            let command = format!("\"{}\" {TRAY_ARG}", current_exe().display());
            registry::set_run_value(RUN_VALUE, &command)?;
            if registry::run_value(LEGACY_RUN_VALUE).is_some() {
                registry::delete_run_value(LEGACY_RUN_VALUE)?;
            }
            if let Some(name) = &tray {
                registry::disable(name)?;
            }
        } else {
            registry::delete_run_value(RUN_VALUE)?;
            if registry::run_value(LEGACY_RUN_VALUE).is_some() {
                registry::delete_run_value(LEGACY_RUN_VALUE)?;
            }
            if let Some(name) = &tray {
                registry::undo_disable(name)?;
            }
        }
        Ok(self.startup(install))
    }

    fn install_engines(&self, tools_dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(tools_dir)
            .map_err(|e| format!("Não foi possível criar {} ({e}).", tools_dir.display()))?;
        for (name, content) in [("package.json", PINNED), ("package-lock.json", PINNED_LOCK)] {
            std::fs::write(tools_dir.join(name), content).map_err(|e| {
                format!(
                    "Não foi possível gravar {name} em {} ({e}).",
                    tools_dir.display()
                )
            })?;
        }
        let prefix = tools_dir.to_string_lossy().into_owned();
        let out = run_process(
            Path::new("npm.cmd"),
            &[
                "ci",
                "--prefix",
                &prefix,
                "--no-audit",
                "--no-fund",
                "--loglevel=error",
            ],
            INSTALL_TIMEOUT,
        )
        .map_err(|e| format!("{e} O Node.js está instalado e no PATH?"))?;
        if out.success {
            return Ok(());
        }
        let detail = out
            .stderr
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or("sem detalhe")
            .to_owned();
        Err(format!("A instalação dos motores falhou: {detail}"))
    }
}

fn current_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// A tarefa agendada existe (`schtasks /Query` só lê).
fn task_exists(name: &str) -> bool {
    let schtasks = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join(r"System32\schtasks.exe"))
        .unwrap_or_else(|| PathBuf::from("schtasks.exe"));
    run_process(&schtasks, &["/Query", "/TN", name], Duration::from_secs(10))
        .is_ok_and(|out| out.success)
}

/// A chave `Run` do usuário e a aprovação dela (o que o Gerenciador de Tarefas mostra em
/// "Aplicativos de inicialização"). Só `HKEY_CURRENT_USER`: nada aqui pede administrador.
mod registry {
    use std::path::Path;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    /// O valor que o app grava para desligar a bandeja antiga: `03` é "desabilitado", como o
    /// Gerenciador de Tarefas grava, mas sem data. Só este valor exato o app desfaz depois.
    const DISABLED_BY_APP: [u8; 12] = [3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    /// O comando aponta para o executável `exe` (com ou sem aspas, sem diferenciar maiúsculas).
    pub fn points_to(command: &str, exe: &Path) -> bool {
        let program = command
            .trim()
            .strip_prefix('"')
            .and_then(|rest| rest.split_once('"').map(|(p, _)| p))
            .unwrap_or_else(|| command.split_whitespace().next().unwrap_or(""));
        !program.is_empty() && program.eq_ignore_ascii_case(&exe.to_string_lossy())
    }

    pub fn run_value(name: &str) -> Option<String> {
        let bytes = imp::read(RUN, name)?;
        let wide: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .take_while(|&c| c != 0)
            .collect();
        Some(String::from_utf16_lossy(&wide))
    }

    /// A entrada não foi desabilitada no Gerenciador de Tarefas (o primeiro byte par é
    /// "habilitado"; sem registro, vale habilitado).
    pub fn approved(name: &str) -> bool {
        imp::read(APPROVED, name).is_none_or(|bytes| bytes.first().is_none_or(|b| b % 2 == 0))
    }

    pub fn set_run_value(name: &str, command: &str) -> Result<(), String> {
        let mut wide: Vec<u8> = command
            .encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        wide.shrink_to_fit();
        imp::write(RUN, name, imp::Kind::Text, &wide)
    }

    pub fn delete_run_value(name: &str) -> Result<(), String> {
        imp::delete(RUN, name)
    }

    pub fn disable(name: &str) -> Result<(), String> {
        if !approved(name) {
            return Ok(()); // já desabilitada (pelo dono ou antes pelo app)
        }
        imp::write(APPROVED, name, imp::Kind::Binary, &DISABLED_BY_APP)
    }

    /// Desfaz só o que o app gravou: uma escolha do dono no Gerenciador de Tarefas fica.
    pub fn undo_disable(name: &str) -> Result<(), String> {
        if imp::read(APPROVED, name).is_some_and(|bytes| bytes == DISABLED_BY_APP) {
            imp::delete(APPROVED, name)?;
        }
        Ok(())
    }

    #[cfg(windows)]
    mod imp {
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY,
            REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteValueW,
            RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
        };

        pub enum Kind {
            Text,
            Binary,
        }

        fn wide(text: &str) -> Vec<u16> {
            text.encode_utf16().chain(Some(0)).collect()
        }

        struct Key(HKEY);
        impl Drop for Key {
            fn drop(&mut self) {
                // SAFETY: a chave foi aberta por RegOpenKeyExW/RegCreateKeyExW e fecha uma vez.
                unsafe { RegCloseKey(self.0) };
            }
        }

        fn open(path: &str, access: u32) -> Option<Key> {
            let path = wide(path);
            let mut key: HKEY = std::ptr::null_mut();
            // SAFETY: caminho terminado em zero; `key` recebe a chave aberta.
            let status =
                unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut key) };
            (status == ERROR_SUCCESS).then_some(Key(key))
        }

        pub fn read(path: &str, name: &str) -> Option<Vec<u8>> {
            let key = open(path, KEY_QUERY_VALUE)?;
            let name = wide(name);
            let mut size = 0u32;
            // SAFETY: primeiro só o tamanho; depois um buffer desse tamanho.
            let status = unsafe {
                RegQueryValueExW(
                    key.0,
                    name.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut size,
                )
            };
            if status != ERROR_SUCCESS {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            let status = unsafe {
                RegQueryValueExW(
                    key.0,
                    name.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    data.as_mut_ptr(),
                    &mut size,
                )
            };
            data.truncate(size as usize);
            (status == ERROR_SUCCESS).then_some(data)
        }

        pub fn write(path: &str, name: &str, kind: Kind, data: &[u8]) -> Result<(), String> {
            let wide_path = wide(path);
            let mut key: HKEY = std::ptr::null_mut();
            // SAFETY: cria (ou abre) a chave em HKEY_CURRENT_USER; `key` recebe a chave.
            let status = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    wide_path.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    std::ptr::null(),
                    &mut key,
                    std::ptr::null_mut(),
                )
            };
            if status != ERROR_SUCCESS {
                return Err(format!(
                    "Não foi possível abrir a inicialização do Windows (erro {status})."
                ));
            }
            let key = Key(key);
            let name = wide(name);
            let kind = match kind {
                Kind::Text => REG_SZ,
                Kind::Binary => REG_BINARY,
            };
            // SAFETY: `data` vive até o fim da chamada; o tamanho é o dele.
            let status = unsafe {
                RegSetValueExW(
                    key.0,
                    name.as_ptr(),
                    0,
                    kind,
                    data.as_ptr(),
                    data.len() as u32,
                )
            };
            if status == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!(
                    "Não foi possível mudar a inicialização do Windows (erro {status})."
                ))
            }
        }

        pub fn delete(path: &str, name: &str) -> Result<(), String> {
            let Some(key) = open(path, KEY_SET_VALUE) else {
                return Ok(());
            };
            let name = wide(name);
            // SAFETY: nome terminado em zero, chave aberta para escrita.
            let status = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
            if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!(
                    "Não foi possível mudar a inicialização do Windows (erro {status})."
                ))
            }
        }
    }

    #[cfg(not(windows))]
    mod imp {
        pub enum Kind {
            Text,
            Binary,
        }
        pub fn read(_: &str, _: &str) -> Option<Vec<u8>> {
            None
        }
        pub fn write(_: &str, _: &str, _: Kind, _: &[u8]) -> Result<(), String> {
            Err("A inicialização com o sistema só existe no Windows.".into())
        }
        pub fn delete(_: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pinned_adapters_come_from_the_tools_manifest() {
        let pinned = pinned_adapters();
        let names: Vec<_> = pinned.iter().map(|(n, _)| n.as_str()).collect();
        assert!(
            names.contains(&"@agentclientprotocol/claude-agent-acp"),
            "{names:?}"
        );
        assert!(
            names.contains(&"@agentclientprotocol/codex-acp"),
            "{names:?}"
        );
        assert!(names.contains(&"opencode-ai"), "{names:?}");
        assert!(
            PINNED_LOCK.contains("\"node_modules/opencode-ai\""),
            "o lock leva o OpenCode"
        );
        assert!(pinned.iter().all(|(_, v)| !v.is_empty()));
    }

    #[test]
    fn node_versions_are_read_by_their_major() {
        assert_eq!(node_major("v22.14.0\n"), Some(22));
        assert_eq!(node_major("20.1.0"), Some(20));
        assert_eq!(node_major("abc"), None);
    }

    #[test]
    fn the_run_command_is_matched_by_its_program() {
        let exe = Path::new(r"C:\Apps\IA_SH_2\desktop.exe");
        assert!(registry::points_to(
            r#""C:\Apps\IA_SH_2\desktop.exe" --bandeja"#,
            exe
        ));
        assert!(registry::points_to(r"c:\apps\ia_sh_2\DESKTOP.EXE", exe));
        assert!(!registry::points_to(
            r#""C:\Outro\desktop.exe" --bandeja"#,
            exe
        ));
        assert!(!registry::points_to("", exe));
    }

    #[test]
    fn installed_adapters_are_read_from_their_package_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir
            .path()
            .join(r"node_modules\@agentclientprotocol\codex-acp");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("package.json"), r#"{ "version": "2.12.1" }"#).unwrap();
        assert_eq!(
            installed_version(dir.path(), "@agentclientprotocol/codex-acp").as_deref(),
            Some("2.12.1")
        );
        assert_eq!(
            installed_version(dir.path(), "@agentclientprotocol/claude-agent-acp"),
            None
        );
    }
}
