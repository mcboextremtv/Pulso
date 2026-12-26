//! Renombrar los archivos de una carpeta según sus etiquetas: «Artista - Título.ext».
//!
//! Diseño seguro: primero se calcula un plan (sin tocar nada) que la persona revisa; si dos archivos
//! quieren el mismo nombre, el segundo lleva « 002», el tercero « 003»… (así quedan juntos y se ven);
//! nunca se sobrescribe un archivo; cada lote queda anotado (nombre viejo → nuevo) y se puede deshacer.
use crate::{library::Track, log::format_utc, lyrics, paths, Result};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Largo máximo de la ruta completa que se permite generar (Windows admite 260).
const MAX_PATH_LEN: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameItem {
    pub id: i64,
    pub from: PathBuf,
    pub to: PathBuf,
    /// El nombre llevó sufijo (« 002»…) porque otro archivo ya usaba el nombre.
    pub suffixed: bool,
}

#[derive(Debug, Default)]
pub struct RenamePlan {
    pub dir: PathBuf,
    pub items: Vec<RenameItem>,
    /// Archivos que ya tienen exactamente el nombre que les correspondería.
    pub unchanged: usize,
    /// Archivos que no se renombran: (ruta, motivo).
    pub skipped: Vec<(String, String)>,
}

/// Cambia por «-» lo que Windows no admite en un nombre de archivo, junta espacios repetidos y
/// quita espacios y puntos de los extremos.
pub fn sanitize(s: &str) -> String {
    // Lo prohibido se marca primero; así un guion que quedaría al principio o al final (por ejemplo,
    // de un «?» final) se quita en lugar de dejarse como parte del nombre.
    const MARK: char = '\u{1}';
    let replaced: String =
        s.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { MARK } else { c }).collect();
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.trim_matches(|c| c == ' ' || c == '.' || c == MARK).replace(MARK, "-")
}

/// «Artista - Título» a partir de las etiquetas; `None` si falta alguno o el artista no sirve («09»…).
pub fn target_stem(artist: &str, title: &str) -> Option<String> {
    if lyrics::is_junk_artist(artist) {
        return None;
    }
    let (a, t) = (sanitize(artist), sanitize(title));
    (!a.is_empty() && !t.is_empty()).then(|| format!("{a} - {t}"))
}

fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Calcula qué archivos de `dir` (solo los que están directamente en ella) se renombrarían.
/// `playing`: ruta de la canción que suena, que se omite (Windows no deja renombrar un archivo abierto).
pub fn plan_folder(dir: &Path, tracks: &[Track], playing: Option<&str>) -> RenamePlan {
    let mut plan = RenamePlan { dir: dir.to_path_buf(), ..Default::default() };
    let mut mine: Vec<&Track> = tracks.iter().filter(|t| Path::new(&t.path).parent() == Some(dir)).collect();
    mine.sort_by_key(|t| file_name(&t.path).to_lowercase());

    // Nombres que ya existen en la carpeta y no son del lote: están ocupados.
    let batch_names: HashSet<String> = mine.iter().map(|t| file_name(&t.path).to_lowercase()).collect();
    let mut taken: HashSet<String> = HashSet::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !batch_names.contains(&n) {
                taken.insert(n);
            }
        }
    }

    struct Cand<'a> {
        t: &'a Track,
        stem: String,
        ext: String,
        name_now: String,
    }
    let mut cands: Vec<Cand> = Vec::new();
    for t in mine {
        let name_now = file_name(&t.path);
        let skip = |plan: &mut RenamePlan, taken: &mut HashSet<String>, why: &str| {
            plan.skipped.push((t.path.clone(), why.to_string()));
            taken.insert(name_now.to_lowercase()); // conserva su nombre: sigue ocupado
        };
        if playing == Some(t.path.as_str()) {
            skip(&mut plan, &mut taken, "está sonando ahora");
            continue;
        }
        let Some(stem) = target_stem(&t.artist, &t.title) else {
            skip(&mut plan, &mut taken, "no tiene artista o título utilizables en sus etiquetas");
            continue;
        };
        let p = Path::new(&t.path);
        let stem_now = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        // El título guardado es el propio nombre del archivo (no tiene etiqueta de título): se omitiría duplicando el artista.
        if sanitize(&t.title).eq_ignore_ascii_case(&sanitize(&stem_now))
            && stem_now.to_lowercase().contains(&t.artist.trim().to_lowercase())
        {
            skip(&mut plan, &mut taken, "su título coincide con el nombre del archivo (¿sin etiqueta de título?)");
            continue;
        }
        let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        // Cabe en el largo máximo de ruta: si hace falta, se recorta el título.
        let room = MAX_PATH_LEN.saturating_sub(dir.as_os_str().len() + 1 + ext.chars().count() + 4);
        if room < 12 {
            skip(&mut plan, &mut taken, "la ruta de la carpeta es demasiado larga");
            continue;
        }
        let stem: String = stem.chars().take(room).collect::<String>().trim_end().to_string();
        cands.push(Cand { t, stem, ext, name_now });
    }

    // Los que ya tienen exactamente su nombre lo conservan.
    let mut done = vec![false; cands.len()];
    for (i, c) in cands.iter().enumerate() {
        if c.name_now == format!("{}{}", c.stem, c.ext) {
            taken.insert(c.name_now.to_lowercase());
            plan.unchanged += 1;
            done[i] = true;
        }
    }
    // Los demás, en orden; si el nombre está ocupado se añade « 002», « 003»…
    for (i, c) in cands.iter().enumerate().filter(|(i, _)| !done[*i]) {
        let _ = i;
        let now_low = c.name_now.to_lowercase();
        let mut n = 1u32;
        loop {
            let name = if n == 1 { format!("{}{}", c.stem, c.ext) } else { format!("{} {:03}{}", c.stem, n, c.ext) };
            let low = name.to_lowercase();
            // El propio archivo puede cambiar solo de mayúsculas.
            if low == now_low || !taken.contains(&low) {
                taken.insert(low);
                plan.items.push(RenameItem {
                    id: c.t.id,
                    from: PathBuf::from(&c.t.path),
                    to: dir.join(&name),
                    suffixed: n > 1,
                });
                break;
            }
            n += 1;
            if n > 999 {
                plan.skipped.push((c.t.path.clone(), "demasiados nombres repetidos".into()));
                break;
            }
        }
    }
    plan
}

#[derive(Debug, Default)]
pub struct RenameResult {
    pub done: Vec<(PathBuf, PathBuf)>,
    pub failed: Vec<(PathBuf, String)>,
}

fn explain_io(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "sin permiso, o el archivo está en uso por otro programa".into(),
        std::io::ErrorKind::NotFound => "el archivo ya no existe".into(),
        _ => e.to_string(),
    }
}

