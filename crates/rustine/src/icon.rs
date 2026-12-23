//! Icône du patch : image choisie -> fichier .ico, ressources du .exe, pixels de la fenêtre Linux.

use image::imageops::{FilterType, overlay, resize};
use image::{ImageFormat, RgbaImage};
use rustine_core::Bytes;
use rustine_core::binary::{Image, fix_pe_checksum};
use rustine_core::model::AddrMode;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;

/// Côté de l'image tirée d'un dessin vectoriel.
const VECTOR: u32 = 256;

/// Un dessin SVG, agrandi ou réduit pour tenir dans un carré de ce côté.
pub fn render_svg(data: &[u8], side: u32) -> Option<RgbaImage> {
    let tree = resvg::usvg::Tree::from_data(data, &Default::default()).ok()?;
    let size = tree.size();
    let k = side as f32 / size.width().max(size.height());
    let (w, h) = ((size.width() * k).round().max(1.0) as u32, (size.height() * k).round().max(1.0) as u32);
    let mut out = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(k, k), &mut out.as_mut());
    let pixels = out.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    RgbaImage::from_raw(w, h, pixels.collect())
}

/// Toutes les tailles d'une image : un .ico en contient plusieurs.
fn images(data: &[u8]) -> Vec<RgbaImage> {
    if data.starts_with(&[0, 0, 1, 0]) {
        let Ok(all) = ico::IconDir::read(Cursor::new(data)) else { return vec![] };
        let read = |e: &ico::IconDirEntry| e.decode().ok().and_then(|i| RgbaImage::from_raw(i.width(), i.height(), i.rgba_data().into()));
        return all.entries().iter().filter_map(read).collect();
    }
    load_image(data).into_iter().collect()
}

/// PNG, JPEG, GIF, BMP, WebP, ICO ou SVG.
pub fn load_image(data: &[u8]) -> Option<RgbaImage> {
    if data.starts_with(&[0, 0, 1, 0]) {
        return images(data).into_iter().max_by_key(|i| i.width());
    }
    image::load_from_memory(data).ok().map(|i| i.into_rgba8()).or_else(|| render_svg(data, VECTOR))
}

/// L'image de cette taille, ou la plus grande réduite, centrée sur un fond transparent.
fn pick(all: &[RgbaImage], size: u32) -> Option<RgbaImage> {
    if let Some(i) = all.iter().find(|i| i.dimensions() == (size, size)) {
        return Some(i.clone());
    }
    let best = all.iter().max_by_key(|i| i.width())?;
    let k = f64::from(size) / f64::from(best.width().max(best.height()));
    let side = |n: u32| ((f64::from(n) * k).round() as u32).max(1);
    let small = resize(best, side(best.width()), side(best.height()), FilterType::Triangle);
    let mut out = RgbaImage::new(size, size);
    overlay(&mut out, &small, ((size - small.width()) / 2).into(), ((size - small.height()) / 2).into());
    Some(out)
}

/// 0xAARRGGBB, petit-boutiste.
fn argb(p: &image::Rgba<u8>) -> [u8; 4] {
    let [r, g, b, a] = p.0;
    [b, g, r, a]
}

/// Image de Windows : 32 bits, lignes de bas en haut, suivie de son masque.
fn bitmap(im: &RgbaImage) -> Bytes {
    let n = im.width();
    let mut d = Bytes::new();
    for v in [40, n, n * 2, 1 | 32 << 16] {
        d.extend(v.to_le_bytes())
    }
    d.resize(40, 0);
    for row in im.rows().rev() {
        d.extend(row.flat_map(argb))
    }
    let width = n.div_ceil(32) as usize * 4;
    for row in im.rows().rev() {
        let mut mask = vec![0; width];
        for (x, _) in row.enumerate().filter(|(_, p)| p.0[3] == 0) {
            mask[x / 8] |= 0x80 >> (x % 8)
        }
        d.extend(mask)
    }
    d
}

