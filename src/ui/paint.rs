//! Bauhaus 3-mode Wada pigment palette (`Paper`, `Lamp`, `Night`), Jost OFL
//! typography loader, contrast math, and measured drawing primitives.

use egui::epaint::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use std::sync::Arc;

pub const FONT_REGULAR: &[u8] = include_bytes!("../../assets/emilie-text.ttf");
pub const FONT_BOLD: &[u8] = include_bytes!("../../assets/emilie-bold.ttf");

/// Three-mode Wada pigment palette persisted in plugin state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ThemeMode {
    Paper = 0,
    Lamp = 1,
    Night = 2,
}

impl ThemeMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Lamp,
            2 => Self::Night,
            _ => Self::Paper,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Paper => Self::Lamp,
            Self::Lamp => Self::Night,
            Self::Night => Self::Paper,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Paper => "Paper",
            Self::Lamp => "Lamp",
            Self::Night => "Night",
        }
    }
}

/// Bauhaus color palette following Jardim Sonoro color semantics:
/// - `blue`: movable controls, active rail fill, handles
/// - `yellow`: fill-only for chosen modes, selected scene, active toggles
/// - `red`: alive signals only (living resonance, pulse heartbeat, panic)
/// - `ink` on `ground`/`card`: >= 12:1 contrast on Paper and Night.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub mode: ThemeMode,
    pub ground: Color32,
    pub stage: Color32,
    pub card: Color32,
    pub rail: Color32,
    pub rule: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub on_yellow: Color32,
    pub on_red: Color32,
    pub blue: Color32,
    pub yellow: Color32,
    pub red: Color32,
    pub sage: Color32,
    pub veil: Color32,
}

pub const PAPER: Look = Look {
    mode: ThemeMode::Paper,
    ground: Color32::from_rgb(0xF4, 0xEF, 0xE4),
    stage: Color32::from_rgb(0xEB, 0xE4, 0xD5),
    card: Color32::from_rgb(0xFA, 0xF6, 0xEE),
    rail: Color32::from_rgb(0xDC, 0xD3, 0xC1),
    rule: Color32::from_rgb(0xC9, 0xBE, 0xA9),
    ink: Color32::from_rgb(0x16, 0x14, 0x11),
    muted: Color32::from_rgb(0x52, 0x4C, 0x43),
    on_yellow: Color32::from_rgb(0x16, 0x14, 0x11),
    on_red: Color32::from_rgb(0xFA, 0xF6, 0xEE),
    blue: Color32::from_rgb(0x24, 0x56, 0x87),
    yellow: Color32::from_rgb(0xE4, 0xB8, 0x4B),
    red: Color32::from_rgb(0xBF, 0x3D, 0x2E),
    sage: Color32::from_rgb(0x47, 0x73, 0x5E),
    veil: Color32::from_rgba_premultiplied(22, 20, 17, 130),
};

pub const LAMP: Look = Look {
    mode: ThemeMode::Lamp,
    ground: Color32::from_rgb(0x23, 0x1E, 0x18),
    stage: Color32::from_rgb(0x1B, 0x17, 0x12),
    card: Color32::from_rgb(0x2D, 0x26, 0x1E),
    rail: Color32::from_rgb(0x40, 0x36, 0x2B),
    rule: Color32::from_rgb(0x4F, 0x43, 0x36),
    ink: Color32::from_rgb(0xF3, 0xE7, 0xCC),
    muted: Color32::from_rgb(0xB9, 0xA7, 0x8B),
    on_yellow: Color32::from_rgb(0x1A, 0x16, 0x11),
    on_red: Color32::from_rgb(0xFB, 0xF4, 0xE8),
    blue: Color32::from_rgb(0x6D, 0xA2, 0xCC),
    yellow: Color32::from_rgb(0xE3, 0xB5, 0x4A),
    red: Color32::from_rgb(0xDF, 0x5A, 0x45),
    sage: Color32::from_rgb(0x7B, 0xA8, 0x8C),
    veil: Color32::from_rgba_premultiplied(12, 10, 8, 165),
};

