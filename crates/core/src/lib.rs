//! Núcleo de Pulso: no depende de ninguna interfaz gráfica.
pub mod errors;
pub mod identify;
pub mod library;
pub mod log;
pub mod lyrics;
pub mod musicbrainz;
pub mod paths;
pub mod player;
pub mod rename;
pub mod settings;
pub mod sys;
pub mod window;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Nombre con el que Pulso se presenta a los servicios en línea (LRCLIB, AcoustID, MusicBrainz).
/// MusicBrainz exige nombre, versión y un contacto.
pub const USER_AGENT: &str =
    concat!("Pulso/", env!("CARGO_PKG_VERSION"), " ( https://github.com/mcboextremtv/Pulso )");
