#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

slint::include_modules!();

mod help;
mod instance;

use pulso_core::{
    identify,
    library::{Library, ScanStats, Track, TrackQuery},
    log, lyrics, musicbrainz, paths,
    player::{PlayState, Player},
    settings::Settings,
    sys, window,
};
use slint::{ComponentHandle, Model, ModelRc, VecModel, Weak};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default, Clone, Copy, PartialEq)]
enum InputKind {
    #[default]
    None,
    New,
    Rename,
}

#[derive(Default)]
struct State {
    /// "folders" o "lists"
    mode: String,
    /// Lista seleccionada (-1 = ninguna / todas las canciones)
    playlist: i64,
    /// Canciones a añadir cuando se elija una lista en el diálogo
    pending_paths: Vec<String>,
    shuffle: bool,
    /// 0 = no repetir, 1 = repetir todo, 2 = repetir una
    repeat: u8,
    /// Orden aleatorio vigente (índices de `view`), posición actual y a qué versión de la lista corresponde
    order: Vec<usize>,
    order_pos: usize,
    order_gen: u64,
    view_gen: u64,
    rng: u64,
    /// Resultados de «Identificar canción» del diálogo de etiquetas
    candidates: Vec<identify::Candidate>,
    /// Datos para Ayuda → Acerca de y diagnóstico
    startup_ms: u128,
    view_ms: u128,
    view_count: usize,
    last_scan: String,
    /// Desglose de la última actualización (recorrer carpetas / leer etiquetas)
    last_scan_detail: String,
    /// Hay una revisión de la biblioteca en marcha
    scanning: bool,
    /// Árbol de carpetas completo (en orden de profundidad) y cuáles están desplegadas
    folder_nodes: Vec<pulso_core::library::FolderNode>,
    expanded: std::collections::HashSet<String>,
    tree_inited: bool,
    /// Plan de renombrado que se está mostrando en el diálogo
    rename_plan: Option<pulso_core::rename::RenamePlan>,
    /// El aviso de la barra de estado actual viene del audio (para borrarlo cuando se recupere)
    audio_error: bool,
    /// Canción que hay que volver a mostrar a la vista tras recargar la lista (p. ej. al reordenarse)
    focus_track: Option<i64>,
    renderer: String,
    phase_new_ms: u128,
    phase_backend_ms: u128,
    phase_show_ms: u128,
    /// Qué se está confirmando en el diálogo de confirmación
    confirm: ConfirmKind,
    input: InputKind,
    /// Pistas en el orden de la lista (sin las filas de grupo).
    view: Vec<Track>,
    /// Fila de la interfaz que ocupa cada pista de `view` (hay filas extra con grupos).
    ui_rows: Vec<usize>,
    query: String,
    /// Carpeta seleccionada (vacía = toda la biblioteca), sin separador final.
    folder: String,
    sort_col: String,
    sort_desc: bool,
    group: bool,
    current: Option<Track>,
    /// Pista cuya letra se está editando (puede no ser la que suena).
    edit_track: Option<Track>,
    /// Pista cuyas etiquetas se están editando.
    tags_track: Option<Track>,
    synced: Vec<(Duration, String)>,
    /// -2 = hay que redibujar, -1 = ninguna línea activa, n = línea activa
    last_lyric: i64,
    last_underruns: u64,
}

type Shared = Arc<Mutex<State>>;
type PlayerRef = Arc<Player>;

/// Un fallo (pánico) en un hilo secundario no debe inutilizar la ventana: si un cerrojo quedó
/// «envenenado», se sigue usando el dato en lugar de cerrar el programa.
trait LockExt<T> {
    fn lock_safe(&self) -> MutexGuard<'_, T>;
}
impl<T> LockExt<T> for Mutex<T> {
    fn lock_safe(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Número de la última recarga de la lista pedida: los resultados de recargas anteriores se descartan.
static REFRESH_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Default, Clone, PartialEq)]
enum ConfirmKind {
    #[default]
    None,
    DeleteList,
    RemoveRoot(String),
    ResetSettings,
    ReplaceLyrics,
}

fn cur_id(g: &State) -> Option<i64> {
    g.current.as_ref().map(|t| t.id)
}

fn fmt_time(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn plain_lines(text: &str) -> Vec<LyricLine> {
    text.lines().map(|l| LyricLine { text: l.into(), current: false }).collect()
}

/// Posición y tamaño actuales de la ventana (si no está maximizada ni minimizada).
fn current_window_rect(ui: &MainWindow) -> Option<window::Rect> {
    let w = ui.window();
    if w.is_maximized() || w.is_minimized() {
        return None;
    }
    let (p, sz) = (w.position(), w.size());
    (sz.width >= 300 && sz.height >= 300 && p.x > -30000 && p.y > -30000).then_some(window::Rect {
        x: p.x,
        y: p.y,
        w: sz.width as i32,
        h: sz.height as i32,
    })
}

fn save_settings(ui: &MainWindow) {
    // Se parte de lo guardado para conservar lo que no cambia (p. ej. la posición normal de la
    // ventana mientras está maximizada).
    let mut s = Settings::load();
    s.sidebar_w = ui.get_sidebar_w();
    s.lyrics_w = ui.get_lyrics_w();
    s.title_w = ui.get_title_w();
    s.artist_w = ui.get_artist_w();
    s.sort_col = ui.get_sort_col().to_string();
    s.sort_desc = ui.get_sort_desc();
    s.group_artist = ui.get_group_artist();
    s.audio_buffer = ui.get_audio_buffer().max(1024) as u32;
    s.sidebar_mode = ui.get_sidebar_mode().to_string();
    s.acoustid_key = ui.get_acoustid_key().to_string();
    s.auto_scan = ui.get_auto_scan();
    s.shuffle = ui.get_shuffle();
    s.compact_view = ui.get_compact();
    s.web_site = ui.get_web_site().max(0) as u8;
    s.show_rename_button = ui.get_show_rename();
    s.last_folder = ui.get_selected_folder().to_string();
    s.repeat = ui.get_repeat().clamp(0, 2) as u8;
    if let Some(r) = current_window_rect(ui) {
        (s.win_x, s.win_y, s.win_w, s.win_h) = (r.x, r.y, r.w, r.h);
    }
    s.win_max = ui.window().is_maximized();
    if let Err(e) = s.save() {
        log::error(&format!("no se pudieron guardar los ajustes: {e}"));
    }
}

/// Coloca la ventana donde estaba, con un tamaño que quepa y siempre a la vista.
fn apply_window_geometry(ui: &MainWindow, cfg: &Settings) {
    let scale = sys::system_scale();
    let default_size = ((1280.0 * scale) as i32, (680.0 * scale) as i32);
    let (size, pos) = window::place_window(cfg.window_rect(), default_size, sys::screen_info());
    ui.window().set_size(slint::PhysicalSize::new(size.0 as u32, size.1 as u32));
    if let Some((x, y)) = pos {
        ui.window().set_position(slint::PhysicalPosition::new(x, y));
    }
    if cfg.win_max {
        ui.window().set_maximized(true);
    }
}

// ---------------------------------------------------------------------------
// Lista de canciones
// ---------------------------------------------------------------------------

/// Segunda línea de la vista compacta: artista (si no es redundante), álbum y duración.
fn detail_for(t: &Track, omit_artist: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !omit_artist && !t.artist.trim().is_empty() {
        parts.push(t.artist.trim().to_string());
    }
    if !t.album.trim().is_empty() {
        parts.push(t.album.trim().to_string());
    }
    parts.push(fmt_time(Duration::from_millis(t.duration_ms)));
    parts.join("  ·  ")
}

fn track_item(t: &Track, index: usize, omit_artist: bool) -> TrackItem {
    TrackItem {
        id: t.id as i32,
        index: index as i32,
        header: false,
        title: t.title.clone().into(),
        artist: t.artist.clone().into(),
        album: t.album.clone().into(),
        duration: fmt_time(Duration::from_millis(t.duration_ms)).into(),
        detail: detail_for(t, omit_artist).into(),
    }
}

/// Filas de la interfaz. Con `group`, antes de cada artista va una fila de encabezado.
/// Devuelve también la fila que ocupa cada pista.
fn build_rows(view: &[Track], group: bool) -> (Vec<TrackItem>, Vec<usize>) {
    let mut items = Vec::with_capacity(view.len() + 16);
    let mut rows = Vec::with_capacity(view.len());
    // Si todas las canciones son del mismo artista (o están agrupadas por artista), no se repite.
    let artists: std::collections::HashSet<String> =
        view.iter().filter(|t| !t.artist.trim().is_empty()).map(|t| t.artist.to_lowercase()).collect();
    let omit_artist = group || artists.len() <= 1;
    let mut i = 0;
    while i < view.len() {
        if group {
            let key = view[i].artist.to_lowercase();
            let mut j = i;
            while j < view.len() && view[j].artist.to_lowercase() == key {
                j += 1;
            }
            let name = if view[i].artist.is_empty() { "Sin artista".to_string() } else { view[i].artist.clone() };
            items.push(TrackItem {
                id: -1,
                index: -1,
                header: true,
                title: name.into(),
                artist: format!("{} canciones", j - i).into(),
                album: "".into(),
                duration: "".into(),
                detail: "".into(),
            });
            for k in i..j {
                rows.push(items.len());
                items.push(track_item(&view[k], k, omit_artist));
            }
            i = j;
        } else {
            rows.push(items.len());
            items.push(track_item(&view[i], i, omit_artist));
            i += 1;
        }
    }
    (items, rows)
}

/// Recarga la lista (búsqueda, carpeta o lista, orden y agrupación) en segundo plano.
/// Cada llamada lleva un número de secuencia: si llegan varias seguidas (al escribir en el buscador,
/// por ejemplo), solo se muestra el resultado de la última y ninguno viejo llega tarde.
fn refresh_view(ui: Weak<MainWindow>, st: Shared) {
    let seq = REFRESH_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    thread::spawn(move || {
        let timer = Instant::now();
        let (query, folder, col, desc, group, playlist) = {
            let g = st.lock_safe();
            let in_lists = g.mode == "lists";
            (
                g.query.clone(),
                if in_lists { String::new() } else { g.folder.clone() },
                g.sort_col.clone(),
                g.sort_desc,
                g.group,
                if in_lists && g.playlist >= 0 { Some(g.playlist) } else { None },
            )
        };
        let prefix = if folder.is_empty() { String::new() } else { format!("{folder}{}", std::path::MAIN_SEPARATOR) };
        let tracks = Library::open(&paths::db_path())
            .and_then(|lib| {
                lib.query_tracks(&TrackQuery {
                    text: &query,
                    folder_prefix: &prefix,
                    playlist,
                    sort_col: &col,
                    desc,
                    group_by_artist: group,
                    limit: 100_000,
                })
            })
            .unwrap_or_default();
        let took = timer.elapsed().as_millis();
        if seq != REFRESH_SEQ.load(Ordering::SeqCst) {
            return; // ya hay una recarga más reciente
        }
        let st2 = st.clone();
        let _ = ui.upgrade_in_event_loop(move |ui| {
            if seq != REFRESH_SEQ.load(Ordering::SeqCst) {
                return;
            }
            let (items, rows) = build_rows(&tracks, group);
            let n = tracks.len();
            {
                let mut g = st2.lock_safe();
                g.view_ms = took;
                g.view_count = n;
                g.view = tracks;
                g.ui_rows = rows;
                g.view_gen += 1;
            }
            ui.set_tracks(model(items));
            // Si una canción cambió de lugar (p. ej. se editó su título con la lista ordenada),
            // se lleva a la vista en lugar de dejarla perdida fuera de la pantalla.
            let focus = st2.lock_safe().focus_track.take();
            if let Some(id) = focus {
                let row = {
                    let g = st2.lock_safe();
                    g.view.iter().position(|t| t.id == id).and_then(|i| g.ui_rows.get(i).copied())
                };
                if let Some(row) = row {
                    let weak = ui.as_weak();
                    slint::Timer::single_shot(Duration::from_millis(80), move || {
                        if let Some(ui) = weak.upgrade() {
                            ui.invoke_center_row(row as i32);
                        }
                    });
                }
            }
            if n == 0 && (playlist.is_some() || ui.get_status_text().is_empty()) {
                let msg = if playlist.is_some() {
                    "Esta lista está vacía: añade canciones con el botón + de cada fila."
                } else {
                    "No hay canciones aquí: usa «Agregar carpeta»."
                };
                ui.set_status_text(msg.into());
            }
        });
    });
}

/// Recarga las listas de reproducción (barra lateral y selector «añadir a…»).
fn refresh_playlists(ui: Weak<MainWindow>) {
    thread::spawn(move || {
        let (total, lists) = Library::open(&paths::db_path())
            .and_then(|lib| Ok((lib.count()?, lib.playlists()?)))
            .unwrap_or((0, vec![]));
        let _ = ui.upgrade_in_event_loop(move |ui| {
            let real: Vec<PlaylistItem> = lists
                .iter()
                .map(|l| PlaylistItem { id: l.id as i32, name: l.name.clone().into(), count: l.count as i32 })
                .collect();
            let mut all = vec![PlaylistItem { id: -1, name: "Todas las canciones".into(), count: total as i32 }];
            all.extend(real.iter().cloned());
            ui.set_playlists(model(all));
            let sel = ui.get_selected_playlist();
            if let Some(i) = ui.get_playlists().iter().position(|p| p.id == sel) {
                let weak = ui.as_weak();
                slint::Timer::single_shot(Duration::from_millis(80), move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.invoke_ensure_playlist_visible(i as i32);
                    }
                });
            }
            ui.set_pick_lists(model(real));
        });
    });
}

