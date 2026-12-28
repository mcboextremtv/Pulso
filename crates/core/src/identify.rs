//! Identificación de canciones: por huella de sonido (Chromaprint + AcoustID) y, como segunda
//! opción, por nombre (ver `musicbrainz`). Solo se usa cuando el usuario lo pide.
use crate::{log, Result};
use rodio::{Decoder, Source as _};
use rusty_chromaprint::{Configuration, FingerprintCompressor, Fingerprinter};
use std::{fs::File, path::Path, time::Duration};

const LOOKUP_URL: &str = "https://api.acoustid.org/v2/lookup";
/// Chromaprint usa los primeros 120 s del audio (igual que `fpcalc`).
const MAX_SECS: usize = 120;

/// De dónde viene una coincidencia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Huella de sonido (AcoustID)
    Fingerprint,
    /// Búsqueda por nombre (MusicBrainz)
    Name,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub year: String,
    /// 0.0 a 1.0
    pub score: f32,
    pub source: Source,
}

impl Candidate {
    /// Primera línea: «Artista — Título».
    pub fn line1(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} — {}", self.artist, self.title)
        }
    }

    /// Segunda línea: álbum, año, puntuación y método.
    pub fn line2(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.album.is_empty() {
            parts.push(self.album.clone());
        }
        if !self.year.is_empty() {
            parts.push(self.year.clone());
        }
        parts.push(format!("{:.0} %", self.score * 100.0));
        parts.push(match self.source {
            Source::Fingerprint => "por sonido".into(),
            Source::Name => "por nombre".into(),
        });
        parts.join("  ·  ")
    }
}

/// Resultado de una consulta a AcoustID.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lookup {
    pub candidates: Vec<Candidate>,
    /// Cuántas huellas coincidieron en AcoustID, tengan o no datos de la canción.
    pub matches: usize,
    /// Duración (s) que se envió.
    pub duration_used: u32,
}

/// Base64 con alfabeto URL-seguro y sin relleno, el formato de huella que espera AcoustID.
fn b64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 2);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(A[(n >> 18 & 63) as usize] as char);
        out.push(A[(n >> 12 & 63) as usize] as char);
        if c.len() > 1 {
            out.push(A[(n >> 6 & 63) as usize] as char);
        }
        if c.len() > 2 {
            out.push(A[(n & 63) as usize] as char);
        }
    }
    out
}

/// Huella de la canción y las duraciones que se pudieron comprobar:
/// `exact` = contada al decodificar (solo si el archivo cabe entero en la ventana de 120 s),
/// `header` = la que declara el decodificador.
pub struct Fingerprint {
    pub text: String,
    pub exact_secs: Option<u32>,
    pub header_secs: Option<u32>,
}

/// Calcula la huella (solo lee el archivo; no lo modifica ni lo bloquea).
pub fn fingerprint(path: &Path) -> Result<Fingerprint> {
    let file = File::open(path)?;
    let dec = Decoder::try_from(file).map_err(|e| format!("formato no compatible: {}", crate::errors::es_audio(&e.to_string())))?;
    let (rate, channels) = (dec.sample_rate(), dec.channels() as u32);
    let header_secs = dec.total_duration().map(|d| d.as_secs_f64().round() as u32).filter(|s| *s > 0);
    let config = Configuration::default();
    let mut printer = Fingerprinter::new(&config);
    printer.start(rate, channels).map_err(|_| "no se pudo iniciar el cálculo de la huella")?;

    let per_sec = rate as usize * channels as usize;
    let limit = per_sec * MAX_SECS;
    let mut buf: Vec<i16> = Vec::with_capacity(16384);
    let mut total = 0usize;
    for s in dec.take(limit) {
        buf.push((s.clamp(-1.0, 1.0) * 32767.0) as i16);
        if buf.len() == 16384 {
            printer.consume(&buf);
            total += buf.len();
            buf.clear();
        }
    }
    if !buf.is_empty() {
        printer.consume(&buf);
        total += buf.len();
    }
    printer.finish();
    if total < per_sec * 4 {
        return Err("la canción es demasiado corta para identificarla".into());
    }
    // Si se leyó menos que el límite, se decodificó el archivo completo: la duración es exacta.
    let exact_secs = (total < limit).then(|| (total as f64 / per_sec as f64).round() as u32);
    let raw = FingerprintCompressor::from(&config).compress(printer.fingerprint());
    Ok(Fingerprint { text: b64url(&raw), exact_secs, header_secs })
}

