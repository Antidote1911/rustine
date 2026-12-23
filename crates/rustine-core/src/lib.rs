//! Moteur de Rustine, sans interface : modèle d'un projet, format des patchs, application, restauration, simulation.
//!
//! Les fichiers (`.nopi`, `.nopiskin`, données embarquées, notes et sauvegardes) sont ceux de Nopi.

#[macro_use]
pub mod field;
#[macro_use]
pub mod messages;
pub mod binary;
pub mod engine;
pub mod host;
pub mod json;
pub mod model;
pub mod paths;
pub mod payload;
pub mod protect;
pub mod regfile;
#[cfg(unix)]
pub mod session;
pub mod skin;
pub mod text;

pub type Bytes = Vec<u8>;
