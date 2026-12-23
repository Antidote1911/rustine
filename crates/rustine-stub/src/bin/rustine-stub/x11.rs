//! X11 sans Xlib, donc dans un exécutable statique. Fonctionne aussi sous Wayland, par XWayland.

use super::{Event as Input, Look};
use rustine_core::session;
use std::path::PathBuf;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::*;
use x11rb::reexports::x11rb_protocol::parse_display::parse_display;
use x11rb::rust_connection::{DefaultStream, RustConnection};
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        UTF8_STRING, _NET_WM_NAME, WM_PROTOCOLS, WM_DELETE_WINDOW, _NET_WM_MOVERESIZE, WM_CHANGE_STATE, _MOTIF_WM_HINTS, _NET_WM_ICON,
        CLIPBOARD, TARGETS, TEXT: b"text/plain;charset=utf-8",
    }
}

pub struct Window {
    c: RustConnection,
    atoms: Atoms,
    root: u32,
    window: u32,
    gc: u32,
    depth: u8,
    width: usize,
    height: usize,
    scale: usize,
    drag: (i32, i32),
    keys: Keys,
    copied: String,
    pixels: Vec<u8>,
}

/// Cookie de l'écran dans un fichier Xauthority : le nom de la machine a pu changer depuis, seul le numéro compte.
fn cookie(file: &[u8], display: &str) -> Option<Vec<u8>> {
    let mut rest = file;
    let mut generic = None;
    while let Some((_family, mut d)) = rest.split_first_chunk::<2>() {
        let mut field = || {
            let (size, after) = d.split_first_chunk::<2>()?;
            let (field, after) = after.split_at_checked(u16::from_be_bytes(*size).into())?;
            d = after;
            Some(field)
        };
        let (Some(_), Some(number), Some(name), Some(data)) = (field(), field(), field(), field()) else { break };
        rest = d;
        if name != b"MIT-MAGIC-COOKIE-1" {
            continue;
        }
        if number == display.as_bytes() {
            return Some(data.into());
        }
        if number.is_empty() {
            generic.get_or_insert(data.to_vec());
        }
    }
    generic
}

fn connect() -> Option<(RustConnection, usize)> {
    let display = parse_display(None).ok()?;
    let stream = display.connect_instruction().find_map(|a| DefaultStream::connect(&a).ok())?.0;
    let mut files: Vec<PathBuf> = std::env::var_os("XAUTHORITY").map(PathBuf::from).into_iter().collect();
    files.extend(std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".Xauthority")));
    files.push(session::user().home.join(".Xauthority")); // en root, avec sudo ou pkexec
    let number = display.display.to_string();
    let cookie = files.iter().find_map(|f| cookie(&std::fs::read(f).ok()?, &number));
    let name = if cookie.is_some() { b"MIT-MAGIC-COOKIE-1".to_vec() } else { vec![] };
    let screen = usize::from(display.screen);
    Some((RustConnection::connect_to_stream_with_auth_info(stream, screen, name, cookie.unwrap_or_default()).ok()?, screen))
}

struct Keys {
    first: u8,
    per_key: usize,
    symbols: Vec<u32>,
}
impl Keys {
    fn read(c: &RustConnection) -> Option<Self> {
        let (first, last) = (c.setup().min_keycode, c.setup().max_keycode);
        let map = c.get_keyboard_mapping(first, last - first + 1).ok()?.reply().ok()?;
        Some(Self { first, per_key: map.keysyms_per_keycode.into(), symbols: map.keysyms })
    }
    /// Caractère produit par une touche ; les touches mortes ne sont pas gérées.
    fn character(&self, code: u8, state: u16) -> Option<char> {
        let row = self.symbols.get(usize::from(code.checked_sub(self.first)?) * self.per_key..)?;
        let row = &row[..self.per_key.min(row.len())];
        let symbol = |i: usize| row.get(i).copied().unwrap_or(0);
        let (shift, caps, control) = (state & 1 != 0, state & 2 != 0, state & 4 != 0);
        if control {
            return None;
        }
        let base = if state & 0x80 != 0 && symbol(4) != 0 { 4 } else { 0 };
        let mut k = Some(symbol(base + usize::from(shift))).filter(|&k| k != 0).unwrap_or(symbol(base));
        if state & 0x10 != 0 && (0xFF80..=0xFFBD).contains(&symbol(1)) {
            k = symbol(usize::from(!shift)) // pavé numérique
        }
        let c = match k {
            0xFFAA..=0xFFB9 => k - 0xFF80,
            0xFF08 => 8,
            0xFF0D | 0xFF8D => 13,
            0xFF1B => 27,
            0x0100_0100..=0x0110_FFFF => k - 0x0100_0000,
            0x20AC => k,
            0x13BC => 0x152,
            0x13BD => 0x153,
            0x20..=0xFF => k,
            _ => return None,
        };
        let c = char::from_u32(c)?;
        Some(if caps && !shift { c.to_uppercase().next().filter(|&u| u < '\u{100}').unwrap_or(c) } else { c })
    }
}

