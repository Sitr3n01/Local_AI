//! Os ícones da janela e da bandeja no tamanho exato que o Windows desenha.
//!
//! O Tauri monta o ícone padrão com o primeiro quadro do `icon.ico`, o de 16 px, e o Windows o
//! amplia para 20 ou 24 px quando a tela está em 125% ou 150%: o ícone fica borrado. Aqui a
//! janela pede ao Windows o quadro do tamanho certo, direto do recurso do executável, e a bandeja
//! recebe o quadro do `.ico` que casa com o tamanho dela. De 16 a 48 px o `.ico` traz só a cabeça
//! da imagem (escolha do dono em 07/12; veja `icons/gen_icon.py`).

use tauri::image::Image;

/// O `icon.ico` do app, o mesmo que o `tauri-build` põe no executável.
const ICO: &[u8] = include_bytes!("../icons/icon.ico");

/// O quadro do `.ico` para `size` px: o menor que não precisa ser ampliado, ou o maior que houver.
pub fn frame(size: u32) -> Option<Image<'static>> {
    let mut frames = entries(ICO);
    frames.sort_by_key(|(side, _)| *side);
    let (_, png) = frames
        .iter()
        .find(|(side, _)| *side >= size)
        .or_else(|| frames.last())?;
    decode_png(png)
}

/// O tamanho do ícone da bandeja na escala do sistema: 16 px a 100%, 20 a 125%, 24 a 150%.
pub fn tray_size() -> u32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
        use windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON;
        // SAFETY: as duas funções só leem configurações do sistema e não recebem ponteiros.
        let side = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
        if side > 0 {
            return side as u32;
        }
    }
    16
}

/// Põe na janela os ícones do executável no tamanho da escala dela: o pequeno (barra de título)
/// e o grande (barra de tarefas e Alt+Tab). O Windows escolhe o quadro do `.ico` que casa.
/// Chame de novo quando a escala mudar (a janela foi para outro monitor).
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn apply<R: tauri::Runtime>(window: &tauri::Window<R>) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXICON, SM_CXSMICON,
            SendMessageW, WM_SETICON,
        };
        /// O recurso do ícone no executável (`tauri-build`: `set_icon_with_id(.., "32512")`).
        const RESOURCE: usize = 32512;

        let handle = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = handle.0 as HWND;
        // SAFETY: `hwnd` é a janela viva deste app (o Tauri acabou de devolvê-la). O nome do
        // recurso é um número (MAKEINTRESOURCE), que o `LoadImageW` aceita no lugar do texto.
        // Os ícones carregados ficam com a janela até o fim do app; trocar de escala carrega
        // outro par e deixa o anterior, que é pequeno.
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let dpi = GetDpiForWindow(hwnd);
            for (which, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                let side = GetSystemMetricsForDpi(metric, dpi);
                let icon = LoadImageW(
                    module,
                    RESOURCE as *const u16,
                    IMAGE_ICON,
                    side,
                    side,
                    LR_DEFAULTCOLOR,
                );
                if icon.is_null() {
                    return Err(format!("o ícone de {side} px não carregou"));
                }
                SendMessageW(hwnd, WM_SETICON, which as usize, icon as isize);
            }
        }
    }
    Ok(())
}

/// Os quadros de um `.ico`: o lado em px e os bytes do PNG de cada um.
fn entries(ico: &[u8]) -> Vec<(u32, &[u8])> {
    let le16 = |at: usize| {
        ico.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    if le16(2) != Some(1) {
        return Vec::new();
    }
    let count = le16(4).unwrap_or(0) as usize;
    (0..count)
        .filter_map(|i| {
            let entry = ico.get(6 + 16 * i..22 + 16 * i)?;
            let side = if entry[0] == 0 {
                256
            } else {
                u32::from(entry[0])
            };
            let size = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
            Some((side, ico.get(offset..offset.checked_add(size)?)?))
        })
        .collect()
}

/// Decodifica um quadro PNG de 8 bits em RGBA.
fn decode_png(bytes: &[u8]) -> Option<Image<'static>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[g, a]| [g, g, g, a])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(Image::new_owned(rgba, info.width, info.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_small_icon_size_has_its_own_frame() {
        // 100%, 125%, 150% e 200% da bandeja e da barra de título; 40 e 48 da barra de tarefas.
        for size in [16, 20, 24, 32, 40, 48] {
            let image = frame(size).expect("o quadro decodifica");
            assert_eq!((image.width(), image.height()), (size, size));
            assert_eq!(image.rgba().len(), (size * size * 4) as usize);
        }
    }

    #[test]
    fn a_size_without_a_frame_takes_the_next_larger_one() {
        let image = frame(30).expect("o quadro decodifica");
        assert_eq!(image.width(), 32);
        let image = frame(1000).expect("o quadro decodifica");
        assert_eq!(image.width(), 256);
    }

    #[test]
    fn a_broken_ico_has_no_frames() {
        assert!(entries(b"").is_empty());
        assert!(entries(&[0, 0, 2, 0, 1, 0]).is_empty());
        // um quadro que aponta para fora do arquivo é ignorado
        let mut ico = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0];
        ico.extend_from_slice(&100u32.to_le_bytes());
        ico.extend_from_slice(&22u32.to_le_bytes());
        assert!(entries(&ico).is_empty());
    }
}