/// Consulta AcoustID. `duration_secs` es la duración TOTAL de la canción.
pub fn lookup(client_key: &str, fingerprint: &str, duration_secs: u32) -> Result<Lookup> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(25)).user_agent(crate::USER_AGENT).build();
    let dur = duration_secs.to_string();
    let form = [
        ("client", client_key),
        ("format", "json"),
        ("meta", "recordings releasegroups"),
        ("duration", dur.as_str()),
        ("fingerprint", fingerprint),
    ];
    let body = match agent.post(LOOKUP_URL).send_form(&form) {
        Ok(r) => r.into_string()?,
        // AcoustID responde con un código HTTP de error y un JSON que explica el motivo.
        Err(ureq::Error::Status(_, r)) => r.into_string().unwrap_or_default(),
        Err(ureq::Error::Transport(t)) => {
            return Err(format!("no se pudo conectar con AcoustID: {}", crate::errors::es_net(&t)).into())
        }
    };
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| "respuesta inesperada de AcoustID")?;
    let mut l = parse_response(&v)?;
    l.duration_used = duration_secs;
    Ok(l)
}

/// Duraciones a probar, de más a menos fiable, sin repetir las que difieren menos de 2 s.
pub fn duration_attempts(exact: Option<u32>, header: Option<u32>, from_library: u32) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for d in [exact, header, Some(from_library)].into_iter().flatten().filter(|d| *d > 0) {
        if out.iter().all(|o| o.abs_diff(d) >= 2) {
            out.push(d);
        }
    }
    out
}

/// Huella + consulta, de principio a fin. Si con una duración no hay datos y hay otra distinta
/// que comprobar (la de la biblioteca puede estar desviada en MP3 de bitrate variable), se reintenta.
pub fn identify(path: &Path, client_key: &str, library_secs: u32) -> Result<Lookup> {
    if client_key.trim().is_empty() {
        return Err("falta la clave de AcoustID (en Ajustes)".into());
    }
    let fp = fingerprint(path)?;
    let attempts = duration_attempts(fp.exact_secs, fp.header_secs, library_secs);
    let mut last = Lookup::default();
    for d in &attempts {
        let l = lookup(client_key.trim(), &fp.text, *d)?;
        log::info(&format!(
            "identify {}: duración enviada {d}s (exacta {:?}, cabecera {:?}, biblioteca {library_secs}s) → {} coincidencias, {} con datos",
            path.display(),
            fp.exact_secs,
            fp.header_secs,
            l.matches,
            l.candidates.len()
        ));
        if !l.candidates.is_empty() {
            return Ok(l);
        }
        last = l;
    }
    Ok(last)
}

fn pick_album(groups: &serde_json::Value) -> String {
    type V = serde_json::Value;
    let list: Vec<&V> = groups.as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let is_plain_album =
        |g: &&V| g["type"].as_str() == Some("Album") && g["secondarytypes"].as_array().map_or(true, |a| a.is_empty());
    list.iter()
        .copied()
        .find(is_plain_album)
        .or_else(|| list.iter().copied().find(|g| g["type"].as_str() == Some("Album")))
        .or_else(|| list.iter().copied().find(|g| matches!(g["type"].as_str(), Some("EP") | Some("Single"))))
        .or_else(|| list.first().copied())
        .map(|g| g["title"].as_str().unwrap_or("").trim().to_string())
        .unwrap_or_default()
}

