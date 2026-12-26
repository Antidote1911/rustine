//! Apparence du patch : couleurs, effet, taille de la fenêtre, place des blocs, images.

use crate::Bytes;

wire_enum! {
    pub enum Effect { None, Stars, Warp, Snow, Embers, Rain, Plasma, City, Valley, Tunnel, Blobs, Morph, Rotozoom, Ball }
    pub enum ProgressStyle { Solid, Striped, Segments }
    pub enum ProgressText { None, Operation, Percent, Both }
}
pub const EFFECT_NAMES: [&str; 14] = [
    "None",
    "Stars",
    "Hyperspace",
    "Snow",
    "Embers",
    "Code rain",
    "Plasma",
    "Electronic city",
    "Vector valley",
    "Tunnel",
    "Blobs",
    "Morphing shapes",
    "Rotozoom",
    "Checkered ball",
];
pub const PRESET_NAMES: [&str; 9] = ["Neon", "Ember", "Matrix", "Pro Light", "Pro Dark", "Inferno", "Industrial", "Overdrive", "Sakura"];
/// Identifiants enregistrés dans les favoris, les catégories et les anciens projets.
pub const PRESET_IDS: [usize; PRESET_NAMES.len()] = [0, 1, 2, 3, 4, 12, 9, 10, 11];

const INFERNO_BACKGROUND: &[u8] = include_bytes!("../assets/skins/inferno.qoi");
const INFERNO_LOGO: &[u8] = include_bytes!("../assets/skins/inferno-logo.qoi");
const OVERDRIVE_BACKGROUND: &[u8] = include_bytes!("../assets/skins/overdrive.qoi");
const OVERDRIVE_LOGO: &[u8] = include_bytes!("../assets/skins/overdrive-logo.qoi");
const SAKURA_BACKGROUND: &[u8] = include_bytes!("../assets/skins/sakura.qoi");
const SAKURA_LOGO: &[u8] = include_bytes!("../assets/skins/sakura-logo.qoi");

/// Au-delà de 0xFFFFFF : couleur automatique.
pub const AUTO: u32 = 0x100_0000;

