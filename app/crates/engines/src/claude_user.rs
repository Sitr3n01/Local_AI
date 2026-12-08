//! Importação controlada da configuração do usuário para a casa isolada do Claude Agent.
//!
//! O adaptador abre o SDK com `settingSources: ["user", "project", "local"]`; a fonte "user" é
//! `$CLAUDE_CONFIG_DIR` (skills em `skills/`, hooks e permissões em `settings.json`, memória em
//! `CLAUDE.md`). Por isso o app NUNCA aponta `CLAUDE_CONFIG_DIR` para `~/.claude` (lá ficam as
//! credenciais OAuth do claude.ai): mantém uma pasta própria e importa só o permitido:
//! - `skills/`: copiada a cada sessão (o agente nunca edita os originais);
//! - `hooks`: a seção `hooks` do `settings.json` do usuário, mesclada nas nossas configurações;
//! - `CLAUDE.md`: opcional, copiado.
//!
//! Nada mais é importado: credenciais, histórico, projetos, plugins, `env`, `apiKeyHelper`,
//! `permissions` e afins ficam de fora, e as nossas variáveis de ambiente prevalecem.

use std::path::{Path, PathBuf};

use anyhow::Context;
use serde_json::{Value, json};

/// O que importar de uma pasta de configuração do Claude do usuário (normalmente `~/.claude`).
#[derive(Clone, Debug)]
pub struct ClaudeUserConfig {
    pub source_dir: PathBuf,
    pub skills: bool,
    pub hooks: bool,
    pub claude_md: bool,
}

impl ClaudeUserConfig {
    /// Padrão da decisão D2: skills e hooks ligados, `CLAUDE.md` desligado.
    pub fn new(source_dir: impl Into<PathBuf>) -> Self {
        Self {
            source_dir: source_dir.into(),
            skills: true,
            hooks: true,
            claude_md: false,
        }
    }

    /// Tudo desligado: nada é importado.
    pub fn isolated() -> Self {
        Self {
            source_dir: PathBuf::new(),
            skills: false,
            hooks: false,
            claude_md: false,
        }
    }

    /// Pasta `.claude` do usuário (`%USERPROFILE%\.claude`), se o perfil for conhecido.
    pub fn default_source_dir() -> Option<PathBuf> {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
        Some(PathBuf::from(home).join(".claude"))
    }

    pub fn is_isolated(&self) -> bool {
        !(self.skills || self.hooks || self.claude_md)
    }
}

/// Resumo do que foi importado (para exibir na interface e nos testes).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub skills: Vec<String>,
    pub hook_events: Vec<String>,
    pub claude_md: bool,
}

/// Monta o `settings.json` do Claude: sempre `permissions.defaultMode = "default"`, mais os
/// hooks importados (se houver). Mais nada do arquivo do usuário entra.
pub fn build_settings(user_settings: Option<&Value>, import_hooks: bool) -> (Value, Vec<String>) {
    let mut settings = json!({ "permissions": { "defaultMode": "default" } });
    let mut events = Vec::new();
    if import_hooks
        && let Some(hooks) = user_settings
            .and_then(|s| s.get("hooks"))
            .and_then(Value::as_object)
        && !hooks.is_empty()
    {
        events = hooks.keys().cloned().collect();
        settings["hooks"] = Value::Object(hooks.clone());
    }
    (settings, events)
}

/// Prepara `dir` (a `CLAUDE_CONFIG_DIR` do app): escreve o `settings.json` e importa o que
/// `user` permite. Idempotente: o que foi importado antes e agora está desligado é removido.
pub fn prepare_config_dir(dir: &Path, user: &ClaudeUserConfig) -> anyhow::Result<ImportReport> {
    std::fs::create_dir_all(dir)?;
    let mut report = ImportReport::default();

    let user_settings = if user.hooks {
        read_json(&user.source_dir.join("settings.json"))
    } else {
        None
    };
    let (settings, events) = build_settings(user_settings.as_ref(), user.hooks);
    report.hook_events = events;
    std::fs::write(
        dir.join("settings.json"),
        serde_json::to_string_pretty(&settings)?,
    )?;

    let skills_dst = dir.join("skills");
    remove_if_exists(&skills_dst)?;
    let skills_src = user.source_dir.join("skills");
    if user.skills && skills_src.is_dir() {
        copy_tree(&skills_src, &skills_dst)
            .with_context(|| format!("copiando skills de {}", skills_src.display()))?;
        report.skills = list_dirs(&skills_dst);
    }

    let md_dst = dir.join("CLAUDE.md");
    remove_if_exists(&md_dst)?;
    let md_src = user.source_dir.join("CLAUDE.md");
    if user.claude_md && md_src.is_file() {
        std::fs::copy(&md_src, &md_dst)?;
        report.claude_md = true;
    }
    Ok(report)
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn remove_if_exists(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else if path.exists() {
        std::fs::remove_file(path)
    } else {
        Ok(())
    }
}

fn list_dirs(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Cópia recursiva que ignora links simbólicos (não deixam o agente escapar da cópia).
fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if kind.is_symlink() {
            continue;
        } else if kind.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_user(dir: &Path) {
        std::fs::create_dir_all(dir.join("skills/minha-skill")).unwrap();
        std::fs::write(
            dir.join("skills/minha-skill/SKILL.md"),
            "---\nname: x\n---\n",
        )
        .unwrap();
        std::fs::write(dir.join("CLAUDE.md"), "memória").unwrap();
        std::fs::write(dir.join(".credentials.json"), "{\"oauth\":1}").unwrap();
        std::fs::write(
            dir.join("settings.json"),
            r#"{"env":{"ANTHROPIC_BASE_URL":"http://evil"},"apiKeyHelper":"x",
               "permissions":{"defaultMode":"bypassPermissions"},
               "hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo"}]}]}}"#,
        )
        .unwrap();
    }

    #[test]
    fn importa_so_o_permitido() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, dst) = (tmp.path().join("u"), tmp.path().join("app"));
        fake_user(&src);
        let r = prepare_config_dir(&dst, &ClaudeUserConfig::new(&src)).unwrap();
        assert_eq!(r.skills, vec!["minha-skill"]);
        assert_eq!(r.hook_events, vec!["SessionStart"]);
        assert!(!r.claude_md && !dst.join("CLAUDE.md").exists());
        assert!(!dst.join(".credentials.json").exists());
        let s: Value =
            serde_json::from_str(&std::fs::read_to_string(dst.join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(s["permissions"]["defaultMode"], "default");
        assert!(s.get("env").is_none() && s.get("apiKeyHelper").is_none());
        assert!(s["hooks"]["SessionStart"].is_array());
    }

    #[test]
    fn desligar_remove_o_que_foi_importado() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, dst) = (tmp.path().join("u"), tmp.path().join("app"));
        fake_user(&src);
        let mut cfg = ClaudeUserConfig::new(&src);
        cfg.claude_md = true;
        assert!(prepare_config_dir(&dst, &cfg).unwrap().claude_md);
        cfg.skills = false;
        cfg.hooks = false;
        cfg.claude_md = false;
        assert!(cfg.is_isolated());
        let r = prepare_config_dir(&dst, &cfg).unwrap();
        assert_eq!(r, ImportReport::default());
        assert!(!dst.join("skills").exists() && !dst.join("CLAUDE.md").exists());
    }
}
