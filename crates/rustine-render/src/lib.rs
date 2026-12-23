//! La fenêtre du patch : toujours la même, dessinée point par point, donc identique sous Linux et Windows.

pub mod canvas;
pub mod demo;
pub mod labels;
mod preview;
mod view;

pub use preview::{Field, Pointer, Preview, TextField};
pub use view::{Id, Prompt, View};
