//! Top header bar (EMILIE geometric wordmark, preset selector, 3-mode theme
//! switcher, fixed-proportion Panic pill) and categorized Preset Browser overlay.
//!
//! Strictly obeys `jardimsonoro/references/responsive-gui.md` §5:
//! Overlay widgets are registered in exact z-order:
//!   1. Backdrop `veil` (`Sense::click_and_drag`, swallows background clicks/drags)
//!   2. Centered `card` (`Sense::click_and_drag`, swallows gaps between buttons)
//!   3. Category buttons, preset rows, and Close button LAST so they win every click!

use crate::params::{EmilieParams, IDS, KEYS};
use crate::presets::{self, Preset};
use crate::ui::paint::{Look, ThemeMode, alpha, blend, chevron, disc, line, measure_width, slab, stroke, text_fit, theme_glyph};
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};
use truce::prelude::Params;
use truce_core::editor::PluginContext;

const CATEGORIES: [&str; 4] = ["Chambers", "Textures", "Reactive", "Autonomous"];

#[derive(Default)]
pub struct LibraryState {
    pub current: usize,
    pub open: bool,
    pub category: usize,
    pub last_preset_rects: Vec<(usize, Rect)>,
    pub last_close_rect: Option<Rect>,
}

impl LibraryState {
    /// Load factory preset `idx` into parameters (via host automation), update
    /// the lock-free 4-scene bank, and trigger Panic so tails discharge cleanly.
    pub fn load_preset(&mut self, idx: usize, ctx: &PluginContext<EmilieParams>) {
        let lib = presets::library();
        if lib.is_empty() {
            return;
        }
        let idx = idx % lib.len();
        let preset = &lib[idx];
        apply_preset(preset, ctx);
        self.current = idx;
        if let Some(cat) = CATEGORIES.iter().position(|&c| c == preset.category) {
            self.category = cat;
        }
    }

    pub fn step(&mut self, delta: isize, ctx: &PluginContext<EmilieParams>) {
        let len = presets::library().len();
        if len == 0 {
            return;
        }
        let next = (self.current as isize + delta).rem_euclid(len as isize) as usize;
        self.load_preset(next, ctx);
    }

    pub fn current_name(&self) -> &str {
        presets::library().get(self.current).map_or("EMILIE", |p| p.name.as_str())
    }
}

pub fn apply_preset(preset: &Preset, ctx: &PluginContext<EmilieParams>) {
    let params = ctx.params();
    for (k, v) in &preset.values {
        if let Some(pos) = KEYS.iter().position(|&key| key == k) {
            let pid: u32 = IDS[pos].into();
            params.set_plain(pid, *v);
            if let Some(norm) = params.get_normalized(pid) {
                ctx.automate(pid, norm);
            }
        }
    }
    params.ui.store_scenes(&preset.scenes);
    // Reset voices & tails cleanly on preset switch (`plugins.md` line 130)
    params.ui.trigger_panic();
}

