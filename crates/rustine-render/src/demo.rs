//! Effets de fond en 3D, à la manière des démos Amiga et Atari ST : tout est calculé point par point, sans carte graphique.

use rustine_core::skin::{Effect, Skin};
use std::f32::consts::PI;
use std::ops::{Add, Mul, Sub};
use std::sync::LazyLock;

const TURN: f64 = (2.0 * PI) as f64;

#[derive(Clone, Copy)]
struct Color {
    r: f32,
    g: f32,
    b: f32,
}
const fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b }
}
impl From<u32> for Color {
    fn from(c: u32) -> Self {
        rgb((c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32)
    }
}
impl Mul<f32> for Color {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        rgb(self.r * k, self.g * k, self.b * k)
    }
}
impl Add for Color {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        rgb(self.r + o.r, self.g + o.g, self.b + o.b)
    }
}
fn mix(a: Color, b: Color, t: f32) -> Color {
    a * (1.0 - t) + b * t
}

#[derive(Clone, Copy, Default)]
struct Vector {
    x: f32,
    y: f32,
    z: f32,
}
const fn vector(x: f32, y: f32, z: f32) -> Vector {
    Vector { x, y, z }
}
impl Add for Vector {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        vector(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for Vector {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        vector(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for Vector {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        vector(self.x * k, self.y * k, self.z * k)
    }
}
fn dot(a: Vector, b: Vector) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}
fn cross(a: Vector, b: Vector) -> Vector {
    vector(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}
fn unit(v: Vector) -> Vector {
    v * (1.0 / dot(v, v).sqrt().max(1e-6))
}

fn random(x: i32, y: i32) -> f32 {
    let n = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263));
    let n = (n ^ n >> 13).wrapping_mul(1274126177);
    ((n ^ n >> 16) & 0xFFFF) as f32 / 65535.0
}
fn fraction(v: f32) -> f32 {
    v - v.floor()
}
fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let v = ((v - a) / (b - a)).clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}
fn wrap(v: i32, n: i32) -> i32 {
    v.rem_euclid(n)
}

struct Scene<'a> {
    px: &'a mut [u32],
    w: i32,
    h: i32,
    time: f64,
    accent: Color,
    text: Color,
    dark: Color,
    warm: Color,
}