model! {
    pub struct Block {
        x: i32 = 0, "x";
        y: i32 = 0, "y";
        w: i32 = 0, "w";
        h: i32 = 0, "h";
        hidden: bool = false, "hidden";
    }
    pub struct ButtonLook {
        label: String = String::new(), "label";
        icon: String = String::new(), "icon";
        color: u32 = AUTO, "color";
        width: u32 = 0, "width";
        height: u32 = 0, "height";
        solid: bool = false, "solid";
    }
    pub struct ImageLayer {
        area: Block = Block::default(), "area";
        pixels: Bytes = Bytes::new(), "pixels";
    }
    pub struct GradientStop {
        position: u32 = 50, "position";
        color: u32 = 0, "color";
        opacity: u32 = 100, "opacity";
    }
    pub struct ButtonColors {
        hover: u32 = AUTO, "hover";
        pressed: u32 = AUTO, "pressed";
        disabled: u32 = AUTO, "disabled";
    }
    /// Barre de progression, dans le panneau du journal.
    pub struct ProgressLook {
        fill: u32 = AUTO, "fill";
        track: u32 = AUTO, "track";
        height: u32 = 8, "height";
        style: ProgressStyle = ProgressStyle::Solid, "style";
        text: ProgressText = ProgressText::Both, "text";
        top: bool = false, "top";
        hidden: bool = false, "hidden";
    }
    /// Valeurs par défaut : « Neon ».
    pub struct Skin {
        effect: Effect = Effect::Stars, "effect";
        accent: u32 = 0x35E0FF, "accent";
        top: u32 = 0x0A0B18, "top";
        bottom: u32 = 0x15102B, "bottom";
        panel: u32 = 0x0B0D1C, "panel";
        label: u32 = 0x7C83A8, "label";
        text: u32 = 0xF2F4FF, "text";
        /// Des cadres, en %.
        opacity: u32 = 80, "opacity";
        /// Barres lumineuses derrière le titre.
        bars: bool = true, "bars";
        width: u32 = 560, "width";
        height: u32 = 492, "height";
        title: Block = block(0, 0, 560, 82), "title";
        fields: Block = block(12, 92, 536, 72), "fields";
        info: Block = block(12, 164, 536, 216), "info";
        scroller: Block = block(0, 384, 560, 62), "scroller";
        buttons: Block = block(76, 458, 408, 26), "buttons";
        logo: Block = block(408, 240, 128, 128), "logo";
        /// Voir `pack_image` ; vide : aucune.
        background: Bytes = Bytes::new(), "background";
        logo_image: Bytes = Bytes::new(), "logoImage";
        /// Luminosité de l'image de fond, en %.
        light: u32 = 50, "light";
        modern: bool = false, "modern" since 2;
        radius: u32 = 0, "radius" since 3;
        shadow: u32 = 0, "shadow" since 3;
        padding: u32 = 8, "padding" since 3;
        button_gap: u32 = 8, "buttonGap" since 3;
        font_name: String = String::new(), "fontName" since 4;
        /// Masques 16 × 32, quatre bits par pixel.
        glyphs: Bytes = Bytes::new(), "glyphs" since 4;
        locks: u32 = 0, "locks" since 4;
        primary: ButtonLook = ButtonLook { solid: true, ..Default::default() }, "primary" since 4;
        restore: ButtonLook = ButtonLook::default(), "restore" since 4;
        about: ButtonLook = ButtonLook::default(), "about" since 4;
        exit: ButtonLook = ButtonLook::default(), "exit" since 4;
        copy_a: Block = hidden_copy(), "copyA" since 4;
        copy_b: Block = hidden_copy(), "copyB" since 4;
        image_a: Bytes = Bytes::new(), "imageA" since 4;
        image_b: Bytes = Bytes::new(), "imageB" since 4;
        /// Identifiants stables, du fond au premier plan. Les boutons restent au-dessus.
        order: Bytes = vec![0, 2, 3, 1, 4, 5, 6, 7], "order" since 5;
        layer_names: Vec<String> = vec![], "layerNames" since 5;
        extra_layers: Vec<ImageLayer> = vec![], "extraLayers" since 5;
        font_size: u32 = 13, "fontSize" since 5;
        font_weight: u32 = 400, "fontWeight" since 5;
        primary_states: ButtonColors = ButtonColors::default(), "primaryStates" since 5;
        restore_states: ButtonColors = ButtonColors::default(), "restoreStates" since 5;
        about_states: ButtonColors = ButtonColors::default(), "aboutStates" since 5;
        exit_states: ButtonColors = ButtonColors::default(), "exitStates" since 5;
        angle: u32 = 90, "angle" since 5;
        start_opacity: u32 = 100, "startOpacity" since 5;
        end_opacity: u32 = 100, "endOpacity" since 5;
        stops: Vec<GradientStop> = vec![], "stops" since 5;
        gradient_over_image: bool = false, "gradientOverImage" since 5;
        progress: ProgressLook = ProgressLook::default(), "progress" since 6;
    }
}

pub const fn block(x: i32, y: i32, w: i32, h: i32) -> Block {
    Block { x, y, w, h, hidden: false }
}
const fn hidden_copy() -> Block {
    Block { x: 0, y: 0, w: 32, h: 32, hidden: true }
}

/// Calques : huit blocs fixes, puis les copies graphiques. L'identifiant est aussi le bit de verrouillage.
pub type Layer = usize;
pub const TITLE: Layer = 0;
pub const SCROLLER: Layer = 1;
pub const FIELDS: Layer = 2;
pub const INFO: Layer = 3;
pub const LOGO: Layer = 4;
pub const COPY_A: Layer = 5;
pub const COPY_B: Layer = 6;
pub const BUTTONS: Layer = 7;
pub const BLOCKS: usize = 8;
pub const MAX_LAYERS: usize = 32;

