//! Biblioteca en SQLite con escaneo incremental (solo relee archivos modificados).
use crate::Result;
use lofty::{
    config::{ParseOptions, WriteOptions},
    prelude::*,
    probe::Probe,
    tag::Tag,
};
use rusqlite::{params, Connection};
use std::{
    collections::{BTreeMap, HashMap},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub const EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "m4a", "aac", "wav", "mp4"];

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ScanStats {
    pub added_or_updated: usize,
    pub unchanged: usize,
    pub removed: usize,
    /// Archivos que no se pudieron leer (los de ahora y los ya conocidos).
    pub failed: usize,
    /// De los anteriores, los que ya habían fallado y no se volvieron a leer (no han cambiado).
    pub failed_known: usize,
    /// Archivos que fallaron por primera vez en este escaneo, con el motivo (para el registro).
    pub failures: Vec<String>,
    /// Lo que tardó el escaneo, y su desglose: recorrer las carpetas y leer etiquetas.
    pub millis: u64,
    pub walk_ms: u64,
    pub read_ms: u64,
}

/// Lee las etiquetas de un archivo (sin tocar la base de datos).
pub fn read_tags(path: &Path) -> Result<Track> {
    // Sin decodificar las carátulas incrustadas: aquí solo hacen falta título, artista, álbum y duración.
    let tagged = Probe::open(path)?.options(ParseOptions::new().read_cover_art(false)).read()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let get = |v: Option<std::borrow::Cow<'_, str>>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    Ok(Track {
        id: 0,
        path: path.to_string_lossy().into_owned(),
        title: tag.and_then(|t| get(t.title())).unwrap_or(stem),
        artist: tag.and_then(|t| get(t.artist())).unwrap_or_default(),
        album: tag.and_then(|t| get(t.album())).unwrap_or_default(),
        duration_ms: tagged.properties().duration().as_millis() as u64,
    })
}

/// Escribe las etiquetas básicas en el archivo (crea la etiqueta si no tenía ninguna).
pub fn write_tags(path: &Path, title: &str, artist: &str, album: &str) -> Result<()> {
    let mut tagged = Probe::open(path)?.read()?;
    if tagged.primary_tag().is_none() {
        let tag_type = tagged.primary_tag_type();
        tagged.insert_tag(Tag::new(tag_type));
    }
    let tag = tagged.primary_tag_mut().ok_or("este formato no admite etiquetas")?;
    let (title, artist, album) = (title.trim(), artist.trim(), album.trim());
    if title.is_empty() { tag.remove_title() } else { tag.set_title(title.to_string()) }
    if artist.is_empty() { tag.remove_artist() } else { tag.set_artist(artist.to_string()) }
    if album.is_empty() { tag.remove_album() } else { tag.set_album(album.to_string()) }
    tagged.save_to_path(path, WriteOptions::default())?;
    Ok(())
}

/// Parámetros de una consulta de canciones.
pub struct TrackQuery<'a> {
    pub text: &'a str,
    /// Prefijo de ruta (con separador final) o vacío.
    pub folder_prefix: &'a str,
    /// Si es `Some`, solo las canciones de esa lista, en el orden de la lista.
    pub playlist: Option<i64>,
    pub sort_col: &'a str,
    pub desc: bool,
    pub group_by_artist: bool,
    pub limit: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistInfo {
    pub id: i64,
    pub name: String,
    pub count: usize,
}

/// Carpeta de la vista en árbol (aplanada, con sangría por `depth`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderNode {
    pub path: String,
    pub name: String,
    pub depth: usize,
    /// Canciones dentro de esta carpeta, incluidas sus subcarpetas.
    pub count: usize,
}

