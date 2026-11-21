//! Mide el escaneo de una biblioteca grande:
//!   cargo run --release -p pulso-core --example bench_scan -- 6000
use pulso_core::library::Library;
use std::{fs, path::PathBuf, time::Instant};

fn wav(secs: u32) -> Vec<u8> {
    let n = 8000 * secs;
    let mut v = Vec::new();
    v.extend(b"RIFF");
    v.extend((36 + n).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(8000u32.to_le_bytes());
    v.extend(8000u32.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(8u16.to_le_bytes());
    v.extend(b"data");
    v.extend(n.to_le_bytes());
    v.extend(std::iter::repeat(128u8).take(n as usize));
    v
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(6000);
    let root: PathBuf = std::env::temp_dir().join(format!("pulso-bench-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let data = wav(1);
    for i in 0..n {
        let dir = root.join(format!("artista {:03}", i / 100)).join(format!("album {}", (i / 10) % 10));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{i:05} tema.wav")), &data).unwrap();
    }
    let db = root.join("bench.db");
    let mut lib = Library::open(&db).unwrap();

    let t = Instant::now();
    let s = lib.scan(&root, |_| {}).unwrap();
    println!("1.er escaneo ({n} archivos):      {:>7.0} ms  (nuevas {})", t.elapsed().as_secs_f64() * 1000.0, s.added_or_updated);

    let t = Instant::now();
    let s = lib.scan(&root, |_| {}).unwrap();
    println!("reescaneo sin cambios:            {:>7.0} ms  (sin cambios {})", t.elapsed().as_secs_f64() * 1000.0, s.unchanged);

    // 50 archivos modificados
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(120);
    for i in 0..50 {
        let p = root.join(format!("artista {:03}", i / 100)).join(format!("album {}", (i / 10) % 10)).join(format!("{i:05} tema.wav"));
        let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(later).unwrap();
    }
    let t = Instant::now();
    let s = lib.scan(&root, |_| {}).unwrap();
    println!("reescaneo con 50 modificados:     {:>7.0} ms  (cambiadas {})", t.elapsed().as_secs_f64() * 1000.0, s.added_or_updated);

    let t = Instant::now();
    let all = lib.search_sorted("", "", "", false, false, 100_000).unwrap();
    println!("consulta de toda la lista:        {:>7.1} ms  ({} filas)", t.elapsed().as_secs_f64() * 1000.0, all.len());
    let t = Instant::now();
    let _ = lib.search_sorted("tema 0012", "", "title", true, true, 100_000).unwrap();
    println!("búsqueda con orden y grupos:      {:>7.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    let t = Instant::now();
    let tree = lib.folder_tree().unwrap();
    println!("árbol de carpetas:                {:>7.1} ms  ({} carpetas)", t.elapsed().as_secs_f64() * 1000.0, tree.len());
    let _ = fs::remove_dir_all(&root);
}
