//! Polices du patch : le studio dessine les caractères d'avance, le patch n'a besoin d'aucune police du système.

use fontdb::{Database, Source};
use rustine_core::Bytes;
use rustine_core::skin::Skin;
use rustine_render::canvas::{smooth_characters, smooth_mask};
use std::path::Path;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path as Outline, PathBuilder, Pixmap, Stroke, Transform};
use ttf_parser::{Face, OutlineBuilder, Tag};

pub struct Installed {
    db: Database,
    /// Triées.
    pub families: Vec<String>,
}
impl Installed {
    pub fn load() -> Self {
        let mut db = Database::new();
        db.load_system_fonts();
        let mut families: Vec<String> = db.faces().filter_map(|f| Some(f.families.first()?.0.clone())).collect();
        families.sort_by_key(|f| f.to_lowercase());
        families.dedup();
        Self { db, families }
    }
    /// La police de cette famille à la graisse la plus proche, dessinée dans `s`. Renvoie son nom complet.
    pub fn bake(&self, family: &str, s: &mut Skin) -> Option<String> {
        let weight = fontdb::Weight(s.font_weight as u16);
        let id = self.db.query(&fontdb::Query { families: &[fontdb::Family::Name(family)], weight, ..Default::default() })?;
        self.db.with_face_data(id, |data, index| bake(data, index, family, s))?
    }
}
/// Police d'un fichier. Renvoie son nom complet.
pub fn bake_file(p: &Path, s: &mut Skin) -> Option<String> {
    let mut db = Database::new();
    let id = *db.load_font_source(Source::File(p.into())).first()?;
    let family = db.face(id)?.families.first()?.0.clone();
    db.with_face_data(id, |data, index| bake(data, index, &family, s))?
}
/// Famille d'un fichier de police.
pub fn family_of(p: &Path) -> Option<String> {
    let mut db = Database::new();
    let id = *db.load_font_source(Source::File(p.into())).first()?;
    Some(db.face(id)?.families.first()?.0.clone())
}

struct Drawn(PathBuilder, f32);
impl OutlineBuilder for Drawn {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x * self.1, -y * self.1)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x * self.1, -y * self.1)
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a * self.1, -b * self.1, x * self.1, -y * self.1)
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let k = self.1;
        self.0.cubic_to(a * k, -b * k, c * k, -d * k, x * k, -y * k)
    }
    fn close(&mut self) {
        self.0.close()
    }
}

fn bake(data: &[u8], index: u32, family: &str, s: &mut Skin) -> Option<String> {
    let mut face = Face::parse(data, index).ok()?;
    face.glyph_index('A').filter(|g| g.0 != 0)?;
    let wanted = s.font_weight as f32;
    let axis = Tag::from_bytes(b"wght");
    let mut has = f32::from(face.weight().to_number());
    if let Some(a) = face.variation_axes().into_iter().find(|a| a.tag == axis) {
        has = wanted.clamp(a.min_value, a.max_value);
        face.set_variation(axis, has);
    }
    let scale = (s.font_size * 2) as f32 / f32::from(face.units_per_em());
    let mut out = Bytes::with_capacity(smooth_characters().len() * 256);
    for (i, c) in smooth_characters().into_iter().enumerate() {
        match face.glyph_index(c).filter(|g| g.0 != 0) {
            None => out.extend_from_slice(smooth_mask(i)),
            Some(g) => {
                let mut b = Drawn(PathBuilder::new(), scale);
                face.outline_glyph(g, &mut b);
                out.extend(b.0.finish().map_or([0; 256], |p| mask(&p, wanted - has)))
            }
        }
    }
    s.glyphs = out;
    s.font_name = family.into();
    let style = face.names().into_iter().filter(|n| matches!(n.name_id, 17 | 2)).filter_map(|n| n.to_string()).last();
    Some(style.map_or(family.into(), |style| format!("{family} · {style}")))
}

/// Un caractère, réduit s'il dépasse de sa case de 16 × 32.
fn mask(p: &Outline, difference: f32) -> [u8; 256] {
    let b = p.bounds();
    let down = 1f32.min(24.0 / (-b.top()).max(1.0)).min(7.0 / b.bottom().max(1.0));
    let across = down.min(15.0 / b.width().max(1.0));
    let place = Transform::from_translate(-(b.left() + b.right()) / 2.0, 0.0).post_scale(across, down).post_translate(8.0, 25.0);
    let mut map = Pixmap::new(16, 32).expect("taille fixe");
    map.fill(tiny_skia::Color::BLACK);
    let ink = |white: bool| {
        let mut paint = Paint::default();
        paint.set_color(if white { tiny_skia::Color::WHITE } else { tiny_skia::Color::BLACK });
        paint
    };
    map.fill_path(p, &ink(true), FillRule::Winding, place, None);
    if difference != 0.0 {
        // une police peut n'avoir qu'une graisse : le trait l'épaissit ou l'amincit
        let stroke = Stroke {
            width: (difference.abs() / 230.0).min(2.0),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        map.stroke_path(p, &ink(difference > 0.0), &stroke, place, None)
    }
    let px = map.pixels();
    std::array::from_fn(|i| px[i * 2].red() & 0xF0 | px[i * 2 + 1].red() >> 4)
}
