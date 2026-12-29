use serde::{Serialize, Serializer};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Package(#[from] kspkg::Error),
    #[error(transparent)]
    Texture(#[from] formats::texture::TextureError),
    #[error(transparent)]
    Malformed(#[from] formats::wire::Malformed),
    #[error(transparent)]
    Model(#[from] formats::model::ModelError),
    #[error(transparent)]
    Localization(#[from] formats::localization::LocalizationError),
    #[error("the game's own package is never overwritten")]
    Protected,
    #[error("not a folder: {0}")]
    NotFolder(String),
    #[error("cannot open the folder: {0}")]
    Opener(#[from] tauri_plugin_opener::Error),
    #[error("the package is no longer open")]
    NotOpen,
    #[error("no such file in the package: {0}")]
    NoSuchFile(String),
    #[error("Assetto Corsa EVO was not found")]
    NoGame,
    #[error("{0}")]
    Json(#[from] serde_json::Error),
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}
