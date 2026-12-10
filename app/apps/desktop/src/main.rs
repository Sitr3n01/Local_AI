//! Local AI: casca desktop (Tauri 2) da interface Pergaminho.
//!
//! A interface estática fica em `ui/`; os comandos em `commands.rs` falam com um
//! [`backend::Backend`]. Por padrão o backend é o [`real::RealBackend`]; com `IA_SH_DEMO=1` o app
//! abre com o `DemoBackend` (dados de mentira, sem rede e sem gravar nada).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod attachments;
mod backend;
mod commands;
mod demo;
mod icons;
mod main_window;
mod real;
mod server_control;
mod server_view;
mod system;
mod title_bar;
mod tray;

use std::sync::Arc;

use commands::SharedBackend;

/// O modo de demonstração (`IA_SH_DEMO=1`): dados de mentira, sem rede e sem gravar nada.
fn demo_mode() -> bool {
    std::env::var_os("IA_SH_DEMO").is_some_and(|v| v == "1")
}

/// Muda as pastas do nome antigo (IA_SH_2) para as do Local AI antes de abrir qualquer banco ou
/// janela (`app_core::app_dirs`). No modo de demonstração só a do WebView2 muda, porque ele não
/// usa a pasta de dados. Se uma pasta estiver presa (o app antigo aberto), o app avisa e fecha:
/// abrir com uma pasta vazia esconderia as conversas e a memória.
fn migrate_dirs(demo: bool) {
    if let Err(message) = app_core::app_dirs::migrate_user_dirs(!demo) {
        fatal(&message);
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn fatal(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "Local AI".encode_utf16().chain(Some(0)).collect();
    // SAFETY: os dois textos terminam em zero e vivem até a caixa fechar; sem janela dona.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn fatal(message: &str) {
    eprintln!("{message}");
}

/// Escolhe o backend: real, ou demonstração com `IA_SH_DEMO=1`. Só roda depois da checagem de
/// instância única (no `setup`): uma segunda abertura não pode mexer nos bancos da primeira.
fn build_backend() -> Result<SharedBackend, String> {
    if demo_mode() {
        return Ok(Arc::new(demo::DemoBackend::new()));
    }
    let deps = real::Deps::production()?;
    let backend = real::RealBackend::new(deps);
    let memory = backend.clone();
    tauri::async_runtime::spawn(async move {
        // Se falhar, o aviso já foi guardado e aparece na interface.
        let _ = memory.start_memory().await;
    });
    // O Llama Chat, a interface do chat. Sem a porta, o aviso já foi guardado e o chat usa a
    // interface personalizada.
    if let Ok(listener) = backend.bind_chat_ui(real::chat_ui::port_from_env()) {
        let chat = backend.clone();
        tauri::async_runtime::spawn(async move {
            let _ = chat.serve_chat_ui(listener).await;
        });
    }
    Ok(Arc::new(backend))
}

fn main() {
    // O desinstalador: só desfaz a abertura com o Windows, com o mesmo código da opção desligada.
    if std::env::args().any(|arg| arg == system::UNINSTALL_ARG) {
        use system::System;
        let install = server_control::Installation::for_control_url("http://127.0.0.1:18091");
        let _ = system::WindowsSystem.set_startup(install.as_ref(), false);
        return;
    }
    migrate_dirs(demo_mode());
    // Aberto pelo Windows no logon: o app fica só na bandeja, sem mostrar a janela.
    let in_tray = std::env::args().any(|arg| arg == system::TRAY_ARG);
    tauri::Builder::default()
        // Precisa ser o primeiro plugin. Abrir o app de novo (menu Iniciar, atalho) mostra a
        // janela que está na bandeja, em vez de criar uma segunda instância.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::open_main(app, None);
        }))
        // Só o comando `workdir_pick` usa o plugin; nenhuma permissão `dialog:*` é concedida à UI.
        .plugin(tauri_plugin_dialog::init())
        // A barra nasce clara; a interface a acerta com o tema salvo assim que carrega.
        .setup(move |app| {
            use tauri::Manager;
            // O plugin de instância única já agiu (ele encerra a segunda abertura ao subir), então
            // só a primeira chega aqui e abre os bancos.
            let backend = match build_backend() {
                Ok(backend) => backend,
                Err(message) => {
                    fatal(&message);
                    std::process::exit(1);
                }
            };
            let on_launch = Arc::clone(&backend);
            app.manage(backend);
            if let Some(window) = app.get_webview_window("main") {
                let _ = title_bar::paint(&window, false);
                // o ícone da escala da tela, em vez do de 16 px ampliado pelo Windows
                let _ = icons::apply(&window.as_ref().window());
                // a janela nasce oculta (tauri.conf.json) e só aparece quando não foi o logon
                if in_tray {
                    main_window::hide(&window);
                } else {
                    main_window::show(&window);
                }
            }
            // o ícone na bandeja do Windows e a janela da central do servidor (oculta)
            tray::install(app)?;
            // com a opção ligada, o servidor sobe junto (sem carregar modelo)
            tauri::async_runtime::spawn(async move {
                let _ = on_launch.startup_launch().await;
            });
            Ok(())
        })
        // Fechar a janela principal só a esconde: o app continua na bandeja, com as conversas e
        // as sessões de agente (decisão do dono, 03/12). "Sair", no menu do ícone, encerra.
        .on_window_event(|window, event| {
            use tauri::Manager;
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    if let Some(main) = window.app_handle().get_webview_window("main") {
                        main_window::hide(&main);
                    }
                }
                // outro monitor, outra escala: o ícone do tamanho novo
                tauri::WindowEvent::ScaleFactorChanged { .. } => {
                    let _ = icons::apply(window);
                }
                // se ela for destruída mesmo assim, não sobra um app sem janela
                tauri::WindowEvent::Destroyed => window.app_handle().exit(0),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings_get,
            commands::settings_save,
            commands::models_list,
            commands::chat_send,
            commands::chat_cancel,
            commands::mode_state,
            commands::permission_answer,
            commands::memory_grant_answer,
            commands::memory_list,
            commands::memory_save,
            commands::memory_delete,
            commands::project_list,
            commands::project_save,
            commands::project_delete,
            commands::profile_get,
            commands::profile_set,
            commands::profile_delete,
            commands::audit_recent,
            commands::conversation_list,
            commands::conversation_move,
            commands::project_workdir_get,
            commands::project_workdir_set,
            commands::conversation_get,
            commands::conversation_rename,
            commands::conversation_delete,
            commands::notices_take,
            commands::chat_ui,
            commands::workdir_pick,
            commands::diagnostics_run,
            commands::engines_install,
            commands::startup_get,
            commands::startup_set,
            commands::model_prefs_get,
            commands::model_prefs_save,
            commands::model_prefs_reset,
            commands::server_snapshot,
            commands::server_detail,
            commands::server_action,
            commands::server_unload,
            commands::server_claude,
            commands::window_theme,
            commands::tray_open,
            commands::tray_hide,
        ])
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            fatal(&format!(
                "Não foi possível abrir a janela do Local AI: {e}\n\nConfira se o Microsoft Edge WebView2 está instalado."
            ));
            std::process::exit(1);
        })
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                use tauri::Manager;
                // O backend só existe se o `setup` chegou a criá-lo.
                if let Some(backend) = app.try_state::<SharedBackend>() {
                    tauri::async_runtime::block_on(backend.shutdown());
                }
            }
        });
}

