//! Registra os comandos do app no manifesto de permissões do Tauri: cada um
//! ganha uma permissão `allow-<comando>`, listada em `capabilities/main.json`.
//!
//! Também embute a interface Llama Chat (`llama-chat/b12973` e `llama-chat/ia-sh`) no
//! executável: o servidor do chat (`src/real/chat_ui.rs`) a serve sem ler o disco.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const COMMANDS: &[&str] = &[
    "settings_get",
    "settings_save",
    "models_list",
    "chat_send",
    "chat_cancel",
    "mode_state",
    "permission_answer",
    "memory_grant_answer",
    "memory_list",
    "memory_save",
    "memory_delete",
    "project_list",
    "project_save",
    "project_delete",
    "profile_get",
    "profile_set",
    "profile_delete",
    "audit_recent",
    "conversation_list",
    "conversation_move",
    "project_workdir_get",
    "project_workdir_set",
    "conversation_get",
    "conversation_rename",
    "conversation_delete",
    "notices_take",
    "workdir_pick",
    "diagnostics_run",
    "engines_install",
    "startup_get",
    "startup_set",
    "model_prefs_get",
    "model_prefs_save",
    "model_prefs_reset",
    "server_snapshot",
    "server_detail",
    "server_action",
    "server_unload",
    "server_claude",
    "tray_open",
    "tray_hide",
    "window_theme",
    "chat_ui",
];

/// Os arquivos de `dir`, com o caminho relativo em `/`, em ordem.
fn files_under(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("não consegui ler {}: {e}", dir.display()))
        .map(|e| e.expect("entrada de pasta ilegível").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            files_under(&path, base, out);
        } else {
            let rel = path
                .strip_prefix(base)
                .expect("fora da pasta")
                .to_string_lossy();
            out.push((rel.replace('\\', "/"), path));
        }
    }
}

/// Gera `llama_chat_assets.rs`: `LLAMA_CHAT` (a interface como veio) e `IA_SH` (o que o app
/// acrescenta), cada um uma lista de `(caminho, bytes)`.
fn embed_llama_chat() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("llama-chat");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut code = String::new();
    for (name, folder) in [("LLAMA_CHAT", "b12973"), ("IA_SH", "ia-sh")] {
        let base = root.join(folder);
        let mut files = Vec::new();
        files_under(&base, &base, &mut files);
        writeln!(code, "pub static {name}: &[(&str, &[u8])] = &[").unwrap();
        for (rel, path) in files {
            println!("cargo:rerun-if-changed={}", path.display());
            writeln!(
                code,
                "    ({rel:?}, include_bytes!({:?})),",
                path.display().to_string()
            )
            .unwrap();
        }
        writeln!(code, "];").unwrap();
    }
    writeln!(code, "pub static AHRI_THEME: &str = {:?};", ahri_theme()).unwrap();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("llama_chat_assets.rs");
    std::fs::write(out, code).expect("não consegui gravar a lista da interface Llama Chat");
}

/// O tema Ahri para o Llama Chat: os dois blocos de variáveis do `ui/ahri.css` (o claro e o
/// escuro), com o prefixo `--ahri-` (para não colidir com as variáveis do Llama Chat) e o escuro
/// em `:root.dark`, que é como o Llama Chat marca o tema escuro. Uma fonte só: mudar o
/// `ahri.css` muda o Llama Chat no próximo build.
fn ahri_theme() -> String {
    let path = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("ui")
        .join("ahri.css");
    println!("cargo:rerun-if-changed={}", path.display());
    let css = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("não consegui ler {}: {e}", path.display()));
    let block = |selector: &str| -> String {
        let start = css
            .find(selector)
            .unwrap_or_else(|| panic!("o ahri.css não tem o bloco {selector}"));
        let open = start + css[start..].find('{').expect("bloco sem chave");
        let close = open + css[open..].find('}').expect("bloco sem fim");
        css[open + 1..close].replace("--", "--ahri-")
    };
    format!(
        ":root {{{}}}\n:root.dark {{{}}}\n",
        block(":root {"),
        block(":root[data-theme='dark'] {")
    )
}

fn main() {
    embed_llama_chat();
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("falha ao gerar o contexto do Tauri");
}
