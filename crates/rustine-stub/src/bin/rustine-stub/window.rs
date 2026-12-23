//! Fenêtre sans bordure, de taille fixe, qui affiche des pixels 0x00RRGGBB.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Close,
    Down(i32, i32),
    Up(i32, i32),
    Move(i32, i32),
    Leave,
    /// 1 : vers le haut, -1 : vers le bas.
    Wheel(i32),
    /// Caractère tapé ; '\u{8}' effacement, '\r' entrée, '\u{1b}' échap.
    Text(char),
}

pub struct Look<'a> {
    pub width: i32,
    pub height: i32,
    pub title: &'a str,
    /// Largeur et hauteur de la zone, en haut à gauche, qui déplace la fenêtre.
    pub drag: (i32, i32),
    /// 48x48 pixels 0xAARRGGBB, ou vide. Sous Windows, l'icône vient des ressources de l'exécutable.
    #[cfg_attr(windows, allow(dead_code))]
    pub icon: &'a [u8],
}

#[cfg(unix)]
#[path = "x11.rs"]
mod system;
#[cfg(windows)]
#[path = "win32.rs"]
mod system;
pub use system::Window;