/// Aplica los cambios (`desde`, `hasta`). Nunca sobrescribe: si el destino existe, ese archivo no se toca.
/// Primero cada archivo pasa a un nombre temporal y luego al definitivo, así también funcionan los
/// intercambios (A→B y B→A). Si un paso falla, el archivo vuelve a su nombre. La letra guardada junto
/// al archivo (`.lrc`, `.lyrics.txt`) se renombra con él.
pub fn apply(pairs: &[(PathBuf, PathBuf)]) -> RenameResult {
    struct Staged {
        from: PathBuf,
        tmp: PathBuf,
        to: PathBuf,
        /// Letras guardadas junto al archivo: (origen, temporal, destino).
        sides: Vec<(PathBuf, PathBuf, PathBuf)>,
    }
    let mut res = RenameResult::default();
    let mut staged: Vec<Staged> = Vec::new();
    for (i, (from, to)) in pairs.iter().enumerate() {
        let tmp = from.with_file_name(format!(".pulso-renombrando-{i}.tmp"));
        match fs::rename(from, &tmp) {
            Ok(()) => {
                let mut sides = Vec::new();
                for (k, (src, dst)) in [
                    (lyrics::sidecar_path(from), lyrics::sidecar_path(to)),
                    (lyrics::plain_sidecar_path(from), lyrics::plain_sidecar_path(to)),
                ]
                .into_iter()
                .enumerate()
                {
                    if src.exists() {
                        let t = from.with_file_name(format!(".pulso-renombrando-{i}-{k}.tmp"));
                        if fs::rename(&src, &t).is_ok() {
                            sides.push((src, t, dst));
                        }
                    }
                }
                staged.push(Staged { from: from.clone(), tmp, to: to.clone(), sides });
            }
            Err(e) => res.failed.push((from.clone(), explain_io(&e))),
        }
    }
    for st in staged {
        let restore = |st: &Staged| {
            let _ = fs::rename(&st.tmp, &st.from);
            for (src, t, _) in &st.sides {
                let _ = fs::rename(t, src);
            }
        };
        if st.to.exists() {
            restore(&st);
            res.failed.push((st.from, "ya existe un archivo con el nombre nuevo".into()));
            continue;
        }
        match fs::rename(&st.tmp, &st.to) {
            Ok(()) => {
                for (src, t, dst) in &st.sides {
                    if dst.exists() || fs::rename(t, dst).is_err() {
                        let _ = fs::rename(t, src); // la letra vuelve a su sitio si no cabe
                    }
                }
                res.done.push((st.from, st.to));
            }
            Err(e) => {
                restore(&st);
                res.failed.push((st.from, explain_io(&e)));
            }
        }
    }
    res
}

// ---------------------------------------------------------------------------
// Registro de lotes (renombrados.txt): sirve de historial y para deshacer
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
pub struct Batch {
    pub id: String,
    pub when: String,
    pub pairs: Vec<(PathBuf, PathBuf)>,
}

const ARROW: &str = " → ";

pub fn log_file() -> PathBuf {
    paths::data_dir().join("renombrados.txt")
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Anota un lote en `file` y devuelve su identificador.
pub fn log_batch_to(file: &Path, dir: &Path, pairs: &[(PathBuf, PathBuf)]) -> Result<String> {
    use std::io::Write;
    if fs::metadata(file).map(|m| m.len() > 1_000_000).unwrap_or(false) {
        let old = file.with_extension("old.txt");
        let _ = fs::remove_file(&old);
        let _ = fs::rename(file, old);
    }
    let secs = now_secs();
    let id = secs.to_string();
    let mut f = fs::OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(f, "== Lote {id} ({}) — {} — {} archivos ==", format_utc(secs), dir.display(), pairs.len())?;
    for (a, b) in pairs {
        writeln!(f, "{}{ARROW}{}", a.display(), b.display())?;
    }
    writeln!(f)?;
    Ok(id)
}

pub fn log_batch(dir: &Path, pairs: &[(PathBuf, PathBuf)]) -> Result<String> {
    log_batch_to(&log_file(), dir, pairs)
}

/// Último lote anotado que no se haya deshecho.
pub fn last_batch_in(file: &Path) -> Option<Batch> {
    let text = fs::read_to_string(file).ok()?;
    let mut batches: Vec<Batch> = Vec::new();
    let mut undone: HashSet<String> = HashSet::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("== Lote ") {
            let id = rest.split([' ', '(']).next().unwrap_or("").to_string();
            if rest.contains(" DESHECHO ") {
                undone.insert(id);
            } else {
                let when = rest.split('(').nth(1).and_then(|s| s.split(')').next()).unwrap_or("").to_string();
                batches.push(Batch { id, when, pairs: Vec::new() });
            }
        } else if let (Some((a, b)), Some(cur)) = (line.split_once(ARROW), batches.last_mut()) {
            cur.pairs.push((PathBuf::from(a), PathBuf::from(b)));
        }
    }
    batches.into_iter().rev().find(|b| !undone.contains(&b.id) && !b.pairs.is_empty())
}

