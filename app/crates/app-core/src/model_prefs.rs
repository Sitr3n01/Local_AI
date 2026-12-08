//! Preferências por modelo e por modo, em `%APPDATA%\IA_SH_2\model-prefs.toml`.
//!
//! O arquivo guarda só as sobrescritas do usuário; os padrões vêm sempre do servidor. A leitura é
//! tolerante: um campo inválido (tipo errado, fora da faixa, nível ou degrau desconhecido) cai
//! sozinho, com um aviso. Um arquivo que nem é TOML vira `model-prefs.toml.bak` e o app segue
//! com os padrões, como faz o [`SettingsStore`](crate::settings::SettingsStore).
//!
//! ```toml
//! version = 1
//!
//! [model."qwen36-35b-a3b-huge-256k".agent]
//! context = "128k"
//! effort = "high"
//! max_tokens = 16384
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

use crate::arbiter::Mode;
use crate::profiles::{ContextChoice, EffortLevel, ModePrefs, SamplingFields, Thinking};
use crate::settings::{Effort, Settings};

const VERSION: i64 = 1;

impl From<Effort> for EffortLevel {
    /// O `effort` global antigo só tinha três níveis.
    fn from(e: Effort) -> Self {
        match e {
            Effort::Low => Self::Low,
            Effort::Medium => Self::Medium,
            Effort::High => Self::High,
        }
    }
}

/// Escolhas do usuário para um modelo, nos dois modos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelPrefs {
    pub chat: ModePrefs,
    pub agent: ModePrefs,
}

impl ModelPrefs {
    pub fn mode(&self, mode: Mode) -> &ModePrefs {
        match mode {
            Mode::Chat => &self.chat,
            Mode::Agent => &self.agent,
        }
    }

    pub fn mode_mut(&mut self, mode: Mode) -> &mut ModePrefs {
        match mode {
            Mode::Chat => &mut self.chat,
            Mode::Agent => &mut self.agent,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.chat.is_empty() && self.agent.is_empty()
    }
}

/// Todas as preferências, por id de modelo no servidor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelPrefsData {
    models: BTreeMap<String, ModelPrefs>,
}

impl ModelPrefsData {
    /// As escolhas do modelo num modo (vazias se não há nenhuma).
    pub fn get(&self, model: &str, mode: Mode) -> ModePrefs {
        self.models
            .get(model)
            .map(|m| m.mode(mode).clone())
            .unwrap_or_default()
    }