impl Window {
    pub fn open(look: &Look) -> Option<Self> {
        let (c, screen) = connect()?;
        let s = c.setup().roots.get(screen).or(c.setup().roots.first())?.clone();
        // Le rendu suppose des pixels 0x00RRGGBB de 32 bits.
        let visual = s.allowed_depths.iter().flat_map(|d| &d.visuals).find(|v| v.visual_id == s.root_visual)?;
        let masks = (visual.red_mask, visual.green_mask, visual.blue_mask);
        let wide = c.setup().pixmap_formats.iter().any(|f| f.depth == s.root_depth && f.bits_per_pixel == 32);
        if !wide || masks != (0xFF0000, 0xFF00, 0xFF) || c.setup().image_byte_order != ImageOrder::LSB_FIRST {
            return None;
        }
        let atoms = Atoms::new(&c).ok()?.reply().ok()?;
        let keys = Keys::read(&c)?;

        // Écrans haute densité : agrandissement entier, aux pixels nets.
        let (sw, sh) = (i32::from(s.width_in_pixels), i32::from(s.height_in_pixels));
        let dense = if sh >= 1800 && sw >= look.width * 3 { 2 } else { 1 };
        let scale = std::env::var("RUSTINE_SCALE").map_or(dense, |v| v.parse().unwrap_or(1));
        let scale = if (1..=4).contains(&scale) { scale } else { 1 };
        let (w, h) = (look.width * scale, look.height * scale);

        let (window, gc) = (c.generate_id().ok()?, c.generate_id().ok()?);
        let events = EventMask::KEY_PRESS
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::LEAVE_WINDOW
            | EventMask::POINTER_MOTION
            | EventMask::EXPOSURE
            | EventMask::STRUCTURE_NOTIFY;
        let aux = CreateWindowAux::new().background_pixel(0).event_mask(events);
        let (x, y) = ((sw - w).max(0) / 2, (sh - h).max(0) / 2);
        let class = WindowClass::INPUT_OUTPUT;
        c.create_window(0, window, s.root, x as i16, y as i16, w as u16, h as u16, 0, class, 0, &aux).ok()?;
        let text = |property: u32, kind: u32, data: &[u8]| c.change_property8(PropMode::REPLACE, window, property, kind, data).map(drop);
        text(AtomEnum::WM_NAME.into(), AtomEnum::STRING.into(), look.title.as_bytes()).ok()?;
        text(atoms._NET_WM_NAME, atoms.UTF8_STRING, look.title.as_bytes()).ok()?;
        text(AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into(), b"rustine-patch\0Rustine Patch\0").ok()?;
        let words = |property: u32, kind: u32, data: &[u32]| c.change_property32(PropMode::REPLACE, window, property, kind, data).map(drop);
        words(atoms.WM_PROTOCOLS, AtomEnum::ATOM.into(), &[atoms.WM_DELETE_WINDOW]).ok()?;
        let mut hints = [0u32; 18];
        hints[0] = 4 | 16 | 32; // position, tailles minimale et maximale
        hints[5..9].copy_from_slice(&[w as u32, h as u32, w as u32, h as u32]);
        words(AtomEnum::WM_NORMAL_HINTS.into(), AtomEnum::WM_SIZE_HINTS.into(), &hints).ok()?;
        // Pas de décorations : la fenêtre dessine sa propre barre de titre.
        words(atoms._MOTIF_WM_HINTS, atoms._MOTIF_WM_HINTS, &[2, 0, 0, 0, 0]).ok()?;
        if look.icon.len() == 48 * 48 * 4 {
            let pixels = look.icon.as_chunks::<4>().0.iter().map(|p| u32::from_le_bytes(*p));
            let icon: Vec<u32> = [48, 48].into_iter().chain(pixels).collect();
            words(atoms._NET_WM_ICON, AtomEnum::CARDINAL.into(), &icon).ok()?
        }
        c.create_gc(gc, window, &CreateGCAux::new()).ok()?;
        c.map_window(window).ok()?;
        c.flush().ok()?;
        Some(Self {
            c,
            atoms,
            root: s.root,
            window,
            gc,
            depth: s.root_depth,
            width: look.width as usize,
            height: look.height as usize,
            scale: scale as usize,
            drag: look.drag,
            keys,
            copied: String::new(),
            pixels: vec![],
        })
    }