pub fn decorative(l: Layer) -> bool {
    matches!(l, LOGO | COPY_A | COPY_B)
}
pub fn is_copy(l: Layer) -> bool {
    matches!(l, COPY_A | COPY_B) || (BLOCKS..MAX_LAYERS).contains(&l)
}
pub fn layer_bit(l: Layer) -> u32 {
    if l < MAX_LAYERS { 1 << l } else { 0 }
}

pub const TOP_MARGIN: i32 = 28; // boutons de la fenêtre : rien de cliquable au-dessus
pub const MIN_WIDTH: i32 = 360;
pub const MIN_HEIGHT: i32 = 300;
pub const MAX_WIDTH: i32 = 1200;
pub const MAX_HEIGHT: i32 = 900;

pub fn buttons_in_column(b: &Block) -> bool {
    b.h >= 100
}

pub fn minimum_size(layer: Layer, b: &Block) -> (i32, i32) {
    match layer {
        TITLE => (160, 60),
        FIELDS => (250, 66),
        INFO => (200, 66),
        SCROLLER => (120, 52),
        BUTTONS if buttons_in_column(b) => (72, 100),
        BUTTONS => (280, 22),
        _ => (16, 16),
    }
}

impl Skin {
    pub fn layer_count(&self) -> usize {
        BLOCKS + self.extra_layers.len()
    }
    pub fn area(&self, l: Layer) -> &Block {
        match l {
            TITLE => &self.title,
            SCROLLER => &self.scroller,
            FIELDS => &self.fields,
            INFO => &self.info,
            LOGO => &self.logo,
            COPY_A => &self.copy_a,
            COPY_B => &self.copy_b,
            BUTTONS => &self.buttons,
            _ => &self.extra_layers[l - BLOCKS].area,
        }
    }
    pub fn area_mut(&mut self, l: Layer) -> &mut Block {
        match l {
            TITLE => &mut self.title,
            SCROLLER => &mut self.scroller,
            FIELDS => &mut self.fields,
            INFO => &mut self.info,
            LOGO => &mut self.logo,
            COPY_A => &mut self.copy_a,
            COPY_B => &mut self.copy_b,
            BUTTONS => &mut self.buttons,
            _ => &mut self.extra_layers[l - BLOCKS].area,
        }
    }
    /// L'image d'une copie graphique.
    pub fn pixels(&self, l: Layer) -> &Bytes {
        match l {
            COPY_A => &self.image_a,
            COPY_B => &self.image_b,
            _ => &self.extra_layers[l - BLOCKS].pixels,
        }
    }
    pub fn pixels_mut(&mut self, l: Layer) -> &mut Bytes {
        match l {
            COPY_A => &mut self.image_a,
            COPY_B => &mut self.image_b,
            _ => &mut self.extra_layers[l - BLOCKS].pixels,
        }
    }
    pub fn locked(&self, l: Layer) -> bool {
        self.locks & layer_bit(l) != 0
    }
    /// Boutons : appliquer, restaurer, à propos, quitter.
    pub fn action(&self, i: usize) -> &ButtonLook {
        [&self.primary, &self.restore, &self.about, &self.exit][i]
    }
    pub fn action_mut(&mut self, i: usize) -> &mut ButtonLook {
        match i {
            0 => &mut self.primary,
            1 => &mut self.restore,
            2 => &mut self.about,
            _ => &mut self.exit,
        }
    }
    pub fn states(&self, i: usize) -> &ButtonColors {
        [&self.primary_states, &self.restore_states, &self.about_states, &self.exit_states][i]
    }
    pub fn states_mut(&mut self, i: usize) -> &mut ButtonColors {
        match i {
            0 => &mut self.primary_states,
            1 => &mut self.restore_states,
            2 => &mut self.about_states,
            _ => &mut self.exit_states,
        }
    }

    pub fn infer_legacy_style(&mut self) {
        self.modern = self.effect == Effect::None && !self.bars;
    }

