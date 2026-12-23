//! Commandes du studio et leurs raccourcis clavier.

use super::kit::*;
use crate::settings::Settings;
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    New,
    Open,
    Save,
    SaveAs,
    Create,
    Simulate,
    Quit,
    Preferences,
    Undo,
    Redo,
    Edit,
    Remove,
    Copy,
    Paste,
    Up,
    Down,
}
use Command::*;

/// Commande, identifiant des réglages, nom, touches d'origine.
const ALL: [(Command, &str, &str, &str); 16] = [
    (New, "new", "&New", "Ctrl+N"),
    (Open, "open", "&Open", "Ctrl+O"),
    (Save, "save", "&Save", "Ctrl+S"),
    (SaveAs, "save-as", "Save &As", "Ctrl+Shift+S"),
    (Create, "create", "Create &Patch", "F9"),
    (Simulate, "simulate", "Si&mulate on a folder...", "Ctrl+F9"),
    (Quit, "quit", "E&xit", "Ctrl+Q"),
    (Preferences, "preferences", "Preferences...", "Ctrl+Comma"),
    (Undo, "undo", "Undo", "Ctrl+Z"),
    (Redo, "redo", "Redo", "Ctrl+Y"),
    (Edit, "edit", "Edit", "Enter"),
    (Remove, "remove", "Remove", "Delete"),
    (Copy, "copy", "Copy", "Ctrl+C"),
    (Paste, "paste", "Paste", "Ctrl+V"),
    (Up, "up", "Move item UP", "Alt+Up"),
    (Down, "down", "Move item DOWN", "Alt+Down"),
];

fn parse(text: &str) -> Option<KeyboardShortcut> {
    let mut m = Modifiers::NONE;
    let mut key = None;
    for part in text.split('+').filter(|p| !p.is_empty()) {
        match part {
            "Ctrl" => m |= Modifiers::COMMAND,
            "Shift" => m |= Modifiers::SHIFT,
            "Alt" => m |= Modifiers::ALT,
            k => key = Some(Key::from_name(k)?),
        }
    }
    Some(KeyboardShortcut::new(m, key?))
}
fn written(s: &KeyboardShortcut) -> String {
    let m = s.modifiers;
    let mut out = String::new();
    for (on, name) in [(m.command, "Ctrl+"), (m.shift, "Shift+"), (m.alt, "Alt+")] {
        if on {
            out += name
        }
    }
    out + s.logical_key.name()
}

pub fn shortcut(c: Command, s: &Settings) -> Option<KeyboardShortcut> {
    let (_, id, _, original) = ALL.iter().find(|a| a.0 == c)?;
    parse(s.keys.get(*id).map_or(*original, String::as_str))
}
/// Bouton de menu, avec son raccourci.
pub fn item(ui: &mut Ui, c: Command, s: &Settings, enabled: bool) -> bool {
    let name = label(ALL.iter().find(|a| a.0 == c).unwrap().2);
    let keys = shortcut(c, s).map_or(String::new(), |k| ui.ctx().format_shortcut(&k));
    ui.add_enabled(enabled, Button::new(name).shortcut_text(keys)).clicked()
}

/// Les commandes tapées. `text` : un champ a le clavier ; `list` : la liste des modules peut le prendre.
/// Le texte collé accompagne `Paste`.
pub fn typed(ctx: &Context, s: &Settings, text: bool, list: bool) -> Vec<(Command, String)> {
    let mut out = vec![];
    for (c, ..) in ALL {
        let local = matches!(c, Edit | Remove | Copy | Paste | Up | Down);
        if local && !list || text && matches!(c, Undo | Redo) {
            continue;
        }
        let Some(keys) = shortcut(c, s) else { continue };
        // egui transforme ces touches-là en événements du presse-papiers
        let command = keys.modifiers == Modifiers::COMMAND;
        let found = match keys.logical_key {
            Key::C if command => ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy))).then(String::new),
            Key::V if command => ctx.input(|i| i.events.iter().find_map(|e| if let Event::Paste(t) = e { Some(t.clone()) } else { None })),
            // consume_shortcut prendrait aussi Ctrl+Maj+S pour Ctrl+S
            _ => ctx
                .input_mut(|i| {
                    let same = |e: &Event| {
                        matches!(e, Event::Key { key, pressed: true, modifiers, .. }
                            if *key == keys.logical_key && modifiers.matches_exact(keys.modifiers))
                    };
                    let at = i.events.iter().position(same);
                    at.map(|k| i.events.remove(k))
                })
                .map(|_| String::new()),
        };
        out.extend(found.map(|t| (c, t)))
    }
    out
}