/// Fichier .ico aux tailles utiles. `None` : image illisible.
pub fn to_ico(data: &[u8]) -> Option<Bytes> {
    let all = images(data);
    // Inutile d'agrandir une petite image au-delà de 48.
    let largest = all.iter().map(|i| i.width().max(i.height())).max()?.max(48);
    let mut entries = vec![];
    for size in [16, 24, 32, 48, 64, 256].into_iter().filter(|&s| s <= largest) {
        let im = pick(&all, size)?;
        let data = if size < 256 {
            bitmap(&im)
        } else {
            let mut png = Cursor::new(vec![]);
            im.write_to(&mut png, ImageFormat::Png).ok()?;
            png.into_inner()
        };
        entries.push((size, data))
    }
    let mut out = [0u16, 1, entries.len() as u16].iter().flat_map(|v| v.to_le_bytes()).collect::<Bytes>();
    let mut at = 6 + 16 * entries.len();
    for (size, data) in &entries {
        out.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((at as u32).to_le_bytes());
        at += data.len()
    }
    out.extend(entries.into_iter().flat_map(|e| e.1));
    Some(out)
}
pub fn from_file(p: &Path) -> Option<Bytes> {
    to_ico(&std::fs::read(p).ok()?)
}
pub fn ico_image(ico: &[u8], size: u32) -> Option<RgbaImage> {
    pick(&images(ico), size)
}
/// 48x48 pixels 0xAARRGGBB ; vide si l'icône est illisible.
pub fn pixels48(ico: &[u8]) -> Bytes {
    ico_image(ico, 48).map(|i| i.pixels().flat_map(argb).collect()).unwrap_or_default()
}

// ---------------------------------------------------------------- ressources d'un .exe

fn get(d: &[u8], at: usize, n: usize) -> u32 {
    d.iter().skip(at).take(n).rev().fold(0, |v, &b| v << 8 | u32::from(b))
}
fn set(d: &mut [u8], at: usize, v: u32, n: usize) {
    d[at..at + n].copy_from_slice(&v.to_le_bytes()[..n])
}

const ICON: u32 = 3;
const GROUP: u32 = 14;
const FOLDER: u32 = 1 << 31;

/// Contenu de chaque type / nom / langue.
type Resources = BTreeMap<u32, BTreeMap<u32, BTreeMap<u32, Bytes>>>;

/// Entrées d'un dossier : identifiant, valeur. Les noms en toutes lettres sont absents de nos modèles.
fn children(d: &[u8], at: usize) -> Option<Vec<(u32, u32)>> {
    if get(d, at + 12, 2) != 0 {
        return None;
    }
    Some((0..get(d, at + 14, 2) as usize).map(|i| (get(d, at + 16 + i * 8, 4), get(d, at + 20 + i * 8, 4))).collect())
}
fn read_resources(exe: &[u8], image: &Image, rva: u32) -> Option<Resources> {
    let offset = |rva: u32| image.to_offset(rva.into(), AddrMode::Rva).map(|o| o as usize);
    let root = offset(rva)?;
    let inside = |v: u32| root + (v & !FOLDER) as usize;
    let mut out = Resources::new();
    for (kind, names) in children(exe, root)?.into_iter().filter(|(k, _)| ![ICON, GROUP].contains(k)) {
        for (name, languages) in children(exe, inside(names))? {
            for (language, leaf) in children(exe, inside(languages))? {
                let from = offset(get(exe, inside(leaf), 4))?;
                let data = exe.get(from..from.checked_add(get(exe, inside(leaf) + 4, 4) as usize)?)?;
                out.entry(kind).or_default().entry(name).or_default().insert(language, data.into());
            }
        }
    }
    Some(out)
}

/// La section entière, faite pour cette adresse.
fn write_resources(all: &Resources, rva: u32) -> Bytes {
    // D'abord les dossiers, en largeur, puis les descriptions des contenus, puis les contenus.
    let folder = |n: usize| 16 + 8 * n;
    let types = folder(all.len());
    let names: usize = all.values().map(|n| folder(n.len())).sum();
    let languages: usize = all.values().flat_map(|n| n.values()).map(|l| folder(l.len())).sum();
    let end = types + names + languages;
    let leaves: Vec<&Bytes> = all.values().flat_map(|n| n.values()).flat_map(|l| l.values()).collect();
    let mut s = vec![0; end + 16 * leaves.len()];
    let mut write = |at: usize, entries: Vec<(u32, u32)>| {
        set(&mut s, at + 14, entries.len() as u32, 2);
        for (i, (id, value)) in entries.into_iter().enumerate() {
            set(&mut s, at + 16 + i * 8, id, 4);
            set(&mut s, at + 20 + i * 8, value, 4)
        }
    };
    let (mut name_at, mut language_at, mut leaf_at) = (types, types + names, end);
    let mut root = vec![];
    for (kind, names) in all {
        root.push((*kind, name_at as u32 | FOLDER));
        let mut list = vec![];
        for (name, languages) in names {
            list.push((*name, language_at as u32 | FOLDER));
            let entries = languages.keys().enumerate().map(|(i, l)| (*l, (leaf_at + 16 * i) as u32)).collect();
            write(language_at, entries);
            language_at += folder(languages.len());
            leaf_at += 16 * languages.len()
        }
        write(name_at, list);
        name_at += folder(names.len())
    }
    write(0, root);
    for (i, data) in leaves.into_iter().enumerate() {
        s.resize(s.len().next_multiple_of(8), 0);
        let at = s.len() as u32;
        set(&mut s, end + 16 * i, rva + at, 4);
        set(&mut s, end + 16 * i + 4, data.len() as u32, 4);
        s.extend(data)
    }
    s
}