    /// Troca as escolhas do modelo num modo. Escolhas vazias apagam o registro.
    pub fn set(&mut self, model: &str, mode: Mode, prefs: ModePrefs) {
        let entry = self.models.entry(model.to_owned()).or_default();
        *entry.mode_mut(mode) = prefs;
        if entry.is_empty() {
            self.models.remove(model);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
}

/// Resultado de [`ModelPrefsStore::load`].
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedPrefs {
    pub prefs: ModelPrefsData,
    /// Aviso para mostrar ao usuário quando algo não pôde ser lido como estava.
    pub warning: Option<String>,
}

/// Arquivo `model-prefs.toml` dentro de um diretório.
pub struct ModelPrefsStore {
    dir: PathBuf,
}

impl ModelPrefsStore {
    const FILE: &'static str = "model-prefs.toml";

    /// Usa o diretório dado (útil em testes).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Armazena no diretório padrão (`%APPDATA%\IA_SH_2`), o mesmo das configurações.
    pub fn at_default_dir() -> Result<Self> {
        let dir = crate::settings::SettingsStore::default_dir()
            .ok_or_else(|| anyhow!("APPDATA não está definido."))?;
        Ok(Self::new(dir))
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(Self::FILE)
    }

    fn backup_path(&self) -> PathBuf {
        self.dir.join(format!("{}.bak", Self::FILE))
    }

    /// Lê as preferências. Nunca falha: arquivo ausente dá o vazio sem aviso; arquivo ilegível
    /// ou corrompido dá o vazio com aviso (e, se corrompido, guarda um `.bak`).
    pub fn load(&self) -> LoadedPrefs {
        let empty = |warning: Option<String>| LoadedPrefs {
            prefs: ModelPrefsData::default(),
            warning,
        };
        let text = match fs::read_to_string(self.path()) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return empty(None),
            Err(e) => {
                return empty(Some(format!(
                    "Não foi possível ler as preferências dos modelos ({e}). Usando os padrões."
                )));
            }
        };
        let table = match toml::from_str::<toml::Table>(&text) {
            Ok(t) => t,
            Err(e) => return empty(Some(self.corrupted(e.message()))),
        };
        let mut warnings = Vec::new();
        let prefs = parse(table, &mut warnings);
        LoadedPrefs {
            prefs,
            warning: (!warnings.is_empty()).then(|| warnings.join(" ")),
        }
    }

    /// O arquivo não é TOML: guarda uma cópia em `.bak` e devolve a mensagem de aviso.
    fn corrupted(&self, reason: &str) -> String {
        let backup = self.backup_path();
        let detail = if fs::copy(self.path(), &backup).is_ok() {
            format!("O arquivo foi guardado em {}.", backup.display())
        } else {
            "Não foi possível guardar uma cópia do arquivo.".into()
        };
        format!(
            "O arquivo de preferências dos modelos está inválido ({reason}). {detail} Usando os padrões."
        )
    }

    /// Valida e grava de forma atômica (arquivo temporário + renomeação). Um valor fora da faixa
    /// recusa a gravação.
    pub fn save(&self, data: &ModelPrefsData) -> Result<()> {
        let mut problems = Vec::new();
        for (id, model) in &data.models {
            for mode in [Mode::Chat, Mode::Agent] {
                let mut sampling = model.mode(mode).sampling;
                sampling.sanitize(&scope(id, mode), &mut problems);
            }
        }
        if !problems.is_empty() {
            bail!("{}", problems.join(" "));
        }
        let text = toml::to_string_pretty(&to_table(data))
            .context("Não foi possível gerar o TOML das preferências.")?;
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

    /// Migração de uma vez só: se o arquivo ainda não existe, o `effort` global antigo vira o
    /// esforço do modelo de chat (modo chat) e do modelo de agente (modo agente) atuais. Cria o
    /// arquivo em qualquer caso (vazio se não há modelos escolhidos), para não repetir. Devolve
    /// `true` quando criou o arquivo.
    pub fn migrate_legacy_effort(&self, settings: &Settings) -> Result<bool> {
        if self.path().exists() {
            return Ok(false);
        }
        let level = EffortLevel::from(settings.effort);
        let mut data = ModelPrefsData::default();
        for (model, mode) in [
            (settings.chat_model.as_deref(), Mode::Chat),
            (settings.agent_model.as_deref(), Mode::Agent),
        ] {
            if let Some(id) = model.map(str::trim).filter(|m| !m.is_empty()) {
                let mut prefs = data.get(id, mode);
                prefs.effort = Some(level);
                data.set(id, mode, prefs);
            }
        }
        self.save(&data)?;
        Ok(true)
    }
}

fn scope(model: &str, mode: Mode) -> String {
    format!("model.\"{model}\".{}", mode.id())
}

/// Lê o documento inteiro, descartando só o que não serve.
fn parse(mut table: toml::Table, warnings: &mut Vec<String>) -> ModelPrefsData {
    match table.remove("version") {
        None => {}
        Some(toml::Value::Integer(VERSION)) => {}
        Some(other) => warnings.push(format!(
            "A versão {other} das preferências dos modelos é desconhecida; lendo o que for possível."
        )),
    }
    let mut data = ModelPrefsData::default();
    let models = match table.remove("model") {
        None => return data,
        Some(toml::Value::Table(t)) => t,
        Some(other) => {
            warnings.push(format!(
                "model = {other} em model-prefs.toml não é uma tabela e foi descartado."
            ));
            return data;
        }
    };
    for (id, value) in models {
        let toml::Value::Table(mut modes) = value else {
            warnings.push(format!(
                "model.\"{id}\" = {value} em model-prefs.toml não é uma tabela e foi descartado."
            ));
            continue;
        };
        let mut prefs = ModelPrefs::default();
        for mode in [Mode::Chat, Mode::Agent] {
            match modes.remove(mode.id()) {
                None => {}
                Some(toml::Value::Table(t)) => {
                    *prefs.mode_mut(mode) = parse_mode(&scope(&id, mode), t, warnings);
                }
                Some(other) => warnings.push(format!(
                    "{} = {other} não é uma tabela e foi descartado.",
                    scope(&id, mode)
                )),
            }
        }
        if !prefs.is_empty() {
            data.models.insert(id, prefs);
        }
    }
    data
}

fn parse_mode(scope: &str, mut table: toml::Table, warnings: &mut Vec<String>) -> ModePrefs {
    let mut prefs = ModePrefs::default();
    let mut bad = |key: &str, value: &toml::Value, why: &str| {
        warnings.push(format!("{scope}.{key} = {value} {why} e foi descartado."));
    };
    let text = |v: &toml::Value| v.as_str().map(str::to_owned);
    let number = |v: &toml::Value| match v {
        toml::Value::Float(f) => Some(*f),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    };

    if let Some(v) = table.remove("context") {
        match text(&v) {
            None => bad("context", &v, "não é um texto"),
            Some(t) => match ContextChoice::parse(&t) {
                Some(c) => prefs.context = Some(c),
                None => bad("context", &v, "não é \"auto\" nem um degrau como \"128k\""),
            },
        }
    }
    if let Some(v) = table.remove("thinking") {
        match text(&v) {
            None => bad("thinking", &v, "não é um texto"),
            Some(t) => match Thinking::parse(&t) {
                Some(x) => prefs.thinking = Some(x),
                None => bad("thinking", &v, "não é \"on\" nem \"off\""),
            },
        }
    }
    if let Some(v) = table.remove("effort") {
        match text(&v) {
            None => bad("effort", &v, "não é um texto"),
            Some(t) => match EffortLevel::parse(&t) {
                Some(x) => prefs.effort = Some(x),
                None => bad("effort", &v, "não é um nível conhecido"),
            },
        }
    }

    let mut sampling = SamplingFields::default();
    for (key, slot) in [
        ("temperature", &mut sampling.temperature),
        ("top_p", &mut sampling.top_p),
        ("min_p", &mut sampling.min_p),
        ("presence_penalty", &mut sampling.presence_penalty),
        ("repeat_penalty", &mut sampling.repeat_penalty),
    ] {
        if let Some(v) = table.remove(key) {
            match number(&v) {
                Some(x) => *slot = Some(x),
                None => bad(key, &v, "não é um número"),
            }
        }
    }
    for (key, slot) in [
        ("top_k", &mut sampling.top_k),
        ("max_tokens", &mut sampling.max_tokens),
    ] {
        if let Some(v) = table.remove(key) {
            match v {
                toml::Value::Integer(i) => match u32::try_from(i) {
                    Ok(x) => *slot = Some(x),
                    Err(_) => bad(key, &v, "está fora da faixa"),
                },
                _ => bad(key, &v, "não é um número inteiro"),
            }
        }
    }
    sampling.sanitize(scope, warnings);
    prefs.sampling = sampling;
    prefs
}

fn to_table(data: &ModelPrefsData) -> toml::Table {
    let mut root = toml::Table::new();
    root.insert("version".into(), toml::Value::Integer(VERSION));
    let mut models = toml::Table::new();
    for (id, model) in &data.models {
        let mut modes = toml::Table::new();
        for mode in [Mode::Chat, Mode::Agent] {
            let prefs = model.mode(mode);
            if !prefs.is_empty() {
                modes.insert(mode.id().into(), toml::Value::Table(mode_table(prefs)));
            }
        }
        models.insert(id.clone(), toml::Value::Table(modes));
    }
    if !models.is_empty() {
        root.insert("model".into(), toml::Value::Table(models));
    }
    root
}

fn mode_table(p: &ModePrefs) -> toml::Table {
    use toml::Value::{Float, Integer, String as Text};
    let mut t = toml::Table::new();
    if let Some(c) = &p.context {
        t.insert("context".into(), Text(c.header_value().to_owned()));
    }
    if let Some(x) = p.thinking {
        t.insert("thinking".into(), Text(x.id().to_owned()));
    }
    if let Some(x) = p.effort {
        t.insert("effort".into(), Text(x.id().to_owned()));
    }
    let s = &p.sampling;
    for (key, v) in [
        ("temperature", s.temperature),
        ("top_p", s.top_p),
        ("min_p", s.min_p),
        ("presence_penalty", s.presence_penalty),
        ("repeat_penalty", s.repeat_penalty),
    ] {
        if let Some(v) = v {
            t.insert(key.into(), Float(v));
        }
    }
    for (key, v) in [("top_k", s.top_k), ("max_tokens", s.max_tokens)] {
        if let Some(v) = v {
            t.insert(key.into(), Integer(i64::from(v)));
        }
    }
    t
}

fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "qwen36-35b-a3b-huge-256k";

    fn store() -> (tempfile::TempDir, ModelPrefsStore) {
        let tmp = tempfile::tempdir().unwrap();
        let store = ModelPrefsStore::new(tmp.path().join("IA_SH_2"));
        (tmp, store)
    }

    fn write(store: &ModelPrefsStore, text: &str) {
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.path(), text).unwrap();
    }

