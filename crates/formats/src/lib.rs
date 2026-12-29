//! Decoders for the file formats inside Assetto Corsa EVO packages.
//!
//! Most game files are protobuf messages. Their schemas are not part of the package but are
//! embedded in the game executable, where [`schema::Schema`] finds them.

pub mod decode;
pub mod file_types;
pub mod localization;
pub mod model;
pub mod schema;
pub mod texture;
pub mod wire;