/// Remplace les icônes d'un exécutable Windows, dans une section ajoutée à la fin.
/// `None` : fichier d'une forme inattendue.
pub fn set_exe_icon(mut exe: Bytes, ico: &[u8]) -> Option<Bytes> {
    let image = Image::parse(&exe).filter(|i| i.pe)?;
    let pe = get(&exe, 0x3C, 4) as usize;
    let optional = pe + 24;
    let folders = optional + if image.is64 { 112 } else { 96 };
    let table = optional + get(&exe, pe + 20, 2) as usize;
    let count = get(&exe, pe + 6, 2);
    let (section_align, file_align) = (get(&exe, optional + 32, 4), get(&exe, optional + 36, 4));
    if section_align == 0 || file_align == 0 || get(&exe, folders - 4, 4) < 3 {
        return None;
    }
    let mut all = match get(&exe, folders + 16, 4) {
        0 => Resources::new(),
        rva => read_resources(&exe, &image, rva)?,
    };

    let icons = get(ico, 4, 2) as usize;
    if get(ico, 0, 4) != 0x10000 || icons == 0 {
        return None;
    }
    let mut group = ico[..6].to_vec();
    for i in 0..icons {
        let entry = ico.get(6 + 16 * i..6 + 16 * (i + 1))?;
        let from = get(entry, 12, 4) as usize;
        let data = ico.get(from..from.checked_add(get(entry, 8, 4) as usize)?)?;
        group.extend(&entry[..12]);
        group.extend((i as u16 + 1).to_le_bytes());
        all.entry(ICON).or_default().insert(i as u32 + 1, [(0, data.to_vec())].into());
    }
    all.entry(GROUP).or_default().insert(1, [(0, group)].into());

    let rva = get(&exe, optional + 56, 4).next_multiple_of(section_align);
    let raw = (exe.len() as u32).next_multiple_of(file_align);
    let mut s = write_resources(&all, rva);
    let size = s.len() as u32;
    let stored = size.next_multiple_of(file_align);
    let header = table + count as usize * 40;
    if image.sections.iter().any(|x| header as u64 + 40 > x.raw) {
        return None; // pas de place pour l'en-tête
    }
    exe.resize(raw as usize, 0);
    s.resize(stored as usize, 0);
    exe.extend(s);
    for h in (table..header).step_by(40).filter(|&h| exe[h..].starts_with(b".rsrc\0\0\0")).collect::<Vec<_>>() {
        // L'ancienne ne sert plus.
        exe[h..h + 8].copy_from_slice(b".rsrc0\0\0");
        let (from, n) = (get(&exe, h + 20, 4) as usize, get(&exe, h + 16, 4) as usize);
        if from + n <= raw as usize {
            exe[from..from + n].fill(0)
        }
    }
    exe[header..header + 40].fill(0);
    exe[header..header + 5].copy_from_slice(b".rsrc");
    let data = get(&exe, optional + 8, 4) + stored;
    for (at, v, n) in [
        (header + 8, size, 4),
        (header + 12, rva, 4),
        (header + 16, stored, 4),
        (header + 20, raw, 4),
        (header + 36, 0x4000_0040, 4), // données initialisées, lecture
        (pe + 6, count + 1, 2),
        (optional + 8, data, 4),
        (optional + 56, (rva + size).next_multiple_of(section_align), 4),
        (folders + 16, rva, 4),
        (folders + 20, size, 4),
    ] {
        set(&mut exe, at, v, n)
    }
    fix_pe_checksum(&mut exe).then_some(exe)
}