fn say(ui: Weak<MainWindow>, msg: String) {
    let _ = ui.upgrade_in_event_loop(move |ui| ui.set_status_text(msg.into()));
}

/// Reconstruye el árbol de carpetas del panel izquierdo.
/// Carpetas que hay que desplegar para que `selected` sea visible (todas las que la contienen).
fn ancestor_paths(selected: &str, nodes: &[pulso_core::library::FolderNode]) -> std::collections::HashSet<String> {
    nodes
        .iter()
        .filter(|n| selected.starts_with(&format!("{}{}", n.path, std::path::MAIN_SEPARATOR)))
        .map(|n| n.path.clone())
        .collect()
}

/// Filas visibles del árbol: (posición en `nodes`, tiene subcarpetas, está desplegada).
/// Una carpeta contraída oculta todo lo que cuelga de ella.
fn visible_folder_rows(
    nodes: &[pulso_core::library::FolderNode],
    expanded: &std::collections::HashSet<String>,
) -> Vec<(usize, bool, bool)> {
    let mut out = Vec::new();
    let mut hide_below: Option<usize> = None;
    for (i, n) in nodes.iter().enumerate() {
        if let Some(d) = hide_below {
            if n.depth > d {
                continue;
            }
            hide_below = None;
        }
        let has_children = nodes.get(i + 1).is_some_and(|m| m.depth > n.depth);
        let open = has_children && expanded.contains(&n.path);
        out.push((i, has_children, open));
        if has_children && !open {
            hide_below = Some(n.depth);
        }
    }
    out
}

/// Vuelve a dibujar el árbol de carpetas con lo que está desplegado (sin consultar la base de datos).
fn apply_folder_rows(ui: &MainWindow, st: &Shared) {
    let (items, total) = {
        let g = st.lock_safe();
        let mut items = vec![FolderItem {
            path: "".into(),
            name: "Todas las canciones".into(),
            depth: 0,
            count: ui.get_library_count(),
            has_children: false,
            expanded: false,
        }];
        for (i, has_children, expanded) in visible_folder_rows(&g.folder_nodes, &g.expanded) {
            let n = &g.folder_nodes[i];
            items.push(FolderItem {
                path: n.path.clone().into(),
                name: n.name.clone().into(),
                depth: n.depth as i32,
                count: n.count as i32,
                has_children,
                expanded,
            });
        }
        (items, ui.get_library_count())
    };
    let _ = total;
    ui.set_folders(model(items));
    let sel = ui.get_selected_folder().to_string();
    if let Some(i) = ui.get_folders().iter().position(|f| f.path.as_str() == sel) {
        let weak = ui.as_weak();
        slint::Timer::single_shot(Duration::from_millis(80), move || {
            if let Some(ui) = weak.upgrade() {
                ui.invoke_ensure_folder_visible(i as i32);
            }
        });
    }
}

fn refresh_folders(ui: Weak<MainWindow>, st: Shared) {
    thread::spawn(move || {
        let (total, nodes) = Library::open(&paths::db_path())
            .and_then(|lib| Ok((lib.count()?, lib.folder_tree()?)))
            .unwrap_or((0, vec![]));
        let _ = ui.upgrade_in_event_loop(move |ui| {
            ui.set_library_count(total as i32);
            let reset_selection = {
                let mut g = st.lock_safe();
                // Al iniciar: todo contraído salvo la rama que lleva a la última carpeta abierta.
                // Si esa carpeta ya no existe, se vuelve a «Todas las canciones».
                let mut reset = false;
                if !g.tree_inited {
                    g.tree_inited = true;
                    if !g.folder.is_empty() && !nodes.iter().any(|n| n.path == g.folder) {
                        g.folder.clear();
                        reset = true;
                    }
                    g.expanded = ancestor_paths(&g.folder, &nodes);
                }
                g.folder_nodes = nodes;
                reset
            };
            if reset_selection {
                ui.set_selected_folder("".into());
            }
            apply_folder_rows(&ui, &st);
        });
    });
}

/// Carpetas de música para la ventana de Ajustes (con aviso si alguna no está disponible).
fn refresh_roots(ui: Weak<MainWindow>) {
    thread::spawn(move || {
        let roots = Library::open(&paths::db_path()).and_then(|lib| lib.roots()).unwrap_or_default();
        let _ = ui.upgrade_in_event_loop(move |ui| {
            let items: Vec<RootItem> = roots
                .into_iter()
                .map(|r| RootItem { ok: Path::new(&r).is_dir(), path: r.into() })
                .collect();
            ui.set_roots(model(items));
        });
    });
}

/// Recarga todo lo que depende de lo que hay en la biblioteca.
fn refresh_all(ui: Weak<MainWindow>, st: Shared) {
    refresh_folders(ui.clone(), st.clone());
    refresh_playlists(ui.clone());
    refresh_roots(ui.clone());
    refresh_view(ui, st);
}

/// Escribe la lista COMPLETA de archivos que Pulso no pudo leer en «archivos-con-problemas.txt»
/// (carpeta de datos). Se rehace en cada revisión, así que siempre está al día.
fn write_problem_list() {
    let path = paths::data_dir().join("archivos-con-problemas.txt");
    let (read, write) = match Library::open(&paths::db_path()).and_then(|l| Ok((l.skipped_files(1_000_000)?, l.write_failures(1_000_000)?))) {
        Ok(v) => v,
        Err(e) => {
            log::error(&format!("no se pudo consultar los archivos con problemas: {e}"));
            return;
        }
    };
    if read.0 == 0 && write.0 == 0 {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let mut t = String::from("Archivos con problemas (se actualiza en cada revisión de la biblioteca)\r\n\r\n");
    if read.0 > 0 {
        t.push_str(&format!("== Archivos que Pulso no pudo leer: {} ==\r\n\r\n", read.0));
        for (p, reason) in &read.1 {
            t.push_str(&format!("{p}\r\n    motivo: {reason}\r\n\r\n"));
        }
    }
    if write.0 > 0 {
        t.push_str(&format!("== Archivos donde no se pudieron guardar etiquetas: {} ==\r\n\r\n", write.0));
        for (p, reason) in &write.1 {
            t.push_str(&format!("{p}\r\n    motivo: {reason}\r\n\r\n"));
        }
    }
    if let Err(e) = std::fs::write(&path, t) {
        log::error(&format!("no se pudo escribir la lista de archivos con problemas: {e}"));
    }
}

fn file_name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Texto del botón «deshacer» del diálogo de renombrado (vacío si no hay nada que deshacer).
fn undo_label() -> String {
    match pulso_core::rename::last_batch() {
        Some(b) => format!("Deshacer el último lote ({} archivos)", b.pairs.len()),
        None => String::new(),
    }
}

/// Resumen, en castellano, de lo que haría un plan de renombrado.
fn rename_summary(plan: &pulso_core::rename::RenamePlan) -> String {
    let n = plan.items.len();
    let suffixed = plan.items.iter().filter(|i| i.suffixed).count();
    let mut s = if n == 0 {
        "No hay archivos que renombrar en esta carpeta.".to_string()
    } else {
        format!("Se renombrarán {n} archivo(s) como «Artista - Título».")
    };
    if suffixed > 0 {
        let (lleva, esos) = if suffixed == 1 { ("lleva", "ese archivo") } else { ("llevan", "esos archivos") };
        s.push_str(&format!(
            " {suffixed} {lleva} «002», «003»… porque ese nombre ya estaba en uso (en naranja): si de verdad son distintos (en vivo, instrumental…) deja {esos} así; si son repetidos, puedes borrar uno."
        ));
    }
    if plan.unchanged > 0 {
        s.push_str(&format!(" {} ya {} el nombre correcto.", plan.unchanged, if plan.unchanged == 1 { "tiene" } else { "tienen" }));
    }
    if !plan.skipped.is_empty() {
        let mut reasons: Vec<(String, usize)> = Vec::new();
        for (_, why) in &plan.skipped {
            match reasons.iter_mut().find(|(r, _)| r == why) {
                Some(x) => x.1 += 1,
                None => reasons.push((why.clone(), 1)),
            }
        }
        let list = reasons.iter().map(|(r, c)| format!("{r} ({c})")).collect::<Vec<_>>().join("; ");
        s.push_str(&format!(" No se tocan: {list}."));
    }
    s.push_str(" Solo se renombran los archivos de esta carpeta, no los de sus subcarpetas.");
    s
}

/// Aplica un renombrado: archivos, biblioteca y listas, y registro. Devuelve (hechos, con error, primer error).
fn run_renames(pairs: &[(PathBuf, PathBuf)], dir: &Path, log_batch: bool) -> (usize, usize, String) {
    let res = pulso_core::rename::apply(pairs);
    let moved: Vec<(String, String)> = res
        .done
        .iter()
        .map(|(a, b)| (a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned()))
        .collect();
    if let Err(e) = Library::open(&paths::db_path()).and_then(|mut l| l.apply_renames(&moved)) {
        log::error(&format!("renombrado: no se pudo actualizar la biblioteca: {e}"));
    }
    if log_batch && !res.done.is_empty() {
        if let Err(e) = pulso_core::rename::log_batch(dir, &res.done) {
            log::error(&format!("renombrado: no se pudo anotar el lote: {e}"));
        }
    }
    for (p, why) in &res.failed {
        log::error(&format!("renombrado: {}: {why}", p.display()));
    }
    log::info(&format!("renombrado en {}: {} hechos, {} con error", dir.display(), res.done.len(), res.failed.len()));
    let first = res.failed.first().map(|(p, why)| format!("{}: {why}", file_name_of(p))).unwrap_or_default();
    (res.done.len(), res.failed.len(), first)
}

/// Abre el Explorador de Windows con el archivo ya seleccionado (en otros sistemas, abre su carpeta).
fn reveal_in_folder(path: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(dir) = Path::new(path).parent() {
            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
        }
    }
}

fn secs(ms: u64) -> String {
    format!("{:.1} s", ms as f64 / 1000.0)
}

/// Anota en el registro lo que encontró un escaneo y los archivos que no pudo leer.
fn log_scan(root: &str, s: &ScanStats) {
    log::info(&format!(
        "escaneo de {root}: {} nuevas o cambiadas, {} sin cambios, {} eliminadas, {} con error ({} ya conocidos), en {} ms (recorrer {} ms, leer etiquetas {} ms)",
        s.added_or_updated, s.unchanged, s.removed, s.failed, s.failed_known, s.millis, s.walk_ms, s.read_ms
    ));
    for f in &s.failures {
        log::error(&format!("no se pudo leer {f}"));
    }
    let more = s.failed.saturating_sub(s.failed_known + s.failures.len());
    if more > 0 {
        log::error(&format!("…y {more} archivos más no se pudieron leer (lista completa: archivos-con-problemas.txt)"));
    }
}