    /// Fenêtre à qui rattacher les boîtes de dialogue ; inutile ici.
    pub fn owner(&self) -> isize {
        0
    }

    /// Message au gestionnaire de fenêtres.
    fn ask_manager(&self, kind: u32, data: [u32; 5]) {
        let m = ClientMessageEvent::new(32, self.window, kind, data);
        let mask = EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT;
        let _ = self.c.send_event(false, self.root, mask, m);
        let _ = self.c.flush();
    }
    pub fn minimize(&self) {
        self.ask_manager(self.atoms.WM_CHANGE_STATE, [3, 0, 0, 0, 0])
    }

    /// Faux : impossible, ou texte trop long pour un seul envoi.
    pub fn set_clipboard(&mut self, text: &str) -> bool {
        if text.len() + 32 > self.c.maximum_request_bytes() {
            return false;
        }
        self.copied = text.into();
        self.c.set_selection_owner(self.window, self.atoms.CLIPBOARD, CURRENT_TIME).is_ok() && self.c.flush().is_ok()
    }

    /// Une autre fenêtre colle : sous X11, c'est à nous de lui donner le texte.
    fn paste(&self, e: &SelectionRequestEvent) {
        let a = &self.atoms;
        let wanted = if e.property == NONE { e.target } else { e.property }; // anciens clients
        let given = if e.selection != a.CLIPBOARD || self.copied.is_empty() {
            false
        } else if e.target == a.TARGETS {
            let list = [a.TARGETS, a.UTF8_STRING, a.TEXT];
            self.c.change_property32(PropMode::REPLACE, e.requestor, wanted, AtomEnum::ATOM, &list).is_ok()
        } else {
            [a.UTF8_STRING, a.TEXT].contains(&e.target)
                && self.c.change_property8(PropMode::REPLACE, e.requestor, wanted, e.target, self.copied.as_bytes()).is_ok()
        };
        let answer = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: e.time,
            requestor: e.requestor,
            selection: e.selection,
            target: e.target,
            property: if given { wanted } else { NONE },
        };
        let _ = self.c.send_event(false, e.requestor, EventMask::NO_EVENT, answer);
        let _ = self.c.flush();
    }

    /// Faux : connexion à l'écran perdue.
    pub fn poll(&mut self, out: &mut Vec<Input>) -> bool {
        loop {
            let event = match self.c.poll_for_event() {
                Ok(Some(e)) => e,
                Ok(None) => return true,
                Err(_) => return false,
            };
            let at = |x: i16, y: i16| (i32::from(x) / self.scale as i32, i32::from(y) / self.scale as i32);
            match event {
                Event::KeyPress(e) => out.extend(self.keys.character(e.detail, e.state.into()).map(Input::Text)),
                // Autre disposition de clavier, choisie pendant que la fenêtre est ouverte.
                Event::MappingNotify(e) if e.request == Mapping::KEYBOARD => {
                    if let Some(k) = Keys::read(&self.c) {
                        self.keys = k
                    }
                }
                Event::ButtonPress(e) => match (e.detail, at(e.event_x, e.event_y)) {
                    (1, (x, y)) if (0..self.drag.0).contains(&x) && (0..self.drag.1).contains(&y) => {
                        // Le gestionnaire de fenêtres prend la suite, une fois le pointeur relâché.
                        let _ = self.c.ungrab_pointer(e.time);
                        self.ask_manager(self.atoms._NET_WM_MOVERESIZE, [e.root_x as u32, e.root_y as u32, 8, 1, 1])
                    }
                    (1, (x, y)) => out.push(Input::Down(x, y)),
                    (4, _) => out.push(Input::Wheel(1)),
                    (5, _) => out.push(Input::Wheel(-1)),
                    _ => {}
                },
                Event::ButtonRelease(e) if e.detail == 1 => {
                    let (x, y) = at(e.event_x, e.event_y);
                    out.push(Input::Up(x, y))
                }
                Event::MotionNotify(e) => {
                    let (x, y) = at(e.event_x, e.event_y);
                    out.push(Input::Move(x, y))
                }
                Event::LeaveNotify(_) => out.push(Input::Leave),
                Event::SelectionClear(_) => self.copied.clear(), // une autre fenêtre a copié
                Event::SelectionRequest(e) => self.paste(&e),
                Event::ClientMessage(e) if e.type_ == self.atoms.WM_PROTOCOLS && e.data.as_data32()[0] == self.atoms.WM_DELETE_WINDOW => {
                    out.push(Input::Close)
                }
                _ => {}
            }
        }
    }

    pub fn present(&mut self, pixels: &[u32]) {
        let (n, row) = (self.scale, self.width * self.scale * 4);
        self.pixels.clear();
        for line in pixels.chunks_exact(self.width) {
            let start = self.pixels.len();
            for p in line {
                (0..n).for_each(|_| self.pixels.extend(p.to_le_bytes()))
            }
            (1..n).for_each(|_| self.pixels.extend_from_within(start..start + row))
        }
        // Par bandes, sous la taille maximale d'une requête.
        let rows = ((self.c.maximum_request_bytes() - 64) / row).clamp(1, self.height * n);
        for (i, band) in self.pixels.chunks(rows * row).enumerate() {
            let (w, h, y) = ((row / 4) as u16, (band.len() / row) as u16, (i * rows) as i16);
            let _ = self.c.put_image(ImageFormat::Z_PIXMAP, self.window, self.gc, w, h, 0, y, 0, self.depth, band);
        }
        let _ = self.c.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies() {
        let entry = |number: &str, name: &str, data: &[u8]| {
            let mut o = vec![1, 0];
            for f in [b"machine".as_slice(), number.as_bytes(), name.as_bytes(), data] {
                o.extend((f.len() as u16).to_be_bytes());
                o.extend(f)
            }
            o
        };
        let magic = "MIT-MAGIC-COOKIE-1";
        let file = [entry("", magic, b"tous"), entry("1", "AUTRE", b"non"), entry("1", magic, b"un")].concat();
        assert_eq!(cookie(&file, "1").unwrap(), b"un");
        assert_eq!(cookie(&file, "2").unwrap(), b"tous");
        assert_eq!(cookie(&file[..file.len() - 1], "1").unwrap(), b"tous");
        assert_eq!(cookie(b"\0\0\xFF", "1"), None);
    }

    #[test]
    fn keyboard() {
        let k = Keys { first: 8, per_key: 6, symbols: vec![0x61, 0x41, 0, 0, 0x20AC, 0, 0xFF95, 0xFFB7, 0, 0, 0, 0] };
        let typed = |code, state| k.character(code, state);
        assert_eq!([typed(8, 0), typed(8, 1), typed(8, 2), typed(8, 3)], ['a', 'A', 'A', 'A'].map(Some));
        assert_eq!(
            [typed(8, 0x80), typed(8, 4), typed(9, 0x10), typed(9, 0), typed(7, 0), typed(99, 0)],
            [Some('€'), None, Some('7'), None, None, None]
        );
    }
}
