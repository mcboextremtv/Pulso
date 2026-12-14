//! Búsqueda por nombre en MusicBrainz (https://musicbrainz.org): segunda opción cuando la huella
//! de sonido no identifica una canción. No necesita clave. MusicBrainz exige un nombre de aplicación
//! con contacto (`USER_AGENT`) y no más de una petición por segundo.
use crate::identify::{dedupe, Candidate, Source};
use crate::Result;
use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

const URL: &str = "https://musicbrainz.org/ws/2/recording/";
static GATE: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

/// Espera lo necesario para no pasar de una petición por segundo (protege también de dobles clics).
fn wait_turn() {
    let mut last = GATE.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = *last {
        let gap = Duration::from_millis(1100);
        if t.elapsed() < gap {
            std::thread::sleep(gap - t.elapsed());
        }
    }
    *last = Some(Instant::now());
}

fn quote(s: &str) -> String {
    s.trim().replace('\\', "\\\\").replace('"', "\\\"")
}

/// Consulta en sintaxis Lucene de MusicBrainz.
pub fn build_query(artist: &str, title: &str) -> String {
    if artist.trim().is_empty() {
        format!("recording:\"{}\"", quote(title))
    } else {
        format!("recording:\"{}\" AND artist:\"{}\"", quote(title), quote(artist))
    }
}

/// Busca grabaciones por título (y artista, si se conoce).
pub fn search(artist: &str, title: &str) -> Result<Vec<Candidate>> {
    if title.trim().is_empty() {
        return Err("escribe al menos el título".into());
    }
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent(crate::USER_AGENT).build();
    let q = build_query(artist, title);
    // MusicBrainz responde 503 (o 429) cuando hay demasiadas consultas en su conjunto, aunque Pulso
    // respete su límite; se reintenta un par de veces respetando el tiempo que ellos indican.
    let mut attempt = 0u64;
    let body = loop {
        wait_turn();
        match agent.get(URL).query("query", &q).query("fmt", "json").query("limit", "12").call() {
            Ok(r) => break r.into_string()?,
            Err(ureq::Error::Status(429 | 503, resp)) => {
                attempt += 1;
                if attempt >= 3 {
                    return Err("MusicBrainz está saturado en este momento (se intentó 3 veces); prueba de nuevo en un minuto".into());
                }
                let wait = resp
                    .header("Retry-After")
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .unwrap_or(2 * attempt)
                    .clamp(1, 8);
                std::thread::sleep(Duration::from_secs(wait));
            }
            Err(ureq::Error::Status(code, _)) => return Err(format!("MusicBrainz respondió con el error {code}").into()),
            Err(ureq::Error::Transport(t)) => {
                return Err(format!("no se pudo conectar con MusicBrainz: {}", crate::errors::es_net(&t)).into())
            }
        }
    };
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| "respuesta inesperada de MusicBrainz")?;
    Ok(parse_search(&v))
}

/// Elige el lanzamiento más representativo: oficial y álbum sin etiquetas secundarias (compilación, en vivo…).
fn pick_release(releases: &serde_json::Value) -> (String, String) {
    type V = serde_json::Value;
    let list: Vec<&V> = releases.as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let primary = |r: &V| r["release-group"]["primary-type"].as_str().unwrap_or("").to_string();
    let plain = |r: &&V| {
        primary(r) == "Album"
            && r["release-group"]["secondary-types"].as_array().map_or(true, |a| a.is_empty())
            && r["status"].as_str().map_or(true, |s| s == "Official")
    };
    let best = list
        .iter()
        .copied()
        .find(plain)
        .or_else(|| list.iter().copied().find(|r| primary(r) == "Album"))
        .or_else(|| list.iter().copied().find(|r| matches!(primary(r).as_str(), "EP" | "Single")))
        .or_else(|| list.first().copied());
    match best {
        Some(r) => (
            r["title"].as_str().unwrap_or("").trim().to_string(),
            r["date"].as_str().unwrap_or("").chars().take(4).collect(),
        ),
        None => (String::new(), String::new()),
    }
}

/// Convierte la respuesta JSON de MusicBrainz en candidatos (ya vienen ordenados por puntuación).
pub fn parse_search(v: &serde_json::Value) -> Vec<Candidate> {
    let mut out = Vec::new();
    for rec in v["recordings"].as_array().into_iter().flatten() {
        let title = rec["title"].as_str().unwrap_or("").trim().to_string();
        if title.is_empty() {
            continue;
        }
        let mut artist = String::new();
        for ac in rec["artist-credit"].as_array().into_iter().flatten() {
            let name = ac["name"].as_str().or_else(|| ac["artist"]["name"].as_str()).unwrap_or("");
            artist.push_str(name);
            artist.push_str(ac["joinphrase"].as_str().unwrap_or(""));
        }
        let score = match &rec["score"] {
            s if s.is_number() => s.as_f64().unwrap_or(0.0),
            s => s.as_str().and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0),
        } as f32
            / 100.0;
        let (album, year) = pick_release(&rec["releases"]);
        out.push(Candidate { artist: artist.trim().to_string(), title, album, year, score, source: Source::Name });
    }
    dedupe(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_escapes_queries() {
        assert_eq!(build_query("Juan Gabriel", "Amor eterno"), "recording:\"Amor eterno\" AND artist:\"Juan Gabriel\"");
        assert_eq!(build_query("  ", "Solo título"), "recording:\"Solo título\"");
        assert_eq!(build_query("", "Dijo \"hola\" \\ adiós"), "recording:\"Dijo \\\"hola\\\" \\\\ adiós\"");
    }

    #[test]
    fn parses_search_results() {
        let json = serde_json::json!({"recordings": [
            {"id": "1", "score": 100, "title": "Amor eterno",
             "artist-credit": [{"name": "Juan Gabriel", "artist": {"name": "Juan Gabriel"}}],
             "releases": [
                {"title": "Éxitos en vivo", "date": "1999-05-01", "status": "Official",
                 "release-group": {"primary-type": "Album", "secondary-types": ["Live"]}},
                {"title": "Recuerdos II", "date": "1986", "status": "Official",
                 "release-group": {"primary-type": "Album"}}]},
            {"id": "2", "score": "88", "title": "Amor eterno",
             "artist-credit": [{"artist": {"name": "Rocío Dúrcal"}, "joinphrase": " & "}, {"name": "Otra"}],
             "releases": [{"title": "Single suelto", "date": "2001-02-03", "release-group": {"primary-type": "Single"}}]},
            {"id": "3", "score": 70, "title": "", "artist-credit": [], "releases": []}
        ]});
        let c = parse_search(&json);
        assert_eq!(c.len(), 2); // se descarta el que no tiene título
        assert_eq!((c[0].artist.as_str(), c[0].album.as_str(), c[0].year.as_str()), ("Juan Gabriel", "Recuerdos II", "1986"));
        assert_eq!(c[0].score, 1.0);
        assert_eq!(c[1].artist, "Rocío Dúrcal & Otra");
        assert_eq!(c[1].line2(), "Single suelto  ·  2001  ·  88 %  ·  por nombre");
    }
}
