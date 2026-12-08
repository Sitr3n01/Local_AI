//! A barra de título do Windows nas cores do app.
//!
//! A barra continua nativa (arrastar, encaixe do Windows 11, botões e teclado do sistema); só as
//! cores mudam, pelo DWM: o fundo é o mesmo da área da conversa, o texto segue a tinta do tema e a
//! borda é a linha discreta da interface. No Windows 10 o DWM ignora as cores e a barra fica como
//! o sistema a desenha. O nome do app não aparece na barra, só no título da janela (barra de
//! tarefas e Alt+Tab).

/// Cores de um tema, em `0x00BBGGRR` (o `COLORREF` do Windows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleBarColors {
    pub caption: u32,
    pub text: u32,
    pub border: u32,
    /// Os glifos dos botões (minimizar, maximizar, fechar) no modo escuro do sistema.
    pub dark: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (b as u32) << 16 | (g as u32) << 8 | r as u32
}

/// As cores do tema: as mesmas de `ahri.css` (`--canvas`, `--ink` e uma linha neutra).
pub fn colors(dark: bool) -> TitleBarColors {
    if dark {
        TitleBarColors {
            caption: rgb(0x16, 0x16, 0x16),
            text: rgb(0xed, 0xed, 0xed),
            border: rgb(0x2b, 0x2b, 0x2b),
            dark: true,
        }
    } else {
        TitleBarColors {
            caption: rgb(0xf5, 0xf5, 0xf5),
            text: rgb(0x1f, 0x1f, 0x1f),
            border: rgb(0xdc, 0xdc, 0xdc),
            dark: false,
        }
    }
}

/// Pinta a barra da janela. Fora do Windows não faz nada.
pub fn paint(window: &tauri::WebviewWindow, dark: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
            DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
        };
        let handle = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = handle.0 as windows_sys::Win32::Foundation::HWND;
        let c = colors(dark);
        let immersive: i32 = i32::from(c.dark);
        let set = |attribute: DWMWINDOWATTRIBUTE, value: *const u32| {
            // SAFETY: `hwnd` é a janela viva deste app (o Tauri acabou de devolvê-la) e `value`
            // aponta para 4 bytes válidos durante a chamada, como o DWM pede para esses atributos.
            unsafe { DwmSetWindowAttribute(hwnd, attribute as u32, value.cast(), 4) }
        };
        // O modo escuro vem antes: ele decide a cor dos glifos dos botões.
        set(
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            std::ptr::from_ref(&immersive).cast(),
        );
        // Falha só quer dizer Windows 10: a barra fica como o sistema desenha.
        set(DWMWA_CAPTION_COLOR, &c.caption);
        set(DWMWA_TEXT_COLOR, &c.text);
        set(DWMWA_BORDER_COLOR, &c.border);
        hide_caption_text(hwnd);
    }
    #[cfg(not(windows))]
    let _ = (window, dark);
    Ok(())
}

/// Tira o nome do app da barra (decisão do dono, 29/11): ela mostra só o ícone e os botões. O
/// título da janela continua o mesmo, e a barra de tarefas e o Alt+Tab ainda mostram "Local AI".
#[cfg(windows)]
fn hide_caption_text(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::Controls::{
        SetWindowThemeAttribute, WTA_NONCLIENT, WTA_OPTIONS, WTNCA_NODRAWCAPTION,
    };
    let options = WTA_OPTIONS {
        dwFlags: WTNCA_NODRAWCAPTION,
        dwMask: WTNCA_NODRAWCAPTION,
    };
    // SAFETY: `hwnd` é a janela viva deste app e `options` vive durante a chamada, com o tamanho
    // exato que o uxtheme pede. Falhar (sem estilos visuais) só deixa o nome na barra.
    unsafe {
        SetWindowThemeAttribute(
            hwnd,
            WTA_NONCLIENT,
            std::ptr::from_ref(&options).cast(),
            std::mem::size_of::<WTA_OPTIONS>() as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_follow_the_interface_tokens() {
        // --canvas claro #f5f5f5 e escuro #161616; COLORREF guarda azul, verde, vermelho
        assert_eq!(colors(false).caption, 0x00f5_f5f5);
        assert_eq!(colors(true).caption, 0x0016_1616);
        assert_eq!(rgb(0x12, 0x34, 0x56), 0x0056_3412);
        assert!(colors(true).dark && !colors(false).dark);
    }
}
