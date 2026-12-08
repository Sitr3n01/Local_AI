//! IA_SH_2: casca desktop (Tauri 2) da interface Pergaminho.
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
mod real;
mod server_control;
mod server_view;
mod system;
mod title_bar;
mod tray;

use std::sync::Arc;

use commands::SharedBackend;

/// Escolhe o backend: real, ou demonstração com `IA_SH_DEMO=1`.
fn build_backend() -> SharedBackend {
    if std::env::var_os("IA_SH_DEMO").is_some_and(|v| v == "1") {
        return Arc::new(demo::DemoBackend::new());
    }
    let deps = real::Deps::production().expect("não foi possível preparar o IA_SH_2");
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
    Arc::new(backend)
}

fn main() {
    let backend = build_backend();
    let on_exit = Arc::clone(&backend);
    let on_launch = Arc::clone(&backend);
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
        .manage(backend)
        // A barra nasce clara; a interface a acerta com o tema salvo assim que carrega.
        .setup(move |app| {
            use tauri::Manager;
            if let Some(window) = app.get_webview_window("main") {
                let _ = title_bar::paint(&window, false);
                // o ícone da escala da tela, em vez do de 16 px ampliado pelo Windows
                let _ = icons::apply(&window.as_ref().window());
                // a janela nasce oculta (tauri.conf.json) e só aparece quando não foi o logon
                if !in_tray {
                    let _ = window.show();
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
                    let _ = window.hide();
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
            commands::startup_get,
            commands::startup_set,
            commands::model_prefs_get,
            commands::model_prefs_save,
            commands::model_prefs_reset,
            commands::server_snapshot,
            commands::server_detail,
            commands::server_action,
            commands::server_claude,
            commands::window_theme,
            commands::tray_open,
            commands::tray_hide,
        ])
        .build(tauri::generate_context!())
        .expect("falha ao iniciar o IA_SH_2")
        .run(move |_app, event| {
            if let tauri::RunEvent::Exit = event {
                tauri::async_runtime::block_on(on_exit.shutdown());
            }
        });
}