    fn sample() -> ModelPrefsData {
        let mut data = ModelPrefsData::default();
        data.set(
            ID,
            Mode::Chat,
            ModePrefs {
                context: Some(ContextChoice::Auto),
                thinking: Some(Thinking::Off),
                sampling: SamplingFields {
                    temperature: Some(0.7),
                    ..SamplingFields::default()
                },
                ..ModePrefs::default()
            },
        );
        data.set(
            ID,
            Mode::Agent,
            ModePrefs {
                context: Some(ContextChoice::Tier("128k".into())),
                effort: Some(EffortLevel::High),
                sampling: SamplingFields {
                    top_k: Some(20),
                    top_p: Some(0.95),
                    max_tokens: Some(16384),
                    ..SamplingFields::default()
                },
                ..ModePrefs::default()
            },
        );
        data
    }

    #[test]
    fn missing_file_is_empty_without_warning() {
        let (_tmp, store) = store();
        let loaded = store.load();
        assert!(loaded.prefs.is_empty());
        assert!(loaded.warning.is_none());
    }

    #[test]
    fn round_trip_and_the_contract_shape() {
        let (_tmp, store) = store();
        let data = sample();
        store.save(&data).unwrap();
        let loaded = store.load();
        assert_eq!(loaded.prefs, data);
        assert!(loaded.warning.is_none());
        let text = fs::read_to_string(store.path()).unwrap();
        assert!(text.contains("version = 1"), "{text}");
        assert!(
            text.contains("[model.qwen36-35b-a3b-huge-256k.chat]"),
            "{text}"
        );
        assert!(
            text.contains("[model.qwen36-35b-a3b-huge-256k.agent]"),
            "{text}"
        );
        assert!(text.contains("effort = \"high\""), "{text}");
        assert!(text.contains("max_tokens = 16384"), "{text}");
        assert!(text.contains("temperature = 0.7"), "{text}");
    }