    pub fn preset(index: usize) -> Self {
        let mut s = Self::default();
        match index {
            1 => {
                // large : colonne à gauche, informations à droite
                s.effect = Effect::Embers;
                (s.accent, s.top, s.bottom, s.panel, s.label) = (0xFF9A3D, 0x140B0A, 0x2A1014, 0x170C0C, 0xA88A7C);
                (s.width, s.height) = (720, 400);
                s.title = block(0, 0, 720, 82);
                s.fields = block(14, 100, 280, 78);
                s.buttons = block(14, 194, 280, 126);
                s.info = block(308, 94, 398, 232);
                s.scroller = block(0, 332, 720, 62);
                s.logo = block(566, 188, 128, 128);
                s.progress.style = ProgressStyle::Striped;
            }
            2 => {
                // compacte, texte défilant sous le titre
                s.effect = Effect::Rain;
                (s.accent, s.top, s.bottom, s.panel, s.label) = (0x5CF07A, 0x050B08, 0x0A1D14, 0x06110B, 0x74A085);
                s.bars = false;
                (s.width, s.height) = (440, 420);
                s.title = block(0, 0, 440, 76);
                s.scroller = block(0, 78, 440, 56);
                s.fields = block(12, 142, 416, 69);
                s.info = block(12, 214, 416, 158);
                s.buttons = block(12, 384, 416, 26);
                s.logo = block(288, 236, 128, 128);
                (s.progress.style, s.progress.height) = (ProgressStyle::Segments, 10);
            }
            3 | 4 => {
                s.modern = true;
                (s.radius, s.shadow, s.padding, s.button_gap) = (8, if index == 3 { 22 } else { 42 }, 14, 12);
                s.effect = Effect::None;
                s.bars = false;
                s.opacity = 100;
                (s.top, s.panel, s.text, s.label, s.accent) = if index == 3 {
                    (0xF1F5F9, 0xFFFFFF, 0x162338, 0x495C73, 0x1856BD)
                } else {
                    (0x101722, 0x1C2839, 0xF1F5FC, 0xAABBD0, 0x83B6FF)
                };
                s.bottom = s.top;
                (s.width, s.height) = (600, 480);
                s.title = block(8, 12, 584, 68);
                s.fields = block(24, 96, 552, 84);
                s.info = block(24, 192, 552, 176);
                s.scroller = Block { hidden: true, ..block(24, 368, 552, 52) };
                s.buttons = block(24, 420, 552, 36);
                s.logo = block(432, 224, 128, 128);
                s.progress.height = 6;
            }
            5 => {
                // Inferno : le démon à gauche, l'emblème au-dessus du titre à droite.
                s = Self::preset(4);
                s.effect = Effect::Embers;
                (s.top, s.bottom, s.panel, s.accent, s.text, s.label) = (0x170809, 0x080506, 0x241413, 0xFF6448, 0xFFEED8, 0xDBAD90);
                (s.radius, s.padding, s.button_gap, s.opacity) = (2, 12, 8, 86);
                (s.width, s.height) = (768, 512);
                s.background = INFERNO_BACKGROUND.to_vec();
                s.light = 100;
                s.logo_image = INFERNO_LOGO.to_vec();
                s.logo = block(433, 12, 210, 70);
                s.title = block(332, 82, 412, 78);
                s.fields = block(332, 172, 412, 81);
                s.info = block(332, 264, 412, 172);
                s.scroller = block(12, 436, 300, 62);
                s.buttons = block(332, 454, 412, 34);
                s.primary.color = 0xA62520;
                (s.progress.style, s.progress.fill, s.progress.height) = (ProgressStyle::Striped, 0xEF4129, 8);
            }
            6 => {
                s = Self::preset(4);
                (s.top, s.bottom, s.panel, s.accent, s.label) = (0x292D30, 0x181B1E, 0x373D42, 0xFFA452, 0xC3CBD1);
                (s.radius, s.shadow, s.button_gap) = (0, 26, 4);
                (0..4).for_each(|i| s.action_mut(i).solid = true);
            }
            7 => {
                // Overdrive : la route reste dégagée à droite.
                s.effect = Effect::None;
                s.bars = false;
                (s.top, s.bottom, s.panel, s.accent, s.text, s.label) = (0x10082D, 0x090520, 0x0C0824, 0x49EDFF, 0xFFF6FF, 0xDCBCFF);
                (s.width, s.height) = (720, 480);
                s.background = OVERDRIVE_BACKGROUND.to_vec();
                s.light = 100;
                // Atténuer les reflets sous le texte défilant et les boutons.
                s.gradient_over_image = true;
                (s.start_opacity, s.end_opacity) = (0, 74);
                s.stops.push(GradientStop { position: 72, color: s.bottom, opacity: 0 });
                s.logo_image = OVERDRIVE_LOGO.to_vec();
                s.logo = block(20, 16, 108, 66);
                s.title = block(128, 4, 336, 88);
                s.fields = block(20, 104, 444, 75);
                s.info = block(20, 188, 444, 168);
                s.scroller = block(20, 360, 444, 60);
                s.buttons = block(20, 426, 444, 30);
                (s.progress.style, s.progress.fill, s.progress.height) = (ProgressStyle::Segments, 0xFF509E, 10);
            }
            8 => {
                // Sakura : paysage en haut, journal sur toute la largeur.
                s = Self::preset(3);
                (s.top, s.bottom, s.panel, s.accent, s.text, s.label) = (0xFFF1DC, 0xF5E3CB, 0xFFFBF2, 0xAC3028, 0x233951, 0x40556A);
                (s.radius, s.shadow, s.opacity) = (6, 14, 90);
                (s.width, s.height) = (672, 504);
                s.background = SAKURA_BACKGROUND.to_vec();
                s.light = 100;
                s.logo_image = SAKURA_LOGO.to_vec();
                s.logo = block(24, 24, 64, 64);
                s.title = block(88, 20, 304, 72);
                s.fields = block(24, 112, 344, 81);
                s.scroller = Block { hidden: true, ..block(24, 194, 344, 52) };
                s.info = block(24, 248, 624, 176);
                s.buttons = block(24, 444, 624, 36);
            }
            _ => {}
        }
        s
    }