/// Agrega una carpeta a la biblioteca (se recuerda) y la escanea.
fn scan_folder(ui: Weak<MainWindow>, st: Shared, root: PathBuf) {
    st.lock_safe().scanning = true;
    thread::spawn(move || {
        sys::lower_current_thread_priority(); // el escaneo no debe quitarle recursos a la música
        let w = ui.clone();
        let result = Library::open(&paths::db_path()).and_then(|mut lib| {
            lib.add_root(&root.to_string_lossy())?;
            lib.scan(&root, |n| {
                if n % 25 == 0 {
                    let _ = w.upgrade_in_event_loop(move |ui| {
                        ui.set_status_text(format!("Escaneando… {n} archivos").into())
                    });
                }
            })
        });
        let msg = match &result {
            Ok(s) => {
                log_scan(&root.to_string_lossy(), s);
                st.lock_safe().last_scan_detail =
                    format!("recorrer carpetas {}, leer etiquetas {}", secs(s.walk_ms), secs(s.read_ms));
                let errs = if s.failed > 0 { format!(", {} con error (lista en Ayuda → Acerca de)", s.failed) } else { String::new() };
                format!(
                    "Listo: {} nuevas o actualizadas, {} sin cambios, {} eliminadas{errs} — {}",
                    s.added_or_updated,
                    s.unchanged,
                    s.removed,
                    secs(s.millis)
                )
            }
            Err(e) => {
                log::error(&format!("el escaneo de {} falló: {e}", root.display()));
                format!("Error al escanear: {e}")
            }
        };
        {
            let mut g = st.lock_safe();
            g.last_scan = msg.clone();
            g.scanning = false;
        }
        write_problem_list();
        say(ui.clone(), msg);
        refresh_all(ui, st);
    });
}

/// Busca cambios en todas las carpetas recordadas (solo relee lo que cambió).
/// Las carpetas que no están disponibles (disco desconectado) se saltan sin borrar nada.
fn rescan_all(ui: Weak<MainWindow>, st: Shared, manual: bool) {
    thread::spawn(move || {
        sys::lower_current_thread_priority();
        if !manual {
            // Al abrir, primero que la ventana y la música estén listas; el escaneo puede esperar un instante.
            thread::sleep(Duration::from_millis(800));
        }
        let timer = Instant::now();
        let roots = match Library::open(&paths::db_path()).and_then(|lib| {
            lib.ensure_roots()?;
            lib.roots()
        }) {
            Ok(r) if !r.is_empty() => r,
            _ => {
                if manual {
                    say(ui, "No hay carpetas en la biblioteca: agrega una primero.".into());
                }
                return;
            }
        };
        say(ui.clone(), "Buscando cambios en tu música…".into());
        st.lock_safe().scanning = true;
        let (mut unavailable, mut added, mut removed, mut failed, mut checked) = (0, 0, 0, 0, 0);
        let (mut walk_ms, mut read_ms) = (0u64, 0u64);
        for root in &roots {
            let path = PathBuf::from(root);
            if !path.is_dir() {
                unavailable += 1;
                log::info(&format!("carpeta no disponible, se omite: {root}"));
                continue;
            }
            let w = ui.clone();
            match Library::open(&paths::db_path()).and_then(|mut lib| {
                lib.scan(&path, |n| {
                    if n % 200 == 0 {
                        let _ = w.upgrade_in_event_loop(move |ui| {
                            ui.set_status_text(format!("Buscando cambios… {n} archivos revisados").into())
                        });
                    }
                })
            }) {
                Ok(s) => {
                    log_scan(root, &s);
                    added += s.added_or_updated;
                    removed += s.removed;
                    failed += s.failed;
                    walk_ms += s.walk_ms;
                    read_ms += s.read_ms;
                    checked += s.added_or_updated + s.unchanged;
                }
                Err(e) => log::error(&format!("el escaneo de {root} falló: {e}")),
            }
        }
        let took = timer.elapsed().as_millis() as u64;
        let changed = added + removed > 0;
        let mut notes = String::new();
        if failed > 0 {
            notes.push_str(&format!(" {failed} archivo(s) no se pudieron leer (lista en Ayuda → Acerca de)."));
        }
        if unavailable > 0 {
            notes.push_str(&format!(" {unavailable} carpeta(s) no disponible(s)."));
        }
        let summary = if changed {
            format!("Biblioteca actualizada: {added} nuevas o cambiadas, {removed} eliminadas.{notes} — {}", secs(took))
        } else {
            format!("Sin cambios ({checked} canciones revisadas).{notes} — {}", secs(took))
        };
        write_problem_list();
        log::info(&format!("actualización de la biblioteca: {summary}"));
        {
            let mut g = st.lock_safe();
            g.last_scan = summary.clone();
            g.scanning = false;
            g.last_scan_detail = format!("recorrer carpetas {}, leer etiquetas {}", secs(walk_ms), secs(read_ms));
        }
        // Al abrir solo se muestra algo si hubo cambios o problemas; a mano, siempre.
        say(ui.clone(), if changed || manual || !notes.is_empty() { summary } else { String::new() });
        if changed {
            refresh_all(ui, st);
        } else {
            refresh_roots(ui);
        }
    });
}

// ---------------------------------------------------------------------------
// Letras
// ---------------------------------------------------------------------------

/// Artista y título para buscar: las etiquetas si existen; si no, se deduce del nombre.
fn names_for(t: &Track, use_folder_hint: bool) -> (String, String) {
    if !lyrics::is_junk_artist(&t.artist) {
        return (t.artist.clone(), t.title.clone());
    }
    // Etiqueta de artista vacía o inútil («09», «<Desconocido>»): se deduce del nombre del archivo…
    let (artist, title) = lyrics::guess_artist_title(&t.title);
    if !artist.is_empty() || !use_folder_hint {
        return (artist, title);
    }
    // …y, solo cuando el usuario lo va a ver y corregir, de la carpeta del artista.
    let roots = Library::open(&paths::db_path()).and_then(|l| l.roots()).unwrap_or_default();
    (lyrics::artist_hint_from_path(&t.path, &roots).unwrap_or_default(), title)
}

/// Muestra `text` como letra de la pista actual (sincronizada o plana).
fn apply_lyrics_text(ui: &MainWindow, st: &Shared, text: &str) {
    let synced = lyrics::parse_lrc(text);
    let mut g = st.lock_safe();
    if !synced.is_empty() {
        g.synced = synced;
        g.last_lyric = -2; // el temporizador reconstruye las líneas en el siguiente ciclo
        ui.set_lyrics_status("".into());
    } else {
        g.synced.clear();
        if text.trim().is_empty() {
            ui.set_lyrics(model(vec![]));
            ui.set_lyrics_status("Sin letra. Pulsa «Editar» para buscarla o pegarla.".into());
        } else {
            ui.set_lyrics(model(plain_lines(text)));
            ui.set_lyrics_status("Letra sin sincronizar".into());
        }
    }
}

/// Letra local (editable por el usuario) o, si no hay, intento automático con LRCLIB.
fn load_lyrics(t: &Track) -> Result<String, String> {
    if let Some(text) = lyrics::load_local(Path::new(&t.path)) {
        return Ok(text);
    }
    fetch_online(t)
}

/// Busca la letra en LRCLIB con el artista y el título de la canción y la guarda junto al archivo.
fn fetch_online(t: &Track) -> Result<String, String> {
    let path = PathBuf::from(&t.path);
    let (artist, title) = names_for(t, false); // la búsqueda automática nunca usa suposiciones por carpeta
    if artist.is_empty() {
        return Err("Sin letra. Pulsa «Editar» para buscarla o pegarla.".into());
    }
    match lyrics::fetch(&artist, &title, &t.album, Some(t.duration_ms / 1000)) {
        Ok(Some(l)) if l.instrumental && l.best_text().is_none() => Err("Instrumental".into()),
        Ok(Some(l)) => match l.best_text() {
            Some(text) => {
                let _ = lyrics::save_local(&path, &text); // se guarda para no volver a pedirla
                Ok(text)
            }
            None => Err("Sin letra disponible. Pulsa «Editar» para pegarla.".into()),
        },
        Ok(None) => Err("No se encontró la letra. Pulsa «Editar» para buscarla o pegarla.".into()),
        Err(e) => Err(format!("No se pudo buscar la letra: {e}")),
    }
}

/// Botón «buscar la letra de nuevo»: misma búsqueda que al reproducir, sin pasar por el editor.
fn search_lyrics_again(weak: Weak<MainWindow>, st: Shared, tr: Track) {
    if let Some(ui) = weak.upgrade() {
        ui.set_lyrics_status("Buscando letra…".into());
    }
    thread::spawn(move || {
        let res = fetch_online(&tr);
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if cur_id(&st.lock_safe()) != Some(tr.id) {
                return; // ya cambió de canción
            }
            match res {
                Ok(text) => apply_lyrics_text(&ui, &st, &text),
                Err(msg) => ui.set_lyrics_status(msg.into()), // la letra que había se conserva
            }
        });
    });
}

fn open_url(url: &str) {
    use std::process::Command;
    #[cfg(windows)]
    let _ = Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(url).spawn();
}

/// Marca la línea activa sin reconstruir el modelo (la vista se desplaza sola hasta ella).
fn update_lyric_highlight(ui: &MainWindow, g: &mut State, idx: i64) {
    let m = ui.get_lyrics();
    if g.last_lyric == -2 || m.row_count() != g.synced.len() {
        ui.set_lyrics(model(
            g.synced.iter().map(|(_, t)| LyricLine { text: t.clone().into(), current: false }).collect(),
        ));
        g.last_lyric = -1; // la línea activa se marca en el siguiente ciclo, ya con las filas creadas
        return;
    }
    let set = |row: i64, current: bool| {
        if row >= 0 {
            if let Some(mut r) = m.row_data(row as usize) {
                r.current = current;
                m.set_row_data(row as usize, r);
            }
        }
    };
    set(g.last_lyric, false);
    set(idx, true);
    g.last_lyric = idx;
}

// ---------------------------------------------------------------------------
// Reproducción
// ---------------------------------------------------------------------------

fn play_at(ui: &MainWindow, st: &Shared, player: &PlayerRef, idx: usize) {
    let (track, ui_row) = {
        let g = st.lock_safe();
        match g.view.get(idx) {
            Some(t) => (t.clone(), g.ui_rows.get(idx).copied()),
            None => return,
        }
    };
    play_track(ui, st, player, track, ui_row);
}

/// Reproduce un archivo que entrega Windows («Abrir con Pulso»): si está en la biblioteca se usa su
/// ficha; si no, se leen sus etiquetas al momento (no se agrega a la biblioteca).
fn open_external(weak: Weak<MainWindow>, st: Shared, player: PlayerRef, path: PathBuf) {
    thread::spawn(move || {
        let path_s = path.to_string_lossy().into_owned();
        let track = Library::open(&paths::db_path())
            .ok()
            .and_then(|l| l.find_by_path(&path_s).ok().flatten())
            .or_else(|| pulso_core::library::read_tags(&path).ok().map(|mut t| { t.id = -1; t }))
            .unwrap_or_else(|| Track {
                id: -1,
                title: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                path: path_s.clone(),
                artist: String::new(),
                album: String::new(),
                duration_ms: 0,
            });
        log::info(&format!("abrir con Pulso: {path_s}"));
        let _ = weak.upgrade_in_event_loop(move |ui| {
            ui.window().set_minimized(false);
            play_track(&ui, &st, &player, track, None);
        });
    });
}