    #[test]
    fn ids_with_dots_and_quotes_round_trip() {
        let (_tmp, store) = store();
        let mut data = ModelPrefsData::default();
        for id in ["qwen3.6.deep", "a\"b"] {
            data.set(
                id,
                Mode::Chat,
                ModePrefs {
                    effort: Some(EffortLevel::Max),
                    ..ModePrefs::default()
                },
            );
        }
        store.save(&data).unwrap();
        assert_eq!(store.load().prefs, data);
    }

    #[test]
    fn setting_empty_prefs_removes_the_record() {
        let mut data = sample();
        data.set(ID, Mode::Chat, ModePrefs::default());
        assert!(data.models.contains_key(ID));
        data.set(ID, Mode::Agent, ModePrefs::default());
        assert!(data.is_empty());
        assert_eq!(data.get("x", Mode::Chat), ModePrefs::default());
    }

    #[test]
    fn a_bad_field_drops_alone_with_a_warning() {
        let (_tmp, store) = store();
        write(
            &store,
            "version = 1\n[model.m.chat]\ncontext = \"128k\"\nthinking = \"off\"\n\
             temperature = 9.0\ntop_p = 0.9\neffort = \"enorme\"\n",
        );
        let loaded = store.load();
        let p = loaded.prefs.get("m", Mode::Chat);
        assert_eq!(p.context, Some(ContextChoice::Tier("128k".into())));
        assert_eq!(p.thinking, Some(Thinking::Off));
        assert_eq!(p.sampling.top_p, Some(0.9));
        assert_eq!(p.sampling.temperature, None);
        assert_eq!(p.effort, None);
        let warning = loaded.warning.expect("deve avisar");
        assert!(warning.contains("temperature"), "{warning}");
        assert!(warning.contains("effort = \"enorme\""), "{warning}");
        assert!(!store.backup_path().exists());
    }