    /// Conserve les images importées si le nouveau modèle ne fournit pas les siennes.
    pub fn with_preset(&self, index: usize) -> Self {
        let mut s = Self::preset(index);
        if s.background.is_empty() && ![INFERNO_BACKGROUND, OVERDRIVE_BACKGROUND, SAKURA_BACKGROUND].contains(&self.background.as_slice()) {
            s.background = self.background.clone();
            s.light = self.light;
        }
        if s.logo_image.is_empty() && ![INFERNO_LOGO, OVERDRIVE_LOGO, SAKURA_LOGO].contains(&self.logo_image.as_slice()) {
            s.logo_image = self.logo_image.clone();
        }
        s
    }

    /// Toute valeur devient utilisable.
    pub fn normalize(&mut self) {
        for c in [&mut self.accent, &mut self.top, &mut self.bottom, &mut self.panel, &mut self.label, &mut self.text] {
            *c &= 0xFFFFFF
        }
        self.opacity = self.opacity.min(100);
        self.light = self.light.min(100);
        for i in 0..4 {
            let a = self.action_mut(i);
            (a.width, a.height, a.color) = (a.width.min(1200), a.height.min(900), a.color.min(AUTO));
        }
        self.extra_layers.truncate(MAX_LAYERS - BLOCKS);
        let count = self.layer_count();
        self.layer_names.truncate(count);
        let mut order = Bytes::new();
        for id in self.order.iter().copied().chain(0..count as u8) {
            if usize::from(id) < count && usize::from(id) != BUTTONS && !order.contains(&id) {
                order.push(id)
            }
        }
        order.push(BUTTONS as u8);
        self.order = order;
        self.font_size = self.font_size.clamp(8, 16);
        self.font_weight = self.font_weight.clamp(100, 900);
        self.angle %= 360;
        self.start_opacity = self.start_opacity.min(100);
        self.end_opacity = self.end_opacity.min(100);
        self.stops.truncate(99);
        for stop in &mut self.stops {
            stop.color &= 0xFFFFFF;
            stop.opacity = stop.opacity.min(100);
            stop.position = stop.position.clamp(1, 99);
        }
        self.stops.sort_by_key(|s| s.position);
        self.stops.dedup_by_key(|s| s.position);
        self.copy_a.hidden |= self.image_a.is_empty();
        self.copy_b.hidden |= self.image_b.is_empty();
        let bar = &mut self.progress;
        (bar.fill, bar.track, bar.height) = (bar.fill.min(AUTO), bar.track.min(AUTO), bar.height.clamp(2, 24));
        (self.radius, self.shadow) = (self.radius.min(18), self.shadow.min(100));
        (self.padding, self.button_gap) = (self.padding.clamp(4, 24), self.button_gap.min(32));
        self.width = self.width.clamp(MIN_WIDTH as u32, MAX_WIDTH as u32);
        self.height = self.height.clamp(MIN_HEIGHT as u32, MAX_HEIGHT as u32);
        (self.info.hidden, self.buttons.hidden) = (false, false); // sans eux, le patch ne sert plus
        let (w, h) = (self.width as i32, self.height as i32);
        for l in 0..count {
            let empty = l >= BLOCKS && self.pixels(l).is_empty();
            let b = self.area_mut(l);
            b.hidden |= empty;
            (b.w, b.h) = (b.w.clamp(1, w), b.h.clamp(1, h));
            let min = minimum_size(l, b);
            let top = if matches!(l, FIELDS | INFO | BUTTONS) { TOP_MARGIN } else { 0 };
            (b.w, b.h) = (b.w.clamp(min.0, w), b.h.clamp(min.1, h - top));
            (b.x, b.y) = (b.x.clamp(0, w - b.w), b.y.clamp(top, h - b.h));
        }
    }