fn play_track(ui: &MainWindow, st: &Shared, player: &PlayerRef, track: Track, ui_row: Option<usize>) {
    player.play(&track.path);
    {
        let mut g = st.lock_safe();
        g.current = Some(track.clone());
        g.synced.clear();
        g.last_lyric = -2;
    }
    ui.set_current_id(track.id as i32);
    ui.set_now_title(track.title.clone().into());
    ui.set_now_artist(track.artist.clone().into());
    ui.set_duration_text(fmt_time(Duration::from_millis(track.duration_ms)).into());
    ui.set_position_text("0:00".into());
    ui.set_progress(0.0);
    ui.set_playing(true);
    ui.set_status_text("".into());
    ui.set_lyrics(model(vec![]));
    ui.set_lyrics_status("Buscando letra…".into());
    if let Some(row) = ui_row {
        ui.invoke_ensure_visible(row as i32); // solo se desplaza si la fila no se ve
    }

    let st = st.clone();
    let weak = ui.as_weak();
    thread::spawn(move || {
        let res = load_lyrics(&track);
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if cur_id(&st.lock_safe()) != Some(track.id) {
                return; // el usuario ya cambió de canción
            }
            match res {
                Ok(text) => apply_lyrics_text(&ui, &st, &text),
                Err(msg) => {
                    ui.set_lyrics(model(vec![]));
                    ui.set_lyrics_status(msg.into());
                }
            }
        });
    });
}

fn rng_next(state: &mut u64) -> u64 {
    if *state == 0 {
        *state = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E3779B97F4A7C15)
            | 1;
    }
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn new_order(len: usize, rng: &mut u64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..len).collect();
    for i in (1..len).rev() {
        v.swap(i, (rng_next(rng) % (i as u64 + 1)) as usize);
    }
    v
}

/// Qué pista toca después (`delta` = 1) o antes (`delta` = -1).
/// `auto` = la pista terminó sola (con «repetir una» se vuelve a tocar la misma).
fn pick_next(g: &mut State, delta: i64, auto: bool) -> Option<usize> {
    let len = g.view.len();
    if len == 0 {
        return None;
    }
    let cur = g.view.iter().position(|t| Some(t.id) == cur_id(g));
    if auto && g.repeat == 2 {
        return cur.or(Some(0));
    }
    if !g.shuffle {
        let next = match cur {
            Some(c) => c as i64 + delta,
            None => if delta > 0 { 0 } else { -1 },
        };
        return if (0..len as i64).contains(&next) {
            Some(next as usize)
        } else if g.repeat == 1 {
            Some(if delta > 0 { 0 } else { len - 1 })
        } else {
            None
        };
    }
    // Aleatorio: se sigue un orden mezclado que empieza en la pista actual y se rehace
    // si la lista cambió o si el usuario saltó a otra pista.
    let valid = g.order_gen == g.view_gen
        && g.order.len() == len
        && cur.map_or(true, |c| g.order.get(g.order_pos) == Some(&c));
    if !valid {
        let mut order = new_order(len, &mut g.rng);
        g.order_pos = usize::MAX; // «todavía no se ha tocado ninguna»
        if let Some(c) = cur {
            if let Some(i) = order.iter().position(|&x| x == c) {
                order.swap(0, i);
                g.order_pos = 0;
            }
        }
        g.order = order;
        g.order_gen = g.view_gen;
    }
    let np = if delta > 0 { g.order_pos.wrapping_add(1) } else { g.order_pos.wrapping_sub(1) };
    if np < len {
        g.order_pos = np;
        return Some(g.order[np]);
    }
    if g.repeat == 1 {
        let last = g.order.last().copied();
        let mut order = new_order(len, &mut g.rng);
        if len > 1 && delta > 0 && order.first().copied() == last {
            order.swap(0, 1); // que la misma no suene dos veces seguidas al reiniciar el ciclo
        }
        g.order = order;
        g.order_pos = if delta > 0 { 0 } else { len - 1 };
        return Some(g.order[g.order_pos]);
    }
    None
}

fn step(ui: &MainWindow, st: &Shared, player: &PlayerRef, delta: i64, auto: bool) {
    let target = pick_next(&mut st.lock_safe(), delta, auto);
    if let Some(i) = target {
        play_at(ui, st, player, i);
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().set_title("Elige tu carpeta de música").pick_folder()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn pick_folder() -> Option<PathBuf> {
    std::env::var_os("PULSO_MUSIC_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Music")))
}

/// Abre una carpeta en el explorador de archivos.
fn open_path(path: &Path) {
    use std::process::Command;
    #[cfg(windows)]
    let _ = Command::new("explorer").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(path).spawn();
}

/// Texto de «Acerca de y diagnóstico»: versión, licencia y lo que midió Pulso en esta sesión.
fn about_markdown(st: &State, ui: &MainWindow) -> String {
    let scan = if st.scanning {
        "en curso: buscando cambios… (vuelve a abrir esta página cuando termine para ver el resultado)".to_string()
    } else if st.last_scan.is_empty() {
        "no hizo falta o no hay carpetas que revisar en esta sesión".to_string()
    } else {
        st.last_scan.clone()
    };
    format!(
        "# Acerca de Pulso\n\n\
         - Versión: {version}\n\
         - Licencia: GNU GPL v3 o posterior (archivo LICENSE)\n\
         - Proyecto: https://github.com/mcboextremtv/Pulso\n\n\
         ## Diagnóstico de esta sesión\n\n\
         - Dibujo: {renderer}\n\
         - Arranque: la ventana estuvo lista en {startup} ms (preparar el dibujo {phase_backend} ms, crear la ventana {phase_window} ms, mostrarla {phase_show} ms)\n\
         - Biblioteca: {total} canciones en total; la lista que ves ({shown}) se cargó en {view_ms} ms\n\
         - Última actualización de la biblioteca: {scan}\n\
         - Desglose de esa actualización: {scan_detail}\n\
         - Audio: búfer de {buffer} tramas; cortes en esta sesión: {cuts}\n\
         - Carpeta de datos: {data}\n\
         - Registro de actividad: {log}\n\n\
         ## Servicios en línea\n\n\
         - Pulso se presenta ante LRCLIB, AcoustID y MusicBrainz como: {ua}\n",
        version = env!("CARGO_PKG_VERSION"),
        renderer = if st.renderer.is_empty() { "—" } else { st.renderer.as_str() },
        scan_detail = if st.last_scan_detail.is_empty() { "—".to_string() } else { st.last_scan_detail.clone() },
        startup = st.startup_ms,
        phase_backend = st.phase_backend_ms,
        phase_window = st.phase_new_ms.saturating_sub(st.phase_backend_ms),
        phase_show = st.phase_show_ms,
        total = ui.get_library_count(),
        shown = st.view_count,
        view_ms = st.view_ms,
        buffer = ui.get_audio_buffer(),
        cuts = ui.get_underruns(),
        data = paths::data_dir().display(),
        log = log::log_path().display(),
        ua = pulso_core::USER_AGENT,
    ) + &unreadable_markdown()
}

/// Parte de «Acerca de» con los archivos que no se pudieron leer (se consulta la base de datos).
fn unreadable_markdown() -> String {
    let lib = Library::open(&paths::db_path());
    let Ok(lib) = lib else { return String::new() };
    let mut md = String::new();
    if let Ok((count, list)) = lib.skipped_files(6) {
        if count > 0 {
            md.push_str(&format!(
                "\n## Archivos que no se pueden leer\n\nSon {count}. Pulso no los vuelve a intentar mientras no cambien; los primeros, con el motivo:\n\n"
            ));
            for (path, reason) in list {
                let reason: String = reason.chars().take(110).collect();
                md.push_str(&format!("- {path} — {reason}\n"));
            }
        }
    }
    if let Ok((count, list)) = lib.write_failures(6) {
        if count > 0 {
            md.push_str(&format!(
                "\n## Archivos donde no se pueden guardar etiquetas\n\nSon {count}. Se pueden reproducir, pero no escribir etiquetas en ellos; los primeros, con el motivo:\n\n"
            ));
            for (path, reason) in list {
                let reason: String = reason.chars().take(110).collect();
                md.push_str(&format!("- {path} — {reason}\n"));
            }
        }
    }
    if !md.is_empty() {
        md.push_str("\nLa lista completa, con la ruta de cada archivo, está en «archivos-con-problemas.txt» (botón «Abrir carpeta de datos»).\n");
    }
    md
}

/// Muestra los resultados de una identificación en el diálogo de etiquetas.
fn present_candidates(
    weak: Weak<MainWindow>,
    st: Shared,
    track_id: i64,
    res: Result<Vec<identify::Candidate>, String>,
    empty_msg: String,
    ok_msg: &'static str,
) {
    let _ = weak.upgrade_in_event_loop(move |ui| {
        // Si el diálogo se cerró o se abrió otra pista, el resultado se descarta.
        if st.lock_safe().tags_track.as_ref().map(|t| t.id) != Some(track_id) || !ui.get_tags_open() {
            return;
        }
        match res {
            Err(e) => ui.set_tags_status(format!("No se pudo identificar: {e}").into()),
            Ok(list) if list.is_empty() => ui.set_tags_status(empty_msg.into()),
            Ok(list) => {
                let items: Vec<CandidateItem> = list
                    .iter()
                    .map(|c| CandidateItem { line1: c.line1().into(), line2: c.line2().into() })
                    .collect();
                st.lock_safe().candidates = list;
                ui.set_tags_candidates(model(items));
                ui.set_tags_status(ok_msg.into());
            }
        }
    });
}

