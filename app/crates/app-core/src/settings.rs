//! Configurações do app, salvas em TOML.
//!
//! Campos desconhecidos são ignorados e campos ausentes assumem o padrão. Um valor inválido
//! (por exemplo `effort = "x"`) volta ao padrão sozinho, com um aviso. Um arquivo que nem é TOML
//! nunca derruba o app: vira `settings.toml.bak` e o app segue com os padrões.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use engines::catalog::EngineKind;
use engines::permission::PermissionMode;
use serde::{Deserialize, Serialize};

/// Nível de esforço do modelo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    Low,
    #[default]
    Medium,
    High,
}

impl Effort {
    /// Rótulo na interface.
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Baixo",
            Self::Medium => "Médio",
            Self::High => "Alto",
        }
    }
}

/// Tecla que envia a mensagem.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SendShortcut {
    #[default]
    Enter,
    CtrlEnter,
}

/// Como o app chama você.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub display_name: String,
    pub nickname: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Endereço do servidor local (edge).
    pub edge_base_url: String,
    /// Id do motor do modo agente: opencode, claude ou codex.
    pub engine: String,
    pub chat_model: Option<String>,
    pub agent_model: Option<String>,
    /// Esforço global antigo. Fica só para ler arquivos antigos e para a migração única para
    /// `model-prefs.toml` (`ModelPrefsStore::migrate_legacy_effort`).
    pub effort: Effort,
    /// Libera os níveis de esforço que o servidor marca como experimentais.
    pub experimental_effort: bool,
    /// Raiz do plano de controle do servidor (de onde sai `/api/v1/status`). `None` usa a porta
    /// seguinte à de `edge_base_url`, como faz o `edge-client`.
    pub edge_status_url: Option<String>,
    /// Raiz do monitor do servidor (`cia-monitor`), lido pelo painel do servidor. `None` usa a
    /// porta 5 acima da de `edge_base_url` (18090 → 18095).
    pub monitor_url: Option<String>,
    /// Pasta em que o agente trabalha. O modo agente não começa sem ela.
    pub agent_workdir: Option<PathBuf>,
    /// O motor Claude carrega suas skills e hooks do usuário.
    pub claude_load_user_config: bool,
    /// Quanto o agente pode fazer sem perguntar (decisão do dono, 04/12). O padrão é perguntar;
    /// cada mensagem pode pedir outro modo só para ela.
    pub agent_permission_mode: PermissionMode,
    /// Ao abrir, o app sobe o servidor se ele estiver parado (decisão do dono, 04/12: ligado
    /// por padrão). Nenhum modelo carrega por isso.
    pub start_server: bool,
    pub send_shortcut: SendShortcut,
    pub reduced_motion: bool,
    /// O chat recebe o "Sobre você" (Personalização) no começo de cada conversa. Ligado por
    /// padrão; o agente não é afetado (ele só lê a memória com a permissão de cada leitura).
    pub personalize_chat: bool,
    pub profile: Profile,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            edge_base_url: "http://127.0.0.1:18090".into(),
            engine: EngineKind::OpenCode.id().into(),
            chat_model: None,
            agent_model: None,
            effort: Effort::default(),
            experimental_effort: false,
            edge_status_url: None,
            monitor_url: None,
            agent_workdir: None,
            claude_load_user_config: true,
            agent_permission_mode: PermissionMode::Ask,
            start_server: true,
            send_shortcut: SendShortcut::default(),
            reduced_motion: false,
            personalize_chat: true,
            profile: Profile::default(),
        }
    }
}

impl Settings {
    /// O motor escolhido, se existe.
    pub fn engine_kind(&self) -> Result<EngineKind> {
        EngineKind::parse(&self.engine)
            .ok_or_else(|| anyhow!("Motor desconhecido: \"{}\".", self.engine))
    }

    /// Confere se os valores podem ser salvos.
    pub fn validate(&self) -> Result<()> {
        self.engine_kind()?;
        let url = self.edge_base_url.trim();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            bail!("O endereço do servidor deve começar com http:// ou https://.");
        }
        if let Some(status) = self.edge_status_url.as_deref().map(str::trim)
            && !(status.starts_with("http://") || status.starts_with("https://"))
        {
            bail!("O endereço do status do servidor deve começar com http:// ou https://.");
        }
        if let Some(monitor) = self.monitor_url.as_deref().map(str::trim)
            && !(monitor.starts_with("http://") || monitor.starts_with("https://"))
        {
            bail!("O endereço do monitor do servidor deve começar com http:// ou https://.");
        }
        Ok(())
    }
}

