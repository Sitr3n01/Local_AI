//! Mostrar e esconder a janela principal. Só esconder a janela não esconde a página: o WebView2
//! segue com `document.hidden == false` e não reduz o trabalho dela. Por isso a visibilidade do
//! controlador do WebView2 acompanha a da janela (o que precisa da janela real para ser conferido).

use tauri::WebviewWindow;

/// Liga ou desliga a visibilidade da página (WebView2). Fora do Windows não faz nada.
fn set_page_visible(window: &WebviewWindow, visible: bool) {
    #[cfg(windows)]
    {
        let _ = window.with_webview(move |webview| {
            // SAFETY: o controlador é do WebView2 desta janela, viva durante a chamada, e ela
            // roda na thread da interface, como o WebView2 exige.
            let _ = unsafe { webview.controller().SetIsVisible(visible) };
        });
    }
    #[cfg(not(windows))]
    let _ = (window, visible);
}

/// Mostra a janela principal e a página dela.
pub fn show(window: &WebviewWindow) {
    set_page_visible(window, true);
    let _ = window.show();
}

/// Mostra a janela sem ativá-la; a página fica visível para não aparecer congelada.
pub fn show_inactive(window: &WebviewWindow) {
    set_page_visible(window, true);
    show_without_focus(window);
}

/// Esconde a janela principal e a página dela (o WebView2 passa a reduzir o trabalho).
pub fn hide(window: &WebviewWindow) {
    let _ = window.hide();
    set_page_visible(window, false);
}

/// Mostra a janela sem tirar o foco de quem está digitando em outro programa: o `show()` do
/// Tauri ativa a janela. Fora do Windows, ou sem a alça da janela, fica com o `show()`.
fn show_without_focus(window: &WebviewWindow) {
    #[cfg(windows)]
    if let Ok(handle) = window.hwnd() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindowAsync};
        let hwnd = handle.0 as windows_sys::Win32::Foundation::HWND;
        // SAFETY: `hwnd` é a janela viva deste app (o Tauri acabou de devolvê-la). A versão
        // assíncrona não espera a thread da janela, que pode não ser esta.
        unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
        return;
    }
    let _ = window.show();
}
