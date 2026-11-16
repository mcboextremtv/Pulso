//! Identificación de canciones por su sonido: huella Chromaprint + consulta a AcoustID.
//! Solo se usa cuando el usuario lo pide y con la clave de aplicación que él mismo registró.
use crate::Result;
use rodio::{Decoder, Source};
use rusty_chromaprint::{Configuration, FingerprintCompressor, Fingerprinter};
use std::{fs::File, path::Path, time::Duration};

const UA: &str = "Pulso/0.1 (reproductor de musica libre)";
const LOOKUP_URL: &str = "https://api.acoustid.org/v2/lookup";
/// Chromaprint usa los primeros 120 s del audio (igual que `fpcalc`).
const MAX_SECS: usize = 120;

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub artist: String,
    pub title: String,
    pub album: String,
    /// 0.0 a 1.0
    pub score: f32,
}

impl Candidate {
    pub fn label(&self) -> String {
        let mut s = if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} — {}", self.artist, self.title)
        };
        if !self.album.is_empty() {
            s.push_str(&format!("  ·  {}", self.album));
        }
        s.push_str(&format!("  ({:.0}%)", self.score * 100.0));
        s
    }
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

/// Calcula la huella de la canción (solo lee el archivo; no lo modifica ni lo bloquea).
pub fn fingerprint(path: &Path) -> Result<String> {
    let file = File::open(path)?;
    let dec = Decoder::try_from(file).map_err(|e| format!("formato no compatible: {e}"))?;
    let (rate, channels) = (dec.sample_rate(), dec.channels() as u32);
    let config = Configuration::default();
    let mut printer = Fingerprinter::new(&config);
    printer.start(rate, channels).map_err(|_| "no se pudo iniciar el cálculo de la huella")?;

    let limit = rate as usize * channels as usize * MAX_SECS;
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
    if total < rate as usize * channels as usize * 4 {
        return Err("la canción es demasiado corta para identificarla".into());
    }
    let raw = FingerprintCompressor::from(&config).compress(printer.fingerprint());
    Ok(b64url(&raw))
}

/// Consulta AcoustID. `duration_secs` es la duración TOTAL de la canción.
pub fn lookup(client_key: &str, fingerprint: &str, duration_secs: u32) -> Result<Vec<Candidate>> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(25)).user_agent(UA).build();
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
        Err(ureq::Error::Transport(t)) => return Err(format!("no se pudo conectar con AcoustID ({t})").into()),
    };
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| "respuesta inesperada de AcoustID")?;
    parse_response(&v)
}

/// Huella + consulta, de principio a fin.
pub fn identify(path: &Path, client_key: &str, duration_secs: u32) -> Result<Vec<Candidate>> {
    if client_key.trim().is_empty() {
        return Err("falta la clave de AcoustID (en Ajustes)".into());
    }
    let fp = fingerprint(path)?;
    lookup(client_key.trim(), &fp, duration_secs)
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

/// Convierte la respuesta JSON de AcoustID en candidatos ordenados por puntuación.
pub fn parse_response(v: &serde_json::Value) -> Result<Vec<Candidate>> {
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
    let mut out: Vec<Candidate> = Vec::new();
    for r in v["results"].as_array().into_iter().flatten() {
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
                score,
            });
        }
    }
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert((c.artist.to_lowercase(), c.title.to_lowercase(), c.album.to_lowercase())));
    out.truncate(8);
    Ok(out)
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
        let c = parse_response(&json).unwrap();
        assert_eq!(c.len(), 2); // el duplicado se descarta
        assert_eq!(c[0].artist, "Juan Gabriel & Rocío Dúrcal");
        assert_eq!(c[0].album, "Siempre en mi mente"); // prefiere el álbum sin «Compilation»
        assert_eq!(c[1].title, "Otra canción");
        assert!(c[0].label().contains("(97%)"));

        let bad = serde_json::json!({"status": "error", "error": {"code": 4, "message": "invalid API key"}});
        assert!(parse_response(&bad).unwrap_err().to_string().contains("APLICACIÓN"));
    }

    #[test]
    fn fingerprints_a_tone() {
        let dir = std::env::temp_dir().join(format!("pulso-fp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tono.wav");
        // 20 s, 44,1 kHz, estéreo, 16 bits, dos tonos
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
        assert!(fp.starts_with("AQAA"), "{fp}");
        assert!(fp.len() > 100, "huella demasiado corta: {}", fp.len());
        assert_eq!(fp, fingerprint(&path).unwrap()); // determinista
        let _ = std::fs::remove_dir_all(&dir);
    }
}
