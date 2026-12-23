//! Tampon de pixels 0x00RRGGBB, et les deux polices.

use rustine_core::skin::Block;
use std::sync::LazyLock;

pub const CHAR: i32 = 8;
pub const LINE: i32 = 16;

pub fn light_color(c: u32) -> bool {
    299 * (c >> 16) + 587 * (c >> 8 & 255) + 114 * (c & 255) > 128000
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let one = |s: u32| {
        let (u, v) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((u + (v - u) * t + 0.5) as u32) << s
    };
    one(0) | one(8) | one(16)
}

pub fn length(s: &str) -> i32 {
    s.chars().count() as i32
}
pub fn elide(s: &str, chars: i32) -> String {
    if length(s) <= chars { s.into() } else { s.chars().take((chars - 1).max(0) as usize).chain(['…']).collect() }
}

/// Coupe aux espaces, à défaut n'importe où ; garde les espaces de début (dessins ASCII).
pub fn wrap(text: &str, chars: i32) -> Vec<String> {
    let chars = chars.max(1) as usize;
    let mut out: Vec<String> = vec![];
    for line in text.split('\n') {
        let line: Vec<char> = line.replace('\r', "").replace('\t', "    ").chars().collect();
        let mut l = &line[..];
        while l.len() > chars {
            let space = (1..=chars).rev().find(|&i| l[i] == ' ');
            let indent = l.iter().position(|&c| c != ' ').unwrap_or(l.len());
            let (part, rest) = match space.filter(|&s| indent < s) {
                Some(s) => (&l[..s], &l[s + 1..]),
                None => l.split_at(chars),
            };
            out.push(part.iter().collect());
            l = rest;
        }
        out.push(l.iter().collect());
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}
impl From<&Block> for Rect {
    fn from(b: &Block) -> Self {
        rect(b.x, b.y, b.w, b.h)
    }
}

/// Numéro du glyphe de chaque caractère dans un fichier de police : caractère sur deux octets, puis `N` octets.
struct Font<const N: usize> {
    index: Vec<u16>,
    glyphs: Vec<&'static [u8; N]>,
}
impl<const N: usize> Font<N> {
    fn new(data: &'static [u8]) -> Self {
        let mut f = Self { index: vec![u16::MAX; 0x2700], glyphs: vec![] };
        for g in data.chunks_exact(N + 2) {
            f.index[usize::from(u16::from_le_bytes([g[0], g[1]]))] = f.glyphs.len() as u16;
            f.glyphs.push(g[2..].try_into().expect("taille fixe"));
        }
        f
    }
    fn number(&self, c: char) -> Option<usize> {
        self.index.get(c as usize).filter(|&&i| i != u16::MAX).map(|&i| usize::from(i))
    }
}
/// Dérivée de Terminus Font (SIL Open Font License 1.1).
static BITMAP: LazyLock<Font<16>> = LazyLock::new(|| Font::new(include_bytes!("../assets/font8x16.bin")));
/// Dérivée d'Adwaita Mono (SIL Open Font License 1.1) : 16 × 32, deux pixels par octet.
static SMOOTH: LazyLock<Font<256>> = LazyLock::new(|| Font::new(include_bytes!("../assets/pro_font.bin")));

/// Lignes d'un caractère de la police bitmap ; « ? » s'il n'existe pas.
pub fn glyph(c: char) -> &'static [u8; 16] {
    let c = if matches!(c, '\u{A0}' | '\u{202F}') { ' ' } else { c };
    let f = &*BITMAP;
    f.glyphs[f.number(c).or_else(|| f.number('?')).unwrap_or(0)]
}
/// Caractères de la police lissée, dans l'ordre des masques d'une police importée.
pub fn smooth_characters() -> Vec<char> {
    let f = &*SMOOTH;
    let mut v = vec![' '; f.glyphs.len()];
    for (c, &i) in f.index.iter().enumerate().filter(|x| *x.1 != u16::MAX) {
        v[usize::from(i)] = char::from_u32(c as u32).unwrap_or(' ')
    }
    v
}
/// Masque d'un de ces caractères : 16 × 32, quatre bits par pixel.
pub fn smooth_mask(index: usize) -> &'static [u8; 256] {
    SMOOTH.glyphs[index]
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    pub clip: Rect,
    pub smooth: bool,
    /// Police importée, à la place de la police lissée.
    pub imported: Option<Vec<u8>>,
    /// Contour des textes, sur un fond chargé.
    pub outline: Option<u32>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        Self { w, h, px: vec![0; (w * h) as usize], clip: rect(0, 0, w, h), smooth: false, imported: None, outline: None }
    }
    pub fn unclip(&mut self) {
        self.clip = rect(0, 0, self.w, self.h)
    }
    fn at(&mut self, x: i32, y: i32) -> Option<&mut u32> {
        if self.clip.has(x, y) { self.px.get_mut((y * self.w + x) as usize) } else { None }
    }
    pub fn fill(&mut self, r: Rect, c: u32) {
        let (x0, x1) = (r.x.max(self.clip.x), (r.x + r.w).min(self.clip.x + self.clip.w));
        for y in r.y.max(self.clip.y)..(r.y + r.h).min(self.clip.y + self.clip.h) {
            if x0 < x1 {
                self.px[(y * self.w + x0) as usize..(y * self.w + x1) as usize].fill(c)
            }
        }
    }
    pub fn blend(&mut self, x: i32, y: i32, c: u32, a: f32) {
        if let Some(p) = self.at(x, y) {
            *p = mix(*p, c, a)
        }
    }
    /// Lumière ajoutée.
    pub fn add(&mut self, x: i32, y: i32, c: u32, a: f32) {
        if let Some(p) = self.at(x, y) {
            let one = |s: u32| ((*p >> s & 255) + ((c >> s & 255) as f32 * a) as u32).min(255) << s;
            *p = one(0) | one(8) | one(16)
        }
    }
    /// Rectangle translucide aux coins adoucis.
    pub fn frame(&mut self, r: Rect, c: u32, fill: f32, line: f32) {
        for j in 0..r.h {
            for i in 0..r.w {
                let (ex, ey) = (i == 0 || i == r.w - 1, j == 0 || j == r.h - 1);
                if !(ex && ey) {
                    self.blend(r.x + i, r.y + j, c, if ex || ey { line.max(fill) } else { fill })
                }
            }
        }
    }
    fn smooth_glyph(&mut self, x: i32, y: i32, c: char, color: u32, scale: i32) -> bool {
        let Some(n) = SMOOTH.number(c) else { return false };
        let pixels: [u8; 256] = match &self.imported {
            Some(all) => all[n * 256..][..256].try_into().expect("taille fixe"),
            None => *SMOOTH.glyphs[n],
        };
        let alpha = |i: i32, j: i32| {
            let pair = pixels[(j * 8 + i / 2) as usize];
            i32::from(if i % 2 == 1 { pair & 15 } else { pair >> 4 })
        };
        for j in 0..LINE * scale {
            for i in 0..CHAR * scale {
                // Taille normale : moyenne des quatre échantillons de la cellule.
                let coverage = if scale == 1 {
                    let (i, j) = (2 * i, 2 * j);
                    (alpha(i, j) + alpha(i + 1, j) + alpha(i, j + 1) + alpha(i + 1, j + 1)) as f32 / 60.0
                } else {
                    alpha(i * 2 / scale, j * 2 / scale) as f32 / 15.0
                };
                if coverage > 0.0 {
                    self.blend(x + i, y + j, color, coverage)
                }
            }
        }
        true
    }
    /// `bottom` : couleur du bas des lettres (dégradé). Renvoie la fin du texte.
    pub fn text(&mut self, mut x: i32, y: i32, s: &str, color: u32, scale: i32, bottom: Option<u32>) -> i32 {
        if let Some(outline) = self.outline {
            // d'abord sous toutes les lettres, pour ne pas mordre sur la voisine
            let mut at = x;
            for c in s.chars() {
                if self.smooth && self.smooth_glyph(at - 1, y, c, outline, scale) {
                    for (dx, dy) in [(1, 0), (0, -1), (0, 1)] {
                        self.smooth_glyph(at + dx, y + dy, c, outline, scale);
                    }
                } else {
                    for (k, j) in bits(glyph(c)) {
                        self.fill(rect(at + k * scale - 1, y + j * scale - 1, scale + 2, scale + 2), outline)
                    }
                }
                at += CHAR * scale
            }
        }
        for c in s.chars() {
            if !(self.smooth && self.smooth_glyph(x, y, c, color, scale)) {
                for (k, j) in bits(glyph(c)) {
                    let color = bottom.map_or(color, |b| mix(color, b, j as f32 / 15.0));
                    self.fill(rect(x + k * scale, y + j * scale, scale, scale), color)
                }
            }
            x += CHAR * scale
        }
        x
    }
    pub fn centered(&mut self, cx: i32, y: i32, s: &str, color: u32, scale: i32, bottom: Option<u32>) {
        self.text(cx - length(s) * CHAR * scale / 2, y, s, color, scale, bottom);
    }
}

/// Points allumés d'un caractère : colonne, ligne.
pub fn bits(g: &'static [u8; 16]) -> impl Iterator<Item = (i32, i32)> {
    g.iter().enumerate().flat_map(|(j, row)| (0..8).filter(move |k| row & (0x80 >> k) != 0).map(move |k| (k, j as i32)))
}
