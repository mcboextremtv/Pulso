//! Registro de actividad: un archivo de texto pequeño en la carpeta de datos que ayuda a
//! diagnosticar problemas (qué encontró el escaneo, qué falló y por qué).
//!
//! Tamaño acotado: cuando `pulso.log` supera `MAX_BYTES` (256 KB) se guarda como `pulso.old.log`
//! (sustituyendo al anterior) y se empieza uno nuevo. La comprobación se hace en cada escritura,
//! así que ni siquiera una sesión muy larga lo agranda sin límite. En total, como máximo unos 512 KB.
use crate::paths;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_BYTES: u64 = 256 * 1024;
static LOCK: OnceLock<Mutex<()>> = OnceLock::new();

pub fn log_path() -> PathBuf {
    paths::data_dir().join("pulso.log")
}

/// Fecha civil (año, mes, día) a partir de días desde 1970-01-01.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

/// «2026-11-16 12:34:56Z» (hora UTC).
pub fn format_utc(secs: i64) -> String {
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}Z", t / 3600, t % 3600 / 60, t % 60)
}

/// Si `path` pasa de `max` bytes, pasa a `pulso.old.log` (sustituyendo al anterior).
pub fn rotate_if_needed(path: &Path, max: u64) -> bool {
    if fs::metadata(path).map(|m| m.len() > max).unwrap_or(false) {
        let old = path.with_file_name("pulso.old.log");
        let _ = fs::remove_file(&old);
        return fs::rename(path, &old).is_ok();
    }
    false
}

fn write(level: &str, msg: &str) {
    let _guard = LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner());
    let path = log_path();
    rotate_if_needed(&path, MAX_BYTES);
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{} {level:<5} {}", format_utc(secs), msg.replace('\n', " | "));
    }
}

pub fn info(msg: &str) {
    write("INFO", msg)
}

pub fn error(msg: &str) {
    write("ERROR", msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates() {
        assert_eq!(format_utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(format_utc(1_700_000_000), "2023-11-14 22:13:20Z");
        assert_eq!(format_utc(1_782_000_000), "2026-06-21 00:00:00Z");
    }

    #[test]
    fn rotates_when_the_log_gets_too_big() {
        let dir = std::env::temp_dir().join(format!("pulso-logrot-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("pulso.log");
        fs::write(&log, vec![b'x'; 300]).unwrap();
        assert!(!rotate_if_needed(&log, 1000)); // todavía cabe
        assert!(rotate_if_needed(&log, 200)); // se pasó: pasa a .old
        assert!(!log.exists() && dir.join("pulso.old.log").exists());
        // Una segunda rotación sustituye a la copia anterior: nunca hay más de dos archivos.
        fs::write(&log, vec![b'y'; 400]).unwrap();
        assert!(rotate_if_needed(&log, 200));
        assert_eq!(fs::read(dir.join("pulso.old.log")).unwrap()[0], b'y');
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