/// PULSO_RENDERER=femtovg (GPU, por defecto) o software. Si la ventana no se puede crear
/// con la GPU, se relanza solo en modo software.
fn main() {
    let t0 = Instant::now();
    // Si algo falla de forma inesperada, queda anotado en el registro (Ayuda → Acerca de dice dónde está).
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("FALLO INESPERADO: {info}");
        log::error(&msg);
        eprintln!("{msg}");
    }));
    log::info(&format!("Pulso {} iniciado", env!("CARGO_PKG_VERSION")));
    // «Abrir con Pulso»: Windows entrega la ruta como argumento. Si ya hay una ventana abierta, se le pasa
    // el archivo y esta copia termina; si no, esta copia lo reproducirá cuando esté lista.
    let open_arg = instance::audio_arg(std::env::args_os().skip(1));
    if let Some(p) = &open_arg {
        if instance::send_to_running(std::slice::from_ref(p)) {
            log::info(&format!("archivo enviado a la ventana de Pulso que ya estaba abierta: {}", p.display()));
            return;
        }
    }
    let forced = std::env::var("PULSO_RENDERER").ok();
    let renderer = forced.clone().unwrap_or_else(|| "femtovg".into());
    let _ = slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name(renderer.clone())
        .select();
    let phase_backend_ms = t0.elapsed().as_millis(); // preparar el dibujo (GPU, tipografías del sistema…)
    let ui = match MainWindow::new() {
        Ok(ui) => ui,
        Err(e) => {
            if forced.is_none() {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).env("PULSO_RENDERER", "software").spawn();
                    return;
                }
            }
            panic!("no se pudo crear la ventana: {e}");
        }
    };
    let phase_new_ms = t0.elapsed().as_millis(); // lo que tardó en crearse la ventana (dibujo, tipografías…)
    let bench = std::env::var_os("PULSO_BENCH").is_some();
    let player: PlayerRef = Arc::new(Player::new());

    // Ajustes guardados: tamaños de paneles y columnas, orden, agrupación y búfer de audio.
    let cfg = Settings::load();
    ui.set_sidebar_w(cfg.sidebar_w);
    ui.set_lyrics_w(cfg.lyrics_w);
    ui.set_title_w(cfg.title_w);
    ui.set_artist_w(cfg.artist_w);
    ui.set_sort_col(cfg.sort_col.clone().into());
    ui.set_sort_desc(cfg.sort_desc);
    ui.set_group_artist(cfg.group_artist);
    ui.set_audio_buffer(cfg.audio_buffer as i32);
    player.set_buffer(cfg.audio_buffer);
    player.set_volume(0.8);

    ui.set_sidebar_mode(cfg.sidebar_mode.clone().into());
    ui.set_acoustid_key(cfg.acoustid_key.clone().into());
    ui.set_acoustid_status(
        if cfg.acoustid_key.is_empty() { "Aún no hay clave. Se guarda sola al escribir o pegar." } else { "Clave guardada." }.into(),
    );
    ui.set_auto_scan(cfg.auto_scan);
    ui.set_shuffle(cfg.shuffle);
    ui.set_repeat(cfg.repeat as i32);
    ui.set_compact(cfg.compact_view);
    ui.set_web_site(cfg.web_site as i32);
    ui.set_show_rename(cfg.show_rename_button);
    ui.set_selected_folder(cfg.last_folder.clone().into());
    let st: Shared = Arc::new(Mutex::new(State {
        shuffle: cfg.shuffle,
        repeat: cfg.repeat,
        mode: cfg.sidebar_mode.clone(),
        folder: cfg.last_folder.clone(),
        playlist: -1,
        last_lyric: -2,
        sort_col: cfg.sort_col.clone(),
        sort_desc: cfg.sort_desc,
        group: cfg.group_artist,
        ..Default::default()
    }));

    ui.on_open_folder({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            if let Some(dir) = pick_folder() {
                scan_folder(w.clone(), st.clone(), dir);
            }
        }
    });
    ui.on_search({
        let (w, st) = (ui.as_weak(), st.clone());
        move |q| {
            st.lock_safe().query = q.to_string();
            refresh_view(w.clone(), st.clone());
        }
    });
    ui.on_toggle_folder({
        let (w, st) = (ui.as_weak(), st.clone());
        move |path| {
            let Some(ui) = w.upgrade() else { return };
            let p = path.to_string();
            let moved_selection = {
                let mut g = st.lock_safe();
                if !g.expanded.remove(&p) {
                    g.expanded.insert(p.clone());
                }
                // Si se contrae una carpeta que contiene la seleccionada, la seleccionada pasa a ser ella
                // (como en el Explorador de Windows).
                let hides_selection = !g.expanded.contains(&p)
                    && g.folder.starts_with(&format!("{p}{}", std::path::MAIN_SEPARATOR));
                if hides_selection {
                    g.folder = p.clone();
                }
                hides_selection
            };
            if moved_selection {
                ui.set_selected_folder(path.clone());
                save_settings(&ui);
                refresh_view(w.clone(), st.clone());
            }
            apply_folder_rows(&ui, &st);
        }
    });
    ui.on_folder_selected({
        let (w, st) = (ui.as_weak(), st.clone());
        move |path| {
            st.lock_safe().folder = path.to_string();
            if let Some(ui) = w.upgrade() {
                ui.set_selected_folder(path.clone());
                save_settings(&ui); // se recuerda la última carpeta abierta
            }
            refresh_view(w.clone(), st.clone());
        }
    });
    // Clic en una cabecera: ascendente → descendente → orden de carpeta.
    ui.on_header_clicked({
        let (w, st) = (ui.as_weak(), st.clone());
        move |col| {
            let Some(ui) = w.upgrade() else { return };
            {
                let mut g = st.lock_safe();
                if g.sort_col != col.as_str() {
                    g.sort_col = col.to_string();
                    g.sort_desc = false;
                } else if !g.sort_desc {
                    g.sort_desc = true;
                } else {
                    g.sort_col.clear();
                    g.sort_desc = false;
                }
                ui.set_sort_col(g.sort_col.clone().into());
                ui.set_sort_desc(g.sort_desc);
            }
            save_settings(&ui);
            refresh_view(w.clone(), st.clone());
        }
    });
    ui.on_toggle_group({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let group = {
                let mut g = st.lock_safe();
                g.group = !g.group;
                g.group
            };
            ui.set_group_artist(group);
            save_settings(&ui);
            refresh_view(w.clone(), st.clone());
        }
    });
    ui.on_layout_changed({
        let w = ui.as_weak();
        move || {
            if let Some(ui) = w.upgrade() {
                save_settings(&ui);
            }
        }
    });
    ui.on_set_buffer({
        let (w, p) = (ui.as_weak(), player.clone());
        move |n| {
            let Some(ui) = w.upgrade() else { return };
            ui.set_audio_buffer(n);
            p.set_buffer(n.max(1024) as u32);
            save_settings(&ui);
        }
    });
    ui.on_play_track({
        let (w, st, p) = (ui.as_weak(), st.clone(), player.clone());
        move |i| {
            if let Some(ui) = w.upgrade() {
                play_at(&ui, &st, &p, i.max(0) as usize);
            }
        }
    });
    ui.on_toggle_play({
        let (w, st, p) = (ui.as_weak(), st.clone(), player.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            match p.status().state {
                PlayState::Playing => {
                    p.pause();
                    ui.set_playing(false);
                }
                PlayState::Paused => {
                    p.resume();
                    ui.set_playing(true);
                }
                PlayState::Stopped => {
                    let idx = {
                        let g = st.lock_safe();
                        g.view.iter().position(|t| Some(t.id) == cur_id(&g))
                    };
                    if let Some(i) = idx {
                        play_at(&ui, &st, &p, i);
                    }
                }
            }
        }
    });
    ui.on_next({
        let (w, st, p) = (ui.as_weak(), st.clone(), player.clone());
        move || {
            if let Some(ui) = w.upgrade() {
                step(&ui, &st, &p, 1, false);
            }
        }
    });
    ui.on_prev({
        let (w, st, p) = (ui.as_weak(), st.clone(), player.clone());
        move || {
            if let Some(ui) = w.upgrade() {
                step(&ui, &st, &p, -1, false);
            }
        }
    });
    ui.on_seek({
        let (st, p) = (st.clone(), player.clone());
        move |f| {
            let cur = st.lock_safe().current.as_ref().map(|t| Duration::from_millis(t.duration_ms));
            if let Some(d) = p.status().duration.or(cur) {
                p.seek(d.mul_f32(f.clamp(0.0, 1.0)));
            }
        }
    });
    ui.on_volume_changed({
        let p = player.clone();
        move |v| p.set_volume(v)
    });

    // ---- Listas de reproducción ----
    ui.on_mode_changed({
        let (w, st) = (ui.as_weak(), st.clone());
        move |mode| {
            let Some(ui) = w.upgrade() else { return };
            st.lock_safe().mode = mode.to_string();
            ui.set_sidebar_mode(mode);
            ui.set_status_text("".into());
            save_settings(&ui);
            refresh_playlists(w.clone());
            refresh_view(w.clone(), st.clone());
        }
    });
    ui.on_playlist_selected({
        let (w, st) = (ui.as_weak(), st.clone());
        move |id| {
            let Some(ui) = w.upgrade() else { return };
            st.lock_safe().playlist = id as i64;
            ui.set_selected_playlist(id);
            ui.set_status_text("".into());
            refresh_view(w.clone(), st.clone());
        }
    });
    ui.on_new_playlist({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            st.lock_safe().input = InputKind::New;
            ui.set_input_title("Nueva lista".into());
            ui.set_input_text("".into());
            ui.set_input_open(true);
        }
    });
    ui.on_rename_playlist({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let id = ui.get_selected_playlist();
            let name = ui.get_playlists().iter().find(|p| p.id == id).map(|p| p.name).unwrap_or_default();
            st.lock_safe().input = InputKind::Rename;
            ui.set_input_title("Renombrar lista".into());
            ui.set_input_text(name);
            ui.set_input_open(true);
        }
    });
    ui.on_input_accepted({
        let (w, st) = (ui.as_weak(), st.clone());
        move |text| {
            let Some(ui) = w.upgrade() else { return };
            let (kind, selected) = (st.lock_safe().input, ui.get_selected_playlist() as i64);
            let name = text.trim().to_string();
            if name.is_empty() {
                return;
            }
            ui.set_input_open(false);
            st.lock_safe().input = InputKind::None;
            let (weak, st) = (w.clone(), st.clone());
            thread::spawn(move || {
                let res = Library::open(&paths::db_path()).and_then(|lib| match kind {
                    InputKind::New => lib.create_playlist(&name).map(Some),
                    InputKind::Rename => lib.rename_playlist(selected, &name).map(|_| None),
                    InputKind::None => Ok(None),
                });
                match res {
                    Ok(new_id) => {
                        refresh_playlists(weak.clone());
                        if let Some(id) = new_id {
                            st.lock_safe().playlist = id;
                            let _ = weak.upgrade_in_event_loop(move |ui| ui.set_selected_playlist(id as i32));
                            refresh_view(weak, st);
                        }
                    }
                    Err(e) => say(weak, format!("No se pudo guardar la lista: {e}")),
                }
            });
        }
    });
    ui.on_delete_playlist({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let id = ui.get_selected_playlist();
            let name = ui.get_playlists().iter().find(|p| p.id == id).map(|p| p.name).unwrap_or_default();
            st.lock_safe().confirm = ConfirmKind::DeleteList;
            ui.set_confirm_text(format!("¿Eliminar la lista «{name}»? Las canciones no se borran de tu disco.").into());
            ui.set_confirm_button("Eliminar lista".into());
            ui.set_confirm_open(true);
        }
    });
    ui.on_confirm_accepted({
        let (w, st, p) = (ui.as_weak(), st.clone(), player.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            ui.set_confirm_open(false);
            let kind = std::mem::take(&mut st.lock_safe().confirm);
            let (weak, st) = (w.clone(), st.clone());
            match kind {
                ConfirmKind::None => {}
                ConfirmKind::ReplaceLyrics => {
                    let tr = st.lock_safe().current.clone();
                    if let Some(tr) = tr {
                        search_lyrics_again(weak, st, tr);
                    }
                }
                ConfirmKind::ResetSettings => {
                    // Se conserva la clave de AcoustID, que el usuario pegó a mano.
                    let cfg = Settings { acoustid_key: ui.get_acoustid_key().to_string(), ..Settings::default() };
                    if let Err(e) = cfg.save() {
                        log::error(&format!("no se pudieron restablecer los ajustes: {e}"));
                    }
                    log::info("ajustes restablecidos por el usuario");
                    ui.set_sidebar_w(cfg.sidebar_w);
                    ui.set_lyrics_w(cfg.lyrics_w);
                    ui.set_title_w(cfg.title_w);
                    ui.set_artist_w(cfg.artist_w);
                    ui.set_sort_col(cfg.sort_col.clone().into());
                    ui.set_sort_desc(cfg.sort_desc);
                    ui.set_group_artist(cfg.group_artist);
                    ui.set_audio_buffer(cfg.audio_buffer as i32);
                    ui.set_sidebar_mode(cfg.sidebar_mode.clone().into());
                    ui.invoke_folder_selected("".into());
                    ui.set_auto_scan(cfg.auto_scan);
                    ui.set_shuffle(cfg.shuffle);
                    ui.set_repeat(cfg.repeat as i32);
                    ui.set_compact(cfg.compact_view);
                    ui.set_web_site(cfg.web_site as i32);
                    ui.set_show_rename(cfg.show_rename_button);
                    p.set_buffer(cfg.audio_buffer);
                    {
                        let mut g = st.lock_safe();
                        g.mode = cfg.sidebar_mode.clone();
                        g.sort_col = cfg.sort_col.clone();
                        g.sort_desc = cfg.sort_desc;
                        g.group = cfg.group_artist;
                        g.shuffle = cfg.shuffle;
                        g.repeat = cfg.repeat;
                        g.order_gen = u64::MAX;
                    }
                    ui.window().set_maximized(false);
                    apply_window_geometry(&ui, &cfg);
                    ui.set_status_text("Ajustes restablecidos a sus valores iniciales.".into());
                    refresh_view(weak, st);
                }
                ConfirmKind::DeleteList => {
                    let id = ui.get_selected_playlist() as i64;
                    ui.set_selected_playlist(-1);
                    ui.set_status_text("".into());
                    st.lock_safe().playlist = -1;
                    thread::spawn(move || {
                        if let Err(e) = Library::open(&paths::db_path()).and_then(|mut lib| lib.delete_playlist(id)) {
                            say(weak.clone(), format!("No se pudo eliminar la lista: {e}"));
                        }
                        refresh_playlists(weak.clone());
                        refresh_view(weak, st);
                    });
                }
                ConfirmKind::RemoveRoot(path) => {
                    thread::spawn(move || {
                        let msg = match Library::open(&paths::db_path()).and_then(|mut lib| lib.remove_root(&path)) {
                            Ok(n) => {
                                log::info(&format!("carpeta quitada de la biblioteca: {path} ({n} canciones)"));
                                format!("Carpeta quitada de la biblioteca ({n} canciones). Tus archivos no se tocaron.")
                            }
                            Err(e) => format!("No se pudo quitar la carpeta: {e}"),
                        };
                        say(weak.clone(), msg);
                        refresh_all(weak, st);
                    });
                }
            }
        }
    });
    ui.on_reset_settings({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            st.lock_safe().confirm = ConfirmKind::ResetSettings;
            ui.set_confirm_text(
                "¿Restablecer los ajustes? Los tamaños de paneles y columnas, el orden, la vista compacta, el botón de renombrar, el búfer de audio, aleatorio y repetir, y la posición de la ventana vuelven a sus valores iniciales. Tu biblioteca, tus listas, tus letras y tu clave de AcoustID no se tocan."
                    .into(),
            );
            ui.set_confirm_button("Restablecer".into());
            ui.set_confirm_open(true);
        }
    });
    ui.on_refresh_lyrics({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let Some(tr) = st.lock_safe().current.clone() else { return };
            if lyrics::load_local(Path::new(&tr.path)).is_some() {
                // Ya hay una letra guardada (quizá corregida a mano): se pide confirmación antes de reemplazarla.
                st.lock_safe().confirm = ConfirmKind::ReplaceLyrics;
                ui.set_confirm_text("Ya hay una letra guardada para esta canción. ¿Buscarla de nuevo y reemplazarla? Si la corregiste a mano, se perderá.".into());
                ui.set_confirm_button("Buscar y reemplazar".into());
                ui.set_confirm_open(true);
            } else {
                search_lyrics_again(w.clone(), st.clone(), tr);
            }
        }
    });
    ui.on_toggle_compact({
        let w = ui.as_weak();
        move || {
            let Some(ui) = w.upgrade() else { return };
            ui.set_compact(!ui.get_compact());
            save_settings(&ui);
        }
    });
    ui.on_add_row({
        let (w, st) = (ui.as_weak(), st.clone());
        move |index| {
            let Some(ui) = w.upgrade() else { return };
            let Some(tr) = st.lock_safe().view.get(index.max(0) as usize).cloned() else { return };
            ui.set_pick_title(format!("Añadir «{}» a…", tr.title).into());
            ui.set_pick_new_name("".into());
            st.lock_safe().pending_paths = vec![tr.path];
            ui.set_pick_open(true);
        }
    });
    ui.on_add_all({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let paths: Vec<String> = st.lock_safe().view.iter().map(|t| t.path.clone()).collect();
            ui.set_pick_title(format!("Añadir las {} canciones que ves a…", paths.len()).into());
            ui.set_pick_new_name("".into());
            st.lock_safe().pending_paths = paths;
            ui.set_pick_open(true);
        }
    });
    // Añade `pending_paths` a una lista existente o recién creada y avisa del resultado.
    fn add_pending(weak: Weak<MainWindow>, st: Shared, target: Result<i64, String>) {
        let paths = std::mem::take(&mut st.lock_safe().pending_paths);
        thread::spawn(move || {
            let msg = match target {
                Err(e) => format!("No se pudo crear la lista: {e}"),
                Ok(id) => Library::open(&paths::db_path())
                    .and_then(|mut lib| {
                        let added = lib.add_to_playlist(id, &paths)?;
                        let name = lib.playlists()?.into_iter().find(|l| l.id == id).map(|l| l.name).unwrap_or_default();
                        Ok((added, name))
                    })
                    .map(|(added, name)| {
                        let skipped = paths.len() - added;
                        match (added, skipped) {
                            (0, _) => format!("Ya estaban todas en «{name}»."),
                            (n, 0) => format!("Añadidas {n} a «{name}»."),
                            (n, k) => format!("Añadidas {n} a «{name}» ({k} ya estaban)."),
                        }
                    })
                    .unwrap_or_else(|e| format!("No se pudo añadir: {e}")),
            };
            say(weak.clone(), msg);
            refresh_playlists(weak);
        });
    }
    ui.on_pick_playlist({
        let (w, st) = (ui.as_weak(), st.clone());
        move |id| {
            if let Some(ui) = w.upgrade() {
                ui.set_pick_open(false);
            }
            add_pending(w.clone(), st.clone(), Ok(id as i64));
        }
    });
    ui.on_pick_new({
        let (w, st) = (ui.as_weak(), st.clone());
        move |name| {
            let name = name.trim().to_string();
            if name.is_empty() {
                return;
            }
            if let Some(ui) = w.upgrade() {
                ui.set_pick_open(false);
            }
            let created = Library::open(&paths::db_path())
                .and_then(|lib| lib.create_playlist(&name))
                .map_err(|e| e.to_string());
            add_pending(w.clone(), st.clone(), created);
        }
    });
    ui.on_remove_row({
        let (w, st) = (ui.as_weak(), st.clone());
        move |index| {
            let (tr, playlist) = {
                let g = st.lock_safe();
                (g.view.get(index.max(0) as usize).cloned(), g.playlist)
            };
            let Some(tr) = tr else { return };
            let (weak, st) = (w.clone(), st.clone());
            thread::spawn(move || {
                let _ = Library::open(&paths::db_path()).and_then(|lib| lib.remove_from_playlist(playlist, &tr.path));
                refresh_playlists(weak.clone());
                refresh_view(weak, st);
            });
        }
    });

    // ---- Identificación (AcoustID): solo se guarda la clave del usuario ----
    ui.on_save_acoustid({
        let w = ui.as_weak();
        move |key| {
            let Some(ui) = w.upgrade() else { return };
            // Solo letras y números; los espacios o saltos de línea al pegar se descartan.
            let clean: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            if clean != key.as_str() {
                ui.set_acoustid_key(clean.clone().into()); // solo si cambió, para no mover el cursor al escribir
            }
            ui.set_acoustid_status(
                if clean.is_empty() { "Sin clave. Se guarda sola al escribir o pegar." } else { "Clave guardada automáticamente." }
                    .into(),
            );
            save_settings(&ui);
        }
    });
    ui.on_open_acoustid_page(|| open_url("https://acoustid.org/new-application"));

    // ---- Carpetas de música y actualización ----
    ui.on_remove_root({
        let (w, st) = (ui.as_weak(), st.clone());
        move |path| {
            let Some(ui) = w.upgrade() else { return };
            st.lock_safe().confirm = ConfirmKind::RemoveRoot(path.to_string());
            ui.set_confirm_text(
                format!("¿Quitar la carpeta «{path}» de la biblioteca? Tus archivos de música no se tocan: solo dejan de aparecer en Pulso hasta que vuelvas a agregarla.").into(),
            );
            ui.set_confirm_button("Quitar carpeta".into());
            ui.set_confirm_open(true);
        }
    });
    ui.on_rescan_all({
        let (w, st) = (ui.as_weak(), st.clone());
        move || rescan_all(w.clone(), st.clone(), true)
    });
    ui.on_toggle_show_rename({
        let w = ui.as_weak();
        move || {
            let Some(ui) = w.upgrade() else { return };
            ui.set_show_rename(!ui.get_show_rename());
            save_settings(&ui);
        }
    });
    ui.on_open_rename({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let (folder, playing) = {
                let g = st.lock_safe();
                (g.folder.clone(), g.current.as_ref().map(|t| t.path.clone()))
            };
            if ui.get_sidebar_mode() != "folders" || folder.is_empty() {
                return;
            }
            st.lock_safe().rename_plan = None;
            ui.set_rename_folder(folder.clone().into());
            ui.set_rename_rows(model(vec![]));
            ui.set_rename_status("".into());
            ui.set_rename_summary("Revisando la carpeta…".into());
            ui.set_rename_done(false);
            ui.set_rename_busy(true);
            ui.set_rename_undo_label(undo_label().into());
            ui.set_rename_open(true);
            let (weak, st2) = (w.clone(), st.clone());
            thread::spawn(move || {
                let prefix = format!("{folder}{}", std::path::MAIN_SEPARATOR);
                let tracks = Library::open(&paths::db_path())
                    .and_then(|l| l.search_in("", &prefix, 1_000_000))
                    .unwrap_or_default();
                let plan = pulso_core::rename::plan_folder(Path::new(&folder), &tracks, playing.as_deref());
                let summary = rename_summary(&plan);
                let rows: Vec<RenameRow> = plan
                    .items
                    .iter()
                    .map(|i| RenameRow {
                        from: file_name_of(&i.from).into(),
                        to: file_name_of(&i.to).into(),
                        suffixed: i.suffixed,
                    })
                    .collect();
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    st2.lock_safe().rename_plan = Some(plan);
                    ui.set_rename_summary(summary.into());
                    ui.set_rename_rows(model(rows));
                    ui.set_rename_busy(false);
                });
            });
        }
    });
    ui.on_rename_apply({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let Some(plan) = st.lock_safe().rename_plan.take() else { return };
            if plan.items.is_empty() {
                return;
            }
            ui.set_rename_busy(true);
            ui.set_rename_status("Renombrando…".into());
            let (weak, st2) = (w.clone(), st.clone());
            thread::spawn(move || {
                let pairs: Vec<(PathBuf, PathBuf)> = plan.items.iter().map(|i| (i.from.clone(), i.to.clone())).collect();
                let (done, failed, first) = run_renames(&pairs, &plan.dir, true);
                let mut msg = format!("Listo: {done} archivo(s) renombrados.");
                if failed > 0 {
                    msg.push_str(&format!(" {failed} no se pudieron renombrar (ver el registro). Por ejemplo, {first}."));
                }
                let (weak2, st3) = (weak.clone(), st2.clone());
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.set_rename_rows(model(vec![]));
                    ui.set_rename_summary("".into());
                    ui.set_rename_status(msg.into());
                    ui.set_rename_undo_label(undo_label().into());
                    ui.set_rename_done(true);
                    ui.set_rename_busy(false);
                });
                refresh_all(weak2, st3);
            });
        }
    });
    ui.on_rename_undo({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let Some(batch) = pulso_core::rename::last_batch() else { return };
            ui.set_rename_busy(true);
            ui.set_rename_rows(model(vec![]));
            ui.set_rename_summary("".into());
            ui.set_rename_status("Deshaciendo…".into());
            let (weak, st2) = (w.clone(), st.clone());
            thread::spawn(move || {
                let pairs: Vec<(PathBuf, PathBuf)> = batch.pairs.iter().map(|(old, new)| (new.clone(), old.clone())).collect();
                let dir = batch.pairs.first().and_then(|(old, _)| old.parent().map(|p| p.to_path_buf())).unwrap_or_default();
                let (done, failed, first) = run_renames(&pairs, &dir, false);
                if failed == 0 {
                    let _ = pulso_core::rename::mark_undone(&batch.id);
                }
                let mut msg = format!("Deshecho: {done} archivo(s) recuperaron su nombre anterior.");
                if failed > 0 {
                    msg.push_str(&format!(" {failed} no se pudieron devolver (ver el registro). Por ejemplo, {first}."));
                }
                let (weak2, st3) = (weak.clone(), st2.clone());
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.set_rename_status(msg.into());
                    ui.set_rename_undo_label(undo_label().into());
                    ui.set_rename_done(true);
                    ui.set_rename_busy(false);
                });
                refresh_all(weak2, st3);
            });
        }
    });
    ui.on_toggle_auto_scan({
        let w = ui.as_weak();
        move || {
            let Some(ui) = w.upgrade() else { return };
            ui.set_auto_scan(!ui.get_auto_scan());
            save_settings(&ui);
        }
    });

    // ---- Aleatorio y repetir ----
    ui.on_toggle_shuffle({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let on = !ui.get_shuffle();
            ui.set_shuffle(on);
            {
                let mut g = st.lock_safe();
                g.shuffle = on;
                g.order_gen = u64::MAX; // fuerza un orden nuevo
            }
            save_settings(&ui);
        }
    });
    ui.on_cycle_repeat({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let next = (ui.get_repeat() + 1) % 3;
            ui.set_repeat(next);
            st.lock_safe().repeat = next as u8;
            save_settings(&ui);
        }
    });

    // ---- Identificar canción (AcoustID) ----
    ui.on_identify_track({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let key = ui.get_acoustid_key().to_string();
            let Some(tr) = st.lock_safe().tags_track.clone() else { return };
            if key.trim().is_empty() {
                ui.set_tags_status("Primero pega tu clave de AcoustID en Ajustes.".into());
                return;
            }
            ui.set_tags_candidates(model(vec![]));
            ui.set_tags_status("Identificando por sonido… puede tardar unos segundos.".into());
            let (weak, st) = (w.clone(), st.clone());
            thread::spawn(move || {
                match identify::identify(Path::new(&tr.path), &key, (tr.duration_ms / 1000) as u32) {
                    Ok(l) => {
                        let empty = if l.matches > 0 {
                            "AcoustID reconoce esta grabación, pero aún no tiene sus datos (título y artista). Prueba «Buscar por nombre»."
                        } else {
                            "AcoustID no tiene esta canción. Prueba «Buscar por nombre»."
                        };
                        present_candidates(weak, st, tr.id, Ok(l.candidates), empty.into(), "Elige la que corresponde; luego revisa y guarda.");
                    }
                    Err(e) => {
                        log::error(&format!("identificación de {} falló: {e}", tr.path));
                        present_candidates(weak, st, tr.id, Err(e.to_string()), String::new(), "");
                    }
                }
            });
        }
    });
    ui.on_reveal_tag_file({
        let st = st.clone();
        move || {
            if let Some(tr) = st.lock_safe().tags_track.clone() {
                reveal_in_folder(&tr.path);
            }
        }
    });
    ui.on_search_by_name({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let Some(tr) = st.lock_safe().tags_track.clone() else { return };
            // Bloqueado mientras hay una búsqueda en curso (un doble clic enviaría dos consultas casi a la vez,
            // algo que MusicBrainz castiga) y hasta que termine la cuenta regresiva.
            if ui.get_name_searching() || !musicbrainz::cooldown_remaining().is_zero() {
                return;
            }
            // Se usan los datos que ves en los campos (puedes corregirlos antes de buscar).
            let (mut artist, mut title) = (ui.get_tags_artist().to_string(), ui.get_tags_title().to_string());
            if artist.trim().is_empty() {
                (artist, title) = lyrics::guess_artist_title(&title);
            }
            let clean = |s: &str| s.trim().trim_matches(|c: char| c.is_whitespace() || "-–—_.".contains(c)).to_string();
            artist = clean(&artist);
            title = clean(&title);
            if title.trim().is_empty() {
                ui.set_tags_status("Escribe al menos el título para buscar por nombre.".into());
                return;
            }
            ui.set_tags_candidates(model(vec![]));
            ui.set_tags_status("Buscando por nombre en MusicBrainz…".into());
            ui.set_name_searching(true);
            let (weak, st) = (w.clone(), st.clone());
            thread::spawn(move || {
                let progress = weak.clone();
                let res = musicbrainz::search_with_progress(&artist, &title, move |n, total| {
                    let _ = progress.upgrade_in_event_loop(move |ui| {
                        ui.set_tags_status(format!("MusicBrainz está ocupado; reintentando ({n} de {total})…").into());
                    });
                });
                match &res {
                    Ok(list) => log::info(&format!("búsqueda por nombre «{artist}» / «{title}»: {} resultados", list.len())),
                    Err(e) => log::error(&format!("búsqueda por nombre «{artist}» / «{title}» falló: {e}")),
                }
                let weak_done = weak.clone();
                present_candidates(
                    weak,
                    st,
                    tr.id,
                    res.map_err(|e| e.to_string()),
                    "MusicBrainz no encontró nada con ese título y artista. Corrígelos arriba y vuelve a probar.".into(),
                    "Resultados por nombre: elige la que corresponde; luego revisa y guarda.",
                );
                let _ = weak_done.upgrade_in_event_loop(|ui| ui.set_name_searching(false));
            });
        }
    });
    ui.on_pick_candidate({
        let (w, st) = (ui.as_weak(), st.clone());
        move |i| {
            let Some(ui) = w.upgrade() else { return };
            let Some(c) = st.lock_safe().candidates.get(i.max(0) as usize).cloned() else { return };
            ui.set_tags_title(c.title.into());
            ui.set_tags_artist(c.artist.into());
            ui.set_tags_album(c.album.into());
            ui.set_tags_status("Revisa los datos y pulsa «Guardar en el archivo».".into());
        }
    });

    // ---- Ayuda, créditos y diagnóstico ----
    let mut titles: Vec<HelpTopic> = help::PAGES.iter().map(|p| HelpTopic { title: help::title_of(p).into() }).collect();
    titles.push(HelpTopic { title: "Acerca de y diagnóstico".into() });
    ui.set_help_topics(model(titles));
    ui.on_help_select({
        let (w, st) = (ui.as_weak(), st.clone());
        move |i| {
            let Some(ui) = w.upgrade() else { return };
            let i = i.max(0) as usize;
            let md = if i < help::PAGES.len() { help::PAGES[i].to_string() } else { about_markdown(&st.lock_safe(), &ui) };
            let lines: Vec<HelpLine> =
                help::parse(&md).into_iter().map(|l| HelpLine { kind: l.kind, text: l.text.into() }).collect();
            ui.set_help_lines(model(lines));
        }
    });
    ui.on_open_data_folder(|| open_path(&paths::data_dir()));

    // ---- Editor de letras ----
    ui.on_edit_lyrics({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let Some(tr) = st.lock_safe().current.clone() else { return };
            let (artist, title) = names_for(&tr, true);
            ui.set_edit_name(format!("Pista: {}", tr.title).into());
            ui.set_edit_artist(artist.into());
            ui.set_edit_title(title.into());
            ui.set_edit_text(lyrics::load_local(Path::new(&tr.path)).unwrap_or_default().into());
            ui.set_edit_status("Escribe o pega la letra. Si tiene marcas [mm:ss.xx] se sincroniza.".into());
            ui.set_editing(true);
            st.lock_safe().edit_track = Some(tr);
        }
    });
    ui.on_search_lyrics({
        let (w, st) = (ui.as_weak(), st.clone());
        move |artist, title| {
            let Some(tr) = st.lock_safe().edit_track.clone() else { return };
            if let Some(ui) = w.upgrade() {
                ui.set_edit_status("Buscando…".into());
            }
            let (artist, title, weak) = (artist.to_string(), title.to_string(), w.clone());
            thread::spawn(move || {
                let r = lyrics::fetch(&artist, &title, &tr.album, Some(tr.duration_ms / 1000));
                let _ = weak.upgrade_in_event_loop(move |ui| match r {
                    Ok(Some(l)) => match l.best_text() {
                        Some(text) => {
                            ui.set_edit_text(text.into());
                            ui.set_edit_status("Letra encontrada: revísala y pulsa Guardar.".into());
                        }
                        None => ui.set_edit_status("Esa canción figura como instrumental.".into()),
                    },
                    Ok(None) => ui.set_edit_status(
                        "No se encontró. Cambia artista o título, o usa «Buscar en la web» y pega la letra.".into(),
                    ),
                    Err(e) => ui.set_edit_status(format!("Error: {e}").into()),
                });
            });
        }
    });
    ui.on_web_lyrics({
        let w = ui.as_weak();
        move |artist, title| {
            let site = w.upgrade().map(|u| u.get_web_site().max(0) as usize).unwrap_or(0);
            open_url(&lyrics::web_search_url_for(site, &artist, &title));
        }
    });
    ui.on_save_lyrics({
        let (w, st) = (ui.as_weak(), st.clone());
        move |text| {
            let Some(ui) = w.upgrade() else { return };
            let Some(tr) = st.lock_safe().edit_track.clone() else { return };
            if let Err(e) = lyrics::save_local(Path::new(&tr.path), &text) {
                ui.set_edit_status(format!("No se pudo guardar: {e}").into());
                return;
            }
            ui.set_editing(false);
            if cur_id(&st.lock_safe()) == Some(tr.id) {
                apply_lyrics_text(&ui, &st, &text);
            }
        }
    });
    ui.on_delete_lyrics({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let Some(tr) = st.lock_safe().current.clone() else { return };
            match lyrics::save_local(Path::new(&tr.path), "") {
                Ok(()) => {
                    apply_lyrics_text(&ui, &st, "");
                    ui.set_lyrics_status("Letra eliminada.".into());
                }
                Err(e) => ui.set_lyrics_status(format!("No se pudo eliminar: {e}").into()),
            }
        }
    });

    // ---- Editor de etiquetas ----
    ui.on_edit_tags({
        let (w, st) = (ui.as_weak(), st.clone());
        move |index| {
            let Some(ui) = w.upgrade() else { return };
            let Some(tr) = st.lock_safe().view.get(index.max(0) as usize).cloned() else { return };
            ui.set_tags_title(tr.title.clone().into());
            ui.set_tags_album(tr.album.clone().into());
            ui.set_tags_path(tr.path.clone().into());
            if lyrics::is_junk_artist(&tr.artist) {
                // El artista de la etiqueta no sirve («09», vacío…): se sugiere el de la carpeta, a la vista.
                let roots = Library::open(&paths::db_path()).and_then(|l| l.roots()).unwrap_or_default();
                match lyrics::artist_hint_from_path(&tr.path, &roots) {
                    Some(hint) => {
                        ui.set_tags_artist(hint.clone().into());
                        let why = if tr.artist.trim().is_empty() {
                            "La etiqueta de artista está vacía".to_string()
                        } else {
                            format!("La etiqueta de artista no sirve («{}»)", tr.artist.trim())
                        };
                        ui.set_tags_status(
                            format!("{why}. Se sugiere «{hint}» por la carpeta donde está la canción: revísalo.").into(),
                        );
                    }
                    None => {
                        ui.set_tags_artist("".into());
                        ui.set_tags_status("Los cambios se escriben dentro del archivo de música.".into());
                    }
                }
            } else {
                ui.set_tags_artist(tr.artist.clone().into());
                ui.set_tags_status("Los cambios se escriben dentro del archivo de música.".into());
            }
            ui.set_tags_candidates(model(vec![]));
            ui.set_tags_open(true);
            {
                let mut g = st.lock_safe();
                g.tags_track = Some(tr);
                g.candidates.clear();
            }
        }
    });
    ui.on_save_tags({
        let (w, st, p) = (ui.as_weak(), st.clone(), player.clone());
        move |title, artist, album| {
            let Some(tr) = st.lock_safe().tags_track.clone() else { return };
            if let Some(ui) = w.upgrade() {
                ui.set_tags_status("Guardando…".into());
            }
            let (title, artist, album) = (title.to_string(), artist.to_string(), album.to_string());
            let (weak, st, p) = (w.clone(), st.clone(), p.clone());
            thread::spawn(move || {
                // Windows no deja escribir un archivo abierto: si es el que suena, se suelta un
                // instante y se retoma en el mismo punto.
                let is_current = cur_id(&st.lock_safe()) == Some(tr.id);
                let before = p.status();
                if is_current {
                    p.stop();
                    thread::sleep(Duration::from_millis(300));
                }
                let result = Library::open(&paths::db_path())
                    .and_then(|lib| lib.apply_tags(tr.id, Path::new(&tr.path), &title, &artist, &album));
                if is_current {
                    p.play(&tr.path);
                    p.seek(before.position);
                    if before.state == PlayState::Paused {
                        p.pause();
                    }
                }
                // Si falla, se explica en castellano y se anota en el registro qué había dentro del archivo.
                let err_text: String = match &result {
                    Err(e) => {
                        let raw = e.to_string();
                        log::error(&format!(
                            "no se pudieron guardar las etiquetas de {}: {raw} ({})",
                            tr.path,
                            pulso_core::library::describe_head(Path::new(&tr.path))
                        ));
                        // También entra en la lista de archivos con problemas (no solo en el registro).
                        let reason = pulso_core::library::save_failure_reason(Path::new(&tr.path), &raw);
                        let _ = Library::open(&paths::db_path()).and_then(|l| l.mark_write_failure(Path::new(&tr.path), &reason));
                        pulso_core::library::explain_save_error(Path::new(&tr.path), &raw)
                    }
                    Ok(()) => String::new(),
                };
                write_problem_list();
                let tr_id = tr.id;
                let _ = weak.upgrade_in_event_loop(move |ui| match result {
                    Ok(()) => {
                        ui.set_tags_open(false);
                        st.lock_safe().focus_track = Some(tr_id);
                        if is_current {
                            let mut g = st.lock_safe();
                            if let Some(c) = g.current.as_mut() {
                                c.title = if title.trim().is_empty() { c.title.clone() } else { title.trim().to_string() };
                                c.artist = artist.trim().to_string();
                                c.album = album.trim().to_string();
                                ui.set_now_title(c.title.clone().into());
                                ui.set_now_artist(c.artist.clone().into());
                            }
                        }
                        refresh_view(ui.as_weak(), st.clone());
                    }
                    Err(_) => ui.set_tags_status(err_text.into()),
                });
            });
        }
    });

    // Un solo temporizador de 250 ms: posición, barra de progreso, letra y paso a la siguiente pista.
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), {
        let (w, st, p) = (ui.as_weak(), st.clone(), player.clone());
        move || {
            let Some(ui) = w.upgrade() else { return };
            let s = p.status();
            {
                let mut g = st.lock_safe();
                let wait = musicbrainz::cooldown_remaining();
                ui.set_name_wait(if wait.is_zero() { 0 } else { ((wait.as_millis() + 999) / 1000) as i32 });
                if let Some(e) = &s.error {
                    ui.set_status_text(e.clone().into());
                    g.audio_error = true;
                } else if g.audio_error {
                    ui.set_status_text("".into()); // el audio se recuperó: se quita el aviso
                    g.audio_error = false;
                }
                if s.underruns != g.last_underruns {
                    g.last_underruns = s.underruns;
                    ui.set_underruns(s.underruns as i32);
                    if bench {
                        eprintln!("[bench] cortes de audio acumulados: {}", s.underruns);
                    }
                }
                if let Some(cur) = g.current.clone() {
                    ui.set_playing(s.state == PlayState::Playing);
                    let dur = s.duration.unwrap_or(Duration::from_millis(cur.duration_ms));
                    ui.set_position_text(fmt_time(s.position).into());
                    ui.set_progress(if dur.as_secs_f32() > 0.0 {
                        (s.position.as_secs_f32() / dur.as_secs_f32()).min(1.0)
                    } else {
                        0.0
                    });
                    if !g.synced.is_empty() {
                        let idx = lyrics::current_line(&g.synced, s.position).map(|i| i as i64).unwrap_or(-1);
                        if idx != g.last_lyric {
                            update_lyric_highlight(&ui, &mut g, idx);
                        }
                    }
                }
            }
            if p.take_finished() {
                step(&ui, &st, &p, 1, true);
            }
        }
    });

    // Otras copias de Pulso («Abrir con Pulso» con una ventana ya abierta) envían aquí sus archivos.
    {
        let (w, st, p) = (ui.as_weak(), st.clone(), player.clone());
        instance::listen(move |path| {
            let (w2, st, p) = (w.clone(), st.clone(), p.clone());
            let _ = w.upgrade_in_event_loop(move |_| open_external(w2, st, p, path));
        });
    }
    if let Some(path) = open_arg {
        let (w, st, p) = (ui.as_weak(), st.clone(), player.clone());
        slint::Timer::single_shot(Duration::from_millis(300), move || open_external(w, st, p, path));
    }

    // La biblioteca se carga cuando la ventana ya está a la vista: así el arranque no compite por el
    // disco y el procesador con la propia ventana (en equipos de 2 núcleos con disco duro se nota).
    {
        let (weak, st, auto_scan) = (ui.as_weak(), st.clone(), cfg.auto_scan);
        slint::Timer::single_shot(Duration::from_millis(40), move || {
            refresh_folders(weak.clone(), st.clone());
            refresh_playlists(weak.clone());
            refresh_roots(weak.clone());
            refresh_view(weak.clone(), st.clone());
            if auto_scan {
                rescan_all(weak, st, false); // en segundo plano; solo relee lo que cambió
            }
        });
    }

    // Tiempo de arranque (se muestra en Ayuda → Acerca de y diagnóstico).
    let phase_show_cell = Arc::new(AtomicU64::new(0));
    {
        let phase_show_cell = phase_show_cell.clone();
        let st = st.clone();
        let renderer = renderer.clone();
        slint::Timer::single_shot(Duration::from_millis(0), move || {
            let ms = t0.elapsed().as_millis();
            {
                let mut g = st.lock_safe();
                g.startup_ms = ms;
                g.renderer = renderer.clone();
                g.phase_new_ms = phase_new_ms;
                g.phase_backend_ms = phase_backend_ms;
                g.phase_show_ms = phase_show_cell.load(Ordering::SeqCst) as u128;
            }
            log::info(&format!(
                "ventana lista en {ms} ms (preparar el dibujo {phase_backend_ms} ms, hasta crear la ventana {phase_new_ms} ms, mostrar {} ms; dibujo: {renderer})",
                phase_show_cell.load(Ordering::SeqCst)
            ));
            if bench {
                eprintln!("[bench] ventana lista en {ms} ms (dibujo: {renderer})");
            }
        });
    }

    // Posición y tamaño: se restauran al abrir (comprobando que quepan y se vean) y se guardan al cerrar.
    apply_window_geometry(&ui, &cfg);
    ui.window().on_close_requested({
        let w = ui.as_weak();
        move || {
            if let Some(ui) = w.upgrade() {
                save_settings(&ui);
            }
            slint::CloseRequestResponse::HideWindow
        }
    });
    let show_timer = Instant::now();
    let _ = ui.show();
    apply_window_geometry(&ui, &cfg); // otra vez, ya con la ventana creada y su escala real
    phase_show_cell.store(show_timer.elapsed().as_millis() as u64, Ordering::SeqCst);
    ui.run().expect("error en la interfaz");
    instance::cleanup();
    log::info("Pulso cerrado");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(n: usize) -> State {
        let view = (0..n)
            .map(|i| Track {
                id: i as i64 + 1,
                path: format!("/{i}"),
                title: format!("t{i}"),
                artist: String::new(),
                album: String::new(),
                duration_ms: 1000,
            })
            .collect();
        State { view, rng: 987654321, view_gen: 1, ..Default::default() }
    }

    /// Avanza como lo hace la aplicación: pide la siguiente y la marca como actual.
    fn go(g: &mut State, delta: i64, auto: bool) -> Option<usize> {
        let i = pick_next(g, delta, auto)?;
        g.current = Some(g.view[i].clone());
        Some(i)
    }

    #[test]
    fn sequential_order_and_repeat_all() {
        let mut g = state(3);
        assert_eq!(go(&mut g, 1, false), Some(0)); // sin pista actual: empieza por la primera
        assert_eq!(go(&mut g, 1, false), Some(1));
        assert_eq!(go(&mut g, -1, false), Some(0));
        assert_eq!(go(&mut g, -1, false), None); // antes de la primera, sin repetir
        g.current = Some(g.view[2].clone());
        assert_eq!(go(&mut g, 1, false), None); // fin de la lista
        g.repeat = 1;
        assert_eq!(go(&mut g, 1, false), Some(0)); // repetir todo: da la vuelta
        assert_eq!(go(&mut g, -1, false), Some(2));
    }

    #[test]
    fn repeat_one_only_applies_when_track_ends() {
        let mut g = state(3);
        g.repeat = 2;
        g.current = Some(g.view[1].clone());
        assert_eq!(go(&mut g, 1, true), Some(1)); // terminó sola: se repite
        assert_eq!(go(&mut g, 1, false), Some(2)); // el botón «siguiente» sí avanza
    }

    #[test]
    fn shuffle_plays_each_track_once_per_cycle() {
        let mut g = state(8);
        g.shuffle = true;
        let mut seen = Vec::new();
        for _ in 0..8 {
            seen.push(go(&mut g, 1, true).unwrap());
        }
        let mut sorted = seen.clone();
        sorted.sort();
        assert_eq!(sorted, (0..8).collect::<Vec<_>>(), "cada canción exactamente una vez: {seen:?}");
        assert_eq!(go(&mut g, 1, true), None); // sin repetir, termina el ciclo

        g.repeat = 1;
        let first_of_next_cycle = go(&mut g, 1, true).unwrap();
        assert_ne!(Some(first_of_next_cycle), seen.last().copied(), "no repite la misma dos veces seguidas");
    }

    #[test]
    fn shuffle_previous_goes_back_and_survives_list_changes() {
        let mut g = state(6);
        g.shuffle = true;
        let a = go(&mut g, 1, false).unwrap();
        let b = go(&mut g, 1, false).unwrap();
        let c = go(&mut g, 1, false).unwrap();
        assert_eq!(go(&mut g, -1, false), Some(b));
        assert_eq!(go(&mut g, -1, false), Some(a));
        assert_eq!(go(&mut g, 1, false), Some(b));
        let _ = c;
        // La lista cambia (otra búsqueda): se rehace el orden empezando por la pista actual.
        g.view = g.view[..4].to_vec();
        g.view_gen += 1;
        g.current = Some(g.view[2].clone());
        let n = go(&mut g, 1, false).unwrap();
        assert!(n < 4 && n != 2);
        // Un salto manual a otra pista también reorganiza sin repetir la que acaba de sonar.
        g.current = Some(g.view[0].clone());
        assert_ne!(go(&mut g, 1, false), Some(0));
    }

    #[test]
    fn compact_detail_omits_the_artist_when_it_is_redundant() {
        let t = |id: i64, artist: &str, album: &str, ms: u64| Track {
            id,
            path: format!("/{id}"),
            title: format!("t{id}"),
            artist: artist.into(),
            album: album.into(),
            duration_ms: ms,
        };
        // Un solo artista: se omite en cada fila.
        let one = vec![t(1, "Adele", "21", 229_000), t(2, "Adele", "21", 243_000)];
        let (items, _) = build_rows(&one, false);
        assert_eq!(items[0].detail.as_str(), "21  ·  3:49");
        // Varios artistas: se muestra.
        let many = vec![t(1, "Adele", "21", 229_000), t(2, "Queen", "", 300_000)];
        let (items, _) = build_rows(&many, false);
        assert_eq!(items[0].detail.as_str(), "Adele  ·  21  ·  3:49");
        assert_eq!(items[1].detail.as_str(), "Queen  ·  5:00");
        // Agrupado por artista: el artista ya está en el encabezado del grupo.
        let (items, _) = build_rows(&many, true);
        assert_eq!(items[1].detail.as_str(), "21  ·  3:49");
    }

    #[test]
    fn folder_tree_starts_collapsed_and_opens_only_the_remembered_branch() {
        use pulso_core::library::FolderNode;
        use std::collections::HashSet;
        let p = |x: &str| {
            x.split('/')
                .filter(|s| !s.is_empty())
                .fold(std::path::PathBuf::from(std::path::MAIN_SEPARATOR_STR), |a, s| a.join(s))
                .to_string_lossy()
                .into_owned()
        };
        let n = |path: &str, depth: usize| FolderNode { path: p(path), name: path.rsplit('/').next().unwrap().into(), depth, count: 1 };
        // A (A1, A2 (x)), B
        let nodes = vec![n("/m/A", 0), n("/m/A/A1", 1), n("/m/A/A2", 1), n("/m/A/A2/x", 2), n("/m/B", 0)];
        let idx = |e: &HashSet<String>| visible_folder_rows(&nodes, e).iter().map(|r| r.0).collect::<Vec<_>>();
        // Todo contraído: solo el primer nivel; A tiene subcarpetas, B no.
        let none = HashSet::new();
        assert_eq!(idx(&none), vec![0, 4]);
        let rows = visible_folder_rows(&nodes, &none);
        assert_eq!((rows[0].1, rows[0].2, rows[1].1), (true, false, false));
        // La última carpeta abierta era A/A2/x: solo se despliega la rama que lleva hasta ella.
        let open = ancestor_paths(&p("/m/A/A2/x"), &nodes);
        assert_eq!(open, [p("/m/A"), p("/m/A/A2")].into_iter().collect::<HashSet<_>>());
        assert_eq!(idx(&open), vec![0, 1, 2, 3, 4]);
        // Si era A/A1, se abre A pero A2 sigue contraída (su hija x queda oculta).
        let open = ancestor_paths(&p("/m/A/A1"), &nodes);
        assert_eq!(idx(&open), vec![0, 1, 2, 4]);
        // Una carpeta cuyo nombre empieza igual no cuenta como contenedora («/m/A» no contiene «/m/AB»).
        assert!(ancestor_paths(&p("/m/AB"), &nodes).is_empty());
    }
}
