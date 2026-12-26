//! Ajustes del usuario en un archivo de texto sencillo (clave=valor), en la carpeta de datos.
use crate::{paths, player::DEFAULT_BUFFER_FRAMES, window::Rect};
use std::{fs, io};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub sidebar_w: f32,
    pub lyrics_w: f32,
    pub title_w: f32,
    pub artist_w: f32,
    /// "", "title", "artist", "album" o "duration" ("" = orden de carpeta)
    pub sort_col: String,
    pub sort_desc: bool,
    pub group_artist: bool,
    pub audio_buffer: u32,
    /// "folders" o "lists"
    pub sidebar_mode: String,
    /// Clave de aplicación de AcoustID (la pone cada usuario)
    pub acoustid_key: String,
    /// Buscar cambios en las carpetas de música al abrir el reproductor
    pub auto_scan: bool,
    pub shuffle: bool,
    /// Vista compacta de la lista (título y, debajo, los demás datos)
    pub compact_view: bool,
    /// Sitio elegido en «Buscar en la web» (índice de `lyrics::WEB_SITES`)
    pub web_site: u8,
    /// Muestra en la barra inferior el botón de renombrar archivos
    pub show_rename_button: bool,
    /// Última carpeta abierta en el árbol (vacío = «Todas las canciones»)
    pub last_folder: String,
    /// 0 = no repetir, 1 = repetir todo, 2 = repetir una
    pub repeat: u8,
    /// Última posición y tamaño de la ventana (píxeles físicos); `win_w` = 0 → no hay datos
    pub win_x: i32,
    pub win_y: i32,
    pub win_w: i32,
    pub win_h: i32,
    pub win_max: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sidebar_w: 220.0,
            lyrics_w: 340.0,
            title_w: 260.0,
            artist_w: 160.0,
            sort_col: String::new(),
            sort_desc: false,
            group_artist: false,
            audio_buffer: DEFAULT_BUFFER_FRAMES,
            sidebar_mode: "folders".into(),
            acoustid_key: String::new(),
            auto_scan: true,
            shuffle: false,
            compact_view: false,
            web_site: 0,
            show_rename_button: false,
            last_folder: String::new(),
            repeat: 0,
            win_x: 0,
            win_y: 0,
            win_w: 0,
            win_h: 0,
            win_max: false,
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let num = || v.parse::<f32>().ok().filter(|n| n.is_finite());
            match k {
                "sidebar_w" => s.sidebar_w = num().unwrap_or(s.sidebar_w).clamp(140.0, 480.0),
                "lyrics_w" => s.lyrics_w = num().unwrap_or(s.lyrics_w).clamp(220.0, 640.0),
                "title_w" => s.title_w = num().unwrap_or(s.title_w).clamp(100.0, 700.0),
                "artist_w" => s.artist_w = num().unwrap_or(s.artist_w).clamp(60.0, 500.0),
                "sort_col" if ["", "title", "artist", "album", "duration"].contains(&v) => {
                    s.sort_col = v.to_string()
                }
                "sort_desc" => s.sort_desc = v == "true",
                "group_artist" => s.group_artist = v == "true",
                "sidebar_mode" if v == "folders" || v == "lists" => s.sidebar_mode = v.to_string(),
                "acoustid_key" if v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphanumeric()) => {
                    s.acoustid_key = v.to_string()
                }
                "auto_scan" => s.auto_scan = v != "false",
                "shuffle" => s.shuffle = v == "true",
                "compact_view" => s.compact_view = v == "true",
                "show_rename_button" => s.show_rename_button = v == "true",
                "last_folder" => s.last_folder = v.to_string(),
                "web_site" => s.web_site = v.parse().ok().filter(|n| (*n as usize) < crate::lyrics::WEB_SITES.len()).unwrap_or(0),
                "repeat" => s.repeat = v.parse().ok().filter(|n| *n <= 2).unwrap_or(0),
                "win_x" => s.win_x = v.parse::<i32>().unwrap_or(0).clamp(-32000, 32000),
                "win_y" => s.win_y = v.parse::<i32>().unwrap_or(0).clamp(-32000, 32000),
                "win_w" => s.win_w = v.parse::<i32>().unwrap_or(0).clamp(0, 20000),
                "win_h" => s.win_h = v.parse::<i32>().unwrap_or(0).clamp(0, 20000),
                "win_max" => s.win_max = v == "true",
                "audio_buffer" => {
                    s.audio_buffer = v.parse().ok().filter(|n| (1024..=65536).contains(n)).unwrap_or(s.audio_buffer)
                }
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let mut t = String::new();
        let mut add = |k: &str, v: String| {
            t.push_str(k);
            t.push('=');
            t.push_str(&v);
            t.push('\n');
        };
        add("sidebar_w", self.sidebar_w.round().to_string());
        add("lyrics_w", self.lyrics_w.round().to_string());
        add("title_w", self.title_w.round().to_string());
        add("artist_w", self.artist_w.round().to_string());
        add("sort_col", self.sort_col.clone());
        add("sort_desc", self.sort_desc.to_string());
        add("group_artist", self.group_artist.to_string());
        add("audio_buffer", self.audio_buffer.to_string());
        add("sidebar_mode", self.sidebar_mode.clone());
        add("acoustid_key", self.acoustid_key.clone());
        add("auto_scan", self.auto_scan.to_string());
        add("shuffle", self.shuffle.to_string());
        add("compact_view", self.compact_view.to_string());
        add("show_rename_button", self.show_rename_button.to_string());
        add("last_folder", self.last_folder.clone());
        add("web_site", self.web_site.to_string());
        add("repeat", self.repeat.to_string());
        add("win_x", self.win_x.to_string());
        add("win_y", self.win_y.to_string());
        add("win_w", self.win_w.to_string());
        add("win_h", self.win_h.to_string());
        add("win_max", self.win_max.to_string());
        t
    }

    pub fn load() -> Self {
        fs::read_to_string(paths::data_dir().join("settings.txt"))
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    /// Escribe a un archivo temporal y lo renombra: un corte a mitad de escritura no deja el archivo roto.
    pub fn save(&self) -> io::Result<()> {
        let dir = paths::data_dir();
        let (tmp, dst) = (dir.join("settings.txt.tmp"), dir.join("settings.txt"));
        fs::write(&tmp, self.to_text())?;
        fs::rename(&tmp, &dst).or_else(|_| {
            // En Windows renombrar sobre un archivo existente puede fallar: se reemplaza.
            let _ = fs::remove_file(&dst);
            fs::rename(&tmp, &dst)
        })
    }

    /// Posición y tamaño guardados de la ventana, si los hay.
    pub fn window_rect(&self) -> Option<Rect> {
        (self.win_w > 0 && self.win_h > 0).then_some(Rect { x: self.win_x, y: self.win_y, w: self.win_w, h: self.win_h })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_sanitize() {
        let s = Settings {
            sidebar_w: 300.0,
            sidebar_mode: "lists".into(),
            acoustid_key: "AbC123".into(),
            sort_col: "artist".into(),
            sort_desc: true,
            group_artist: true,
            audio_buffer: 16384,
            auto_scan: false,
            shuffle: true,
            compact_view: true,
            web_site: 3,
            show_rename_button: true,
            last_folder: "/música/Baladas = y más".into(),
            repeat: 2,
            win_x: -1500,
            win_y: 60,
            win_w: 1200,
            win_h: 700,
            win_max: true,
            ..Default::default()
        };
        assert_eq!(s.window_rect(), Some(Rect { x: -1500, y: 60, w: 1200, h: 700 }));
        assert_eq!(Settings::default().window_rect(), None);
        assert_eq!(Settings::parse(&s.to_text()), s);
        let bad = Settings::parse("sidebar_w=99999\nsort_col=drop table\naudio_buffer=3\nrepeat=9\nbasura");
        assert_eq!(bad.sidebar_w, 480.0);
        assert_eq!(bad.sort_col, "");
        assert_eq!(bad.audio_buffer, DEFAULT_BUFFER_FRAMES);
        assert_eq!(bad.repeat, 0);
        assert!(Settings::default().auto_scan);
    }
}