pub struct ShortcutsForm {
    keys: Vec<Option<KeyboardShortcut>>,
    /// Ligne qui attend une touche.
    waiting: Option<usize>,
}
impl ShortcutsForm {
    pub fn new(s: &Settings) -> Self {
        Self { keys: ALL.iter().map(|a| shortcut(a.0, s)).collect(), waiting: None }
    }
}
impl Form<()> for ShortcutsForm {
    fn title(&self) -> String {
        tr!("Keyboard shortcuts...").into()
    }
    fn width(&self) -> f32 {
        460.0
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        if let Some(i) = self.waiting {
            let pressed = ui.input_mut(|input| {
                let at = input
                    .events
                    .iter()
                    .position(|e| matches!(e, Event::Key { pressed: true, .. } | Event::Copy | Event::Cut | Event::Paste(_)))?;
                let modifiers = input.modifiers;
                let simple = |key| Some((key, Modifiers::COMMAND));
                match input.events.remove(at) {
                    Event::Key { key, modifiers: m, .. } => Some((key, m)),
                    Event::Copy => simple(Key::C),
                    Event::Cut => simple(Key::X),
                    Event::Paste(_) => simple(Key::V),
                    _ => Some((Key::Escape, modifiers)),
                }
            });
            if let Some((key, m)) = pressed {
                if key != Key::Escape {
                    let m = Modifiers { alt: m.alt, shift: m.shift, command: m.command, ..Modifiers::NONE };
                    self.keys[i] = Some(KeyboardShortcut::new(m, key))
                }
                self.waiting = None
            }
        }
        Grid::new("keys").num_columns(3).striped(true).show(ui, |ui| {
            for (i, a) in ALL.iter().enumerate() {
                let name = ui.label(label(a.2));
                let text = match &self.keys[i] {
                    _ if self.waiting == Some(i) => tr!("press the keys...").into(),
                    Some(k) => ui.ctx().format_shortcut(k),
                    None => String::new(),
                };
                if ui.add(Button::new(text).min_size(vec2(170.0, 0.0))).labelled_by(name.id).clicked() {
                    self.waiting = Some(i)
                }
                if ui.button("✖").on_hover_text(tr!("no shortcut")).clicked() {
                    self.keys[i] = None
                }
                ui.end_row()
            }
        });
        if ui.button(tr!("Reset shortcuts")).clicked() {
            self.keys = ALL.iter().map(|a| parse(a.3)).collect()
        }
    }
    fn check(&mut self, cx: &mut Cx) -> Check<()> {
        for (i, k) in self.keys.iter().enumerate() {
            if k.is_some() && self.keys[..i].contains(k) {
                return bad("Shortcut already used.");
            }
        }
        cx.settings.keys.clear();
        for (a, k) in ALL.iter().zip(&self.keys) {
            if *k != parse(a.3) {
                cx.settings.keys.insert(a.1.into(), k.as_ref().map_or(String::new(), written));
            }
        }
        Check::Done(())
    }
}

#[test]
fn every_original_shortcut_is_valid() {
    for (_, id, _, keys) in ALL {
        assert_eq!(parse(keys).map(|k| written(&k)).as_deref(), Some(keys), "{id}")
    }
}