    /// Images illisibles retirées, puis `normalize`.
    pub fn clean(&mut self) {
        self.normalize();
        for image in [&mut self.background, &mut self.logo_image, &mut self.image_a, &mut self.image_b]
            .into_iter()
            .chain(self.extra_layers.iter_mut().map(|l| &mut l.pixels))
        {
            if unpack_image(image).is_none() {
                image.clear()
            }
        }
        self.normalize();
    }

    /// Paires de blocs qui se chevauchent ; le logo peut se poser sur les autres.
    fn overlaps(&self) -> u32 {
        let (mut bits, mut bit) = (0, 1);
        for i in 0..BLOCKS {
            for j in i + 1..BLOCKS {
                let (a, b) = (self.area(i), self.area(j));
                let apart = decorative(i) || decorative(j) || a.hidden || b.hidden;
                if !apart && a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h {
                    bits |= bit
                }
                bit <<= 1;
            }
        }
        bits
    }

    fn stretched(&self, width: i32, height: i32) -> Self {
        let mut s = self.clone();
        s.normalize();
        let (w, h, bottom) = (s.width as i32, s.height as i32, s.info.y + s.info.h);
        s.width = width.clamp(MIN_WIDTH, MAX_WIDTH) as u32;
        let dw = s.width as i32 - w;
        // Les informations absorbent la hauteur.
        let dh = (height.clamp(MIN_HEIGHT, MAX_HEIGHT) - h).max(minimum_size(INFO, &s.info).1 - s.info.h);
        s.height = (h + dh).clamp(MIN_HEIGHT, MAX_HEIGHT) as u32;
        for l in s.order.clone().into_iter().map(Layer::from) {
            let locked = s.locked(l);
            let b = s.area_mut(l);
            if locked {
                let (right, low) = ((b.x + b.w) as u32, (b.y + b.h) as u32);
                (s.width, s.height) = (s.width.max(right), s.height.max(low));
                continue;
            }
            let right = w - b.x - b.w;
            if l < BLOCKS && !decorative(l) && b.w * 10 >= w * 6 {
                // pleine largeur, centré si le minimum est atteint
                b.w += dw;
                b.x -= (minimum_size(l, b).0 - b.w).max(0) / 2;
            } else if l == INFO && right <= 40 {
                b.w += dw // à droite d'une colonne
            } else if (b.x - right).abs() <= w / 10 {
                b.x += dw / 2 // centré
            } else if b.x > right {
                b.x += dw // à droite
            }
            if l == INFO {
                b.h += dh
            } else if b.y + b.h / 2 >= bottom {
                b.y += dh
            }
        }
        s.normalize();
        s
    }

