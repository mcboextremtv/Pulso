//! Una sola ventana de Pulso al «Abrir con Pulso»: si ya hay una abierta, se le pasa el archivo en
//! lugar de abrir otra copia. Se comunican por una conexión local (solo 127.0.0.1) cuyo puerto queda
//! anotado en un archivo de la carpeta de datos.
use pulso_core::{library::EXTENSIONS, paths};
use std::{
    io::{BufRead, BufReader, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

const HELLO: &str = "PULSO-OK";

/// ¿Es un archivo de audio que Pulso puede reproducir?
pub fn is_audio_file(p: &Path) -> bool {
    p.is_file()
        && p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e.to_lowercase().as_str()))
}

/// Primer archivo de audio entre los argumentos de la línea de órdenes (lo que entrega Windows).
pub fn audio_arg(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<PathBuf> {
    args.into_iter().map(PathBuf::from).find(|p| is_audio_file(p))
}

fn port_file() -> PathBuf {
    paths::data_dir().join("instancia.puerto")
}

/// Si ya hay un Pulso abierto, le envía los archivos y devuelve `true` (esta copia puede cerrarse).
pub fn send_to_running(files: &[PathBuf]) -> bool {
    send_to(&port_file(), files)
}

pub fn send_to(port_file: &Path, files: &[PathBuf]) -> bool {
    let Some(port) = std::fs::read_to_string(port_file).ok().and_then(|t| t.trim().parse::<u16>().ok()) else {
        return false;
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(400)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = s.set_write_timeout(Some(Duration::from_millis(1500)));
    for f in files {
        if writeln!(s, "ABRIR\t{}", f.display()).is_err() {
            return false;
        }
    }
    let _ = s.flush();
    let _ = s.shutdown(Shutdown::Write);
    // Solo se da por entregado si quien contesta es realmente Pulso (el puerto podría haberlo reutilizado otro programa).
    let mut reply = String::new();
    BufReader::new(&s).read_line(&mut reply).is_ok() && reply.trim() == HELLO
}

/// Queda a la escucha; `on_open` recibe cada archivo que otra copia de Pulso envíe.
pub fn listen(on_open: impl Fn(PathBuf) + Send + 'static) {
    listen_at(port_file(), on_open)
}

pub fn listen_at(port_file: PathBuf, on_open: impl Fn(PathBuf) + Send + 'static) {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else { return };
    let Ok(addr) = listener.local_addr() else { return };
    let _ = std::fs::write(&port_file, addr.port().to_string());
    let _ = std::thread::Builder::new().name("pulso-instancia".into()).spawn(move || {
        for conn in listener.incoming().flatten() {
            handle(conn, &on_open);
        }
    });
}

fn handle(mut s: TcpStream, on_open: &impl Fn(PathBuf)) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let lines: Vec<String> = BufReader::new(&s).lines().map_while(Result::ok).take(64).collect();
    for l in lines {
        if let Some(p) = l.strip_prefix("ABRIR\t") {
            let p = PathBuf::from(p);
            if is_audio_file(&p) {
                on_open(p);
            }
        }
    }
    let _ = writeln!(s, "{HELLO}");
}

/// Al cerrar Pulso, deja de anunciarse.
pub fn cleanup() {
    let _ = std::fs::remove_file(port_file());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn picks_the_first_audio_file_from_the_arguments() {
        let d = std::env::temp_dir().join(format!("pulso-args-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let song = d.join("Canción de prueba.MP3");
        std::fs::write(&song, b"x").unwrap();
        std::fs::write(d.join("notas.txt"), b"x").unwrap();
        let args = ["--algo".into(), d.join("notas.txt").into_os_string(), d.join("no existe.mp3").into_os_string(), song.clone().into_os_string()];
        assert_eq!(audio_arg(args), Some(song));
        assert_eq!(audio_arg(Vec::<std::ffi::OsString>::new()), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_second_launch_hands_the_file_to_the_running_one() {
        let d = std::env::temp_dir().join(format!("pulso-inst-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let song = d.join("a.mp3");
        std::fs::write(&song, b"x").unwrap();
        let pf = d.join("instancia.puerto");
        // Sin nadie escuchando (o con un archivo de puerto viejo), no hay a quién enviarlo.
        assert!(!send_to(&pf, &[song.clone()]));
        std::fs::write(&pf, "9").unwrap();
        assert!(!send_to(&pf, &[song.clone()]));
        // Con una copia escuchando, recibe la ruta y contesta.
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        listen_at(pf.clone(), move |p| {
            let _ = tx.lock().unwrap().send(p);
        });
        assert!(send_to(&pf, &[song.clone()]));
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), song);
        // Un archivo que no es de audio no se reproduce.
        std::fs::write(d.join("x.txt"), b"x").unwrap();
        assert!(send_to(&pf, &[d.join("x.txt")]));
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
