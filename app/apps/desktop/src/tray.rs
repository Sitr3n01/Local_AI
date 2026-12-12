//! O Local AI na bandeja do Windows (área de notificação, ao lado do relógio).
//!
//! Um ícone abre a central do servidor (`ui/bandeja.html`) numa janela flutuante perto dele,
//! como a bandeja do próprio servidor (`cia-tray`), no design do app:
//! - clique esquerdo abre ou fecha a janela; ela também fecha ao perder o foco, como os
//!   painéis do Windows;
//! - clique direito mostra um menu: abrir o app, o painel do servidor e sair.
//!
//! A janela nasce oculta no `setup`: criar janelas dentro de eventos trava no Windows (WebView2).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, Rect, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

/// O rótulo da janela flutuante (e da capacidade dela, `capabilities/bandeja.json`).
pub const LABEL: &str = "bandeja";
/// Tamanho da janela, em pixels lógicos.
const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 600.0;
/// Distância entre a janela, o ícone e as bordas da área útil.
const GAP: f64 = 12.0;
/// Um clique no ícone logo depois de a janela fechar por perder o foco é o mesmo clique que a
/// fechou: não a reabre.
const REOPEN_GUARD: Duration = Duration::from_millis(350);

/// Quando a janela fechou por perder o foco.
#[derive(Default)]
pub struct TrayState {
    hidden_at: Mutex<Option<Instant>>,
}

/// Põe o ícone na bandeja e prepara a janela (oculta).
pub fn install(app: &tauri::App) -> tauri::Result<()> {
    app.manage(TrayState::default());
    build_window(app.handle())?;
    let open = MenuItem::with_id(app, "abrir", "Abrir o Local AI", true, None::<&str>)?;
    let server = MenuItem::with_id(app, "servidor", "Painel do servidor", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "sair", "Sair", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &server, &separator, &quit])?;
    let mut builder = TrayIconBuilder::with_id("local-ai")
        .tooltip("Local AI · servidor local")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "abrir" => open_main(app, None),
            "servidor" => open_main(app, Some("servidor")),
            "sair" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                toggle(tray.app_handle(), rect);
            }
        });
    // o quadro do .ico no tamanho da bandeja; o padrão do Tauri é o de 16 px, ampliado pelo Windows
    if let Some(icon) = crate::icons::frame(crate::icons::tray_size())
        .or_else(|| app.default_window_icon().cloned())
    {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn build_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("bandeja.html".into()))
        .title("Local AI · servidor")
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .decorations(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .shadow(true)
        .visible(false)
        .build()?;
    let handle = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            let _ = handle.hide();
            if let Some(state) = handle.try_state::<TrayState>() {
                *state
                    .hidden_at
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Instant::now());
            }
        }
    });
    Ok(window)
}

/// Abre a janela junto do ícone, ou fecha se estiver aberta.
fn toggle(app: &AppHandle, icon: Rect) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        return;
    }
    if let Some(state) = app.try_state::<TrayState>() {
        let hidden_at = *state
            .hidden_at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if hidden_at.is_some_and(|at| at.elapsed() < REOPEN_GUARD) {
            return;
        }
    }
    place(app, &window, icon);
    let _ = window.show();
    let _ = window.set_focus();
    // a página lê o servidor na hora em que aparece
    let _ = app.emit_to(LABEL, "bandeja:aberta", ());
}

