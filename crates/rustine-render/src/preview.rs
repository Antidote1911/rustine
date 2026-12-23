//! Aperçu du studio : la vraie fenêtre, avec une exécution fictive. Aucun clic n'atteint le moteur.

use crate::canvas::{Rect, rect};
use crate::labels::{labels, system_language};
use crate::view::{Id, LABELS, Sample, View, button_place, info_box, title_place};
use rustine_core::messages::Language;
use rustine_core::model::PatchInfo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Move,
    Press,
    Release,
}

/// Textes modifiables dans l'aperçu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextField {
    Application,
    Caption,
    Url,
    Author,
    Date,
    ReleaseInfo,
    ScrollText,
    About,
}
impl TextField {
    pub fn name(self) -> &'static str {
        match self {
            Self::Application => "Application",
            Self::Caption => "Patcher Caption",
            Self::Url => "URL",
            Self::Author => "Author",
            Self::Date => "Release Date",
            Self::ReleaseInfo => "Release Info",
            Self::ScrollText => "Scrolltext",
            Self::About => "About Box Message",
        }
    }
    pub fn of(self, info: &mut PatchInfo) -> &mut String {
        match self {
            Self::Application => &mut info.application,
            Self::Caption => &mut info.caption,
            Self::Url => &mut info.url,
            Self::Author => &mut info.author,
            Self::Date => &mut info.date,
            Self::ReleaseInfo => &mut info.release_info,
            Self::ScrollText => &mut info.scroll_text,
            Self::About => &mut info.about,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub text: TextField,
    pub area: Rect,
    /// Plusieurs lignes.
    pub lines: bool,
}

pub struct Preview(View);

impl Preview {
    pub fn new(info: &PatchInfo) -> Self {
        let mut v = View::new(info);
        v.sample = Some(Sample::default());
        v.music = (!info.music.is_empty()).then_some(true);
        Self(v)
    }
    pub fn size(&self) -> (i32, i32) {
        self.0.size()
    }
    /// Pixels 0x00RRGGBB.
    pub fn frame(&mut self, seconds: f64) -> &[u32] {
        self.0.time = seconds;
        self.0.draw();
        self.0.pixels()
    }
    /// `None` : celle du système.
    pub fn set_language(&mut self, language: Option<Language>) {
        let v = &mut self.0;
        v.labels = labels(language.unwrap_or_else(system_language));
        if v.has_log() {
            let (log, scroll) = (v.show_log, v.scroll);
            v.show_sample(v.sample.as_ref().is_some_and(|s| s.restored));
            v.show_log = log;
            v.scroll = scroll.min(v.max_scroll())
        }
        v.draw()
    }
    fn sample(&mut self) -> &mut Sample {
        self.0.sample.get_or_insert_default()
    }
    pub fn disable_buttons(&mut self, disabled: bool) {
        self.sample().disabled = disabled
    }
    /// Journal fictif et barre arrêtée à cette valeur.
    pub fn show_progress(&mut self, fraction: f64) {
        self.0.show_sample(false);
        self.sample().fixed = Some(fraction)
    }
    /// Faux pour fermer la maquette.
    pub fn interact(&mut self, x: i32, y: i32, event: Pointer) -> bool {
        let v = &mut self.0;
        v.mouse = (x, y);
        let clicked = match event {
            Pointer::Move => None,
            Pointer::Press => {
                v.press();
                None
            }
            Pointer::Release => v.release(),
        };
        let play = |v: &mut View, restored| {
            let start = v.time;
            v.show_sample(restored);
            if let Some(s) = &mut v.sample {
                s.start = start
            }
        };
        match clicked {
            Some(Id::Close | Id::Exit) => return false,
            Some(Id::Patch) => play(v, false),
            Some(Id::Ok) => {
                if v.confirm_restore {
                    play(v, true)
                }
                (v.confirm_restore, v.about) = (false, false)
            }
            Some(Id::About) => v.about = true,
            Some(Id::Restore) => v.confirm_restore = true,
            Some(Id::Cancel) => v.confirm_restore = false,
            Some(id @ (Id::ShowLog | Id::ShowInfo)) => {
                v.show_log = id == Id::ShowLog;
                v.scroll = 0
            }
            _ => {}
        }
        true
    }

    /// Place des textes, pour les modifier dans l'aperçu.
    pub fn fields(info: &PatchInfo) -> Vec<Field> {
        let mut s = info.skin.clone();
        s.normalize();
        let mut out = vec![];
        let mut push = |text, area, lines| out.push(Field { text, area, lines });
        let b = &s.title;
        if !b.hidden {
            // Sans nom d'application, c'est le titre qui s'affiche en grand : voir View::title().
            let caption = if info.caption.is_empty() { "Patch" } else { &info.caption };
            let (big, title, small) = if info.application.is_empty() {
                (TextField::Caption, caption, TextField::Application)
            } else {
                (TextField::Application, info.application.as_str(), TextField::Caption)
            };
            let p = title_place(b, title, s.width as i32);
            let m = (b.w - p.room) / 2;
            push(big, rect(b.x + m, p.y - 3, b.w - 2 * m, 16 * p.scale + 5), false);
            push(small, rect(b.x + m, p.caption - 3, b.w - 2 * m, 22), false)
        }
        let b = &s.fields;
        if !b.hidden {
            for (i, text) in (0..).zip([TextField::Url, TextField::Author, TextField::Date]) {
                push(text, rect(b.x + LABELS, b.y + i * (b.h / 3), b.w - LABELS, 21), false)
            }
        }
        push(TextField::ReleaseInfo, info_box(&s.info), true);
        let b = &s.scroller;
        if !b.hidden {
            push(TextField::ScrollText, rect(b.x + 4, b.y + 4, b.w - 8, b.h - 8), false)
        }
        push(TextField::About, button_place(&s, 2), true);
        out
    }
}