    #[test]
    fn wrong_types_unknown_tiers_and_levels_drop_one_by_one() {
        let (_tmp, store) = store();
        write(
            &store,
            "[model.m.agent]\ncontext = \"grande\"\nthinking = 1\neffort = [\"low\"]\n\
             temperature = \"quente\"\ntop_k = 1.5\nmax_tokens = -3\nmin_p = 1\n\
             repeat_penalty = 1.2\n",
        );
        let loaded = store.load();
        let p = loaded.prefs.get("m", Mode::Agent);
        assert_eq!(p.context, None);
        assert_eq!(p.thinking, None);
        assert_eq!(p.effort, None);
        assert_eq!(p.sampling.temperature, None);
        assert_eq!(p.sampling.top_k, None);
        assert_eq!(p.sampling.max_tokens, None);
        assert_eq!(p.sampling.min_p, Some(1.0), "inteiro vale como número");
        assert_eq!(p.sampling.repeat_penalty, Some(1.2));
        let warning = loaded.warning.expect("deve avisar");
        for key in [
            "context",
            "thinking",
            "effort",
            "temperature",
            "top_k",
            "max_tokens",
        ] {
            assert!(
                warning.contains(&format!("model.\"m\".agent.{key}")),
                "{key}: {warning}"
            );
        }
    }

    #[test]
    fn bad_structure_drops_only_that_part() {
        let (_tmp, store) = store();
        write(
            &store,
            "version = 7\n[model]\nruim = 3\n[model.bom]\nchat = \"x\"\n[model.bom.agent]\neffort = \"low\"\n",
        );
        let loaded = store.load();
        assert_eq!(
            loaded.prefs.get("bom", Mode::Agent).effort,
            Some(EffortLevel::Low)
        );
        assert_eq!(loaded.prefs.get("bom", Mode::Chat), ModePrefs::default());
        assert_eq!(loaded.prefs.models.len(), 1);
        let warning = loaded.warning.expect("deve avisar");
        assert!(warning.contains("versão 7"), "{warning}");
        assert!(warning.contains("model.\"ruim\""), "{warning}");
        assert!(warning.contains("model.\"bom\".chat"), "{warning}");

        write(&store, "model = 5\n");
        let loaded = store.load();
        assert!(loaded.prefs.is_empty());
        assert!(loaded.warning.expect("deve avisar").contains("model = 5"));
    }