pub fn last_batch() -> Option<Batch> {
    last_batch_in(&log_file())
}

pub fn mark_undone_in(file: &Path, id: &str) -> Result<()> {
    use std::io::Write;
    let mut f = fs::OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(f, "== Lote {id} DESHECHO ({}) ==\n", format_utc(now_secs()))?;
    Ok(())
}

pub fn mark_undone(id: &str) -> Result<()> {
    mark_undone_in(&log_file(), id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64, dir: &Path, file: &str, artist: &str, title: &str) -> Track {
        Track {
            id,
            path: dir.join(file).to_string_lossy().into_owned(),
            title: title.into(),
            artist: artist.into(),
            album: String::new(),
            duration_ms: 1000,
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pulso-rn-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn sanitizes_names_for_windows() {
        assert_eq!(sanitize("  Hola   mundo. "), "Hola mundo");
        assert_eq!(sanitize("a<b>c|d"), "a-b-c-d");
        assert_eq!(sanitize("AC/DC"), "AC-DC");
        assert_eq!(target_stem("Adele", "Hello?"), Some("Adele - Hello".into()));
        assert_eq!(sanitize("Back: In Black?"), "Back- In Black");
        assert_eq!(target_stem("09", "Tema"), None); // artista inútil
        assert_eq!(target_stem("", "Tema"), None);
        assert_eq!(target_stem("Alguien", " . "), None);
    }

    #[test]
    fn plans_names_and_suffixes_collisions() {
        let d = tmp("plan");
        for f in ["a1.mp3", "a2.mp3", "a3.MP3", "ya.mp3", "Queen - Radio.mp3", "suelto.mp3", "x.mp3"] {
            fs::write(d.join(f), b"x").unwrap();
        }
        // Un archivo del disco que no está en la biblioteca y ocupa un nombre.
        fs::write(d.join("Otro - Tema.mp3"), b"x").unwrap();
        let tracks = vec![
            track(1, &d, "a1.mp3", "Adele", "Hello"),
            track(2, &d, "a2.mp3", "Adele", "Hello"), // mismo nombre → « 002»
            track(3, &d, "a3.MP3", "adele", "hello"), // mismo nombre sin importar mayúsculas → « 003», conserva .MP3
            track(4, &d, "ya.mp3", "Queen", "Radio"), // ya tiene otro nombre; el correcto lo ocupa «Queen - Radio.mp3»
            track(5, &d, "Queen - Radio.mp3", "Queen", "Radio"), // ya correcto
            track(6, &d, "suelto.mp3", "09", "Sin artista"), // artista inútil
            track(7, &d, "x.mp3", "Otro", "Tema"), // el nombre lo ocupa un archivo ajeno
        ];
        let p = plan_folder(&d, &tracks, None);
        let to = |id: i64| p.items.iter().find(|i| i.id == id).map(|i| i.to.file_name().unwrap().to_string_lossy().into_owned());
        assert_eq!(to(1).as_deref(), Some("Adele - Hello.mp3"));
        assert_eq!(to(2).as_deref(), Some("Adele - Hello 002.mp3"));
        assert_eq!(to(3).as_deref(), Some("adele - hello 003.MP3")); // conserva las mayúsculas de sus etiquetas y su extensión
        assert_eq!(to(4).as_deref(), Some("Queen - Radio 002.mp3"));
        assert_eq!(to(7).as_deref(), Some("Otro - Tema 002.mp3"));
        assert_eq!(p.unchanged, 1);
        assert_eq!(p.skipped.len(), 1);
        assert!(p.skipped[0].0.ends_with("suelto.mp3"));
        assert!(p.items.iter().find(|i| i.id == 2).unwrap().suffixed);
        // La canción que suena no se toca.
        let playing = d.join("a1.mp3").to_string_lossy().into_owned();
        let p2 = plan_folder(&d, &tracks, Some(&playing));
        assert!(p2.items.iter().all(|i| i.id != 1));
        assert!(p2.skipped.iter().any(|(path, why)| path == &playing && why.contains("sonando")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn skips_titles_that_are_just_the_file_name_and_subfolders() {
        let d = tmp("skip");
        fs::create_dir_all(d.join("sub")).unwrap();
        fs::write(d.join("Adele - Hello.mp3"), b"x").unwrap();
        fs::write(d.join("sub/z.mp3"), b"x").unwrap();
        let tracks = vec![
            // título = nombre del archivo y contiene al artista → sin etiqueta de título real
            track(1, &d, "Adele - Hello.mp3", "Adele", "Adele - Hello"),
            // en una subcarpeta: no es de esta carpeta
            Track { id: 2, path: d.join("sub/z.mp3").to_string_lossy().into_owned(), title: "Z".into(), artist: "Y".into(), album: String::new(), duration_ms: 1 },
        ];
        let p = plan_folder(&d, &tracks, None);
        assert!(p.items.is_empty());
        assert_eq!(p.skipped.len(), 1);
        assert!(p.skipped[0].1.contains("coincide con el nombre"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn applies_swaps_sidecars_and_never_overwrites() {
        let d = tmp("apply");
        for (f, c) in [("A.mp3", "a"), ("B.mp3", "b"), ("C.mp3", "c"), ("ocupado.mp3", "o")] {
            fs::write(d.join(f), c).unwrap();
        }
        fs::write(d.join("A.lrc"), "[00:01.00] letra").unwrap();
        // Intercambio A↔B, C→D (con su letra), y C2→ocupado (ya existe: no se toca).
        let pairs = vec![
            (d.join("A.mp3"), d.join("B.mp3")),
            (d.join("B.mp3"), d.join("A.mp3")),
            (d.join("C.mp3"), d.join("D.mp3")),
        ];
        let r = apply(&pairs);
        assert_eq!((r.done.len(), r.failed.len()), (3, 0));
        assert_eq!(fs::read_to_string(d.join("B.mp3")).unwrap(), "a"); // lo que era A ahora es B
        assert_eq!(fs::read_to_string(d.join("A.mp3")).unwrap(), "b");
        assert!(d.join("B.lrc").exists() && !d.join("A.lrc").exists()); // la letra viajó con su canción
        // Destino ocupado: falla ese archivo y el original queda intacto.
        let r2 = apply(&[(d.join("D.mp3"), d.join("ocupado.mp3"))]);
        assert_eq!((r2.done.len(), r2.failed.len()), (0, 1));
        assert_eq!(fs::read_to_string(d.join("D.mp3")).unwrap(), "c");
        assert_eq!(fs::read_to_string(d.join("ocupado.mp3")).unwrap(), "o");
        assert!(r2.failed[0].1.contains("ya existe"));
        // No quedan temporales.
        assert!(fs::read_dir(&d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn logs_batches_and_finds_the_last_undoable_one() {
        let d = tmp("log");
        let log = d.join("renombrados.txt");
        assert!(last_batch_in(&log).is_none());
        let p1 = vec![(d.join("a.mp3"), d.join("A - 1.mp3"))];
        let p2 = vec![(d.join("b.mp3"), d.join("B - 2.mp3")), (d.join("c.mp3"), d.join("C - 3.mp3"))];
        let id1 = log_batch_to(&log, &d, &p1).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100)); // identificadores distintos
        let id2 = log_batch_to(&log, &d, &p2).unwrap();
        assert_ne!(id1, id2);
        let last = last_batch_in(&log).unwrap();
        assert_eq!((last.id.as_str(), last.pairs.len()), (id2.as_str(), 2));
        assert_eq!(last.pairs[0], p2[0]);
        // Al deshacer el último, el anterior pasa a ser el último deshacible.
        mark_undone_in(&log, &id2).unwrap();
        assert_eq!(last_batch_in(&log).unwrap().id, id1);
        mark_undone_in(&log, &id1).unwrap();
        assert!(last_batch_in(&log).is_none());
        let _ = fs::remove_dir_all(&d);
    }
}