/// Resultado de [`SettingsStore::load`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub settings: Settings,
    /// Aviso para mostrar ao usuário quando algo não pôde ser lido como estava.
    pub warning: Option<String>,
}

/// Arquivo `settings.toml` dentro de um diretório.
pub struct SettingsStore {
    dir: PathBuf,
}

impl SettingsStore {
    const FILE: &'static str = "settings.toml";

    /// Usa o diretório dado (útil em testes).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Diretório padrão: `%APPDATA%\app.local-ai.desktop` ([`crate::app_dirs::data_dir`]).
    pub fn default_dir() -> Option<PathBuf> {
        crate::app_dirs::data_dir()
    }

    /// Armazena no diretório padrão.
    pub fn at_default_dir() -> Result<Self> {
        let dir = Self::default_dir().ok_or_else(|| anyhow!("APPDATA não está definido."))?;
        Ok(Self::new(dir))
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(Self::FILE)
    }

    fn backup_path(&self) -> PathBuf {
        self.dir.join(format!("{}.bak", Self::FILE))
    }

    /// Lê as configurações. Nunca falha: arquivo ausente dá os padrões sem aviso; arquivo
    /// ilegível ou corrompido dá os padrões com aviso (e, se corrompido, guarda um `.bak`).
    pub fn load(&self) -> Loaded {
        let path = self.path();
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Loaded {
                    settings: Settings::default(),
                    warning: None,
                };
            }
            Err(e) => {
                return Loaded {
                    settings: Settings::default(),
                    warning: Some(format!(
                        "Não foi possível ler as configurações ({e}). Usando os padrões."
                    )),
                };
            }
        };
        let table = match toml::from_str::<toml::Table>(&text) {
            Ok(t) => t,
            Err(e) => return self.corrupted(e.message()),
        };
        let mut warnings = Vec::new();
        let mut settings = match table.clone().try_into::<Settings>() {
            Ok(s) => s,
            Err(_) => {
                let (s, dropped) = salvage(table);
                if !dropped.is_empty() {
                    warnings.push(format!(
                        "Valores inválidos em {} voltaram ao padrão: {}.",
                        Self::FILE,
                        dropped.join(", ")
                    ));
                }
                s
            }
        };
        if let Err(e) = settings.engine_kind() {
            let wrong = std::mem::replace(&mut settings.engine, Settings::default().engine);
            warnings.push(format!(
                "{e} Voltando para o motor \"{}\" (era \"{wrong}\").",
                settings.engine
            ));
        }
        Loaded {
            settings,
            warning: (!warnings.is_empty()).then(|| warnings.join(" ")),
        }
    }

    /// O arquivo não é TOML: guarda uma cópia em `.bak` e devolve os padrões.
    fn corrupted(&self, reason: &str) -> Loaded {
        let backup = self.backup_path();
        let saved = fs::copy(self.path(), &backup).is_ok();
        let detail = if saved {
            format!("O arquivo foi guardado em {}.", backup.display())
        } else {
            "Não foi possível guardar uma cópia do arquivo.".into()
        };
        Loaded {
            settings: Settings::default(),
            warning: Some(format!(
                "O arquivo de configurações está inválido ({reason}). {detail} Usando os padrões."
            )),
        }
    }

    /// Valida e grava de forma atômica (arquivo temporário + renomeação).
    pub fn save(&self, settings: &Settings) -> Result<()> {
        settings.validate()?;
        let text = toml::to_string_pretty(settings).context("Não foi possível gerar o TOML.")?;
        fs::create_dir_all(&self.dir)
            .with_context(|| format!("Não foi possível criar {}.", self.dir.display()))?;
        let tmp = self.dir.join(format!("{}.tmp", Self::FILE));
        write_synced(&tmp, text.as_bytes())
            .with_context(|| format!("Não foi possível gravar {}.", tmp.display()))?;
        fs::rename(&tmp, self.path()).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            anyhow!(
                "Não foi possível substituir {}: {e}.",
                self.path().display()
            )
        })
    }
}