    #[test]
    fn a_file_that_is_not_toml_goes_to_bak() {
        let (_tmp, store) = store();
        let junk = "model = [[[ nao e toml\n";
        write(&store, junk);
        let loaded = store.load();
        assert!(loaded.prefs.is_empty());
        let warning = loaded.warning.expect("deve avisar");
        assert!(warning.contains("model-prefs.toml.bak"), "{warning}");
        assert_eq!(fs::read_to_string(store.backup_path()).unwrap(), junk);
    }

    #[test]
    fn saving_is_atomic_and_leaves_no_temporary() {
        let (_tmp, store) = store();
        store.save(&sample()).unwrap();
        store.save(&ModelPrefsData::default()).unwrap();
        assert!(store.load().prefs.is_empty());
        let names: Vec<_> = fs::read_dir(&store.dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["model-prefs.toml"]);
        assert!(
            fs::read_to_string(store.path())
                .unwrap()
                .contains("version = 1")
        );
    }

    #[test]
    fn saving_an_out_of_range_value_is_refused_and_keeps_the_old_file() {
        let (_tmp, store) = store();
        store.save(&sample()).unwrap();
        let before = fs::read_to_string(store.path()).unwrap();
        let mut data = ModelPrefsData::default();
        data.set(
            "m",
            Mode::Chat,
            ModePrefs {
                sampling: SamplingFields {
                    temperature: Some(5.0),
                    ..SamplingFields::default()
                },
                ..ModePrefs::default()
            },
        );
        assert!(store.save(&data).is_err());
        assert_eq!(fs::read_to_string(store.path()).unwrap(), before);
    }

    #[test]
    fn the_old_global_effort_migrates_once() {
        let (_tmp, store) = store();
        let settings = Settings {
            chat_model: Some("gemma".into()),
            agent_model: Some("qwen".into()),
            effort: Effort::High,
            ..Settings::default()
        };
        assert!(store.migrate_legacy_effort(&settings).unwrap());
        let loaded = store.load();
        assert_eq!(
            loaded.prefs.get("gemma", Mode::Chat).effort,
            Some(EffortLevel::High)
        );
        assert_eq!(loaded.prefs.get("gemma", Mode::Agent).effort, None);
        assert_eq!(
            loaded.prefs.get("qwen", Mode::Agent).effort,
            Some(EffortLevel::High)
        );
        assert_eq!(loaded.prefs.get("qwen", Mode::Chat).effort, None);

        // Segunda vez: o arquivo existe, nada muda.
        let again = Settings {
            effort: Effort::Low,
            ..settings
        };
        assert!(!store.migrate_legacy_effort(&again).unwrap());
        assert_eq!(
            store.load().prefs.get("gemma", Mode::Chat).effort,
            Some(EffortLevel::High)
        );
    }

    #[test]
    fn migration_without_models_still_creates_the_file() {
        let (_tmp, store) = store();
        assert!(store.migrate_legacy_effort(&Settings::default()).unwrap());
        assert!(store.path().exists());
        assert!(store.load().prefs.is_empty());
        assert!(!store.migrate_legacy_effort(&Settings::default()).unwrap());
    }

    #[test]
    fn migration_respects_an_existing_file() {
        let (_tmp, store) = store();
        write(&store, "version = 1\n");
        let settings = Settings {
            chat_model: Some("gemma".into()),
            ..Settings::default()
        };
        assert!(!store.migrate_legacy_effort(&settings).unwrap());
        assert!(store.load().prefs.is_empty());
    }

    #[test]
    fn default_dir_is_the_settings_dir() {
        if let Ok(store) = ModelPrefsStore::at_default_dir() {
            assert!(
                store.path().ends_with("IA_SH_2/model-prefs.toml")
                    || store.path().ends_with("IA_SH_2\\model-prefs.toml")
            );
        }
    }
}