/// Paint the top Bauhaus header bar and handle theme/preset/panic clicks.
pub fn draw_header(
    ui: &mut Ui,
    rect: Rect,
    lib: &mut LibraryState,
    peak: f32,
    k: &Look,
    ctx: &PluginContext<EmilieParams>,
) {
    let p = &ui.painter().clone();
    slab(p, rect, 7.0, k.card, stroke(1.0, k.rule));

    let h = rect.height();
    let compact = rect.width() < 460.0 || h < 34.0;
    let pad_x = if compact { 7.0 } else { 12.0 };
    let cy = rect.center().y;

    // 1. Left: Geometric EMILIE wordmark + living resonance dot
    let title_sz = if compact { 14.0 } else { 17.5 };
    let dot_r = if compact { 3.2 } else { 4.0 };
    let dot_c = pos2(rect.min.x + pad_x + dot_r, cy);
    let alive_a = (0.30 + peak * 1.4).clamp(0.30, 1.0);
    disc(p, dot_c, dot_r, alpha(k.red, alive_a));

    let word_x = dot_c.x + dot_r + if compact { 6.0 } else { 8.0 };
    let word_w = measure_width(p, "EMILIE", title_sz, true) + 4.0;
    let word_r = Rect::from_min_max(pos2(word_x, rect.min.y), pos2(word_x + word_w, rect.max.y));
    text_fit(p, word_r, Align2::LEFT_CENTER, "EMILIE", title_sz, k.ink, true);

    let mut left_edge = word_r.max.x + if compact { 6.0 } else { 10.0 };
    if rect.width() >= 760.0 {
        let sub_w = measure_width(p, "JARDIM SONORO", 10.0, false) + 6.0;
        let sub_r = Rect::from_min_max(pos2(left_edge, rect.min.y + 1.0), pos2(left_edge + sub_w, rect.max.y));
        text_fit(p, sub_r, Align2::LEFT_CENTER, "JARDIM SONORO", 10.0, alpha(k.muted, 0.8), false);
        left_edge = sub_r.max.x + 12.0;
    }

    // 2. Right: Fixed-proportion Panic pill + 3-mode Theme button
    let btn_h = (h - 10.0).clamp(20.0, 28.0);
    let panic_w = if rect.width() < 370.0 { 44.0 } else { 58.0 };
    let panic_r = Rect::from_min_max(
        pos2(rect.max.x - pad_x - panic_w, cy - btn_h * 0.5),
        pos2(rect.max.x - pad_x, cy + btn_h * 0.5),
    );
    let panic_resp = ui.interact(panic_r, ui.make_persistent_id("emilie_panic_btn"), Sense::click());
    if panic_resp.clicked() {
        ctx.params().ui.trigger_panic();
    }
    let panic_fill = if panic_resp.is_pointer_button_down_on() {
        k.red
    } else if panic_resp.hovered() {
        alpha(k.red, 0.22)
    } else {
        k.ground
    };
    let panic_text_col = if panic_resp.is_pointer_button_down_on() { k.on_red } else { k.red };
    slab(p, panic_r, 5.0, panic_fill, stroke(1.0, alpha(k.red, 0.72)));
    text_fit(
        p,
        panic_r.shrink2(vec2(3.0, 0.0)),
        Align2::CENTER_CENTER,
        if panic_w < 50.0 { "Stop" } else { "Panic" },
        if compact { 10.0 } else { 11.0 },
        panic_text_col,
        true,
    );

    let theme_gap = if compact { 5.0 } else { 8.0 };
    let show_theme_name = rect.width() >= 640.0;
    let theme_w = if show_theme_name { 68.0 } else { btn_h.max(24.0) };
    let theme_r = Rect::from_min_max(
        pos2(panic_r.min.x - theme_gap - theme_w, cy - btn_h * 0.5),
        pos2(panic_r.min.x - theme_gap, cy + btn_h * 0.5),
    );
    let theme_resp = ui.interact(theme_r, ui.make_persistent_id("emilie_theme_btn"), Sense::click());
    if theme_resp.clicked() {
        let next = k.mode.next();
        ctx.params().ui.set_theme_mode(next as u8);
    }
    let theme_fill = if theme_resp.hovered() { blend(k.rail, k.card, 0.45) } else { k.ground };
    slab(p, theme_r, 5.0, theme_fill, stroke(1.0, k.rule));
    let glyph_r = (btn_h * 0.30).clamp(5.0, 7.2);
    if show_theme_name {
        let gc = pos2(theme_r.min.x + 13.0, cy);
        theme_glyph(p, gc, glyph_r, k.mode, k.ink, k.yellow);
        let lr = Rect::from_min_max(pos2(gc.x + glyph_r + 4.0, theme_r.min.y), pos2(theme_r.max.x - 4.0, theme_r.max.y));
        text_fit(p, lr, Align2::LEFT_CENTER, k.mode.name(), 10.5, k.ink, false);
    } else {
        theme_glyph(p, theme_r.center(), glyph_r, k.mode, k.ink, k.yellow);
    }

    // 3. Center: [<] [Preset Pill] [>] constrained strictly between left_edge and theme_r
    let right_edge = theme_r.min.x - theme_gap;
    let avail = (right_edge - left_edge).max(60.0);
    let max_bar_w = avail.min(if compact { avail } else { 320.0 });
    let bar_x0 = if avail > max_bar_w {
        (left_edge + right_edge - max_bar_w) * 0.5
    } else {
        left_edge
    };
    let bar_r = Rect::from_min_max(pos2(bar_x0, cy - btn_h * 0.5), pos2(bar_x0 + max_bar_w, cy + btn_h * 0.5));

    let show_arrows = bar_r.width() >= 110.0;
    let arrow_w = if show_arrows { btn_h.min(24.0) } else { 0.0 };

    if show_arrows {
        let prev_r = Rect::from_min_max(bar_r.min, pos2(bar_r.min.x + arrow_w, bar_r.max.y));
        let next_r = Rect::from_min_max(pos2(bar_r.max.x - arrow_w, bar_r.min.y), bar_r.max);
        let prev_resp = ui.interact(prev_r, ui.make_persistent_id("emilie_preset_prev"), Sense::click());
        let next_resp = ui.interact(next_r, ui.make_persistent_id("emilie_preset_next"), Sense::click());
        if prev_resp.clicked() {
            lib.step(-1, ctx);
        }
        if next_resp.clicked() {
            lib.step(1, ctx);
        }
        let pill_r = Rect::from_min_max(pos2(prev_r.max.x + 2.0, bar_r.min.y), pos2(next_r.min.x - 2.0, bar_r.max.y));
        draw_preset_pill(ui, pill_r, lib, k);

        slab(
            p,
            prev_r,
            5.0,
            if prev_resp.hovered() { blend(k.rail, k.card, 0.45) } else { k.ground },
            stroke(1.0, k.rule),
        );
        slab(
            p,
            next_r,
            5.0,
            if next_resp.hovered() { blend(k.rail, k.card, 0.45) } else { k.ground },
            stroke(1.0, k.rule),
        );
        chevron(p, prev_r.center(), 4.2, -1.0, stroke(1.4, k.ink));
        chevron(p, next_r.center(), 4.2, 1.0, stroke(1.4, k.ink));
    } else {
        draw_preset_pill(ui, bar_r, lib, k);
    }
}