pub const NIGHT: Look = Look {
    mode: ThemeMode::Night,
    ground: Color32::from_rgb(0x11, 0x14, 0x1A),
    stage: Color32::from_rgb(0x0B, 0x0E, 0x13),
    card: Color32::from_rgb(0x18, 0x1C, 0x24),
    rail: Color32::from_rgb(0x29, 0x30, 0x3E),
    rule: Color32::from_rgb(0x37, 0x40, 0x52),
    ink: Color32::from_rgb(0xF0, 0xF3, 0xF8),
    muted: Color32::from_rgb(0x9D, 0xA8, 0xBC),
    on_yellow: Color32::from_rgb(0x11, 0x14, 0x1A),
    on_red: Color32::from_rgb(0xF7, 0xF9, 0xFC),
    blue: Color32::from_rgb(0x70, 0xAA, 0xE6),
    yellow: Color32::from_rgb(0xE6, 0xBF, 0x56),
    red: Color32::from_rgb(0xE6, 0x5B, 0x4C),
    sage: Color32::from_rgb(0x6D, 0xB3, 0x95),
    veil: Color32::from_rgba_premultiplied(6, 8, 12, 175),
};

pub fn look(mode: ThemeMode) -> Look {
    match mode {
        ThemeMode::Paper => PAPER,
        ThemeMode::Lamp => LAMP,
        ThemeMode::Night => NIGHT,
    }
}

/// Linear mix between two colors (`t` in `0..=1`).
#[inline]
pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (f32::from(x) * (1.0 - t) + f32::from(y) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), mix(a.a(), b.a()))
}

