//! Dónde y con qué tamaño abrir la ventana, comprobando que siempre quede a la vista.
use crate::sys::Screen;

/// Posición y tamaño en píxeles físicos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub const MIN_W: i32 = 760;
pub const MIN_H: i32 = 480;

/// `saved` = última posición y tamaño; `default_size` = tamaño por omisión.
/// Devuelve (tamaño, posición); posición `None` = que decida el sistema.
///
/// Con datos de pantalla (Windows): el tamaño nunca supera la zona útil de la pantalla principal,
/// y si la posición guardada ya no queda a la vista (otro monitor, otra resolución) se centra.
pub fn place_window(
    saved: Option<Rect>,
    default_size: (i32, i32),
    screen: Option<Screen>,
) -> ((i32, i32), Option<(i32, i32)>) {
    let (w, h) = saved.map(|r| (r.w, r.h)).unwrap_or(default_size);
    let Some(s) = screen else {
        return ((w, h), saved.map(|r| (r.x, r.y)));
    };
    let w = w.min(s.work_w).max(MIN_W.min(s.work_w));
    let h = h.min(s.work_h).max(MIN_H.min(s.work_h));
    if let Some(r) = saved {
        // La franja del título debe verse en algún monitor.
        let visible = r.x + w > s.virt_x + 100
            && r.x < s.virt_x + s.virt_w - 100
            && r.y >= s.virt_y - 10
            && r.y < s.virt_y + s.virt_h - 60;
        if visible {
            return ((w, h), Some((r.x, r.y)));
        }
    }
    ((w, h), Some(((s.work_w - w) / 2, (s.work_h - h) / 2)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: Screen = Screen { work_w: 1366, work_h: 728, virt_x: 0, virt_y: 0, virt_w: 1366, virt_h: 768 };

    #[test]
    fn default_size_is_reduced_and_centered_on_small_screens() {
        // 1280x680 con escala 125 % = 1600x850: no cabe en 1366x728.
        let (size, pos) = place_window(None, (1600, 850), Some(ONE));
        assert_eq!(size, (1366, 728));
        assert_eq!(pos, Some((0, 0)));
        let (size, pos) = place_window(None, (1000, 600), Some(ONE));
        assert_eq!((size, pos), ((1000, 600), Some((183, 64))));
    }

    #[test]
    fn keeps_a_visible_saved_position() {
        let saved = Rect { x: 120, y: 40, w: 1000, h: 600 };
        assert_eq!(place_window(Some(saved), (1280, 680), Some(ONE)), ((1000, 600), Some((120, 40))));
    }

    #[test]
    fn recenters_when_saved_position_is_off_screen() {
        // Estaba en un segundo monitor que ya no está.
        let saved = Rect { x: 2500, y: 100, w: 1000, h: 600 };
        assert_eq!(place_window(Some(saved), (1280, 680), Some(ONE)), ((1000, 600), Some((183, 64))));
        let above = Rect { x: 100, y: -400, w: 1000, h: 600 };
        assert_eq!(place_window(Some(above), (1280, 680), Some(ONE)).1, Some((183, 64)));
    }

    #[test]
    fn keeps_position_on_a_second_monitor_that_exists() {
        let two = Screen { work_w: 1920, work_h: 1040, virt_x: -1920, virt_y: 0, virt_w: 3840, virt_h: 1080 };
        let saved = Rect { x: -1500, y: 60, w: 1200, h: 700 };
        assert_eq!(place_window(Some(saved), (1280, 680), Some(two)), ((1200, 700), Some((-1500, 60))));
    }

    #[test]
    fn without_screen_data_it_trusts_the_saved_values() {
        let saved = Rect { x: 50, y: 60, w: 900, h: 500 };
        assert_eq!(place_window(Some(saved), (1280, 680), None), ((900, 500), Some((50, 60))));
        assert_eq!(place_window(None, (1280, 680), None), ((1280, 680), None));
    }
}