fn draw_preset_pill(ui: &mut Ui, r: Rect, lib: &mut LibraryState, k: &Look) {
    let resp = ui.interact(r, ui.make_persistent_id("emilie_preset_pill"), Sense::click());
    if resp.clicked() {
        lib.open = !lib.open;
    }
    let p = ui.painter();
    let fill = if lib.open {
        k.yellow
    } else if resp.hovered() {
        blend(k.rail, k.card, 0.45)
    } else {
        k.ground
    };
    let col = if lib.open { k.on_yellow } else { k.ink };
    slab(p, r, 5.0, fill, stroke(1.0, if lib.open { k.yellow } else { k.rule }));
    let fsz = if r.height() < 24.0 || r.width() < 120.0 { 10.5 } else { 11.5 };
    text_fit(p, r.shrink2(vec2(6.0, 0.0)), Align2::CENTER_CENTER, lib.current_name(), fsz, col, lib.open);
}

/// Categorized Preset Browser Overlay (`responsive-gui.md` §5 widget order!).
pub fn draw_drawer(
    ui: &mut Ui,
    full: Rect,
    safe: Rect,
    lib: &mut LibraryState,
    k: &Look,
    ctx: &PluginContext<EmilieParams>,
) {
    if !lib.open {
        lib.last_preset_rects.clear();
        lib.last_close_rect = None;
        return;
    }

    // 1. FIRST register the full backdrop veil so background sliders never steal drag
    //    AND later-registered card/button widgets win clicks above it!
    let veil_resp = ui.interact(full, ui.make_persistent_id("emilie_drawer_veil"), Sense::click_and_drag());
    ui.painter().rect_filled(full, 0.0, k.veil);

    // Compute centered card inside safe area
    let cw = (safe.width() * 0.88).clamp(270.0, 560.0).min(safe.width() - 8.0);
    let ch = (safe.height() * 0.84).clamp(240.0, 440.0).min(safe.height() - 8.0);
    let card = Rect::from_center_size(safe.center(), vec2(cw, ch));

    // 2. SECOND register the card container to swallow clicks between buttons
    let _card_resp = ui.interact(card, ui.make_persistent_id("emilie_drawer_card"), Sense::click_and_drag());
    slab(ui.painter(), card, 10.0, k.card, stroke(1.2, k.rule));

    let pad = if cw < 330.0 { 10.0 } else { 14.0 };
    let inner = Rect::from_min_max(pos2(card.min.x + pad, card.min.y + pad), pos2(card.max.x - pad, card.max.y - pad));

    // Header row: "PRESETS" + Close button
    let hdr_h = 26.0;
    let hdr_r = Rect::from_min_max(inner.min, pos2(inner.max.x - 30.0, inner.min.y + hdr_h));
    text_fit(ui.painter(), hdr_r, Align2::LEFT_CENTER, "FACTORY PRESETS", 12.5, k.ink, true);

    let close_r = Rect::from_min_max(pos2(inner.max.x - 26.0, inner.min.y), pos2(inner.max.x, inner.min.y + 24.0));
    lib.last_close_rect = Some(close_r);

    // Category tabs
    let cat_y0 = inner.min.y + hdr_h + 6.0;
    let cat_h = 24.0;
    let cat_gap = 5.0;
    let cat_w = (inner.width() - cat_gap * 3.0) / 4.0;

    // 3. LAST register all interactive buttons (close, categories, preset rows)
    let close_resp = ui.interact(close_r, ui.make_persistent_id("emilie_drawer_close"), Sense::click());
    slab(
        ui.painter(),
        close_r,
        5.0,
        if close_resp.hovered() { blend(k.rail, k.card, 0.4) } else { k.ground },
        stroke(1.0, k.rule),
    );
    text_fit(ui.painter(), close_r, Align2::CENTER_CENTER, "×", 14.0, k.ink, true);

    let mut close_now = close_resp.clicked() || veil_resp.clicked();

    for (ci, &cat_name) in CATEGORIES.iter().enumerate() {
        let cr = Rect::from_min_max(pos2(inner.min.x + ci as f32 * (cat_w + cat_gap), cat_y0), pos2(inner.min.x + ci as f32 * (cat_w + cat_gap) + cat_w, cat_y0 + cat_h));
        let resp = ui.interact(cr, ui.make_persistent_id(("emilie_cat", ci)), Sense::click());
        if resp.clicked() {
            lib.category = ci;
        }
        let chosen = ci == lib.category;
        slab(
            ui.painter(),
            cr,
            5.0,
            if chosen { k.yellow } else if resp.hovered() { blend(k.rail, k.card, 0.4) } else { k.ground },
            stroke(1.0, if chosen { k.yellow } else { k.rule }),
        );
        let fsz = if cat_w < 72.0 { 9.5 } else { 11.0 };
        text_fit(
            ui.painter(),
            cr.shrink2(vec2(3.0, 0.0)),
            Align2::CENTER_CENTER,
            cat_name,
            fsz,
            if chosen { k.on_yellow } else { k.ink },
            chosen,
        );
    }

    let list_y0 = cat_y0 + cat_h + 10.0;
    line(ui.painter(), pos2(inner.min.x, list_y0 - 5.0), pos2(inner.max.x, list_y0 - 5.0), stroke(0.8, k.rule));

    let chosen_cat = CATEGORIES[lib.category.min(CATEGORIES.len() - 1)];
    let matching: Vec<(usize, &Preset)> = presets::library()
        .iter()
        .enumerate()
        .filter(|(_, p)| p.category == chosen_cat)
        .collect();

    let count = matching.len().max(1);
    let row_gap = 6.0;
    let avail_h = (inner.max.y - list_y0).max(60.0);
    let row_h = ((avail_h - row_gap * (count.saturating_sub(1)) as f32) / count as f32).clamp(38.0, 88.0);

    lib.last_preset_rects.clear();
    let mut picked: Option<usize> = None;

    for (row_i, (global_idx, preset)) in matching.iter().enumerate() {
        let ry0 = list_y0 + row_i as f32 * (row_h + row_gap);
        let ry1 = (ry0 + row_h).min(inner.max.y);
        let rr = Rect::from_min_max(pos2(inner.min.x, ry0), pos2(inner.max.x, ry1));
        lib.last_preset_rects.push((*global_idx, rr));

        let resp = ui.interact(rr, ui.make_persistent_id(("emilie_preset_row", *global_idx)), Sense::click());
        if resp.clicked() {
            picked = Some(*global_idx);
        }

        let selected = *global_idx == lib.current;
        let fill = if selected {
            k.yellow
        } else if resp.hovered() {
            blend(k.rail, k.card, 0.4)
        } else {
            k.ground
        };
        let border = if selected { k.yellow } else { k.rule };
        slab(ui.painter(), rr, 6.0, fill, stroke(1.0, border));

        let title_col = if selected { k.on_yellow } else { k.ink };
        let desc_col = if selected { alpha(k.on_yellow, 0.80) } else { k.muted };
        let pad_r = rr.shrink2(vec2(10.0, 5.0));
        let title_r = Rect::from_min_max(pad_r.min, pos2(pad_r.max.x, pad_r.min.y + pad_r.height() * 0.46));
        let desc_r = Rect::from_min_max(pos2(pad_r.min.x, title_r.max.y), pad_r.max);

        text_fit(ui.painter(), title_r, Align2::LEFT_CENTER, &preset.name, 12.5, title_col, true);
        if desc_r.height() >= 11.0 {
            text_fit(ui.painter(), desc_r, Align2::LEFT_CENTER, &preset.comment, 10.5, desc_col, false);
        }
    }

    if let Some(idx) = picked {
        lib.load_preset(idx, ctx);
        close_now = true;
    }
    if close_now {
        lib.open = false;
    }
}

/// Helper to read theme mode with test-only env override (`EMILIE_THEME`).
pub fn resolve_theme(ui_shared_theme: u8) -> ThemeMode {
    if let Ok(v) = std::env::var("EMILIE_THEME") {
        match v.to_ascii_lowercase().as_str() {
            "paper" | "0" => return ThemeMode::Paper,
            "lamp" | "1" => return ThemeMode::Lamp,
            "night" | "2" => return ThemeMode::Night,
            _ => {}
        }
    }
    ThemeMode::from_u8(ui_shared_theme)
}