/// Dessine par-dessus les pixels déjà présents. Faux : cet effet n'est pas dessiné ici.
pub fn draw_demo(px: &mut [u32], w: i32, h: i32, time: f64, s: &Skin) -> bool {
    let accent = Color::from(s.accent);
    // Couleur complémentaire douce, pour que l'effet ne soit pas d'une seule teinte.
    let warm = mix(rgb(accent.g, accent.b, accent.r), rgb(255.0, 120.0, 90.0), 0.5);
    let mut scene = Scene { px, w, h, time, accent, text: s.text.into(), dark: mix(s.top.into(), s.bottom.into(), 0.3), warm };
    match s.effect {
        Effect::City => scene.city(),
        Effect::Valley => scene.valley(),
        Effect::Tunnel => scene.tunnel(),
        Effect::Blobs => scene.blobs(),
        Effect::Morph => scene.morph(),
        Effect::Rotozoom => scene.rotozoom(),
        Effect::Ball => scene.ball(),
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------- ville

/// Une rue toutes les trois cases ; ailleurs, un immeuble par case. Le plan se répète toutes les 192 cases.
fn building_height(cx: i32, cy: i32) -> f32 {
    if wrap(cx, 3) == 0 || wrap(cy, 3) == 0 {
        return 0.0;
    }
    let r = random(wrap(cx, 192), wrap(cy, 192));
    0.5 + r * r * 3.4 + if r > 0.93 { 2.5 } else { 0.0 }
}

/// Trajet au milieu des rues : tout droit, virage à gauche, tout droit, virage à droite... Position et angle.
fn drive(distance: f64) -> (f32, f32, f32) {
    let (straight, turn) = (4.0, f64::from(PI / 2.0));
    let round = 2.0 * (straight + turn);
    let k = (distance / round).floor();
    let (d, base) = ((distance - k * round) as f32, (k % 32.0 * 6.0) as f32);
    let (s, q) = (straight as f32, turn as f32);
    let (x, y, angle) = if d < s {
        (1.0 + d, 0.0, 0.0)
    } else if d < s + q {
        (5.0 + (d - s).sin(), 1.0 - (d - s).cos(), d - s)
    } else if d < 2.0 * s + q {
        (6.0, 1.0 + d - s - q, q)
    } else {
        (7.0 - (d - 2.0 * s - q).cos(), 5.0 + (d - 2.0 * s - q).sin(), 2.0 * q + s + s - d)
    };
    (x + base + 0.5, y + base + 0.5, angle)
}

const AROUND: usize = 36;
const ACROSS: usize = 16;

/// Point (u, v) de chaque forme : un même maillage passe de l'une à l'autre.
fn shape(which: i32, u: f32, v: f32) -> Vector {
    let (a, b, polar) = (u * 2.0 * PI, v * 2.0 * PI, v * PI);
    let sphere = vector(polar.sin() * a.cos(), polar.cos(), polar.sin() * a.sin());
    match which {
        0 => sphere * 1.25,
        // tore
        1 => vector((1.0 + 0.42 * b.cos()) * a.cos(), 0.42 * b.sin(), (1.0 + 0.42 * b.cos()) * a.sin()),
        // cube
        2 => sphere * (0.95 / sphere.x.abs().max(sphere.y.abs()).max(sphere.z.abs())),
        3 => {
            // nœud de trèfle
            let line = |t: f32| vector(t.sin() + 2.0 * (2.0 * t).sin(), t.cos() - 2.0 * (2.0 * t).cos(), -(3.0 * t).sin()) * 0.42;
            let p = line(a);
            let along = unit(line(a + 0.01) - p);
            let side = unit(cross(along, vector(0.0, 0.0, 1.0)));
            p + (side * b.cos() + cross(side, along) * b.sin()) * 0.24
        }
        4 => sphere * (0.95 + 0.45 * (5.0 * a).sin() * (4.0 * polar).sin()), // étoile de mer
        _ => {
            // ruban torsadé
            let (twist, across, thick) = (a * 1.5, b.cos() * 0.55, b.sin() * 0.13);
            let r = 1.0 + across * twist.cos() - thick * twist.sin();
            vector(r * a.cos(), across * twist.sin() + thick * twist.cos(), r * a.sin())
        }
    }
}

/// Hauteur aux croisements du quadrillage de la vallée ; se répète toutes les 128 cases.
static RELIEF: LazyLock<Vec<f32>> = LazyLock::new(|| {
    (0..128 * 128).map(|n| (n % 128, n / 128)).map(|(i, j)| random(i, j) * 0.7 + random(i / 3, j / 3 + 500) * 1.3).collect()
});

impl Scene<'_> {
    /// Temps réduit à une période : les nombres restent précis même après des heures.
    fn cycle(&self, speed: f64, period: f64) -> f32 {
        (self.time * speed % period) as f32
    }
    fn size(&self) -> (f32, f32) {
        (self.w as f32, self.h as f32)
    }
    fn blend(&mut self, x: i32, y: i32, c: Color, a: f32) {
        let p = &mut self.px[(y * self.w + x) as usize];
        let k = (a.clamp(0.0, 1.0) * 256.0) as i32;
        let one = |under: u32, over: f32| ((under as i32 * (256 - k) + (over as i32).clamp(0, 255) * k) >> 8) as u32;
        *p = one(*p >> 16 & 255, c.r) << 16 | one(*p >> 8 & 255, c.g) << 8 | one(*p & 255, c.b)
    }
    fn add(&mut self, x: i32, y: i32, c: Color, a: f32) {
        let p = &mut self.px[(y * self.w + x) as usize];
        let one = |under: u32, over: f32| (under + (over * a).max(0.0) as u32).min(255);
        *p = one(*p >> 16 & 255, c.r) << 16 | one(*p >> 8 & 255, c.g) << 8 | one(*p & 255, c.b)
    }
    /// Bloc de 2 x 2.
    fn blend2(&mut self, x: i32, y: i32, c: Color, a: f32) {
        for j in y..self.h.min(y + 2) {
            for i in x..self.w.min(x + 2) {
                self.blend(i, j, c, a)
            }
        }
    }

    fn city(&mut self) {
        const FAR: f32 = 36.0;
        let (w, h) = self.size();
        let (accent, warm) = (self.accent, self.warm);
        let way = self.time * 1.5;
        let (at_x, at_y, _) = drive(way);
        let angle = drive(way + 0.7).2; // regarde un peu en avance dans les virages
        let eye = 1.75 + 1.35 * self.cycle(0.21, TURN).sin();
        let (focal, horizon) = (0.75 * w, h * (0.56 - 0.11 * eye));
        let (fx, fy, beat) = (angle.cos(), angle.sin(), self.cycle(1.0, 3600.0));
        let (wall, lamp) = (mix(self.dark, accent, 0.10), mix(accent, self.text, 0.55));
        for x in 0..self.w {
            let side = (x as f32 - w / 2.0) / focal;
            let (dx, dy) = (fx - fy * side, fy + fx * side);
            let step = |d: f32| (1.0 / if d.abs() < 1e-5 { 1e-5 } else { d }).abs();
            let (step_x, step_y) = (step(dx), step(dy));
            let (mut cx, mut cy) = (at_x.floor() as i32, at_y.floor() as i32);
            let first = |d: f32, at: f32, c: i32| if d < 0.0 { at - c as f32 } else { c as f32 + 1.0 - at };
            let (mut next_x, mut next_y) = (first(dx, at_x, cx) * step_x, first(dy, at_y, cy) * step_y);
            let (mut near, mut along_x) = (0.02f32, false);
            let mut limit = self.h; // tout ce qui est dessous est déjà dessiné, du plus proche au plus loin
            while near < FAR && limit > 0 {
                let (height, far) = (building_height(cx, cy), next_x.min(next_y));
                let (fog, detail) = ((-near * 0.085).exp(), (1.4 - near / 11.0).clamp(0.0, 1.0));
                if height > 0.0 {
                    // façade
                    let top = ((horizon + (eye - height) * focal / near) as i32).max(0);
                    let u = fraction(if along_x { at_y + dy * near } else { at_x + dx * near });
                    let column = u * 7.0;
                    let (id, floor) = (wrap(cx, 192) * 7 + column as i32, wrap(cy, 192) * 40);
                    let (light, in_column) = (if along_x { 1.0 } else { 0.65 }, fraction(column));
                    let edge = !(0.025..=0.975).contains(&u);
                    for y in top..limit {
                        let z = eye - (y as f32 - horizon) * near / focal;
                        let level = z * 7.0;
                        let mut c = wall * light;
                        if edge || height - z < 0.035 {
                            c = mix(c, accent, 0.35 + 0.6 * detail)
                        } else {
                            let in_level = fraction(level);
                            let r = random(id, floor + level as i32);
                            let lit = r > 0.62 && (r < 0.97 || fraction(beat * 0.8 + r * 90.0) > 0.5); // quelques-unes clignotent
                            let pane = in_column > 0.2 && in_column < 0.8 && in_level > 0.25 && in_level < 0.75;
                            let glass = if pane && lit { (if r > 0.86 { warm } else { lamp }) * light } else { c };
                            c = mix(mix(c, accent, 0.13 * light), glass, detail)
                        }
                        self.blend(x, y, c, fog * 0.94)
                    }
                    limit = limit.min(top)
                }
                if eye > height {
                    // toit ou rue, jusqu'au bord opposé de la case
                    let drop = (eye - height) * focal;
                    let top = ((horizon + drop / far).ceil() as i32).max(0);
                    for y in top..limit {
                        let d = drop / (y as f32 - horizon).max(0.5);
                        let (wx, wy) = (at_x + dx * d, at_y + dy * d);
                        let (u, v) = (fraction(wx), fraction(wy));
                        let mut c = wall * 0.6;
                        if height > 0.0 {
                            if u.min(v).min(1.0 - u).min(1.0 - v) < 0.035 {
                                c = accent * (0.4 + 0.6 * detail)
                            }
                        } else {
                            // pistes d'un circuit imprimé, et deux files de lumières qui se croisent
                            let mut street = |across: f32, along: f32| {
                                let off = across - 0.5;
                                let a = off.abs();
                                if a < 0.018 && fraction(along * 2.0) < 0.5 {
                                    c = mix(c, accent, 0.7 * detail)
                                }
                                if a > 0.44 && a < 0.47 {
                                    c = mix(c, accent, 0.5 * detail)
                                }
                                if a > 0.17 && a < 0.25 {
                                    let go = fraction((along + if off > 0.0 { -beat * 2.2 } else { beat * 1.7 }) / 3.0);
                                    if go < 0.12 {
                                        let (lamp, t) = if off > 0.0 { (warm, go / 0.12) } else { (lamp, 1.0 - go / 0.12) };
                                        c = mix(c, lamp, t)
                                    }
                                }
                            };
                            if wrap(cy, 3) == 0 {
                                street(v, wx)
                            }
                            if wrap(cx, 3) == 0 {
                                street(u, wy)
                            }
                        }
                        self.blend(x, y, c, (-d * 0.085).exp() * 0.94)
                    }
                    limit = limit.min(top)
                }
                near = far;
                along_x = next_x < next_y;
                if along_x {
                    next_x += step_x;
                    cx += if dx < 0.0 { -1 } else { 1 }
                } else {
                    next_y += step_y;
                    cy += if dy < 0.0 { -1 } else { 1 }
                }
            }
        }
        // lueur à l'horizon
        for y in (horizon as i32 - 60).max(0)..self.h.min(horizon as i32 + 40) {
            let a = 1.0 - (y as f32 - horizon).abs() / 60.0;
            for x in 0..self.w {
                self.add(x, y, accent, a.max(0.0) * 0.12)
            }
        }
    }

    fn valley(&mut self) {
        let relief = |x: i32, z: i32| RELIEF[(wrap(z, 128) * 128 + wrap(x, 128)) as usize];
        let (w, h) = self.size();
        let (accent, warm, text) = (self.accent, self.warm, self.text);
        let (z0, x0, eye) = (self.cycle(2.6, 128.0), 2.2 * self.cycle(0.31, TURN).sin(), 1.25 + 0.35 * self.cycle(0.43, TURN).sin());
        let (turn, focal, horizon) = (0.28 * self.cycle(0.31, TURN).cos(), 0.7 * w, h * 0.42);
        // Soleil rayé
        let radius = self.w.min(self.h) as f32 * 0.27;
        let (sun_x, sun_y) = (w / 2.0 - turn * focal, horizon - radius * 0.35);
        for y in ((sun_y - radius) as i32).max(0)..self.h.min(horizon as i32 + 2) {
            let v = (y as f32 - sun_y) / radius;
            let half = (1.0 - v * v).max(0.0).sqrt() * radius;
            if v > -0.1 && fraction(v * 7.0 - self.cycle(0.5, 1.0)) < 0.12 + v * 0.5 {
                continue;
            }
            for x in ((sun_x - half) as i32).max(0)..self.w.min((sun_x + half) as i32) {
                self.blend(x, y, mix(warm, accent, (v + 1.0) * 0.6), 0.6)
            }
        }
        let ground = mix(self.dark, accent, 0.05);
        for x in 0..self.w {
            let side = (x as f32 - w / 2.0) / focal;
            let (dx, dz) = (side + turn, 1.0 - side * turn);
            let (mut limit, mut d) = (self.h, 0.5f32);
            while d < 42.0 && limit > 0 {
                let far = d;
                d *= 1.018;
                let (wx, wz) = (x0 + dx * far, z0 + dz * far);
                let (ix, iz) = (wx.floor() as i32, wz.floor() as i32);
                let (u, v) = (wx - ix as f32, wz - iz as f32);
                let a = relief(ix, iz) * (1.0 - u) + relief(ix + 1, iz) * u;
                let b = relief(ix, iz + 1) * (1.0 - u) + relief(ix + 1, iz + 1) * u;
                let slope = smooth(1.5, 8.0, wx.abs()); // plat au milieu, montagnes sur les côtés
                let height = (a * (1.0 - v) + b * v) * slope * 1.9;
                let y = ((horizon + (eye - height) * focal / far) as i32).max(0);
                if y >= limit {
                    continue;
                }
                let thin = 0.02 + far * 0.0045;
                let line = (1.0 - u.min(1.0 - u) / thin).max(1.0 - v.min(1.0 - v) / thin);
                let fog = (-far * 0.05).exp();
                let c = mix(mix(ground, accent, height * 0.10), mix(accent, text, height * 0.15), line.clamp(0.0, 1.0) * 0.85);
                for j in y..limit {
                    self.blend(x, j, c, (fog * 1.25).min(1.0))
                }
                limit = y
            }
        }
    }

    fn tunnel(&mut self) {
        let (w, h) = self.size();
        let (accent, dark) = (self.accent, self.dark);
        let (go, spin, bend) = (self.cycle(1.3, 64.0), self.cycle(0.05, 1.0), self.cycle(0.6, TURN));
        let (cx, cy) = (w * (0.5 + 0.17 * self.cycle(0.7, TURN).sin()), h * (0.5 + 0.15 * self.cycle(0.53, TURN).cos()));
        for y in (0..self.h).step_by(2) {
            for x in (0..self.w).step_by(2) {
                let (mut dx, mut dy) = ((x as f32 - cx) / h, (y as f32 - cy) / h);
                let first = (dx * dx + dy * dy).sqrt() + 0.01;
                dx += 0.05 * (bend + 0.5 / first).sin(); // le tube ondule au loin
                dy += 0.05 * (bend * 2.0 + 0.4 / first).cos();
                let r = (dx * dx + dy * dy).sqrt() + 0.004;
                let deep = 0.42 / r;
                let u = fraction(dy.atan2(dx) / (2.0 * PI) + spin + 0.06 * (deep * 0.6 + bend).sin()) * 18.0;
                let v = (deep + go) * 3.0;
                let (iu, iv) = (u as i32, wrap(v as i32, 192));
                let (fu, fv, tile) = (u - iu as f32, fraction(v), random(iu, iv));
                let border = smooth(0.1, 0.02, fu.min(1.0 - fu)).max(smooth(0.12, 0.02, fv.min(1.0 - fv)));
                let mut c = mix(dark, accent, 0.08 + 0.3 * tile);
                if tile > 0.9 {
                    c = self.warm * 0.8
                }
                if iv % 12 == 0 {
                    c = mix(accent, self.text, 0.5) // anneaux de lumière
                }
                self.blend2(x, y, mix(c, dark, border * 0.8), (r * 2.6 - 0.06).clamp(0.0, 0.85))
            }
        }
    }

    fn blobs(&mut self) {
        let (w, h) = self.size();
        let size = self.w.min(self.h) as f32;
        let all: [(f32, f32, f32); 8] = std::array::from_fn(|i| {
            let (k, i64) = (i as f32, i as f64);
            (
                w * (0.5 + 0.42 * (self.cycle(0.31 + i64 * 0.067, TURN) + k * 1.9).sin()),
                h * (0.5 + 0.42 * (self.cycle(0.43 + i64 * 0.053, TURN) + k * 2.7).sin()),
                size * (0.075 + 0.045 * random(i as i32, 77)),
            )
        });
        let light = unit(vector(-0.5, -0.7, 0.6));
        let shine = unit(light + vector(0.0, 0.0, 1.0));
        let chrome = self.cycle(1.1, TURN);
        for y in (0..self.h).step_by(2) {
            for x in (0..self.w).step_by(2) {
                let (mut field, mut gx, mut gy, mut tint) = (0f32, 0f32, 0f32, 0f32);
                for (i, &(bx, by, r)) in all.iter().enumerate() {
                    let (dx, dy) = (x as f32 - bx, y as f32 - by);
                    let d2 = dx * dx + dy * dy + 1.0;
                    let f = r * r / d2;
                    field += f;
                    gx += f * dx / d2;
                    gy += f * dy / d2;
                    if i % 2 == 1 {
                        tint += f
                    }
                }
                if field < 0.55 {
                    continue;
                }
                let body = mix(self.accent, self.warm, (tint / field).clamp(0.0, 1.0));
                if field < 1.0 {
                    self.blend2(x, y, body, (field - 0.55) * (field - 0.55) * 1.2); // halo
                    continue;
                }
                // Plus le champ est fort, plus la surface fait face à l'œil.
                let lift = (1.0 - 1.0 / field).max(0.0).sqrt();
                let (flat, g) = ((1.0 - lift * lift).sqrt(), (gx * gx + gy * gy).sqrt() + 1e-9);
                let n = vector(gx / g * flat, gy / g * flat, lift);
                let (diffuse, gloss) = (dot(n, light).max(0.0), dot(n, shine).max(0.0).powf(40.0));
                let bands = 0.5 + 0.5 * (n.y * 9.0 + n.x * 4.0 + chrome).sin(); // reflet de chrome
                let c = mix(self.dark, body, 0.2 + 0.65 * diffuse + 0.15 * bands) + self.text * gloss;
                self.blend2(x, y, c, 0.25 + 0.67 * smooth(1.0, 1.05, field))
            }
        }
    }

    fn triangle(&mut self, mut p: [Vector; 3], color: Color, alpha: f32) {
        p.sort_by(|s, t| s.y.total_cmp(&t.y));
        let edge = |s: Vector, t: Vector, y: f32| if t.y - s.y < 1e-4 { s.x } else { s.x + (t.x - s.x) * (y - s.y) / (t.y - s.y) };
        for y in (p[0].y.ceil() as i32).max(0)..self.h.min(p[2].y.ceil() as i32) {
            let fy = y as f32;
            let (l, r) = (edge(p[0], p[2], fy), if fy < p[1].y { edge(p[0], p[1], fy) } else { edge(p[1], p[2], fy) });
            let (l, r) = if l > r { (r, l) } else { (l, r) };
            for x in (l.ceil() as i32).max(0)..self.w.min(r.ceil() as i32) {
                self.add(x, y, color, alpha)
            }
        }
    }
    fn morph(&mut self) {
        const SHAPES: i32 = 6;
        let (w, h) = self.size();
        let phase = self.cycle(0.2, f64::from(SHAPES)); // 5 secondes par forme
        let from = phase as i32 % SHAPES;
        let (to, t) = ((from + 1) % SHAPES, smooth(0.5, 1.0, fraction(phase)));
        let (ax, ay) = (self.cycle(0.7, TURN), self.cycle(0.93, TURN));
        let (sx, kx, sy, ky) = (ax.sin(), ax.cos(), ay.sin(), ay.cos());
        let scale = w.min(h) * 1.35;
        let (ox, oy) = (w * (0.5 + 0.1 * self.cycle(0.37, TURN).sin()), h * (0.5 + 0.07 * self.cycle(0.51, TURN).sin()));
        let (mut world, mut screen) = (vec![], vec![]);
        for i in 0..=AROUND {
            for j in 0..=ACROSS {
                let (u, v) = (i as f32 / AROUND as f32, j as f32 / ACROSS as f32);
                let p = shape(from, u, v) * (1.0 - t) + shape(to, u, v) * t;
                let q = vector(p.x * ky + p.z * sy, p.y, p.z * ky - p.x * sy);
                let r = vector(q.x, q.y * kx - q.z * sx, q.y * sx + q.z * kx);
                let k = scale / (r.z + 4.4);
                world.push(r);
                screen.push(vector(ox + r.x * k, oy + r.y * k, 0.0));
            }
        }
        // Facettes translucides, l'arrière visible à travers l'avant (« glenz vectors »).
        let light = unit(vector(-0.4, -0.6, -0.7));
        for i in 0..AROUND {
            for j in 0..ACROSS {
                let a = i * (ACROSS + 1) + j;
                let (b, c) = (a + 1, a + ACROSS + 1);
                let d = c + 1;
                let n = cross(world[d] - world[a], world[c] - world[b]);
                let size = dot(n, n).sqrt();
                if size < 1e-6 {
                    continue;
                }
                let lit = dot(n, light).abs() / size;
                let alpha = 0.07 + 0.33 * lit * lit;
                let color = if (i / 2 + j / 2) % 2 == 1 { self.accent } else { self.text };
                self.triangle([screen[a], screen[b], screen[d]], color, alpha);
                self.triangle([screen[a], screen[d], screen[c]], color, alpha);
            }
        }
    }

    fn rotozoom(&mut self) {
        let angle = 1.6 * self.cycle(0.23, TURN).sin() + self.cycle(0.17, TURN);
        let zoom = 0.62 + 0.42 * self.cycle(0.61, TURN).sin();
        let (c, s) = (angle.cos() * zoom, angle.sin() * zoom);
        let (mx, my) = (128.0 * self.cycle(0.4, TURN).sin(), 128.0 * self.cycle(0.29, TURN).cos());
        let shift = self.cycle(24.0, 64.0) as i32;
        for y in (0..self.h).step_by(2) {
            let dy = (y - self.h / 2) as f32;
            let wave = 6.0 * (dy * 0.02 + angle).sin();
            for x in (0..self.w).step_by(2) {
                let dx = (x - self.w / 2) as f32;
                let (u, v) = ((dx * c - dy * s + mx + wave).floor() as i32, (dx * s + dy * c + my).floor() as i32);
                let k = ((((u ^ v) & 63) + shift) % 64 - 32).abs() as f32 / 32.0; // la texture « XOR »
                let check = (u >> 6 ^ v >> 6) & 1 != 0;
                self.blend2(x, y, mix(self.dark, if check { self.accent } else { self.warm }, 0.1 + 0.75 * k * k), 0.62)
            }
        }
    }

    fn disc(&mut self, (ox, oy): (f32, f32), r: f32, pixel: impl Fn(f32, f32, f32) -> (Color, f32)) {
        for y in ((oy - r) as i32).max(0)..self.h.min((oy + r) as i32 + 1) {
            for x in ((ox - r) as i32).max(0)..self.w.min((ox + r) as i32 + 1) {
                let (nx, ny) = ((x as f32 - ox) / r, (y as f32 - oy) / r);
                let d = nx * nx + ny * ny;
                if d < 1.0 {
                    let (c, a) = pixel(nx, ny, d);
                    self.blend(x, y, c, a)
                }
            }
        }
    }
    fn ball(&mut self) {
        let (w, h) = self.size();
        let r = w.min(h) * 0.25;
        let (back, cell) = (h * 0.82, h / 14.0);
        // Pièce quadrillée : mur, puis sol en perspective
        for y in 0..self.h {
            for x in 0..self.w {
                let (fx, fy) = (x as f32 - w / 2.0, y as f32);
                let line = if fy < back {
                    fraction(fx / cell).min(fraction((back - fy) / cell)) * cell < 1.0
                } else {
                    let depth = 1.0 + (fy - back) / (h - back) * 0.6; // le sol s'avance vers l'œil
                    fraction(fx / (cell * depth)) * cell * depth < 1.2 || fraction((1.0 - 1.0 / depth) * 13.0) < 0.12
                };
                if line {
                    self.blend(x, y, self.accent, 0.45)
                }
            }
        }
        let (side, bounce) = (self.cycle(0.27, 2.0), self.cycle(1.9, f64::from(PI)).sin().abs());
        let swing = (side - 1.0).abs();
        let (cx, cy) = (r * 1.05 + (w - 2.1 * r) * swing, h * 0.95 - r - bounce * (h * 0.93 - 2.0 * r));
        let spin = if side < 1.0 { 1.0 } else { -1.0 } * self.cycle(0.55, 1.0);
        let (st, ct) = (0.3f32.sin(), 0.3f32.cos());
        let light = unit(vector(-0.5, -0.6, 0.65));
        let shine = unit(light + vector(0.0, 0.0, 1.0));
        let (text, warm) = (self.text, self.warm);
        self.disc((cx + r * 0.35, cy + r * 0.12), r, |_, _, d| (rgb(0.0, 0.0, 0.0), ((1.0 - d) * 4.0).min(0.45))); // ombre au mur
        self.disc((cx, cy), r, |nx, ny, d| {
            let n = vector(nx, ny, (1.0 - d).sqrt());
            let q = vector(n.x * ct + n.y * st, n.y * ct - n.x * st, n.z); // axe penché
            let lon = ((q.x.atan2(q.z) / (2.0 * PI) + spin) * 16.0).floor() as i32;
            let lat = (q.y.clamp(-1.0, 1.0).acos() / PI * 8.0) as i32;
            let (lit, gloss) = (0.3 + 0.75 * dot(n, light).max(0.0), dot(n, shine).max(0.0).powf(50.0));
            let c = (if (lon + lat) & 1 != 0 { text } else { warm }) * lit + rgb(255.0, 255.0, 255.0) * (gloss * 0.7);
            (c, ((1.0 - d.sqrt()) * r).min(1.0))
        })
    }
}