#[cfg(test)]
mod tests {
    /// O identificador do Tauri dá nome à pasta do WebView2; a pasta de dados usa o mesmo
    /// (`app_core::app_dirs`). Os dois precisam andar juntos, senão a migração muda uma pasta e o
    /// WebView2 abre outra.
    #[test]
    fn the_tauri_identifier_is_the_data_folder_name() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], app_core::app_dirs::APP_ID);
        assert_eq!(conf["productName"], "Local AI");
        assert_eq!(conf["app"]["windows"][0]["title"], "Local AI");
    }

    /// O desinstalador chama o app com o argumento que desliga a abertura com o Windows.
    #[test]
    fn the_uninstaller_turns_off_the_windows_startup() {
        let hooks = include_str!("../installer/ganchos.nsh");
        assert!(hooks.contains("NSIS_HOOK_PREUNINSTALL"), "{hooks}");
        assert!(hooks.contains(crate::system::UNINSTALL_ARG), "{hooks}");
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.installer.conf.json")).unwrap();
        assert_eq!(
            conf["bundle"]["windows"]["nsis"]["installerHooks"],
            "installer/ganchos.nsh"
        );
    }

    /// A CSP é a defesa da interface contra script injetado: só os arquivos do app rodam, nada
    /// de inline nem eval, e os quadros só podem vir do loopback (o Llama Chat).
    #[test]
    fn the_content_security_policy_stays_strict() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = conf["app"]["security"]["csp"].as_str().unwrap();
        let directives: std::collections::HashMap<&str, Vec<&str>> = csp
            .split(';')
            .filter_map(|d| {
                let mut parts = d.split_whitespace();
                Some((parts.next()?, parts.collect()))
            })
            .collect();
        for (name, only) in [
            ("default-src", "'self'"),
            ("script-src", "'self'"),
            ("style-src", "'self'"),
            ("object-src", "'none'"),
            ("base-uri", "'none'"),
            ("frame-ancestors", "'none'"),
        ] {
            assert_eq!(directives.get(name), Some(&vec![only]), "{name}: {csp}");
        }
        assert!(!csp.contains("unsafe-"), "{csp}");
        assert!(
            directives["frame-src"]
                .iter()
                .all(|s| s.starts_with("http://127.0.0.1:")),
            "{csp}"
        );
        assert_eq!(
            directives["connect-src"],
            vec!["ipc:", "http://ipc.localhost"],
            "{csp}"
        );
    }
}