    /// Les blocs suivent la fenêtre, le plus près possible de la taille voulue sans se chevaucher.
    pub fn resized(&self, width: i32, height: i32) -> Self {
        // Les images ne comptent pas dans le calcul, et sont lourdes à copier.
        let mut start = self.clone();
        start.normalize();
        let before = start.overlaps();
        let mut light = start.clone();
        for image in [&mut light.background, &mut light.logo_image, &mut light.glyphs] {
            image.clear()
        }
        for l in (COPY_A..BUTTONS).chain(BLOCKS..light.layer_count()) {
            light.pixels_mut(l).truncate(1)
        }
        let fits = |w, h| light.stretched(w, h).overlaps() & !before == 0;
        let approach = |from: i32, mut to: i32, ok: &dyn Fn(i32) -> bool| {
            while to != from && !ok(to) {
                to += if to < from { 1 } else { -1 }
            }
            to
        };
        let h = start.height as i32;
        let w = approach(start.width as i32, width.clamp(MIN_WIDTH, MAX_WIDTH), &|v| fits(v, h));
        let h = approach(h, height.clamp(MIN_HEIGHT, MAX_HEIGHT), &|v| fits(w, v));
        start.stretched(w, h)
    }
}

// ---------------------------------------------------------------- images

/// Pixels en 0xAARRGGBB, compressés sans perte au format QOI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pixels {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

const MAX_SIDE: u32 = 4096;

fn slot(c: u32) -> usize {
    let [b, g, r, a] = c.to_le_bytes().map(usize::from);
    (r * 3 + g * 5 + b * 7 + a * 11) % 64
}

pub fn pack_image(p: &Pixels) -> Bytes {
    let mut o = b"qoif".to_vec();
    o.extend_from_slice(&(p.w as u32).to_be_bytes());
    o.extend_from_slice(&(p.h as u32).to_be_bytes());
    o.extend_from_slice(&[4, 0]);
    let mut seen = [0u32; 64];
    let (mut last, mut run) = (0xFF00_0000u32, 0u8);
    for (i, &c) in p.px.iter().enumerate() {
        if c == last {
            run += 1;
            if run == 62 || i + 1 == p.px.len() {
                o.push(0xC0 | (run - 1));
                run = 0;
            }
            continue;
        }
        if run > 0 {
            o.push(0xC0 | (run - 1));
            run = 0;
        }
        let k = slot(c);
        if seen[k] == c {
            o.push(k as u8);
        } else {
            seen[k] = c;
            let [b, g, r, a] = c.to_le_bytes();
            let [lb, lg, lr, la] = last.to_le_bytes();
            let (dr, dg, db) = (r.wrapping_sub(lr) as i8, g.wrapping_sub(lg) as i8, b.wrapping_sub(lb) as i8);
            let (rg, bg) = (dr.wrapping_sub(dg), db.wrapping_sub(dg));
            let (small, medium) = (-2..2, -8..8);
            if a != la {
                o.extend_from_slice(&[0xFF, r, g, b, a]);
            } else if small.contains(&dr) && small.contains(&dg) && small.contains(&db) {
                o.push(0x40 | ((dr + 2) << 4 | (dg + 2) << 2 | (db + 2)) as u8);
            } else if (-32..32).contains(&dg) && medium.contains(&rg) && medium.contains(&bg) {
                o.extend_from_slice(&[0x80 | (dg + 32) as u8, ((rg + 8) as u8) << 4 | (bg + 8) as u8]);
            } else {
                o.extend_from_slice(&[0xFE, r, g, b]);
            }
        }
        last = c;
    }
    o.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    o
}

