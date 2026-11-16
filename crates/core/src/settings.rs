//! Ajustes del usuario en un archivo de texto sencillo (clave=valor), en la carpeta de datos.
use crate::{paths, player::DEFAULT_BUFFER_FRAMES};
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
    /// 0 = no repetir, 1 = repetir todo, 2 = repetir una
    pub repeat: u8,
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
            repeat: 0,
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
                "repeat" => s.repeat = v.parse().ok().filter(|n| *n <= 2).unwrap_or(0),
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
        add("repeat", self.repeat.to_string());
        t
    }

    pub fn load() -> Self {
        fs::read_to_string(paths::data_dir().join("settings.txt"))
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        fs::write(paths::data_dir().join("settings.txt"), self.to_text())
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
            repeat: 2,
            ..Default::default()
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
        let bad = Settings::parse("sidebar_w=99999\nsort_col=drop table\naudio_buffer=3\nrepeat=9\nbasura");
        assert_eq!(bad.sidebar_w, 480.0);
        assert_eq!(bad.sort_col, "");
        assert_eq!(bad.audio_buffer, DEFAULT_BUFFER_FRAMES);
        assert_eq!(bad.repeat, 0);
        assert!(Settings::default().auto_scan);
    }
}
