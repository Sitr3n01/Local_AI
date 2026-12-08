//! As pastas de dados do app e a migração das pastas do nome antigo (IA_SH_2).
//!
//! As duas pastas levam o identificador do app, como o Tauri faz com a do WebView2:
//! - `%APPDATA%\app.local-ai.desktop`: configurações, conversas, memória, preferências e `tools`;
//! - `%LOCALAPPDATA%\app.local-ai.desktop`: os dados do WebView2 (as conversas do Llama Chat).
//!
//! Até a versão 1.0.1 elas eram `%APPDATA%\IA_SH_2` e `%LOCALAPPDATA%\app.ia-sh-2.desktop`. Na
//! abertura, [`migrate`] renomeia cada pasta antiga inteira para a nova: nada é copiado pela
//! metade, e uma pasta nova que já existe nunca é sobrescrita.

use std::path::{Path, PathBuf};

/// O identificador do app (`identifier` do `tauri.conf.json`), que dá nome às duas pastas.
pub const APP_ID: &str = "app.local-ai.desktop";
/// A pasta de dados do nome antigo, em `%APPDATA%`.
pub const LEGACY_DATA_DIR: &str = "IA_SH_2";
/// O identificador antigo, que dava nome à pasta do WebView2 em `%LOCALAPPDATA%`.
pub const LEGACY_APP_ID: &str = "app.ia-sh-2.desktop";

/// `%APPDATA%\app.local-ai.desktop`, a pasta dos dados do app.
pub fn data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(APP_ID))
}

/// O que aconteceu com uma pasta na migração.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Move {
    /// Não havia pasta antiga.
    Nothing,
    /// A pasta antiga virou a nova.
    Moved,
    /// A pasta nova já existia e ficou como estava. `old_left` diz se a antiga também existe
    /// (ela não é tocada).
    AlreadyNew { old_left: bool },
}

/// As duas pastas que a migração olha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Migration {
    /// `%APPDATA%`: `IA_SH_2` → `app.local-ai.desktop`. `None` quando não foi pedida.
    pub data: Option<Move>,
    /// `%LOCALAPPDATA%`: `app.ia-sh-2.desktop` → `app.local-ai.desktop`.
    pub webview: Move,
}

/// Renomeia as pastas do nome antigo para as do nome novo, debaixo de `roaming` (o `%APPDATA%`)
/// e de `local` (o `%LOCALAPPDATA%`). Com `roaming` em `None`, só a do WebView2 muda (o modo
/// de demonstração não usa a pasta de dados).
///
/// Um erro diz o que fazer: em geral é o app antigo aberto, segurando os arquivos. A pasta que
/// já mudou fica mudada, e a próxima abertura tenta a outra de novo.
pub fn migrate(roaming: Option<&Path>, local: &Path) -> Result<Migration, String> {
    let data = match roaming {
        Some(root) => Some(move_dir(&root.join(LEGACY_DATA_DIR), &root.join(APP_ID))?),
        None => None,
    };
    let webview = move_dir(&local.join(LEGACY_APP_ID), &local.join(APP_ID))?;
    Ok(Migration { data, webview })
}

/// [`migrate`] nas pastas do usuário (`APPDATA` e `LOCALAPPDATA`). Sem as variáveis, não há o
/// que mover.
pub fn migrate_user_dirs(with_data: bool) -> Result<Migration, String> {
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return Ok(Migration {
            data: None,
            webview: Move::Nothing,
        });
    };
    migrate(roaming.as_deref().filter(|_| with_data), &local)
}