pub struct Library {
    conn: Connection,
}

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS tracks (
                 id          INTEGER PRIMARY KEY,
                 path        TEXT UNIQUE NOT NULL,
                 title       TEXT NOT NULL,
                 artist      TEXT NOT NULL,
                 album       TEXT NOT NULL,
                 duration_ms INTEGER NOT NULL,
                 mtime       INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS playlists (
                 id      INTEGER PRIMARY KEY,
                 name    TEXT NOT NULL,
                 created INTEGER NOT NULL DEFAULT 0
             );
             -- Se enlaza por ruta (no por id): si un disco se desconecta y la biblioteca se
             -- reescanea, la lista conserva sus canciones y vuelven a aparecer al reconectarlo.
             CREATE TABLE IF NOT EXISTS playlist_items (
                 playlist_id INTEGER NOT NULL,
                 position    INTEGER NOT NULL,
                 path        TEXT NOT NULL,
                 PRIMARY KEY (playlist_id, path)
             );
             CREATE INDEX IF NOT EXISTS idx_items_path ON playlist_items(path);
             -- Carpetas de música del usuario (para actualizarlas al abrir y administrarlas)
             CREATE TABLE IF NOT EXISTS roots (path TEXT PRIMARY KEY);
             -- Archivos que no se pudieron leer: no se reintentan hasta que cambien (fecha de modificación)
             -- Archivos en los que no se pudieron guardar etiquetas (se olvidan cuando el archivo cambia)
             CREATE TABLE IF NOT EXISTS writefail (
                 path   TEXT PRIMARY KEY,
                 mtime  INTEGER NOT NULL,
                 reason TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS skipped (
                 path   TEXT PRIMARY KEY,
                 mtime  INTEGER NOT NULL,
                 reason TEXT NOT NULL
             );",
        )?;
        Ok(Self { conn })
    }

    /// Escanea `root` recursivamente. `progress` recibe el nº de archivos revisados.
    /// Solo relee las etiquetas de lo nuevo o modificado. Un archivo que no se puede leer se anota
    /// y no se reintenta mientras no cambie: releerlo en cada escaneo puede costar muchísimo.
    pub fn scan(&mut self, root: &Path, mut progress: impl FnMut(usize)) -> Result<ScanStats> {
        let t0 = std::time::Instant::now();
        // Un disco desconectado no debe vaciar la biblioteca: sin carpeta, no se toca nada.
        if !root.is_dir() {
            return Err(format!("la carpeta no está disponible: {}", root.display()).into());
        }
        let t_walk = std::time::Instant::now();
        let files = collect_audio_files(root);
        let walk_ms = t_walk.elapsed().as_millis() as u64;

        // Lo que ya se conoce de esta carpeta, en una consulta cada cosa (prefijo exacto con separador:
        // «D:\Música» no debe alcanzar a «D:\Música Vieja»). Lo que no aparezca en el disco sobra.
        let prefix = with_separator(&root.to_string_lossy());
        let mut stale: HashMap<String, i64> = {
            let mut q = self.conn.prepare("SELECT path, mtime FROM tracks WHERE substr(path, 1, length(?1)) = ?1")?;
            let rows = q.query_map([&prefix], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            rows.filter_map(|r| r.ok()).collect()
        };
        let mut skipped: HashMap<String, i64> = {
            let mut q = self.conn.prepare("SELECT path, mtime FROM skipped WHERE substr(path, 1, length(?1)) = ?1")?;
            let rows = q.query_map([&prefix], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            rows.filter_map(|r| r.ok()).collect()
        };

        let mut stats = ScanStats { walk_ms, ..Default::default() };
        let mut read_time = std::time::Duration::ZERO;
        let tx = self.conn.transaction()?;
        {
            let mut upsert = tx.prepare(
                "INSERT INTO tracks (path, title, artist, album, duration_ms, mtime)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(path) DO UPDATE SET title=?2, artist=?3, album=?4,
                     duration_ms=?5, mtime=?6",
            )?;
            let mut mark_bad = tx.prepare(
                "INSERT INTO skipped (path, mtime, reason) VALUES (?1, ?2, ?3)
                 ON CONFLICT(path) DO UPDATE SET mtime=?2, reason=?3",
            )?;
            for (i, (file, mtime)) in files.iter().enumerate() {
                let path_s = file.to_string_lossy().into_owned();
                if stale.remove(&path_s) == Some(*mtime) {
                    stats.unchanged += 1;
                } else if skipped.remove(&path_s) == Some(*mtime) {
                    // Ya falló antes y no ha cambiado: no se vuelve a leer.
                    stats.failed += 1;
                    stats.failed_known += 1;
                } else {
                    let t = std::time::Instant::now();
                    let res = read_tags(file);
                    read_time += t.elapsed();
                    match res {
                        Ok(t) => {
                            upsert.execute(params![
                                path_s, t.title, t.artist, t.album, t.duration_ms as i64, mtime
                            ])?;
                            stats.added_or_updated += 1;
                            // Si antes estaba anotado como ilegible y ahora se leyó, deja de estarlo.
                            tx.execute("DELETE FROM skipped WHERE path = ?1", [&path_s])?;
                        }
                        Err(e) => {
                            stats.failed += 1;
                            let reason = failure_reason(file, &crate::errors::es_tags(&e.to_string()));
                            mark_bad.execute(params![path_s, mtime, reason])?;
                            // Se guardan todos (hasta un tope de seguridad) para registrarlos completos.
                            if stats.failures.len() < 2000 {
                                stats.failures.push(format!("{}: {reason}", file.display()));
                            }
                        }
                    }
                }
                progress(i + 1);
            }
        }
        for gone in stale.keys() {
            tx.execute("DELETE FROM tracks WHERE path = ?1", [gone])?;
            stats.removed += 1;
        }
        // Fallos de escritura de archivos que cambiaron o ya no existen: se olvidan.
        {
            let mut q = tx.prepare("SELECT path, mtime FROM writefail WHERE substr(path, 1, length(?1)) = ?1")?;
            let rows: Vec<(String, i64)> =
                q.query_map([&prefix], |r| Ok((r.get(0)?, r.get(1)?)))?.filter_map(|r| r.ok()).collect();
            drop(q);
            if !rows.is_empty() {
                let present: HashMap<String, i64> =
                    files.iter().map(|(p, m)| (p.to_string_lossy().into_owned(), *m)).collect();
                for (p, m) in rows {
                    if present.get(&p) != Some(&m) {
                        tx.execute("DELETE FROM writefail WHERE path = ?1", [&p])?;
                    }
                }
            }
        }
        // Archivos anotados como ilegibles que ya no existen.
        for gone in skipped.keys() {
            tx.execute("DELETE FROM skipped WHERE path = ?1", [gone])?;
        }
        tx.commit()?;
        stats.read_ms = read_time.as_millis() as u64;
        stats.millis = t0.elapsed().as_millis() as u64;
        Ok(stats)
    }

    /// Cuántos archivos están anotados como ilegibles, y los primeros con su motivo.
    pub fn skipped_files(&self, limit: usize) -> Result<(usize, Vec<(String, String)>)> {
        let count: i64 = self.conn.query_row("SELECT COUNT(*) FROM skipped", [], |r| r.get(0))?;
        let mut q = self.conn.prepare("SELECT path, reason FROM skipped ORDER BY path COLLATE NOCASE LIMIT ?1")?;
        let rows = q.query_map([limit as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok((count as usize, rows.filter_map(|r| r.ok()).collect()))
    }

    /// Busca en título, artista y álbum. Cadena vacía = toda la biblioteca.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Track>> {
        self.search_in(query, "", limit)
    }

    /// Igual que `search`, limitado a una carpeta (y sus subcarpetas).
    /// `folder_prefix` debe terminar en el separador de rutas; vacío = sin límite.
    pub fn search_in(&self, query: &str, folder_prefix: &str, limit: usize) -> Result<Vec<Track>> {
        self.search_sorted(query, folder_prefix, "", false, false, limit)
    }

    /// Búsqueda con orden. `sort_col`: "title", "artist", "album", "duration" o "" (orden de
    /// carpeta). Con `group_by_artist` las pistas salen agrupadas por artista.
    pub fn search_sorted(
        &self,
        query: &str,
        folder_prefix: &str,
        sort_col: &str,
        desc: bool,
        group_by_artist: bool,
        limit: usize,
    ) -> Result<Vec<Track>> {
        self.query_tracks(&TrackQuery {
            text: query,
            folder_prefix,
            playlist: None,
            sort_col,
            desc,
            group_by_artist,
            limit,
        })
    }

    /// Consulta general: texto, carpeta o lista, orden y agrupación.
    /// Dentro de una lista, sin orden elegido, las pistas salen en el orden de la lista.
    pub fn query_tracks(&self, q: &TrackQuery) -> Result<Vec<Track>> {
        use rusqlite::types::Value;
        // Lista cerrada: el nombre de columna nunca viene del usuario tal cual.
        let default_col = if q.playlist.is_some() { "p.position" } else { "t.path COLLATE NOCASE" };
        let col = match q.sort_col {
            "title" => "t.title COLLATE NOCASE",
            "artist" => "t.artist COLLATE NOCASE",
            "album" => "t.album COLLATE NOCASE",
            "duration" => "t.duration_ms",
            _ => default_col,
        };
        let dir = if q.desc { "DESC" } else { "ASC" };
        let order = if q.group_by_artist {
            format!("t.artist COLLATE NOCASE ASC, {col} {dir}, t.path COLLATE NOCASE")
        } else {
            format!("{col} {dir}, t.path COLLATE NOCASE")
        };
        let mut params: Vec<Value> = vec![
            Value::Text(format!("%{}%", q.text.trim())),
            Value::Integer(q.limit as i64),
            Value::Text(q.folder_prefix.to_string()),
        ];
        let join = match q.playlist {
            Some(id) => {
                params.push(Value::Integer(id));
                "JOIN playlist_items p ON p.path = t.path AND p.playlist_id = ?4"
            }
            None => "",
        };
        let sql = format!(
            "SELECT t.id, t.path, t.title, t.artist, t.album, t.duration_ms FROM tracks t {join}
             WHERE (t.title LIKE ?1 OR t.artist LIKE ?1 OR t.album LIKE ?1)
               AND (?3 = '' OR substr(t.path, 1, length(?3)) = ?3)
             ORDER BY {order}
             LIMIT ?2"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params), |r| {
            Ok(Track {
                id: r.get(0)?,
                path: r.get(1)?,
                title: r.get(2)?,
                artist: r.get(3)?,
                album: r.get(4)?,
                duration_ms: r.get::<_, i64>(5)? as u64,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ---------------- Carpetas de música ----------------

    pub fn add_root(&self, path: &str) -> Result<()> {
        let p = path.trim_end_matches(std::path::MAIN_SEPARATOR);
        self.conn.execute("INSERT OR IGNORE INTO roots (path) VALUES (?1)", [p])?;
        Ok(())
    }

    pub fn roots(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT path FROM roots ORDER BY path COLLATE NOCASE")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Quita la carpeta de la biblioteca y sus canciones de la base de datos (los archivos no se
    /// tocan, y las listas conservan sus rutas). Devuelve cuántas canciones salieron.
    pub fn remove_root(&mut self, path: &str) -> Result<usize> {
        let base = path.trim_end_matches(std::path::MAIN_SEPARATOR);
        let prefix = with_separator(base);
        let tx = self.conn.transaction()?;
        let n = tx.execute("DELETE FROM tracks WHERE substr(path, 1, length(?1)) = ?1", [&prefix])?;
        tx.execute("DELETE FROM skipped WHERE substr(path, 1, length(?1)) = ?1", [&prefix])?;
        tx.execute("DELETE FROM writefail WHERE substr(path, 1, length(?1)) = ?1", [&prefix])?;
        tx.execute("DELETE FROM roots WHERE path = ?1", [base])?;
        tx.commit()?;
        Ok(n)
    }

    /// Bibliotecas creadas con versiones anteriores no recordaban sus carpetas: si hay
    /// canciones pero ninguna carpeta, se deduce la carpeta común a todas.
    pub fn ensure_roots(&self) -> Result<()> {
        if !self.roots()?.is_empty() {
            return Ok(());
        }
        let mut stmt = self.conn.prepare("SELECT path FROM tracks")?;
        let paths: Vec<String> = stmt.query_map([], |r| r.get(0))?.filter_map(|r| r.ok()).collect();
        let dirs: Vec<PathBuf> = paths.iter().filter_map(|p| Path::new(p).parent().map(Path::to_path_buf)).collect();
        let Some(first) = dirs.first() else { return Ok(()) };
        let comps = |d: &PathBuf| -> Vec<OsString> { d.components().map(|c| c.as_os_str().to_owned()).collect() };
        let mut common = comps(first);
        for d in &dirs[1..] {
            let c = comps(d);
            let n = common.iter().zip(&c).take_while(|(a, b)| a == b).count();
            common.truncate(n);
        }
        // Solo con una carpeta real en común (no la raíz de un disco, ni nada).
        if common.len() >= 2 {
            let root: PathBuf = common.iter().collect();
            self.add_root(&root.to_string_lossy())?;
        }
        Ok(())
    }

    // ---------------- Listas de reproducción ----------------

    pub fn create_playlist(&self, name: &str) -> Result<i64> {
        let name = name.trim();
        if name.is_empty() {
            return Err("el nombre de la lista no puede estar vacío".into());
        }
        let now = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.conn.execute("INSERT INTO playlists (name, created) VALUES (?1, ?2)", params![name, now])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err("el nombre de la lista no puede estar vacío".into());
        }
        self.conn.execute("UPDATE playlists SET name = ?2 WHERE id = ?1", params![id, name])?;
        Ok(())
    }

    /// Borra la lista (no las canciones).
    pub fn delete_playlist(&mut self, id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM playlist_items WHERE playlist_id = ?1", [id])?;
        tx.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Listas con su número de canciones disponibles ahora en la biblioteca.
    pub fn playlists(&self) -> Result<Vec<PlaylistInfo>> {
        let mut stmt = self.conn.prepare(
            "SELECT l.id, l.name,
                    (SELECT COUNT(*) FROM playlist_items i JOIN tracks t ON t.path = i.path
                      WHERE i.playlist_id = l.id)
             FROM playlists l ORDER BY l.name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(PlaylistInfo { id: r.get(0)?, name: r.get(1)?, count: r.get::<_, i64>(2)? as usize })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Añade canciones al final de la lista, sin repetir las que ya están. Devuelve cuántas añadió.
    pub fn add_to_playlist(&mut self, id: i64, paths: &[String]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut next: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position), 0) FROM playlist_items WHERE playlist_id = ?1",
            [id],
            |r| r.get(0),
        )?;
        let mut added = 0;
        {
            let mut ins = tx.prepare(
                "INSERT OR IGNORE INTO playlist_items (playlist_id, position, path) VALUES (?1, ?2, ?3)",
            )?;
            for p in paths {
                if ins.execute(params![id, next + 1, p])? > 0 {
                    next += 1;
                    added += 1;
                }
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn remove_from_playlist(&self, id: i64, path: &str) -> Result<()> {
        self.conn.execute("DELETE FROM playlist_items WHERE playlist_id = ?1 AND path = ?2", params![id, path])?;
        Ok(())
    }

    /// Escribe título, artista y álbum en el archivo y actualiza la biblioteca.
    /// Un campo vacío se borra de la etiqueta (el título vacío vuelve al nombre del archivo).
    pub fn apply_tags(&self, id: i64, path: &Path, title: &str, artist: &str, album: &str) -> Result<()> {
        write_tags(path, title, artist, album)?;
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let title = if title.trim().is_empty() { stem } else { title.trim().to_string() };
        let mtime = fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.conn.execute(
            "UPDATE tracks SET title = ?2, artist = ?3, album = ?4, mtime = ?5 WHERE id = ?1",
            params![id, title, artist.trim(), album.trim(), mtime],
        )?;
        self.conn.execute("DELETE FROM writefail WHERE path = ?1", [path.to_string_lossy().as_ref()])?;
        Ok(())
    }

    /// Busca una canción de la biblioteca por su ruta (sin distinguir mayúsculas, como Windows).
    pub fn find_by_path(&self, path: &str) -> Result<Option<Track>> {
        let mut q = self.conn.prepare(
            "SELECT id, path, title, artist, album, duration_ms FROM tracks WHERE path = ?1 COLLATE NOCASE LIMIT 1",
        )?;
        let mut rows = q.query_map([path], |r| {
            Ok(Track {
                id: r.get(0)?,
                path: r.get(1)?,
                title: r.get(2)?,
                artist: r.get(3)?,
                album: r.get(4)?,
                duration_ms: r.get::<_, i64>(5)? as u64,
            })
        })?;
        Ok(rows.next().transpose()?)
    }

    /// Tras renombrar archivos: actualiza sus rutas en la biblioteca, las listas y las notas de problemas,
    /// para que no se pierdan ni haga falta volver a leer sus etiquetas.
    pub fn apply_renames(&mut self, pairs: &[(String, String)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (old, new) in pairs {
            for table in ["tracks", "playlist_items", "skipped", "writefail"] {
                tx.execute(&format!("UPDATE OR IGNORE {table} SET path = ?2 WHERE path = ?1"), [old, new])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Anota que no se pudieron guardar etiquetas en este archivo (queda en la lista de problemas).
    pub fn mark_write_failure(&self, path: &Path, reason: &str) -> Result<()> {
        let mtime = fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.conn.execute(
            "INSERT INTO writefail (path, mtime, reason) VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET mtime = ?2, reason = ?3",
            params![path.to_string_lossy().as_ref(), mtime, reason],
        )?;
        Ok(())
    }

    /// Archivos en los que no se pueden guardar etiquetas: (total, los primeros con su motivo).
    pub fn write_failures(&self, limit: usize) -> Result<(usize, Vec<(String, String)>)> {
        let count: i64 = self.conn.query_row("SELECT COUNT(*) FROM writefail", [], |r| r.get(0))?;
        let mut q = self.conn.prepare("SELECT path, reason FROM writefail ORDER BY path COLLATE NOCASE LIMIT ?1")?;
        let rows = q.query_map([limit as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok((count as usize, rows.filter_map(|r| r.ok()).collect()))
    }

    /// Árbol de carpetas de la biblioteca, aplanado y ordenado. Empieza debajo de la
    /// carpeta común a todas las canciones (no se muestran niveles vacíos de arriba).
    pub fn folder_tree(&self) -> Result<Vec<FolderNode>> {
        let mut stmt = self.conn.prepare("SELECT path FROM tracks")?;
        let paths: Vec<String> = stmt.query_map([], |r| r.get(0))?.filter_map(|r| r.ok()).collect();

        let mut direct: BTreeMap<PathBuf, usize> = BTreeMap::new();
        for p in &paths {
            if let Some(dir) = Path::new(p).parent() {
                *direct.entry(dir.to_path_buf()).or_default() += 1;
            }
        }
        let comps: Vec<Vec<OsString>> = direct
            .keys()
            .map(|d| d.components().map(|c| c.as_os_str().to_owned()).collect())
            .collect();
        let Some(first) = comps.first() else { return Ok(vec![]) };
        let mut common = first.clone();
        for c in &comps[1..] {
            let n = common.iter().zip(c).take_while(|(a, b)| a == b).count();
            common.truncate(n);
        }
        let base = common.len();

        let mut counts: BTreeMap<PathBuf, usize> = BTreeMap::new();
        for (dir, n) in &direct {
            for anc in dir.ancestors() {
                if anc.components().count() <= base {
                    break;
                }
                *counts.entry(anc.to_path_buf()).or_default() += n;
            }
        }
        let mut nodes: Vec<(Vec<String>, FolderNode)> = counts
            .into_iter()
            .map(|(p, count)| {
                let key: Vec<String> =
                    p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.to_string_lossy().into_owned());
                let depth = key.len() - base - 1;
                (key, FolderNode { path: p.to_string_lossy().into_owned(), name, depth, count })
            })
            .collect();
        nodes.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(nodes.into_iter().map(|(_, n)| n).collect())
    }

    pub fn count(&self) -> Result<usize> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get::<_, i64>(0))? as usize)
    }
}

/// Qué formato parece tener un archivo según sus primeros bytes.
pub fn sniff_format(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"ID3") {
        return Some("MP3 (con etiqueta ID3)");
    }
    if head.len() >= 8 && &head[4..8] == b"ftyp" {
        return Some("M4A/MP4");
    }
    if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WAVE" {
        return Some("WAV");
    }
    if head.starts_with(b"fLaC") {
        return Some("FLAC");
    }
    if head.starts_with(b"OggS") {
        return Some("OGG");
    }
    if head.len() >= 2 && head[0] == 0xFF && head[1] & 0xF0 == 0xF0 && (head[1] >> 1) & 3 == 0 {
        return Some("AAC (ADTS)");
    }
    if head.len() >= 2 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0 {
        return Some("MP3");
    }
    None
}

fn read_head(path: &Path) -> Vec<u8> {
    use std::io::Read;
    let mut buf = vec![0u8; 16];
    match fs::File::open(path).and_then(|mut f| f.read(&mut buf)) {
        Ok(n) => {
            buf.truncate(n);
            buf
        }
        Err(_) => Vec::new(),
    }
}

/// Extensión que le corresponde a un formato detectado por `sniff_format`.
pub fn extension_for(format: &str) -> Option<&'static str> {
    match format {
        "M4A/MP4" => Some("m4a"),
        "FLAC" => Some("flac"),
        "OGG" => Some("ogg"),
        "WAV" => Some("wav"),
        "AAC (ADTS)" => Some("aac"),
        f if f.starts_with("MP3") => Some("mp3"),
        _ => None,
    }
}

/// Formato del audio que hay tras las etiquetas ID3 del principio (o desde el principio si no hay).
/// Sirve para descubrir, por ejemplo, un M4A guardado como «.mp3» aunque empiece con una etiqueta ID3.
pub fn sniff_after_id3(path: &Path) -> Option<&'static str> {
    use std::io::Read;
    let mut buf = vec![0u8; 128 * 1024];
    let n = fs::File::open(path).and_then(|mut f| f.read(&mut buf)).ok()?;
    let buf = &buf[..n];
    let mut pos = 0usize;
    while pos + 10 <= buf.len() && &buf[pos..pos + 3] == b"ID3" {
        let size = buf[pos + 6..pos + 10].iter().fold(0usize, |a, b| (a << 7) | (*b & 0x7F) as usize);
        let footer = if buf[pos + 5] & 0x10 != 0 { 10 } else { 0 };
        pos += 10 + size + footer;
    }
    if pos >= buf.len() {
        return None;
    }
    sniff_format(&buf[pos..buf.len().min(pos + 16)])
}

/// Descripción para el registro: extensión, formato aparente y primeros bytes.
pub fn describe_head(path: &Path) -> String {
    let head = read_head(path);
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let hex: Vec<String> = head.iter().map(|b| format!("{b:02X}")).collect();
    format!(
        "extensión .{ext}, parece {}, tras la etiqueta ID3 hay {}, primeros bytes: {}",
        sniff_format(&head).unwrap_or("desconocido"),
        sniff_after_id3(path).unwrap_or("algo desconocido"),
        hex.join(" ")
    )
}

/// Cuánto relleno tolera la biblioteca de etiquetas entre la etiqueta ID3 y el primer fragmento de audio.
pub const MAX_JUNK_BYTES: usize = 1024;

/// Disposición del principio de un MP3: etiquetas ID3 y relleno hasta el primer fragmento de audio.
#[derive(Debug, PartialEq, Eq)]
pub struct Mp3Layout {
    /// Bytes que ocupan las etiquetas ID3 del principio (si hay varias seguidas, todas).
    pub tag_size: usize,
    /// Bytes de relleno o basura entre la última etiqueta y el primer fragmento de audio válido.
    pub junk_bytes: usize,
}

/// Longitud de un fragmento MPEG de audio si su cabecera es válida (4 bytes).
fn mpeg_frame_len(h: &[u8]) -> Option<usize> {
    if h.len() < 4 || h[0] != 0xFF || h[1] & 0xE0 != 0xE0 {
        return None;
    }
    let version = (h[1] >> 3) & 3; // 0 = MPEG 2.5, 2 = MPEG 2, 3 = MPEG 1, 1 = reservado
    let layer = (h[1] >> 1) & 3; // 1 = III, 2 = II, 3 = I, 0 = reservado
    let (br_idx, sr_idx, pad) = ((h[2] >> 4) as usize, ((h[2] >> 2) & 3) as usize, ((h[2] >> 1) & 1) as usize);
    if version == 1 || layer == 0 || br_idx == 0 || br_idx == 15 || sr_idx == 3 {
        return None;
    }
    const V1_L1: [usize; 15] = [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448];
    const V1_L2: [usize; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384];
    const V1_L3: [usize; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const V2_L1: [usize; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256];
    const V2_L23: [usize; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let kbps = match (version, layer) {
        (3, 3) => V1_L1[br_idx],
        (3, 2) => V1_L2[br_idx],
        (3, _) => V1_L3[br_idx],
        (_, 3) => V2_L1[br_idx],
        _ => V2_L23[br_idx],
    };
    let rate = match version {
        3 => [44100, 48000, 32000][sr_idx],
        2 => [22050, 24000, 16000][sr_idx],
        _ => [11025, 12000, 8000][sr_idx],
    };
    let bitrate = kbps * 1000;
    Some(match (layer, version) {
        (3, _) => (12 * bitrate / rate + pad) * 4,
        (1, 3) | (2, _) => 144 * bitrate / rate + pad,
        _ => 72 * bitrate / rate + pad, // capa III de MPEG 2 / 2.5
    })
}

/// Analiza el principio de un MP3 con etiqueta ID3: tamaño de las etiquetas y relleno hasta el audio.
/// Lee solo los primeros 128 KB. `None` si no empieza con ID3 o no se encuentra audio MP3 válido.
pub fn analyze_mp3_head(path: &Path) -> Option<Mp3Layout> {
    use std::io::Read;
    let mut buf = vec![0u8; 128 * 1024];
    let n = fs::File::open(path).and_then(|mut f| f.read(&mut buf)).ok()?;
    let buf = &buf[..n];
    let mut pos = 0usize;
    // Etiquetas ID3 (puede haber varias seguidas, algo habitual en archivos retocados muchas veces).
    while pos + 10 <= buf.len() && &buf[pos..pos + 3] == b"ID3" {
        let size = buf[pos + 6..pos + 10].iter().fold(0usize, |a, b| (a << 7) | (*b & 0x7F) as usize);
        let footer = if buf[pos + 5] & 0x10 != 0 { 10 } else { 0 };
        pos += 10 + size + footer;
    }
    if pos == 0 {
        return None;
    }
    // Primer fragmento válido, confirmado por otro fragmento válido justo a continuación.
    let mut i = pos;
    while i + 4 <= buf.len() {
        if let Some(len) = mpeg_frame_len(&buf[i..]) {
            let j = i + len;
            if j + 4 <= buf.len() && mpeg_frame_len(&buf[j..]).is_some() {
                return Some(Mp3Layout { tag_size: pos, junk_bytes: i - pos });
            }
        }
        i += 1;
    }
    None
}

/// ¿El formato visto por dentro corresponde a la extensión? `None` si no se conoce esa extensión.
fn format_matches_extension(seen: &str, ext: &str) -> Option<bool> {
    let expected = match ext {
        "mp3" => "MP3",
        "wav" => "WAV",
        "flac" => "FLAC",
        "ogg" => "OGG",
        "m4a" | "mp4" => "M4A/MP4",
        "aac" => "AAC",
        _ => return None,
    };
    Some(seen.starts_with(expected))
}

/// Causa, en castellano, de que no se puedan escribir etiquetas en un archivo.
pub fn save_failure_reason(path: &Path, err: &str) -> String {
    let unsupported = err.contains("does not support it");
    if !err.contains("No format could be determined") && !unsupported {
        return crate::errors::es_tags(err);
    }
    let head = read_head(path);
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if unsupported {
        // La etiqueta ID3 no se puede escribir en M4A/MP4 ni OGG/Opus: casi siempre es un archivo con la extensión equivocada.
        return match sniff_after_id3(path) {
            Some(f) if format_matches_extension(f, &ext) == Some(false) => format!(
                "el archivo se llama «.{ext}» pero su audio es {f}, un formato que no admite este tipo de etiqueta"
            ),
            _ => format!("el archivo es «.{ext}», pero su contenido es de un formato que no admite este tipo de etiqueta"),
        };
    }
    match sniff_format(&head) {
        // El contenido es de otro formato que el que dice la extensión.
        Some(f) if format_matches_extension(f, &ext) == Some(false) => {
            format!("el archivo se llama «.{ext}» pero por dentro parece ser {f}")
        }
        // El contenido sí corresponde a la extensión: se mide qué hay entre la etiqueta y el audio.
        Some(f) if f.starts_with("MP3") => match analyze_mp3_head(path) {
            Some(l) if l.junk_bytes > MAX_JUNK_BYTES => format!(
                "el archivo es «.{ext}» y tiene una etiqueta de {} bytes seguida de {} bytes de relleno antes del audio (Pulso tolera hasta {MAX_JUNK_BYTES})",
                l.tag_size, l.junk_bytes
            ),
            Some(l) if l.junk_bytes > 0 => format!(
                "el archivo es «.{ext}» y tiene {} bytes de relleno entre la etiqueta y el audio, y su estructura no es válida",
                l.junk_bytes
            ),
            None => format!("el archivo es «.{ext}» y empieza con una etiqueta, pero no se encuentra audio MP3 válido detrás (¿incompleto o de otro formato?)"),
            _ => format!("el archivo es «.{ext}» y empieza como un {f}, pero su etiqueta o su cabecera están dañadas"),
        },
        Some(f) => format!("el archivo es «.{ext}» y empieza como un {f}, pero su etiqueta o su cabecera están dañadas"),
        None if !head.is_empty() && head.iter().all(|b| *b == 0) => "el archivo empieza con relleno vacío".to_string(),
        None => "su contenido no se reconoce".to_string(),
    }
}

/// Mensaje comprensible cuando no se pueden escribir etiquetas en un archivo.
pub fn explain_save_error(path: &Path, err: &str) -> String {
    let reason = save_failure_reason(path, err);
    if !(err.contains("No format could be determined") || err.contains("does not support it")) {
        return format!("No se pudo guardar: {reason}");
    }
    let real_ext = sniff_after_id3(path).and_then(extension_for);
    let current = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let advice = if reason.contains("bytes de relleno") {
        "Solución: recorta ese relleno con otro programa (por ejemplo ffmpeg; ver Ayuda → Solución de problemas) y vuelve a editarlas aquí.".to_string()
    } else if let Some(ext) = real_ext.filter(|e| *e != current && reason.contains("su audio es")) {
        format!("Solución: cámbiale la extensión a «.{ext}» (la de su formato real) y vuelve a editarlo.")
    } else {
        "Solución: quítale las etiquetas con otro programa y vuelve a editarlas aquí.".to_string()
    };
    format!(
        "No se pudieron guardar las etiquetas: {reason}. Se puede reproducir, pero no se pueden escribir etiquetas en él. {advice}"
    )
}

/// Motivo de un fallo de lectura. Si el contenido no corresponde a la extensión (un M4A guardado como
/// «.mp3», por ejemplo), lo dice: es la causa más frecuente y el mensaje de la biblioteca no la explica.
pub fn failure_reason(path: &Path, err: &str) -> String {
    let head = read_head(path);
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let expected = match ext.as_str() {
        "mp3" => Some("MP3"),
        "wav" => Some("WAV"),
        "flac" => Some("FLAC"),
        "ogg" => Some("OGG"),
        "m4a" | "mp4" => Some("M4A/MP4"),
        "aac" => Some("AAC"),
        _ => None,
    };
    match (sniff_format(&head), expected) {
        (Some(seen), Some(exp)) if !seen.starts_with(exp) => {
            format!("el contenido parece ser {seen} pero la extensión es .{ext} ({err})")
        }
        (None, _) if !head.is_empty() && head.iter().all(|b| *b == 0) => {
            format!("el archivo empieza con relleno vacío ({err})")
        }
        _ => err.to_string(),
    }
}

/// Ruta con el separador final (una sola vez).
fn with_separator(p: &str) -> String {
    format!("{}{}", p.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR)
}

/// Archivos de audio bajo `root`, con su fecha de modificación (segundos).
/// Se usa `DirEntry::metadata`: en Windows sale del propio listado de la carpeta, sin una consulta
/// extra al disco por cada archivo, lo que acelera mucho los escaneos en discos duros.
fn collect_audio_files(root: &Path) -> Vec<(PathBuf, i64)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                stack.push(entry.path());
                continue;
            }
            let p = entry.path();
            let is_audio = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
                .unwrap_or(false);
            if is_audio {
                let mtime = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                out.push((p, mtime));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WAV mono de 8 kHz, 8 bits, `secs` segundos de silencio.
    fn silent_wav(secs: u32) -> Vec<u8> {
        let data_len = 8000 * secs;
        let mut v = Vec::new();
        v.extend(b"RIFF");
        v.extend((36 + data_len).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        v.extend(1u16.to_le_bytes()); // PCM
        v.extend(1u16.to_le_bytes()); // mono
        v.extend(8000u32.to_le_bytes());
        v.extend(8000u32.to_le_bytes());
        v.extend(1u16.to_le_bytes());
        v.extend(8u16.to_le_bytes());
        v.extend(b"data");
        v.extend(data_len.to_le_bytes());
        v.extend(std::iter::repeat(128u8).take(data_len as usize));
        v
    }

    #[test]
    fn scan_is_incremental() {
        let dir = std::env::temp_dir().join(format!("pulso-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("sub/tono.wav"), silent_wav(2)).unwrap();
        fs::write(dir.join("notas.txt"), b"no es audio").unwrap();

        let mut lib = Library::open_in_memory().unwrap();
        let s1 = lib.scan(&dir, |_| {}).unwrap();
        assert_eq!((s1.added_or_updated, s1.unchanged, s1.removed), (1, 0, 0));

        let tracks = lib.search("", 100).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "tono");
        assert!((1900..=2100).contains(&tracks[0].duration_ms), "{}", tracks[0].duration_ms);

        let s2 = lib.scan(&dir, |_| {}).unwrap();
        assert_eq!((s2.added_or_updated, s2.unchanged), (0, 1));
        assert_eq!(lib.search("ton", 10).unwrap().len(), 1);
        assert_eq!(lib.search("zzz", 10).unwrap().len(), 0);

        fs::remove_file(dir.join("sub/tono.wav")).unwrap();
        let s3 = lib.scan(&dir, |_| {}).unwrap();
        assert_eq!(s3.removed, 1);
        assert_eq!(lib.count().unwrap(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_tree_and_filter() {
        let lib = Library::open_in_memory().unwrap();
        // Rutas con el separador propio de cada sistema (en Windows, "\\").
        let native = |s: &str| {
            s.split('/')
                .filter(|x| !x.is_empty())
                .fold(PathBuf::from(std::path::MAIN_SEPARATOR_STR), |acc, x| acc.join(x))
                .to_string_lossy()
                .into_owned()
        };
        for (i, p) in ["/m/rock/a/1.mp3", "/m/rock/b/2.mp3", "/m/pop/3.mp3"].iter().enumerate() {
            lib.conn
                .execute(
                    "INSERT INTO tracks (path,title,artist,album,duration_ms,mtime) VALUES (?1,?2,'','',1000,0)",
                    params![native(p), format!("t{i}")],
                )
                .unwrap();
        }
        let tree = lib.folder_tree().unwrap();
        let view: Vec<(&str, usize, usize)> = tree.iter().map(|n| (n.name.as_str(), n.depth, n.count)).collect();
        assert_eq!(view, vec![("pop", 0, 1), ("rock", 0, 2), ("a", 1, 1), ("b", 1, 1)]);

        let sep = std::path::MAIN_SEPARATOR;
        let rock = tree.iter().find(|n| n.name == "rock").unwrap();
        let under_rock = lib.search_in("", &format!("{}{sep}", rock.path), 100).unwrap();
        assert_eq!(under_rock.len(), 2);
        assert_eq!(lib.search_in("t2", "", 100).unwrap().len(), 1);
    }

    #[test]
    fn sorts_groups_and_edits_tags() {
        let dir = std::env::temp_dir().join(format!("pulso-tags-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for n in ["b.wav", "a.wav", "c.wav"] {
            fs::write(dir.join(n), silent_wav(1)).unwrap();
        }
        let mut lib = Library::open_in_memory().unwrap();
        lib.scan(&dir, |_| {}).unwrap();

        let titles = |v: Vec<Track>| v.into_iter().map(|t| t.title).collect::<Vec<_>>();
        assert_eq!(titles(lib.search_sorted("", "", "title", false, false, 10).unwrap()), ["a", "b", "c"]);
        assert_eq!(titles(lib.search_sorted("", "", "title", true, false, 10).unwrap()), ["c", "b", "a"]);

        let a = lib.search("a", 10).unwrap().into_iter().find(|t| t.title == "a").unwrap();
        lib.apply_tags(a.id, Path::new(&a.path), "Mi canción", "Zeta", "Mi álbum").unwrap();
        let again = lib.search("Mi canción", 10).unwrap();
        assert_eq!((again[0].artist.as_str(), again[0].album.as_str()), ("Zeta", "Mi álbum"));
        let from_file = read_tags(Path::new(&a.path)).unwrap();
        assert_eq!((from_file.title.as_str(), from_file.artist.as_str()), ("Mi canción", "Zeta"));

        // Agrupado por artista: los sin artista primero, "Zeta" al final.
        let g = lib.search_sorted("", "", "", false, true, 10).unwrap();
        assert_eq!(g.last().unwrap().artist, "Zeta");
        // Tras editar, un nuevo escaneo no debe tratarlo como cambiado.
        assert_eq!(lib.scan(&dir, |_| {}).unwrap().unchanged, 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn playlists_lifecycle() {
        let mut lib = Library::open_in_memory().unwrap();
        for (i, p) in ["/m/a.mp3", "/m/b.mp3", "/m/c.mp3"].iter().enumerate() {
            lib.conn
                .execute(
                    "INSERT INTO tracks (path,title,artist,album,duration_ms,mtime) VALUES (?1,?2,'','',1000,0)",
                    params![p, format!("t{}", 3 - i)], // títulos t3, t2, t1: orden alfabético inverso al de ruta
                )
                .unwrap();
        }
        let id = lib.create_playlist("  Mis favoritas ").unwrap();
        assert!(lib.create_playlist("   ").is_err());

        // Se añade en este orden: c, a. Un duplicado y una ruta inexistente no cuentan como canciones.
        let added = lib.add_to_playlist(id, &["/m/c.mp3".into(), "/m/a.mp3".into(), "/m/c.mp3".into()]).unwrap();
        assert_eq!(added, 2);
        lib.add_to_playlist(id, &["/m/falta.mp3".into()]).unwrap();
        assert_eq!(lib.playlists().unwrap(), vec![PlaylistInfo { id, name: "Mis favoritas".into(), count: 2 }]);

        let q = |sort: &'static str| TrackQuery { text: "", folder_prefix: "", playlist: Some(id), sort_col: sort, desc: false, group_by_artist: false, limit: 10 };
        let paths = |v: Vec<Track>| v.into_iter().map(|t| t.path).collect::<Vec<_>>();
        assert_eq!(paths(lib.query_tracks(&q("")).unwrap()), ["/m/c.mp3", "/m/a.mp3"]); // orden de la lista
        assert_eq!(paths(lib.query_tracks(&q("title")).unwrap()), ["/m/c.mp3", "/m/a.mp3"]); // t1 (c), t3 (a)

        lib.remove_from_playlist(id, "/m/c.mp3").unwrap();
        assert_eq!(lib.playlists().unwrap()[0].count, 1);
        lib.rename_playlist(id, "Otro nombre").unwrap();
        assert_eq!(lib.playlists().unwrap()[0].name, "Otro nombre");
        assert_eq!(lib.search("", 10).unwrap().len(), 3); // las canciones siguen en la biblioteca

        lib.delete_playlist(id).unwrap();
        assert!(lib.playlists().unwrap().is_empty());
    }

    #[test]
    fn roots_are_safe_and_independent() {
        let base = std::env::temp_dir().join(format!("pulso-roots-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (a, a2) = (base.join("Musica"), base.join("Musica Vieja"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&a2).unwrap();
        fs::write(a.join("uno.wav"), silent_wav(1)).unwrap();
        fs::write(a2.join("dos.wav"), silent_wav(1)).unwrap();

        let mut lib = Library::open_in_memory().unwrap();
        lib.add_root(&a.to_string_lossy()).unwrap();
        lib.add_root(&a2.to_string_lossy()).unwrap();
        lib.scan(&a, |_| {}).unwrap();
        lib.scan(&a2, |_| {}).unwrap();
        assert_eq!(lib.count().unwrap(), 2);

        // Reescanear «Musica» no debe tocar «Musica Vieja» (prefijo parecido).
        let s = lib.scan(&a, |_| {}).unwrap();
        assert_eq!((s.removed, lib.count().unwrap()), (0, 2));

        // Una carpeta que no existe (disco desconectado) no borra nada.
        let gone = base.join("Disco externo");
        assert!(lib.scan(&gone, |_| {}).is_err());
        assert_eq!(lib.count().unwrap(), 2);

        // Quitar una carpeta solo saca sus canciones.
        assert_eq!(lib.remove_root(&a.to_string_lossy()).unwrap(), 1);
        assert_eq!(lib.roots().unwrap(), vec![a2.to_string_lossy().into_owned()]);
        assert_eq!(lib.search("", 10).unwrap()[0].title, "dos");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn infers_roots_for_old_libraries() {
        let lib = Library::open_in_memory().unwrap();
        let native = |s: &str| {
            s.split('/')
                .filter(|x| !x.is_empty())
                .fold(PathBuf::from(std::path::MAIN_SEPARATOR_STR), |acc, x| acc.join(x))
                .to_string_lossy()
                .into_owned()
        };
        for p in ["/datos/musica/rock/a.mp3", "/datos/musica/pop/b.mp3"] {
            lib.conn
                .execute(
                    "INSERT INTO tracks (path,title,artist,album,duration_ms,mtime) VALUES (?1,'t','','',1000,0)",
                    params![native(p)],
                )
                .unwrap();
        }
        lib.ensure_roots().unwrap();
        assert_eq!(lib.roots().unwrap(), vec![native("/datos/musica")]);
        lib.ensure_roots().unwrap(); // no duplica
        assert_eq!(lib.roots().unwrap().len(), 1);
    }

    #[test]
    fn playlists_handle_thousands_of_tracks_repeatedly() {
        let mut lib = Library::open_in_memory().unwrap();
        {
            let tx = lib.conn.unchecked_transaction().unwrap();
            for i in 0..5000 {
                tx.execute(
                    "INSERT INTO tracks (path,title,artist,album,duration_ms,mtime) VALUES (?1,?2,'','',1000,0)",
                    params![format!("/m/{i:05}.mp3"), format!("t{i}")],
                )
                .unwrap();
            }
            tx.commit().unwrap();
        }
        let all: Vec<String> = lib.search("", 100_000).unwrap().into_iter().map(|t| t.path).collect();
        assert_eq!(all.len(), 5000);

        let t0 = std::time::Instant::now();
        let a = lib.create_playlist("Todo").unwrap();
        assert_eq!(lib.add_to_playlist(a, &all).unwrap(), 5000);
        assert_eq!(lib.add_to_playlist(a, &all).unwrap(), 0); // repetir la acción no duplica ni falla
        // Una segunda lista con las mismas canciones también funciona.
        let b = lib.create_playlist("Otra").unwrap();
        assert_eq!(lib.add_to_playlist(b, &all).unwrap(), 5000);
        let counts: Vec<usize> = lib.playlists().unwrap().iter().map(|l| l.count).collect();
        assert_eq!(counts, vec![5000, 5000]);
        let q = TrackQuery { text: "", folder_prefix: "", playlist: Some(a), sort_col: "", desc: false, group_by_artist: false, limit: 100_000 };
        assert_eq!(lib.query_tracks(&q).unwrap().len(), 5000);
        assert!(t0.elapsed() < std::time::Duration::from_secs(5), "demasiado lento: {:?}", t0.elapsed());
    }

    #[test]
    fn unreadable_files_are_remembered_until_they_change() {
        let dir = std::env::temp_dir().join(format!("pulso-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("bueno.wav"), silent_wav(1)).unwrap();
        fs::write(dir.join("roto.wav"), b"esto no es un archivo de audio").unwrap();

        let mut lib = Library::open_in_memory().unwrap();
        let s1 = lib.scan(&dir, |_| {}).unwrap();
        assert_eq!((s1.added_or_updated, s1.failed, s1.failed_known), (1, 1, 0));
        assert_eq!(s1.failures.len(), 1);

        // Segunda vez: sigue contando como ilegible, pero no se vuelve a leer.
        let s2 = lib.scan(&dir, |_| {}).unwrap();
        assert_eq!((s2.unchanged, s2.failed, s2.failed_known), (1, 1, 1));
        assert!(s2.failures.is_empty() && s2.read_ms == 0);
        let (count, list) = lib.skipped_files(5).unwrap();
        assert_eq!(count, 1);
        assert!(list[0].0.ends_with("roto.wav") && !list[0].1.is_empty());

        // Si el archivo cambia, se vuelve a intentar (y esta vez se arregla).
        fs::write(dir.join("roto.wav"), silent_wav(1)).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        fs::OpenOptions::new().write(true).open(dir.join("roto.wav")).unwrap().set_modified(later).unwrap();
        let s3 = lib.scan(&dir, |_| {}).unwrap();
        assert_eq!((s3.added_or_updated, s3.failed), (1, 0));
        assert_eq!(lib.skipped_files(5).unwrap().0, 0);

        // Un archivo anotado que desaparece también se olvida.
        fs::write(dir.join("otro.wav"), b"basura").unwrap();
        lib.scan(&dir, |_| {}).unwrap();
        assert_eq!(lib.skipped_files(5).unwrap().0, 1);
        fs::remove_file(dir.join("otro.wav")).unwrap();
        lib.scan(&dir, |_| {}).unwrap();
        assert_eq!(lib.skipped_files(5).unwrap().0, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn explains_format_problems_when_saving() {
        assert_eq!(sniff_format(b"ID3\x03\x00\x00"), Some("MP3 (con etiqueta ID3)"));
        assert_eq!(sniff_format(b"\x00\x00\x00\x18ftypM4A "), Some("M4A/MP4"));
        assert_eq!(sniff_format(&[0xFF, 0xFB, 0x90, 0x00]), Some("MP3"));
        assert_eq!(sniff_format(&[0xFF, 0xF1, 0x50, 0x80]), Some("AAC (ADTS)"));
        assert_eq!(sniff_format(b"RIFF\x24\x00\x00\x00WAVEfmt "), Some("WAV"));
        assert_eq!(sniff_format(b"hola"), None);

        let dir = std::env::temp_dir().join(format!("pulso-sniff-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let falso = dir.join("falso.mp3");
        fs::write(&falso, b"\x00\x00\x00\x18ftypM4A \x00\x00\x00\x00").unwrap();
        let msg = explain_save_error(&falso, "No format could be determined from the provided file");
        assert!(msg.contains("«.mp3»") && msg.contains("M4A/MP4") && msg.contains("Se puede reproducir"), "{msg}");
        let ceros = dir.join("ceros.mp3");
        fs::write(&ceros, vec![0u8; 64]).unwrap();
        assert!(explain_save_error(&ceros, "No format could be determined from the provided file").contains("relleno vacío"));
        // Cualquier otro error pasa tal cual.
        assert!(explain_save_error(&falso, "disco lleno").contains("disco lleno"));
        // Un MP3 que empieza como MP3: lo dañado es la etiqueta, no hay contradicción con la extensión.
        // Etiqueta sin audio detrás: el mensaje lo dice con precisión.
        let id3 = dir.join("etiqueta.mp3");
        fs::write(&id3, b"ID3\x03\x00\x00\x00\x00\x20\x64PRIV\x00\x00").unwrap();
        let m = explain_save_error(&id3, "No format could be determined from the provided file");
        assert!(m.contains("no se encuentra audio MP3 válido") && !m.contains("parece ser") && m.contains("Solución"), "{m}");
        // Audio justo tras la etiqueta (sin relleno) y aun así falla: lo dañado es la etiqueta o la cabecera.
        let mut ok = b"ID3\x03\x00\x00\x00\x00\x00\x0A".to_vec();
        ok.extend(vec![0u8; 10]);
        for _ in 0..3 {
            let mut frame = vec![0u8; 417];
            frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
            ok.extend(frame);
        }
        let sano = dir.join("sano.mp3");
        fs::write(&sano, &ok).unwrap();
        let m = explain_save_error(&sano, "No format could be determined from the provided file");
        assert!(m.contains("dañadas") && !m.contains("parece ser"), "{m}");
        assert!(describe_head(&falso).contains("66 74 79 70"));
        let _ = fs::remove_dir_all(&dir);
    }
    #[test]
    fn reasons_mention_mismatched_containers() {
        let dir = std::env::temp_dir().join(format!("pulso-reason-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let m4a_as_mp3 = dir.join("a.mp3");
        fs::write(&m4a_as_mp3, b"\x00\x00\x00\x18ftypM4A \x00\x00\x00\x00").unwrap();
        let r = failure_reason(&m4a_as_mp3, "Mpeg: File contains an invalid frame");
        assert!(r.contains("parece ser M4A/MP4") && r.contains(".mp3") && r.contains("Mpeg:"), "{r}");
        // Si el contenido coincide con la extensión, se deja el mensaje original.
        let real = dir.join("b.wav");
        fs::write(&real, b"RIFF\x24\x00\x00\x00WAVEfmt ").unwrap();
        assert_eq!(failure_reason(&real, "dañado"), "dañado");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_failures_are_listed_and_forgotten_when_fixed() {
        let dir = std::env::temp_dir().join(format!("pulso-wf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.wav");
        fs::write(&f, silent_wav(1)).unwrap();
        let mut lib = Library::open_in_memory().unwrap();
        lib.scan(&dir, |_| {}).unwrap();
        lib.mark_write_failure(&f, "etiqueta dañada").unwrap();
        assert_eq!(lib.write_failures(5).unwrap().0, 1);
        // Un escaneo con el archivo sin cambios conserva la nota…
        lib.scan(&dir, |_| {}).unwrap();
        assert_eq!(lib.write_failures(5).unwrap().0, 1);
        // …y si el archivo cambia (quizá lo arreglaron), se olvida.
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(90);
        fs::OpenOptions::new().write(true).open(&f).unwrap().set_modified(later).unwrap();
        lib.scan(&dir, |_| {}).unwrap();
        assert_eq!(lib.write_failures(5).unwrap().0, 0);
        // Guardar con éxito también la quita.
        lib.mark_write_failure(&f, "x").unwrap();
        let id = lib.search("", 5).unwrap()[0].id;
        lib.apply_tags(id, &f, "T", "A", "B").unwrap();
        assert_eq!(lib.write_failures(5).unwrap().0, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn measures_junk_between_the_tag_and_the_audio() {
        let dir = std::env::temp_dir().join(format!("pulso-junk-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // Etiqueta ID3v2.3 de 2114 bytes (como el archivo real), 1968 bytes de basura y tres fragmentos MPEG1 capa III
        // de 128 kbps a 44,1 kHz (417 bytes cada uno).
        let mut data = b"ID3\x03\x00\x00\x00\x00\x10\x42".to_vec();
        data.extend(vec![0u8; 2114]);
        let mut junk = vec![0u8; 1968];
        junk[..4].copy_from_slice(b"\x00\x00La"); // restos de texto, como en el archivo real
        data.extend(junk);
        for _ in 0..3 {
            let mut frame = vec![0u8; 417];
            frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
            data.extend(frame);
        }
        let f = dir.join("conbasura.mp3");
        fs::write(&f, &data).unwrap();
        assert_eq!(analyze_mp3_head(&f), Some(Mp3Layout { tag_size: 2124, junk_bytes: 1968 }));
        let msg = explain_save_error(&f, "No format could be determined from the provided file");
        assert!(msg.contains("1968 bytes de relleno") && msg.contains("tolera hasta 1024") && msg.contains("ffmpeg"), "{msg}");

        // Sin basura: el audio empieza justo tras la etiqueta.
        let mut limpio = b"ID3\x03\x00\x00\x00\x00\x00\x0A".to_vec();
        limpio.extend(vec![0u8; 10]);
        for _ in 0..3 {
            let mut frame = vec![0u8; 417];
            frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
            limpio.extend(frame);
        }
        let g = dir.join("limpio.mp3");
        fs::write(&g, &limpio).unwrap();
        assert_eq!(analyze_mp3_head(&g), Some(Mp3Layout { tag_size: 20, junk_bytes: 0 }));
        // Una etiqueta sin audio MP3 válido detrás.
        let h = dir.join("sinaudio.mp3");
        fs::write(&h, b"ID3\x03\x00\x00\x00\x00\x00\x0Axxxxxxxxxxzzzzzzzz").unwrap();
        assert_eq!(analyze_mp3_head(&h), None);
        // Longitud de fragmento conocida y cabeceras inválidas.
        assert_eq!(mpeg_frame_len(&[0xFF, 0xFB, 0x90, 0x00]), Some(417));
        assert_eq!(mpeg_frame_len(&[0xFF, 0xFB, 0xF0, 0x00]), None); // tasa de bits inválida
        assert_eq!(mpeg_frame_len(&[0xFF, 0xE9, 0x90, 0x00]), None); // versión reservada
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn renamed_files_keep_their_place_in_playlists() {
        let mut lib = Library::open_in_memory().unwrap();
        lib.conn
            .execute("INSERT INTO tracks (path,title,artist,album,duration_ms,mtime) VALUES ('/m/a.mp3','T','A','',1000,0)", [])
            .unwrap();
        let pl = lib.create_playlist("L").unwrap();
        lib.add_to_playlist(pl, &["/m/a.mp3".to_string()]).unwrap();
        lib.apply_renames(&[("/m/a.mp3".into(), "/m/A - T.mp3".into())]).unwrap();
        let t = lib.search("", 10).unwrap();
        assert_eq!(t[0].path, "/m/A - T.mp3");
        assert_eq!(lib.playlists().unwrap()[0].count, 1); // sigue en la lista
    }

    #[test]
    fn finds_tracks_by_path_ignoring_case() {
        let lib = Library::open_in_memory().unwrap();
        lib.conn
            .execute("INSERT INTO tracks (path,title,artist,album,duration_ms,mtime) VALUES ('D:\\Música\\A.mp3','T','A','',1000,0)", [])
            .unwrap();
        assert_eq!(lib.find_by_path("d:\\música\\a.MP3").unwrap().unwrap().title, "T");
        assert!(lib.find_by_path("D:\\otra.mp3").unwrap().is_none());
    }

    #[test]
    fn explains_a_container_that_does_not_accept_id3_tags() {
        let dir = std::env::temp_dir().join(format!("pulso-unsup-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // «.mp3» que por dentro es M4A: sin etiqueta ID3 y con ella por delante.
        let plain = dir.join("a.mp3");
        fs::write(&plain, b"\x00\x00\x00\x18ftypM4A \x00\x00\x00\x00").unwrap();
        let mut with_tag = b"ID3\x03\x00\x00\x00\x00\x00\x04abcd".to_vec();
        with_tag.extend(b"\x00\x00\x00\x18ftypM4A \x00\x00\x00\x00");
        let tagged = dir.join("b.mp3");
        fs::write(&tagged, &with_tag).unwrap();
        let err = "Attempted to write a tag to a format that does not support it";
        for f in [&plain, &tagged] {
            assert_eq!(sniff_after_id3(f), Some("M4A/MP4"));
            let m = explain_save_error(f, err);
            assert!(m.contains("su audio es M4A/MP4") && m.contains("«.m4a»") && m.contains("Solución"), "{m}");
        }
        // Si el contenido es del formato que dice la extensión, no se acusa a la extensión.
        let wav = dir.join("c.wav");
        fs::write(&wav, b"RIFF\x24\x00\x00\x00WAVEfmt ").unwrap();
        assert!(!explain_save_error(&wav, err).contains("su audio es"));
        assert_eq!(extension_for("M4A/MP4"), Some("m4a"));
        assert_eq!(extension_for("MP3 (con etiqueta ID3)"), Some("mp3"));
        let _ = fs::remove_dir_all(&dir);
    }
}