/// Põe a janela junto do ícone, dentro da área útil do monitor dele.
fn place(app: &AppHandle, window: &WebviewWindow, icon: Rect) {
    let mut scale = window.scale_factor().unwrap_or(1.0);
    let monitor = {
        let at = icon.position.to_physical::<f64>(scale);
        app.monitor_from_point(at.x, at.y).ok().flatten()
    };
    if let Some(monitor) = &monitor {
        scale = monitor.scale_factor();
    }
    let at = icon.position.to_physical::<f64>(scale);
    let size = icon.size.to_physical::<f64>(scale);
    let work = monitor.as_ref().map(|m| {
        let area = m.work_area();
        let (left, top) = (f64::from(area.position.x), f64::from(area.position.y));
        Area {
            left,
            top,
            right: left + f64::from(area.size.width),
            bottom: top + f64::from(area.size.height),
        }
    });
    let (x, y) = placement(
        Area {
            left: at.x,
            top: at.y,
            right: at.x + size.width,
            bottom: at.y + size.height,
        },
        work,
        (WIDTH * scale, HEIGHT * scale),
        GAP * scale,
    );
    let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

/// Um retângulo em pixels físicos.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

/// Onde a janela fica: centrada no ícone, acima dele (a barra de tarefas embaixo) ou abaixo
/// (a barra em cima), sem sair da área útil do monitor.
fn placement(icon: Area, work: Option<Area>, (width, height): (f64, f64), gap: f64) -> (f64, f64) {
    let center = (icon.left + icon.right) / 2.0;
    let mut x = center - width / 2.0;
    let mut y = icon.top - height - gap;
    if let Some(work) = work {
        if y < work.top {
            y = icon.bottom + gap;
        }
        x = x.clamp(
            work.left + gap,
            (work.right - width - gap).max(work.left + gap),
        );
        y = y.clamp(
            work.top + gap,
            (work.bottom - height - gap).max(work.top + gap),
        );
    }
    (x, y)
}

/// Mostra a janela principal (e, com `route`, abre essa tela nela). Fecha a da bandeja.
pub fn open_main(app: &AppHandle, route: Option<&str>) {
    if let Some(flyout) = app.get_webview_window(LABEL) {
        let _ = flyout.hide();
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        crate::main_window::show(&main);
        let _ = main.set_focus();
        if let Some(route) = route {
            let _ = app.emit_to("main", "ia:navegar", route);
        }
    }
}

/// O que fazer com a janela principal quando o app precisa do dono (pedido de permissão ou de
/// memória): mostrá-la, só chamar a atenção ou nada.
#[derive(Debug, PartialEq, Eq)]
enum Attention {
    /// Escondida na bandeja: mostra sem pegar o foco e pisca.
    ShowAndFlash,
    /// Visível, mas em segundo plano: só pisca.
    Flash,
    /// Já está em primeiro plano.
    None,
}

fn attention_for(visible: bool, focused: bool) -> Attention {
    match (visible, focused) {
        (false, _) => Attention::ShowAndFlash,
        (true, false) => Attention::Flash,
        (true, true) => Attention::None,
    }
}

/// Avisa o dono de que o app espera uma resposta dele. Com a janela escondida na bandeja, o
/// pedido ficaria invisível até vencer o prazo e ser negado.
pub fn request_attention(app: &AppHandle) {
    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    let action = attention_for(
        main.is_visible().unwrap_or(true),
        main.is_focused().unwrap_or(false),
    );
    if action == Attention::None {
        return;
    }
    if action == Attention::ShowAndFlash {
        crate::main_window::show_inactive(&main);
    }
    let _ = main.request_user_attention(Some(tauri::UserAttentionType::Informational));
}

/// Uma tela da janela principal que a bandeja pode abrir: letras, números e hífen.
pub fn valid_route(route: &str) -> bool {
    !route.is_empty()
        && route.len() <= 64
        && route
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area {
        left: 0.0,
        top: 0.0,
        right: 1920.0,
        bottom: 1032.0, // 1080 menos a barra de tarefas
    };

    #[test]
    fn a_hidden_window_is_shown_and_a_background_one_only_flashes() {
        assert_eq!(attention_for(false, false), Attention::ShowAndFlash);
        assert_eq!(attention_for(true, false), Attention::Flash);
        assert_eq!(attention_for(true, true), Attention::None);
    }

    #[test]
    fn with_the_taskbar_below_the_window_sits_above_the_icon() {
        let icon = Area {
            left: 1700.0,
            top: 1040.0,
            right: 1724.0,
            bottom: 1064.0,
        };
        let (x, y) = placement(icon, Some(SCREEN), (360.0, 600.0), 12.0);
        assert_eq!(x, 1712.0 - 180.0);
        assert!(y + 600.0 <= SCREEN.bottom - 12.0, "acima da barra: {y}");
    }

    #[test]
    fn near_the_corner_it_stays_inside_the_work_area() {
        let icon = Area {
            left: 1890.0,
            top: 1040.0,
            right: 1914.0,
            bottom: 1064.0,
        };
        let (x, _) = placement(icon, Some(SCREEN), (360.0, 600.0), 12.0);
        assert_eq!(x, 1920.0 - 360.0 - 12.0);
    }

    #[test]
    fn with_the_taskbar_on_top_it_opens_below_the_icon() {
        let work = Area {
            top: 48.0,
            ..SCREEN
        };
        let icon = Area {
            left: 1700.0,
            top: 12.0,
            right: 1724.0,
            bottom: 36.0,
        };
        let (_, y) = placement(icon, Some(work), (360.0, 600.0), 12.0);
        // abaixo do ícone, a 12 px da borda da área útil (que começa embaixo da barra)
        assert_eq!(y, 48.0 + 12.0);
    }

    #[test]
    fn only_plain_routes_are_opened() {
        assert!(valid_route("servidor"));
        assert!(valid_route("c-123"));
        assert!(!valid_route(""));
        assert!(!valid_route("javascript:alert(1)"));
        assert!(!valid_route("Servidor"));
    }
}