/// Copy `c` with multiplied alpha `a` in `0..=1`.
#[inline]
pub fn alpha(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

/// WCAG 2.x relative luminance for contrast verification.
pub fn relative_luminance(c: Color32) -> f64 {
    let lin = |u: u8| {
        let s = f64::from(u) / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// Contrast ratio between two opaque colors (1.0 ..= 21.0).
pub fn contrast_ratio(a: Color32, b: Color32) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Register bundled SIL OFL Jost regular and bold fonts once per egui context.
pub fn load_letters(ctx: &egui::Context) {
    let id = egui::Id::new("emilie_fonts_loaded");
    if ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    let mut defs = FontDefinitions::default();
    defs.font_data.insert("emilie_reg".to_owned(), Arc::new(FontData::from_static(FONT_REGULAR)));
    defs.font_data.insert("emilie_bold".to_owned(), Arc::new(FontData::from_static(FONT_BOLD)));

    defs.families.entry(FontFamily::Proportional).or_default().insert(0, "emilie_reg".to_owned());
    defs.families.insert(FontFamily::Name("bold".into()), vec!["emilie_bold".to_owned(), "emilie_reg".to_owned()]);
    ctx.set_fonts(defs);
    ctx.data_mut(|d| d.insert_temp(id, true));
}

#[inline]
pub fn font(ctx: &egui::Context, size: f32, bold: bool) -> FontId {
    if bold && ctx.fonts(|f| f.families().iter().any(|fam| matches!(fam, FontFamily::Name(n) if n.as_ref() == "bold"))) {
        FontId::new(size.max(9.0), FontFamily::Name("bold".into()))
    } else {
        FontId::new(size.max(9.0), FontFamily::Proportional)
    }
}

/// Draw single-line text strictly clamped inside `safe`, never overflowing the screen.
pub fn text_clamped(p: &Painter, pos: Pos2, align: Align2, s: &str, size: f32, color: Color32, bold: bool, safe: Rect) -> Rect {
    let galley = p.layout_no_wrap(s.to_owned(), font(p.ctx(), size, bold), color);
    let sz = galley.size();
    let mut r = align.anchor_size(pos, sz);
    if r.max.x > safe.max.x {
        r = r.translate(vec2(safe.max.x - r.max.x, 0.0));
    }
    if r.min.x < safe.min.x {
        r = r.translate(vec2(safe.min.x - r.min.x, 0.0));
    }
    if r.max.y > safe.max.y {
        r = r.translate(vec2(0.0, safe.max.y - r.max.y));
    }
    if r.min.y < safe.min.y {
        r = r.translate(vec2(0.0, safe.min.y - r.min.y));
    }
    p.galley(r.min, galley, color);
    r
}

/// Draw single-line text ellipsized cleanly inside `bounds` (`max_rows: 1`, `overflow: '…'`).
pub fn text_fit(p: &Painter, bounds: Rect, align: Align2, s: &str, size: f32, color: Color32, bold: bool) -> Rect {
    let max_w = bounds.width().max(4.0);
    let mut job = LayoutJob::single_section(
        s.to_owned(),
        TextFormat {
            font_id: font(p.ctx(), size, bold),
            color,
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: max_w,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = p.layout_job(job);
    let anchor = align.pos_in_rect(&bounds);
    let mut r = align.anchor_size(anchor, galley.size());
    // Clamp strictly inside bounds
    if r.min.x < bounds.min.x {
        r = r.translate(vec2(bounds.min.x - r.min.x, 0.0));
    }
    if r.min.y < bounds.min.y {
        r = r.translate(vec2(0.0, bounds.min.y - r.min.y));
    }
    p.galley(r.min, galley, color);
    r
}

/// Measure width of a single-line string without drawing it.
pub fn measure_width(p: &Painter, s: &str, size: f32, bold: bool) -> f32 {
    p.layout_no_wrap(s.to_owned(), font(p.ctx(), size, bold), Color32::WHITE).size().x
}

// ---- Geometric Bauhaus primitives -----------------------------------------

#[inline]
pub fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

#[inline]
pub fn slab(p: &Painter, r: Rect, radius: f32, fill: Color32, stroke: Stroke) {
    p.rect(r, radius, fill, stroke, egui::StrokeKind::Inside);
}

#[inline]
pub fn disc(p: &Painter, center: Pos2, radius: f32, fill: Color32) {
    p.circle_filled(center, radius, fill);
}

#[inline]
pub fn ring(p: &Painter, center: Pos2, radius: f32, stroke: Stroke) {
    p.circle_stroke(center, radius, stroke);
}

#[inline]
pub fn line(p: &Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    p.line_segment([a, b], stroke);
}

/// Crisp geometric left (`dir < 0`) or right (`dir > 0`) chevron inside `c`.
pub fn chevron(p: &Painter, c: Pos2, r: f32, dir: f32, stroke: Stroke) {
    let dx = r * 0.48 * dir.signum();
    let dy = r * 0.85;
    let tip = pos2(c.x + dx, c.y);
    let top = pos2(c.x - dx, c.y - dy);
    let bot = pos2(c.x - dx, c.y + dy);
    p.line_segment([top, tip], stroke);
    p.line_segment([tip, bot], stroke);
}

/// Geometric Bauhaus icon for the 3 palette modes (`Paper`, `Lamp`, `Night`).
pub fn theme_glyph(p: &Painter, c: Pos2, r: f32, mode: ThemeMode, ink: Color32, accent: Color32) {
    match mode {
        ThemeMode::Paper => {
            // Crisp sun disc + 4 cardinal Bauhaus rays
            disc(p, c, r * 0.42, accent);
            ring(p, c, r * 0.42, stroke(1.2, ink));
            let s = stroke(1.2, ink);
            for i in 0..4 {
                let a = i as f32 * std::f32::consts::FRAC_PI_2;
                let (sa, ca) = a.sin_cos();
                line(p, pos2(c.x + ca * r * 0.64, c.y + sa * r * 0.64), pos2(c.x + ca * r * 0.94, c.y + sa * r * 0.94), s);
            }
        }
        ThemeMode::Lamp => {
            // Warm Bauhaus shade trapezoid + luminous amber filament dot
            let pts = vec![
                pos2(c.x - r * 0.42, c.y - r * 0.68),
                pos2(c.x + r * 0.42, c.y - r * 0.68),
                pos2(c.x + r * 0.74, c.y + r * 0.22),
                pos2(c.x - r * 0.74, c.y + r * 0.22),
            ];
            p.add(egui::Shape::convex_polygon(pts, accent, stroke(1.1, ink)));
            line(p, pos2(c.x, c.y + r * 0.22), pos2(c.x, c.y + r * 0.76), stroke(1.3, ink));
            line(p, pos2(c.x - r * 0.42, c.y + r * 0.76), pos2(c.x + r * 0.42, c.y + r * 0.76), stroke(1.3, ink));
        }
        ThemeMode::Night => {
            // Bauhaus crescent moon constructed cleanly from two arcs
            ring(p, c, r * 0.68, stroke(1.3, ink));
            disc(p, pos2(c.x - r * 0.16, c.y), r * 0.42, accent);
            disc(p, pos2(c.x + r * 0.14, c.y - r * 0.10), r * 0.36, NIGHT.card);
        }
    }
}

/// Apply base egui visuals matching the active theme.
pub fn visuals(mode: ThemeMode) -> egui::Visuals {
    let k = look(mode);
    let mut v = match mode {
        ThemeMode::Paper => egui::Visuals::light(),
        ThemeMode::Lamp | ThemeMode::Night => egui::Visuals::dark(),
    };
    v.panel_fill = k.ground;
    v.window_fill = k.card;
    v.extreme_bg_color = k.stage;
    v.override_text_color = Some(k.ink);
    v
}

#[inline]
pub fn inset_rect(r: Rect, dx: f32, dy: f32) -> Rect {
    Rect::from_min_max(pos2(r.min.x + dx, r.min.y + dy), pos2(r.max.x - dx, r.max.y - dy))
}

#[inline]
pub fn v2(x: f32, y: f32) -> Vec2 {
    vec2(x, y)
}
