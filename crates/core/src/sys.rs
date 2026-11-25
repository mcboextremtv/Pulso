//! Pequeños ajustes del sistema operativo. Solo en Windows hacen algo; en otros sistemas no hacen nada.

#[cfg(windows)]
mod win {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentThread() -> isize;
        pub fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        pub fn GetSystemMetrics(index: i32) -> i32;
        pub fn GetDC(hwnd: isize) -> isize;
        pub fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        pub fn GetDeviceCaps(hdc: isize, index: i32) -> i32;
    }
}

/// Baja un poco la prioridad de CPU del hilo actual (no la de disco): así escanear la biblioteca
/// no le quita tiempo a la música ni a la ventana, sin que el escaneo se vuelva eterno en un disco
/// duro ocupado (la prioridad de disco «muy baja» lo hacía esperar detrás de todo lo demás).
#[cfg(windows)]
pub fn lower_current_thread_priority() {
    // THREAD_PRIORITY_BELOW_NORMAL = -1
    unsafe {
        win::SetThreadPriority(win::GetCurrentThread(), -1);
    }
}
#[cfg(not(windows))]
pub fn lower_current_thread_priority() {}

/// Medidas de pantalla en píxeles físicos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    /// Zona útil de la pantalla principal (sin barra de tareas).
    pub work_w: i32,
    pub work_h: i32,
    /// Escritorio virtual: abarca todos los monitores.
    pub virt_x: i32,
    pub virt_y: i32,
    pub virt_w: i32,
    pub virt_h: i32,
}

#[cfg(windows)]
pub fn screen_info() -> Option<Screen> {
    // SM_CXFULLSCREEN=16, SM_CYFULLSCREEN=17, SM_XVIRTUALSCREEN=76, SM_YVIRTUALSCREEN=77,
    // SM_CXVIRTUALSCREEN=78, SM_CYVIRTUALSCREEN=79
    unsafe {
        let m = |i: i32| win::GetSystemMetrics(i);
        let s = Screen { work_w: m(16), work_h: m(17), virt_x: m(76), virt_y: m(77), virt_w: m(78), virt_h: m(79) };
        (s.work_w > 0 && s.work_h > 0 && s.virt_w > 0 && s.virt_h > 0).then_some(s)
    }
}
#[cfg(not(windows))]
pub fn screen_info() -> Option<Screen> {
    None
}

/// Escala de la pantalla (1.0 = 100 %, 1.25 = 125 %…).
#[cfg(windows)]
pub fn system_scale() -> f32 {
    unsafe {
        let hdc = win::GetDC(0);
        if hdc == 0 {
            return 1.0;
        }
        let dpi = win::GetDeviceCaps(hdc, 88); // LOGPIXELSX
        win::ReleaseDC(0, hdc);
        if dpi >= 96 {
            dpi as f32 / 96.0
        } else {
            1.0
        }
    }
}
#[cfg(not(windows))]
pub fn system_scale() -> f32 {
    1.0
}