/// Quita duplicados (mismo artista, título y álbum), conserva el orden y limita a 8.
pub(crate) fn dedupe(out: &mut Vec<Candidate>) {
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert((c.artist.to_lowercase(), c.title.to_lowercase(), c.album.to_lowercase())));
    out.truncate(8);
}

/// Convierte la respuesta JSON de AcoustID en candidatos ordenados por puntuación.
pub fn parse_response(v: &serde_json::Value) -> Result<Lookup> {
    if v["status"].as_str() != Some("ok") {
        let code = v["error"]["code"].as_i64().unwrap_or(0);
        let msg = v["error"]["message"].as_str().unwrap_or("error desconocido");
        return Err(match code {
            4 => "AcoustID no acepta la clave: usa la clave de APLICACIÓN, no la de usuario".to_string(),
            3 => "AcoustID rechazó la huella de esta canción".to_string(),
            13 => "demasiadas consultas seguidas: espera unos segundos".to_string(),
            _ => format!("AcoustID respondió: {msg}"),
        }
        .into());
    }
    let results = v["results"].as_array().cloned().unwrap_or_default();
    let mut out: Vec<Candidate> = Vec::new();
    for r in &results {
        let score = r["score"].as_f64().unwrap_or(0.0) as f32;
        for rec in r["recordings"].as_array().into_iter().flatten() {
            let title = rec["title"].as_str().unwrap_or("").trim().to_string();
            if title.is_empty() {
                continue;
            }
            let mut artist = String::new();
            for a in rec["artists"].as_array().into_iter().flatten() {
                artist.push_str(a["name"].as_str().unwrap_or(""));
                artist.push_str(a["joinphrase"].as_str().unwrap_or(""));
            }
            out.push(Candidate {
                artist: artist.trim().to_string(),
                title,
                album: pick_album(&rec["releasegroups"]),
                year: String::new(),
                score,
                source: Source::Fingerprint,
            });
        }
    }
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    dedupe(&mut out);
    Ok(Lookup { candidates: out, matches: results.len(), duration_used: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_reference() {
        // Cabecera real de una huella: algoritmo 1, longitud 32 → "AQAAIA".
        assert_eq!(b64url(&[1, 0, 0, 0x20]), "AQAAIA");
        // Debe coincidir con el base64 URL-seguro estándar (sin relleno) para cualquier longitud.
        for n in 0..12u8 {
            let data: Vec<u8> = (0..n).map(|i| i.wrapping_mul(97).wrapping_add(250)).collect();
            let expected = {
                const T: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
                let bits: String = data.iter().map(|b| format!("{b:08b}")).collect();
                bits.as_bytes()
                    .chunks(6)
                    .map(|c| {
                        let mut v = std::str::from_utf8(c).unwrap().to_string();
                        while v.len() < 6 {
                            v.push('0');
                        }
                        T.as_bytes()[usize::from_str_radix(&v, 2).unwrap()] as char
                    })
                    .collect::<String>()
            };
            assert_eq!(b64url(&data), expected, "longitud {n}");
        }
    }

    #[test]
    fn parses_acoustid_response() {
        let json = serde_json::json!({
            "status": "ok",
            "results": [
                {"id": "a", "score": 0.62, "recordings": [
                    {"id": "r1", "title": "Otra canción", "artists": [{"name": "Alguien"}], "releasegroups": []}]},
                {"id": "b", "score": 0.97, "recordings": [
                    {"id": "r2", "title": "Hasta que te conocí", "artists": [
                        {"name": "Juan Gabriel", "joinphrase": " & "}, {"name": "Rocío Dúrcal"}],
                     "releasegroups": [
                        {"title": "Éxitos", "type": "Album", "secondarytypes": ["Compilation"]},
                        {"title": "Siempre en mi mente", "type": "Album"}]},
                    {"id": "r2b", "title": "Hasta que te conocí", "artists": [
                        {"name": "Juan Gabriel", "joinphrase": " & "}, {"name": "Rocío Dúrcal"}],
                     "releasegroups": [{"title": "Siempre en mi mente", "type": "Album"}]}]}
            ]
        });
        let l = parse_response(&json).unwrap();
        assert_eq!((l.candidates.len(), l.matches), (2, 2)); // el duplicado se descarta
        let c = &l.candidates;
        assert_eq!(c[0].artist, "Juan Gabriel & Rocío Dúrcal");
        assert_eq!(c[0].album, "Siempre en mi mente"); // prefiere el álbum sin «Compilation»
        assert_eq!(c[1].title, "Otra canción");
        assert_eq!(c[0].line1(), "Juan Gabriel & Rocío Dúrcal — Hasta que te conocí");
        assert_eq!(c[0].line2(), "Siempre en mi mente  ·  97 %  ·  por sonido");

        let bad = serde_json::json!({"status": "error", "error": {"code": 4, "message": "invalid API key"}});
        assert!(parse_response(&bad).unwrap_err().to_string().contains("APLICACIÓN"));
    }

    #[test]
    fn distinguishes_unknown_from_known_without_data() {
        // La huella coincide pero AcoustID aún no tiene los datos de la canción.
        let known = serde_json::json!({"status": "ok", "results": [{"id": "x", "score": 0.9}]});
        let l = parse_response(&known).unwrap();
        assert_eq!((l.candidates.len(), l.matches), (0, 1));
        let unknown = serde_json::json!({"status": "ok", "results": []});
        let l = parse_response(&unknown).unwrap();
        assert_eq!((l.candidates.len(), l.matches), (0, 0));
    }

    #[test]
    fn picks_durations_to_try() {
        // Exacta primero; la de la biblioteca solo si difiere al menos 2 s.
        assert_eq!(duration_attempts(Some(214), None, 215), vec![214]);
        assert_eq!(duration_attempts(Some(214), Some(240), 241), vec![214, 240]);
        assert_eq!(duration_attempts(None, None, 200), vec![200]);
        assert_eq!(duration_attempts(None, Some(0), 0), Vec::<u32>::new());
        assert_eq!(duration_attempts(None, Some(300), 187), vec![300, 187]);
    }

    #[test]
    fn fingerprints_a_tone_and_reports_exact_duration() {
        let dir = std::env::temp_dir().join(format!("pulso-fp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tono.wav");
        // 20 s, 44,1 kHz, estéreo, 16 bits
        let n = 44100usize * 20;
        let mut data = Vec::with_capacity(n * 4);
        // Señal variada (notas que cambian cada medio segundo + algo de ruido): se parece más a música.
        let mut rng = 0x2545F4914F6CDD1Du64;
        let mut noise = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng % 2000) as f32 - 1000.0
        };
        for i in 0..n {
            let t = i as f32 / 44100.0;
            let note = [262.0, 330.0, 392.0, 523.0, 294.0, 440.0, 349.0, 494.0][(t * 2.0) as usize % 8];
            let l = ((t * note * std::f32::consts::TAU).sin() * 7000.0 + noise()) as i16;
            let r = ((t * note * 1.5 * std::f32::consts::TAU).sin() * 7000.0 + noise()) as i16;
            data.extend(l.to_le_bytes());
            data.extend(r.to_le_bytes());
        }
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(44100u32.to_le_bytes());
        wav.extend((44100u32 * 4).to_le_bytes());
        wav.extend(4u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        std::fs::write(&path, wav).unwrap();

        let fp = fingerprint(&path).unwrap();
        assert!(fp.text.starts_with("AQAA"), "{}", fp.text);
        assert!(fp.text.len() > 100, "huella demasiado corta: {}", fp.text.len());
        assert_eq!(fp.exact_secs, Some(20)); // el archivo cabe entero en la ventana: duración exacta
        assert_eq!(fp.text, fingerprint(&path).unwrap().text); // determinista
        let _ = std::fs::remove_dir_all(&dir);
    }
}