/// Monta as configurações a partir de um TOML válido em que algum valor não serve. Começa dos
/// padrões e aceita um campo por vez. Devolve também os campos descartados (`chave = valor`).
fn salvage(incoming: toml::Table) -> (Settings, Vec<String>) {
    let mut root = toml::Table::try_from(Settings::default()).unwrap_or_default();
    let mut dropped = Vec::new();
    merge_valid(&mut root, &mut Vec::new(), incoming, &mut dropped);
    (root.try_into().unwrap_or_default(), dropped)
}

/// Junta `incoming` em `root` na posição `path`. Desce nas subtabelas que já existem nos padrões
/// (como `profile`) e desfaz cada valor que impeça a leitura de [`Settings`].
fn merge_valid(
    root: &mut toml::Table,
    path: &mut Vec<String>,
    incoming: toml::Table,
    dropped: &mut Vec<String>,
) {
    for (key, value) in incoming {
        let into_table = matches!(table_at(root, path).get(&key), Some(toml::Value::Table(_)));
        match value {
            toml::Value::Table(sub) if into_table => {
                path.push(key);
                merge_valid(root, path, sub, dropped);
                path.pop();
            }
            value => {
                let previous = table_at(root, path).insert(key.clone(), value.clone());
                if root.clone().try_into::<Settings>().is_ok() {
                    continue;
                }
                let table = table_at(root, path);
                match previous {
                    Some(p) => table.insert(key.clone(), p),
                    None => table.remove(&key),
                };
                let mut name = path.clone();
                name.push(key);
                dropped.push(format!("{} = {value}", name.join(".")));
            }
        }
    }
}

/// A subtabela em `path`. Só é chamada com caminhos que [`merge_valid`] já percorreu.
fn table_at<'a>(root: &'a mut toml::Table, path: &[String]) -> &'a mut toml::Table {
    let mut table = root;
    for key in path {
        table = match table.get_mut(key) {
            Some(toml::Value::Table(sub)) => sub,
            _ => unreachable!("o caminho só passa por subtabelas existentes"),
        };
    }
    table
}

fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, SettingsStore) {
        let tmp = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(tmp.path().join("IA_SH_2"));
        (tmp, store)
    }

    #[test]
    fn padroes() {
        let s = Settings::default();
        assert_eq!(s.edge_base_url, "http://127.0.0.1:18090");
        assert_eq!(s.engine, "opencode");
        assert_eq!(s.effort, Effort::Medium);
        assert!(!s.experimental_effort);
        assert!(s.claude_load_user_config);
        assert_eq!(s.agent_permission_mode, PermissionMode::Ask);
        assert!(s.start_server, "o servidor sobe junto por padrão");
        assert_eq!(s.send_shortcut, SendShortcut::Enter);
        assert!(!s.reduced_motion);
        assert!(s.personalize_chat, "o chat usa o Sobre você por padrão");
        assert_eq!(s.profile, Profile::default());
        assert!(s.chat_model.is_none() && s.agent_model.is_none());
        assert!(s.edge_status_url.is_none() && s.agent_workdir.is_none());
        s.validate().unwrap();
    }

    #[test]
    fn rotulos_de_esforco() {
        let labels: Vec<_> = [Effort::Low, Effort::Medium, Effort::High]
            .map(Effort::label)
            .into();
        assert_eq!(labels, ["Baixo", "Médio", "Alto"]);
    }

    #[test]
    fn ida_e_volta() {
        let (_tmp, store) = store();
        let s = Settings {
            engine: "claude".into(),
            chat_model: Some("gemma".into()),
            agent_model: Some("qwen".into()),
            effort: Effort::High,
            experimental_effort: true,
            edge_status_url: Some("http://127.0.0.1:19001".into()),
            monitor_url: Some("http://127.0.0.1:19005".into()),
            agent_workdir: Some(PathBuf::from(r"C:\work\proj")),
            claude_load_user_config: false,
            agent_permission_mode: PermissionMode::Edits,
            start_server: false,
            send_shortcut: SendShortcut::CtrlEnter,
            reduced_motion: true,
            profile: Profile {
                display_name: "Ana".into(),
                nickname: "ani".into(),
            },
            ..Settings::default()
        };
        store.save(&s).unwrap();
        let loaded = store.load();
        assert_eq!(loaded.settings, s);
        assert!(loaded.warning.is_none());
        let text = fs::read_to_string(store.path()).unwrap();
        assert!(text.contains("send_shortcut = \"ctrl_enter\""), "{text}");
        assert!(text.contains("agent_permission_mode = \"edits\""), "{text}");
    }

    #[test]
    fn modo_de_permissao_ausente_ou_invalido_volta_a_perguntar() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.path(), "reduced_motion = true\n").unwrap();
        let loaded = store.load();
        assert_eq!(loaded.settings.agent_permission_mode, PermissionMode::Ask);
        assert!(loaded.warning.is_none(), "arquivo antigo não avisa");
        // "auto" não existe: só o campo volta ao padrão, e o aviso diz qual foi
        fs::write(
            store.path(),
            "agent_permission_mode = \"auto\"\nreduced_motion = true\n",
        )
        .unwrap();
        let loaded = store.load();
        assert_eq!(loaded.settings.agent_permission_mode, PermissionMode::Ask);
        assert!(loaded.settings.reduced_motion);
        assert!(
            loaded
                .warning
                .expect("deve avisar")
                .contains("agent_permission_mode")
        );
        fs::write(store.path(), "agent_permission_mode = \"full\"\n").unwrap();
        assert_eq!(
            store.load().settings.agent_permission_mode,
            PermissionMode::Full
        );
    }

    #[test]
    fn arquivo_ausente_da_padroes_sem_aviso() {
        let (_tmp, store) = store();
        let loaded = store.load();
        assert_eq!(loaded.settings, Settings::default());
        assert!(loaded.warning.is_none());
    }

    #[test]
    fn personalizar_o_chat_ausente_vale_ligado_e_desligado_persiste() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.path(), "effort = \"low\"\n").unwrap();
        assert!(store.load().settings.personalize_chat);
        let off = Settings {
            personalize_chat: false,
            ..Settings::default()
        };
        store.save(&off).unwrap();
        assert!(!store.load().settings.personalize_chat);
    }

    #[test]
    fn campos_desconhecidos_e_ausentes() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(
            store.path(),
            "futuro = 1\neffort = \"low\"\n[profile]\nnickname = \"x\"\nextra = true\n",
        )
        .unwrap();
        let loaded = store.load();
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.settings.effort, Effort::Low);
        assert_eq!(loaded.settings.profile.nickname, "x");
        assert_eq!(loaded.settings.profile.display_name, "");
        assert_eq!(loaded.settings.engine, "opencode");
    }

    #[test]
    fn esforco_experimental_tolera_tipo_errado_e_ausencia() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(
            store.path(),
            "reduced_motion = true
",
        )
        .unwrap();
        assert!(!store.load().settings.experimental_effort);
        fs::write(
            store.path(),
            "experimental_effort = \"sim\"
reduced_motion = true
",
        )
        .unwrap();
        let loaded = store.load();
        assert!(!loaded.settings.experimental_effort);
        assert!(loaded.settings.reduced_motion);
        assert!(
            loaded
                .warning
                .expect("deve avisar")
                .contains("experimental_effort")
        );
        fs::write(
            store.path(),
            "experimental_effort = true
",
        )
        .unwrap();
        assert!(store.load().settings.experimental_effort);
    }

    #[test]
    fn arquivo_corrompido_guarda_bak_e_da_padroes() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        let junk = "effort = [[[ nao e toml\n";
        fs::write(store.path(), junk).unwrap();
        let loaded = store.load();
        assert_eq!(loaded.settings, Settings::default());
        let warning = loaded.warning.expect("deve avisar");
        assert!(warning.contains("settings.toml.bak"), "{warning}");
        assert_eq!(fs::read_to_string(store.backup_path()).unwrap(), junk);
    }

    #[test]
    fn valor_de_enum_invalido_cai_so_o_campo() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        let text = "effort = \"enorme\"\nengine = \"claude\"\nreduced_motion = true\n";
        fs::write(store.path(), text).unwrap();
        let loaded = store.load();
        assert_eq!(loaded.settings.effort, Effort::Medium);
        assert_eq!(loaded.settings.engine, "claude");
        assert!(loaded.settings.reduced_motion);
        let warning = loaded.warning.expect("deve avisar");
        assert!(warning.contains("effort = \"enorme\""), "{warning}");
        assert!(!store.backup_path().exists(), "não é arquivo corrompido");
        assert_eq!(
            fs::read_to_string(store.path()).unwrap(),
            text,
            "não regrava"
        );
    }

    #[test]
    fn tipo_errado_em_subtabela_e_opcional_cai_so_o_campo() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(
            store.path(),
            "chat_model = 5\nagent_model = \"qwen\"\nsend_shortcut = \"ctrl_enter\"\n\
             [profile]\ndisplay_name = \"Ana\"\nnickname = 3\n",
        )
        .unwrap();
        let loaded = store.load();
        let s = &loaded.settings;
        assert!(s.chat_model.is_none());
        assert_eq!(s.agent_model.as_deref(), Some("qwen"));
        assert_eq!(s.send_shortcut, SendShortcut::CtrlEnter);
        assert_eq!(s.profile.display_name, "Ana");
        assert_eq!(s.profile.nickname, "");
        let warning = loaded.warning.expect("deve avisar");
        assert!(warning.contains("chat_model = 5"), "{warning}");
        assert!(warning.contains("profile.nickname = 3"), "{warning}");
    }

    #[test]
    fn subtabela_com_tipo_errado_volta_ao_padrao() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.path(), "profile = \"x\"\neffort = \"low\"\n").unwrap();
        let loaded = store.load();
        assert_eq!(loaded.settings.profile, Profile::default());
        assert_eq!(loaded.settings.effort, Effort::Low);
        let warning = loaded.warning.expect("deve avisar");
        assert!(warning.contains("profile = \"x\""), "{warning}");
    }

    #[test]
    fn campo_invalido_e_motor_desconhecido_avisam_juntos() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.path(), "engine = \"zzz\"\neffort = 7\n").unwrap();
        let loaded = store.load();
        assert_eq!(loaded.settings.engine, "opencode");
        let warning = loaded.warning.expect("deve avisar");
        assert!(
            warning.contains("effort = 7") && warning.contains("zzz"),
            "{warning}"
        );
    }

    #[test]
    fn motor_desconhecido_no_arquivo_volta_ao_padrao_com_aviso() {
        let (_tmp, store) = store();
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.path(), "engine = \"zzz\"\neffort = \"high\"\n").unwrap();
        let loaded = store.load();
        assert_eq!(loaded.settings.engine, "opencode");
        assert_eq!(loaded.settings.effort, Effort::High);
        let warning = loaded.warning.expect("deve avisar");
        assert!(warning.contains("zzz"), "{warning}");
    }

    #[test]
    fn motor_que_saiu_do_app_e_recusado() {
        // o Hermes saiu em 09/12/2026: uma configuração antiga com ele não é gravada
        let s = Settings {
            engine: "hermes".into(),
            ..Settings::default()
        };
        let err = s.engine_kind().unwrap_err().to_string();
        assert!(err.contains("Motor desconhecido"), "{err}");
        let (_tmp, store) = store();
        assert!(store.save(&s).is_err());
        assert!(
            !store.path().exists(),
            "não deve gravar configuração inválida"
        );
    }

    #[test]
    fn motores_ativos_sao_aceitos() {
        for id in ["opencode", "claude", "codex"] {
            let s = Settings {
                engine: id.into(),
                ..Settings::default()
            };
            assert_eq!(s.engine_kind().unwrap().id(), id);
        }
    }

    #[test]
    fn endereco_invalido_nao_salva() {
        let (_tmp, store) = store();
        let s = Settings {
            edge_base_url: "127.0.0.1:18090".into(),
            ..Settings::default()
        };
        assert!(store.save(&s).is_err());
    }

    #[test]
    fn endereco_de_status_invalido_nao_salva() {
        let (_tmp, store) = store();
        let s = Settings {
            edge_status_url: Some("127.0.0.1:18091".into()),
            ..Settings::default()
        };
        assert!(store.save(&s).is_err());
        let s = Settings {
            monitor_url: Some("127.0.0.1:18095".into()),
            ..Settings::default()
        };
        assert!(store.save(&s).is_err());
    }

    #[test]
    fn gravacao_atomica_nao_deixa_temporario_e_substitui() {
        let (_tmp, store) = store();
        store.save(&Settings::default()).unwrap();
        let s = Settings {
            reduced_motion: true,
            ..Settings::default()
        };
        store.save(&s).unwrap();
        assert!(store.load().settings.reduced_motion);
        let names: Vec<_> = fs::read_dir(&store.dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["settings.toml"]);
    }

    #[test]
    fn diretorio_padrao_usa_appdata() {
        if let Some(dir) = SettingsStore::default_dir() {
            assert!(dir.ends_with(crate::app_dirs::APP_ID));
        }
    }
}
