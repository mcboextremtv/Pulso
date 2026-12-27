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

// MusicBrainz limita las consultas por dirección IP (1 por segundo de media) y, mientras se supera,
// rechaza TODAS (503), también los reintentos. Por eso Pulso no reintenta: espera lo que MusicBrainz
// indique (o 15 s), más un margen, y mientras tanto el botón queda bloqueado con una cuenta regresiva.
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// Margen que se suma a la espera antes de volver a consultar.
const MARGIN_SECS: u64 = 2;
/// Espera base si MusicBrainz no dice cuánto esperar.
const DEFAULT_WAIT_SECS: u64 = 15;
/// Espera mínima aunque MusicBrainz pida menos: en la práctica su «Retry-After: 1» no basta para que vuelva a aceptar
/// consultas (con 24 de 32 rechazadas tras esperar 3 a 10 s, según el registro real).
const MIN_WAIT_SECS: u64 = 10;
const MAX_WAIT_SECS: u64 = 120;
static COOLDOWN_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static STRIKES: AtomicU32 = AtomicU32::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Tiempo que falta para poder volver a consultar MusicBrainz (cero si ya se puede).
pub fn cooldown_remaining() -> Duration {
    Duration::from_millis(COOLDOWN_UNTIL_MS.load(Relaxed).saturating_sub(now_ms()))
}

/// Espera tras un rechazo: lo que pida MusicBrainz (o 15 s), duplicada por cada rechazo seguido
/// (hasta 2 minutos), más el margen de seguridad.
pub fn cooldown_for(retry_after: Option<u64>, strikes: u32) -> Duration {
    let base = retry_after.unwrap_or(DEFAULT_WAIT_SECS).max(MIN_WAIT_SECS);
    let scaled = base.saturating_mul(1u64 << strikes.min(3)).min(MAX_WAIT_SECS);
    Duration::from_secs(scaled + MARGIN_SECS)
}

fn start_cooldown(wait: Duration) {
    COOLDOWN_UNTIL_MS.store(now_ms() + wait.as_millis() as u64, Relaxed);
}

/// Busca grabaciones por título (y artista, si se conoce).
pub fn search(artist: &str, title: &str) -> Result<Vec<Candidate>> {
    if title.trim().is_empty() {
        return Err("escribe al menos el título".into());
    }
    let remaining = cooldown_remaining();
    if !remaining.is_zero() {
        return Err(format!("MusicBrainz pide esperar; podrás volver a consultarlo en {} s", remaining.as_secs() + 1).into());
    }
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent(crate::USER_AGENT).build();
    let q = build_query(artist, title);
    wait_turn();
    let body = match agent.get(URL).query("query", &q).query("fmt", "json").query("limit", "12").call() {
        Ok(r) => {
            STRIKES.store(0, Relaxed);
            r.into_string()?
        }
        Err(ureq::Error::Status(429 | 503, resp)) => {
            let retry_after = resp.header("Retry-After").and_then(|v| v.trim().parse::<u64>().ok());
            let wait = cooldown_for(retry_after, STRIKES.fetch_add(1, Relaxed));
            start_cooldown(wait);
            crate::log::info(&format!(
                "MusicBrainz rechazó la consulta (Retry-After: {retry_after:?}); bloqueo de {} s",
                wait.as_secs()
            ));
            return Err(format!("MusicBrainz está saturado en este momento; podrás volver a intentarlo en {} s", wait.as_secs()).into());
        }
        Err(ureq::Error::Status(code, _)) => return Err(format!("MusicBrainz respondió con el error {code}").into()),
        Err(ureq::Error::Transport(t)) => {
            return Err(format!("no se pudo conectar con MusicBrainz: {}", crate::errors::es_net(&t)).into())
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

    #[test]
    fn cooldown_follows_what_musicbrainz_asks_plus_a_margin() {
        let secs = |d: Duration| d.as_secs();
        assert_eq!(secs(cooldown_for(Some(30), 0)), 32); // lo que piden + 2 s de margen
        assert_eq!(secs(cooldown_for(Some(1), 0)), 12); // piden 1 s, pero se espera al menos 10 s + margen
        assert_eq!(secs(cooldown_for(Some(1), 1)), 22); // y se duplica si vuelve a rechazar
        assert_eq!(secs(cooldown_for(Some(1), 3)), 82);
        assert_eq!(secs(cooldown_for(None, 0)), 17); // sin indicación: 15 s + 2 s
        assert_eq!(secs(cooldown_for(None, 1)), 32); // el segundo rechazo seguido duplica
        assert_eq!(secs(cooldown_for(None, 9)), 122); // con tope de 2 minutos + margen
        // El bloqueo es global (sobrevive a cerrar el diálogo) y se descuenta con el tiempo.
        start_cooldown(Duration::from_secs(30));
        let left = cooldown_remaining();
        assert!(left > Duration::from_secs(28) && left <= Duration::from_secs(30), "{left:?}");
        assert!(search("A", "B").unwrap_err().to_string().contains("podrás volver a consultarlo"));
        start_cooldown(Duration::ZERO);
        assert!(cooldown_remaining().is_zero());
    }
}
