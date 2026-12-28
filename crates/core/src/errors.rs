//! Mensajes de error en castellano para los errores técnicos (en inglés) de las bibliotecas que usa Pulso.

/// Frase de la biblioteca de etiquetas → explicación en castellano.
const TAGS: &[(&str, &str)] = &[
    ("No format could be determined", "no se reconoce el formato del archivo"),
    ("UTF-16 string has an invalid byte order mark", "un texto de la etiqueta está dañado (marca de orden de bytes UTF-16 inválida)"),
    ("Text decoding", "un texto de la etiqueta no se puede decodificar"),
    ("File contains an invalid frame", "el audio tiene un fragmento dañado"),
    ("invalid sample frequency index", "la cabecera del audio es inválida (frecuencia de muestreo)"),
    ("doesn't contain a RIFF chunk", "no es un WAV válido (falta la cabecera RIFF)"),
    ("invalid item size", "la etiqueta tiene un elemento con un tamaño inválido"),
    ("invalid unsynchronisation", "la etiqueta tiene una desincronización inválida"),
    ("extended header with an invalid size", "la etiqueta tiene una cabecera extendida con un tamaño inválido"),
    ("compressed ID3v2", "la etiqueta está comprimida (formato no admitido)"),
    ("Failed to parse a frame ID", "la etiqueta tiene un identificador de campo dañado"),
    ("Frame isn't long enough", "un campo de la etiqueta está incompleto"),
    ("abnormally large amount of data", "un campo de la etiqueta declara un tamaño anormalmente grande"),
    ("Expected a tag, found invalid data", "se esperaba una etiqueta y hay datos inválidos"),
    ("Picture:", "la carátula incrustada tiene datos inválidos"),
    ("Something went wrong in the MPEG file", "el archivo MP3 tiene un problema interno"),
    ("does not support it", "este formato no admite ese tipo de etiqueta"),
    ("MP4 Atom", "la estructura del archivo M4A/MP4 está dañada"),
    ("failed to fill whole buffer", "el archivo está incompleto: la etiqueta declara más datos de los que hay"),
    ("unexpected EOF", "el archivo está incompleto"),
    ("end of file", "el archivo está incompleto"),
];

/// Traduce un error de la biblioteca de etiquetas. Si no lo conoce, conserva el original entre
/// paréntesis para que no se pierda información.
pub fn es_tags(msg: &str) -> String {
    for (needle, es) in TAGS {
        if msg.contains(needle) {
            return (*es).to_string();
        }
    }
    format!("error en el archivo (detalle técnico: {})", msg.trim())
}

/// Explica un error de red sin mostrar direcciones ni texto del sistema en inglés.
pub fn es_net(t: &ureq::Transport) -> String {
    use ureq::ErrorKind;
    match t.kind() {
        ErrorKind::Dns => "no se encontró el servidor (¿sin conexión a internet?)".into(),
        ErrorKind::ConnectionFailed => "no se pudo conectar (¿sin internet o bloqueado por un cortafuegos?)".into(),
        ErrorKind::Io if t.to_string().to_lowercase().contains("timed out") => "se agotó el tiempo de espera".into(),
        ErrorKind::Io => "se interrumpió la conexión".into(),
        ErrorKind::TooManyRedirects => "el servidor redirigió demasiadas veces".into(),
        _ => "error de red".into(),
    }
}

/// Traduce los errores del motor de audio y del dispositivo de sonido.
pub fn es_audio(msg: &str) -> String {
    const AUDIO: &[(&str, &str)] = &[
        ("no longer available", "el dispositivo de audio ya no está disponible (¿se desconectó?)"),
        ("configuration is not supported", "el dispositivo no admite la configuración de audio"),
        ("Unrecognized format", "formato no reconocido"),
        ("unsupported", "formato o variante no admitido"),
        ("Unsupported", "formato o variante no admitido"),
        ("end of stream", "el archivo está incompleto"),
        ("out of bounds", "el archivo tiene datos dañados y no se puede decodificar"),
    ];
    for (needle, es) in AUDIO {
        if msg.contains(needle) {
            return (*es).to_string();
        }
    }
    msg.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_the_messages_seen_in_real_logs() {
        for (en, must) in [
            ("Text decoding: UTF-16 string has an invalid byte order mark", "UTF-16"),
            ("Mpeg: File contains an invalid frame", "fragmento dañado"),
            ("Aac: File contains an invalid sample frequency index", "frecuencia de muestreo"),
            ("Wav: WAV file doesn't contain a RIFF chunk", "RIFF"),
            ("No format could be determined from the provided file", "no se reconoce el formato"),
            ("failed to fill whole buffer", "incompleto"),
        ] {
            let es = es_tags(en);
            assert!(es.contains(must), "{en} → {es}");
            assert!(!es.contains("File") && !es.contains("string"), "queda inglés: {es}");
        }
        // Lo desconocido conserva el original para no perder datos.
        assert!(es_tags("algo raro").contains("algo raro"));
        assert_eq!(es_audio("out of bounds"), "el archivo tiene datos dañados y no se puede decodificar");
        assert_eq!(es_audio("The requested device is no longer available. For example, it has been unplugged."),
                   "el dispositivo de audio ya no está disponible (¿se desconectó?)");
    }
}