fn move_dir(old: &Path, new: &Path) -> Result<Move, String> {
    if new.exists() {
        return Ok(Move::AlreadyNew {
            old_left: old.exists(),
        });
    }
    if !old.exists() {
        return Ok(Move::Nothing);
    }
    std::fs::rename(old, new).map(|()| Move::Moved).map_err(|e| {
        format!(
            "Não deu para mudar {} para {} ({e}). Se o IA_SH_2 antigo estiver aberto, saia dele \
             (clique direito no ícone da bandeja > Sair) e abra o Local AI de novo.",
            old.display(),
            new.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn roots() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let roaming = tmp.path().join("Roaming");
        let local = tmp.path().join("Local");
        fs::create_dir_all(&roaming).unwrap();
        fs::create_dir_all(&local).unwrap();
        (tmp, roaming, local)
    }

    #[test]
    fn the_old_folders_become_the_new_ones_with_everything_inside() {
        let (_tmp, roaming, local) = roots();
        fs::create_dir_all(roaming.join(LEGACY_DATA_DIR).join("tools")).unwrap();
        fs::write(
            roaming.join(LEGACY_DATA_DIR).join("conversas.db"),
            b"conversas",
        )
        .unwrap();
        fs::write(roaming.join(LEGACY_DATA_DIR).join("memoria.db"), b"memoria").unwrap();
        fs::create_dir_all(local.join(LEGACY_APP_ID).join("EBWebView")).unwrap();
        fs::write(
            local
                .join(LEGACY_APP_ID)
                .join("EBWebView")
                .join("Local State"),
            b"{}",
        )
        .unwrap();

        let m = migrate(Some(&roaming), &local).unwrap();

        assert_eq!(m.data, Some(Move::Moved));
        assert_eq!(m.webview, Move::Moved);
        assert!(!roaming.join(LEGACY_DATA_DIR).exists());
        assert!(!local.join(LEGACY_APP_ID).exists());
        assert_eq!(
            fs::read(roaming.join(APP_ID).join("conversas.db")).unwrap(),
            b"conversas"
        );
        assert_eq!(
            fs::read(roaming.join(APP_ID).join("memoria.db")).unwrap(),
            b"memoria"
        );
        assert!(roaming.join(APP_ID).join("tools").is_dir());
        assert!(
            local
                .join(APP_ID)
                .join("EBWebView")
                .join("Local State")
                .is_file()
        );
    }

    #[test]
    fn a_new_folder_that_exists_is_never_overwritten_and_the_old_one_stays() {
        let (_tmp, roaming, local) = roots();
        fs::create_dir_all(roaming.join(LEGACY_DATA_DIR)).unwrap();
        fs::write(
            roaming.join(LEGACY_DATA_DIR).join("conversas.db"),
            b"antiga",
        )
        .unwrap();
        fs::create_dir_all(roaming.join(APP_ID)).unwrap();
        fs::write(roaming.join(APP_ID).join("conversas.db"), b"nova").unwrap();

        let m = migrate(Some(&roaming), &local).unwrap();

        assert_eq!(m.data, Some(Move::AlreadyNew { old_left: true }));
        assert_eq!(m.webview, Move::Nothing);
        assert_eq!(
            fs::read(roaming.join(APP_ID).join("conversas.db")).unwrap(),
            b"nova"
        );
        assert_eq!(
            fs::read(roaming.join(LEGACY_DATA_DIR).join("conversas.db")).unwrap(),
            b"antiga"
        );
    }

    #[test]
    fn a_second_run_finds_nothing_to_do() {
        let (_tmp, roaming, local) = roots();
        fs::create_dir_all(roaming.join(LEGACY_DATA_DIR)).unwrap();
        migrate(Some(&roaming), &local).unwrap();
        let again = migrate(Some(&roaming), &local).unwrap();
        assert_eq!(again.data, Some(Move::AlreadyNew { old_left: false }));
        assert_eq!(again.webview, Move::Nothing);
    }

    #[test]
    fn without_the_data_root_only_the_webview_folder_moves() {
        let (_tmp, roaming, local) = roots();
        fs::create_dir_all(roaming.join(LEGACY_DATA_DIR)).unwrap();
        fs::create_dir_all(local.join(LEGACY_APP_ID)).unwrap();

        let m = migrate(None, &local).unwrap();

        assert_eq!(m.data, None);
        assert_eq!(m.webview, Move::Moved);
        assert!(
            roaming.join(LEGACY_DATA_DIR).is_dir(),
            "a pasta de dados não é tocada"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_held_open_stays_put_and_says_what_to_do() {
        use std::os::windows::fs::OpenOptionsExt;
        let (_tmp, roaming, local) = roots();
        let old = roaming.join(LEGACY_DATA_DIR);
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("memoria.db"), b"memoria").unwrap();
        // Como o app antigo aberto: o banco aberto sem FILE_SHARE_DELETE impede renomear a pasta.
        let _held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0x1 | 0x2) // FILE_SHARE_READ | FILE_SHARE_WRITE
            .open(old.join("memoria.db"))
            .unwrap();

        let err = migrate(Some(&roaming), &local).unwrap_err();

        assert!(err.contains("saia dele"), "{err}");
        assert!(old.join("memoria.db").is_file());
        assert!(!roaming.join(APP_ID).exists(), "nada pela metade");
    }

    #[test]
    fn the_data_dir_takes_the_app_id() {
        if let Some(dir) = data_dir() {
            assert!(dir.ends_with(APP_ID));
        }
    }
}
