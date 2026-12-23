//! Thèmes sombre et clair du studio.

use eframe::egui::*;

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

struct Colors {
    window: u32,
    base: u32,
    faint: u32,
    raised: u32,
    hover: u32,
    line: u32,
    text: u32,
    strong: u32,
    accent: u32,
    selected: u32,
}
const DARK: Colors = Colors {
    window: 0x1E2027,
    base: 0x15171C,
    faint: 0x24262E,
    raised: 0x2F333D,
    hover: 0x3A3F4C,
    line: 0x3A3E4A,
    text: 0xDADDE5,
    strong: 0xFFFFFF,
    accent: 0x2FA8C8,
    selected: 0x24505F,
};
const LIGHT: Colors = Colors {
    window: 0xEEF3F8,
    base: 0xFFFFFF,
    faint: 0xE3EBF3,
    raised: 0xD6E1EC,
    hover: 0xC5D6E6,
    line: 0xAFC1D2,
    text: 0x152B40,
    strong: 0x000000,
    accent: 0x14678B,
    selected: 0xA9D3E6,
};

pub fn accent(light: bool) -> (Color32, Color32) {
    if light { (rgb(0x126085), Color32::WHITE) } else { (rgb(DARK.accent), rgb(0x0C0E12)) }
}

pub fn apply(ctx: &Context, light: bool) {
    let c = if light { LIGHT } else { DARK };
    let mut v = if light { Visuals::light() } else { Visuals::dark() };
    v.panel_fill = rgb(c.window);
    v.window_fill = rgb(c.window);
    v.window_stroke = Stroke::new(1.0, rgb(c.accent));
    v.extreme_bg_color = rgb(c.base);
    v.faint_bg_color = rgb(c.faint);
    v.hyperlink_color = rgb(c.accent);
    v.selection.bg_fill = rgb(c.selected);
    v.selection.stroke = Stroke::new(1.0, rgb(c.accent));
    v.slider_trailing_fill = true;
    let w = &mut v.widgets;
    let line = Stroke::new(1.0, rgb(c.line));
    let text = Stroke::new(1.0, rgb(c.text));
    (w.noninteractive.bg_stroke, w.noninteractive.fg_stroke) = (line, text);
    for (s, fill, border) in [
        (&mut w.inactive, c.raised, c.line),
        (&mut w.hovered, c.hover, c.accent),
        (&mut w.active, c.selected, c.accent),
        (&mut w.open, c.hover, c.accent),
    ] {
        (s.bg_fill, s.weak_bg_fill) = (rgb(fill), rgb(fill));
        s.bg_stroke = Stroke::new(1.0, rgb(border));
        s.fg_stroke = text;
        s.expansion = 0.0
    }
    w.active.fg_stroke = Stroke::new(1.5, rgb(c.strong));
    // un seul thème : celui des réglages, pas celui du système
    ctx.set_theme(if light { Theme::Light } else { Theme::Dark });
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(7.0, 5.0);
        s.spacing.button_padding = vec2(7.0, 3.0);
        s.spacing.slider_width = 120.0;
        s.interaction.selectable_labels = false
    })
}
