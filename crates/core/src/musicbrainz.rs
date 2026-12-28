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

// MusicBrainz tiene tres límites (por programa, por IP y GLOBAL) y, cuando su servicio está saturado,
// responde 503 a parte de las consultas. Según su propio personal, esos 503 vienen del límite global
// (su servidor de búsqueda está sobrecargado, sobre todo por robots) y lo recomendable es «seguir
// reintentando al ritmo normal hasta que pase». Por eso Pulso reintenta solo, con pausas, y solo si
// siguen rechazando bloquea el botón unos segundos con una cuenta regresiva.
use std::io::Read;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// Margen que se suma a la espera antes de volver a consultar.
const MARGIN_SECS: u64 = 2;
/// Espera tras agotar los reintentos (crece en cada fallo seguido hasta `MAX_STEP_SECS`).
const STEP_SECS: u64 = 10;
const MAX_STEP_SECS: u64 = 30;
/// Tope si MusicBrainz pide esperar más.
const MAX_WAIT_SECS: u64 = 120;
/// Intentos por búsqueda y pausa entre ellos (siempre muy por debajo de 1 consulta por segundo).
const ATTEMPTS: usize = 5;
const PAUSE_SECS: u64 = 3;
static COOLDOWN_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static STRIKES: AtomicU32 = AtomicU32::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Tiempo que falta para poder volver a consultar MusicBrainz (cero si ya se puede).
pub fn cooldown_remaining() -> Duration {
    Duration::from_millis(COOLDOWN_UNTIL_MS.load(Relaxed).saturating_sub(now_ms()))
}

/// Espera tras agotar los reintentos: 10, 20 y 30 s en fallos seguidos (o lo que MusicBrainz pida si es más),
/// más el margen de seguridad.
pub fn cooldown_for(retry_after: Option<u64>, strikes: u32) -> Duration {
    let escalated = (STEP_SECS * (strikes as u64 + 1)).min(MAX_STEP_SECS);
    Duration::from_secs(retry_after.unwrap_or(0).max(escalated).min(MAX_WAIT_SECS) + MARGIN_SECS)
}

fn start_cooldown(wait: Duration) {
    COOLDOWN_UNTIL_MS.store(now_ms() + wait.as_millis() as u64, Relaxed);
}

/// Resumen de una respuesta rechazada (503/429) para el registro: así se puede distinguir en el futuro
/// entre «límite por IP», «sobrecarga global» u otra causa.
fn describe_rejection(resp: ureq::Response) -> String {
    let heads: Vec<String> = ["Retry-After", "X-RateLimit-Limit", "X-RateLimit-Remaining", "X-RateLimit-Reset", "Server", "Content-Type"]
        .iter()
        .filter_map(|n| resp.header(n).map(|v| format!("{n}={v}")))
        .collect();
    let status = resp.status();
    let mut body = String::new();
    let _ = resp.into_reader().take(300).read_to_string(&mut body);
    format!("HTTP {status}; {}; cuerpo: {}", heads.join(", "), body.replace(['\n', '\r'], " ").trim())
}

/// Busca grabaciones por título (y artista, si se conoce).
pub fn search(artist: &str, title: &str) -> Result<Vec<Candidate>> {
    search_with_progress(artist, title, |_, _| {})
}

/// Igual que `search`, avisando antes de cada reintento con (intento que viene, total de intentos).
pub fn search_with_progress(artist: &str, title: &str, on_retry: impl Fn(usize, usize)) -> Result<Vec<Candidate>> {
    if title.trim().is_empty() {
        return Err("escribe al menos el título".into());
    }
    let remaining = cooldown_remaining();
    if !remaining.is_zero() {
        return Err(format!("MusicBrainz pide esperar; podrás volver a consultarlo en {} s", remaining.as_secs() + 1).into());
    }
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent(crate::USER_AGENT).build();
    let q = build_query(artist, title);
    let mut retry_after: Option<u64> = None;
    let mut last = String::new();
    for attempt in 1..=ATTEMPTS {
        if attempt > 1 {
            on_retry(attempt, ATTEMPTS);
            std::thread::sleep(Duration::from_secs(PAUSE_SECS.max(retry_after.unwrap_or(0).min(10))));
        }
        wait_turn();
        match agent.get(URL).query("query", &q).query("fmt", "json").query("limit", "12").call() {
            Ok(r) => {
                STRIKES.store(0, Relaxed);
                if attempt > 1 {
                    crate::log::info(&format!("MusicBrainz respondió al intento {attempt} de {ATTEMPTS}"));
                }
                let body = r.into_string()?;
                let v: serde_json::Value =
                    serde_json::from_str(&body).map_err(|_| "respuesta inesperada de MusicBrainz")?;
                return Ok(parse_search(&v));
            }
            Err(ureq::Error::Status(429 | 503, resp)) => {
                retry_after = resp.header("Retry-After").and_then(|v| v.trim().parse::<u64>().ok());
                last = describe_rejection(resp);
            }
            Err(ureq::Error::Status(code, _)) => return Err(format!("MusicBrainz respondió con el error {code}").into()),
            Err(ureq::Error::Transport(t)) => {
                return Err(format!("no se pudo conectar con MusicBrainz: {}", crate::errors::es_net(&t)).into())
            }
        }
    }
    let wait = cooldown_for(retry_after, STRIKES.fetch_add(1, Relaxed));
    start_cooldown(wait);
    crate::log::info(&format!("MusicBrainz rechazó los {ATTEMPTS} intentos; última respuesta: {last}; bloqueo de {} s", wait.as_secs()));
    Err(format!(
        "MusicBrainz rechazó las {ATTEMPTS} consultas: su servidor de búsqueda está sobrecargado (es cosa de ellos, no de tu conexión). Podrás volver a intentarlo en {} s",
        wait.as_secs()
    )
    .into())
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
    fn cooldown_is_short_and_grows_only_a_little() {
        let secs = |d: Duration| d.as_secs();
        assert_eq!(secs(cooldown_for(None, 0)), 12); // 10 s + margen
        assert_eq!(secs(cooldown_for(Some(1), 0)), 12); // su «Retry-After: 1» no acorta la espera mínima
        assert_eq!(secs(cooldown_for(Some(1), 1)), 22);
        assert_eq!(secs(cooldown_for(Some(1), 2)), 32);
        assert_eq!(secs(cooldown_for(Some(1), 9)), 32); // tope de 30 s + margen
        assert_eq!(secs(cooldown_for(Some(60), 0)), 62); // si piden más, se respeta
        assert_eq!(secs(cooldown_for(Some(900), 0)), 122); // con tope de 2 minutos
        // El bloqueo es global (sobrevive a cerrar el diálogo) y se descuenta con el tiempo.
        start_cooldown(Duration::from_secs(30));
        let left = cooldown_remaining();
        assert!(left > Duration::from_secs(28) && left <= Duration::from_secs(30), "{left:?}");
        assert!(search("A", "B").unwrap_err().to_string().contains("podrás volver a consultarlo"));
        start_cooldown(Duration::ZERO);
        assert!(cooldown_remaining().is_zero());
    }

    #[test]
    fn describes_a_rejected_response_for_the_log() {
        let raw = "HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nServer: nginx\r\nContent-Type: application/json\r\n\r\n{\"error\":\"Your requests are exceeding the allowable rate limit.\"}";
        let resp: ureq::Response = raw.parse().unwrap();
        let d = describe_rejection(resp);
        assert!(d.starts_with("HTTP 503;") && d.contains("Retry-After=1") && d.contains("Server=nginx") && d.contains("allowable rate limit"), "{d}");
    }
}