pub fn unpack_image(d: &[u8]) -> Option<Pixels> {
    if d.len() < 22 || !d.starts_with(b"qoif") {
        return None;
    }
    let w = u32::from_be_bytes(d[4..8].try_into().unwrap());
    let h = u32::from_be_bytes(d[8..12].try_into().unwrap());
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return None;
    }
    let count = (w * h) as usize;
    let mut px = Vec::with_capacity(count);
    let mut seen = [0u32; 64];
    let mut c = 0xFF00_0000u32;
    let mut data = d[14..].iter().copied();
    while px.len() < count {
        let t = data.next()?;
        let mut next = || data.next().unwrap_or(0);
        let mut run = 1;
        let [mut b, mut g, mut r, mut a] = c.to_le_bytes();
        match t {
            0xFE | 0xFF => {
                (r, g, b) = (next(), next(), next());
                if t == 0xFF {
                    a = next()
                }
            }
            0x00..=0x3F => [b, g, r, a] = seen[usize::from(t)].to_le_bytes(),
            0xC0.. => run = usize::from(t & 63) + 1,
            _ => {
                let (dr, dg, db) = if t >> 6 == 1 {
                    ((t >> 4 & 3).wrapping_sub(2), (t >> 2 & 3).wrapping_sub(2), (t & 3).wrapping_sub(2))
                } else {
                    let n = next();
                    let dg = (t & 63).wrapping_sub(32);
                    (dg.wrapping_add(n >> 4).wrapping_sub(8), dg, dg.wrapping_add(n & 15).wrapping_sub(8))
                };
                (r, g, b) = (r.wrapping_add(dr), g.wrapping_add(dg), b.wrapping_add(db));
            }
        }
        c = u32::from_le_bytes([b, g, r, a]);
        seen[slot(c)] = c;
        px.resize((px.len() + run).min(count), c);
    }
    Some(Pixels { w: w as i32, h: h as i32, px })
}

/// Moyenne en réduction, interpolation en agrandissement ; couleurs pondérées par leur opacité.
pub fn scaled(p: &Pixels, w: i32, h: i32) -> Pixels {
    let mut o = Pixels { w, h, px: vec![] };
    if p.w <= 0 || p.h <= 0 || w <= 0 || h <= 0 {
        return o;
    }
    let parts = |from: i32, to: i32| -> Vec<Vec<(usize, f32)>> {
        let step = f64::from(from) / f64::from(to);
        (0..to)
            .map(|i| {
                let i = f64::from(i);
                if step <= 1.0 {
                    let c = ((i + 0.5) * step - 0.5).clamp(0.0, f64::from(from) - 1.0);
                    let a = c as usize;
                    let f = (c - a as f64) as f32;
                    let mut l = vec![(a, 1.0 - f)];
                    if f > 0.0 {
                        l.push(((a + 1).min(from as usize - 1), f))
                    }
                    l
                } else {
                    ((i * step) as i32..from)
                        .take_while(|&k| f64::from(k) < (i + 1.0) * step)
                        .map(|k| {
                            let k64 = f64::from(k);
                            (k as usize, (((k64 + 1.0).min((i + 1.0) * step) - k64.max(i * step)) / step) as f32)
                        })
                        .collect()
                }
            })
            .collect()
    };
    let (xs, ys) = (parts(p.w, w), parts(p.h, h));
    o.px.reserve((w * h) as usize);
    for ly in &ys {
        for lx in &xs {
            let (mut a, mut r, mut g, mut b) = (0f32, 0f32, 0f32, 0f32);
            for &(y, wy) in ly {
                for &(x, wx) in lx {
                    let c = p.px[y * p.w as usize + x];
                    let k = wx * wy * (c >> 24) as f32;
                    a += k;
                    r += k * (c >> 16 & 255) as f32;
                    g += k * (c >> 8 & 255) as f32;
                    b += k * (c & 255) as f32;
                }
            }
            let u = |v: f32| (if a > 0.0 { v / a + 0.5 } else { 0.0 }).clamp(0.0, 255.0) as u32;
            o.px.push(((a + 0.5).clamp(0.0, 255.0) as u32) << 24 | u(r) << 16 | u(g) << 8 | u(b));
        }
    }
    o
}
