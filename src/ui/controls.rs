//! Bauhaus parameter controls: `slide`, `lean` (bipolar), `switch`, and `words`
//! (multi-position pill selector with BOTH click and vertical step-drag).
//!
//! Conventions (`jardimsonoro/references/plugins.md`):
//! - Blue (`k.blue`) = movable active value / handle
//! - Yellow (`k.yellow`) = fill-only for chosen mode / engaged toggle
//! - Red (`k.red`) = alive signal indicator only
//! - Shift = 6× fine-tune; double-click = factory default
//! - `asleep` dims inactive dependent parameters while keeping them editable

use crate::params::{EmilieParams, EmilieParamsParamId as P, IDS};
use crate::ui::paint::{Look, alpha, blend, disc, line, slab, stroke, text_fit};
use egui::{Align2, Pos2, Rect, Sense, Stroke, Ui, pos2};
use std::sync::OnceLock;
use truce::prelude::Params;
use truce_core::editor::PluginContext;

/// Cached factory default normalized values indexed by `IDS`.
fn default_norm(id: P) -> f64 {
    static DEFAULTS: OnceLock<[f64; IDS.len()]> = OnceLock::new();
    let arr = DEFAULTS.get_or_init(|| {
        let fresh = EmilieParams::new();
        std::array::from_fn(|i| fresh.get_normalized(IDS[i].into()).unwrap_or(0.0))
    });
    let idx = IDS.iter().position(|&p| p == id).unwrap_or(0);
    arr[idx]
}

/// Visual style for continuous sliders.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SliderKind {
    /// Standard 0..1 unipolar fill from left edge.
    Slide,
    /// Center-zero bipolar fill extending from `anchor` (e.g. 0.5 for Pitch/DejaVu, 2/3 for Output).
    Lean(u16), // anchor in thousandths (0..=1000)
    /// Reverse-marker slider (Size: vertical hairline at 0.30 showing reverse threshold).
    ReverseMark(u16),
}

/// Render a split-rail Bauhaus slider (`Slide`, `Lean`, or `ReverseMark`).
/// Returns `true` if the user modified the parameter on this frame.
pub fn slider(
    ui: &mut Ui,
    rect: Rect,
    id: P,
    label: &str,
    kind: SliderKind,
    asleep: bool,
    k: &Look,
    ctx: &PluginContext<EmilieParams>,
) -> bool {
    let pid: u32 = id.into();
    let mut norm = ctx.params().get_normalized(pid).unwrap_or(0.0) as f32;
    let val_text = ctx.format_param(pid);
    let egui_id = ui.make_persistent_id(("emilie_sl", pid));
    let resp = ui.interact(rect, egui_id, Sense::click_and_drag());

    let mut changed = false;
    if resp.double_clicked() {
        let def = default_norm(id);
        ctx.automate(pid, def);
        norm = def as f32;
        changed = true;
    } else if resp.drag_started() {
        ctx.begin_edit(pid);
    }

    if resp.dragged() {
        let shift = ui.input(|i| i.modifiers.shift);
        let sens = if shift { 6.0 } else { 1.0 };
        let rail_w = (rect.width() - 8.0).max(40.0);
        // Support primarily horizontal drag along the rail, plus subtle vertical drag for touch comfort
        let delta = resp.drag_delta();
        let d = (delta.x - delta.y * 0.45) / (rail_w * sens);
        let next = (norm + d).clamp(0.0, 1.0);
        if (next - norm).abs() > 1e-5 {
            norm = next;
            ctx.set_param(pid, f64::from(norm));
            changed = true;
        }
    } else if resp.clicked() && !resp.double_clicked() {
        // Direct click on the rail jumps cleanly to the clicked position
        if let Some(pos) = resp.interact_pointer_pos() {
            let x0 = rect.min.x + 4.0;
            let x1 = (rect.max.x - 4.0).max(x0 + 4.0);
            if pos.y >= rect.center().y - 4.0 {
                let next = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                ctx.automate(pid, f64::from(next));
                norm = next;
                changed = true;
            }
        }
    }

    if resp.drag_stopped() {
        ctx.end_edit(pid);
    }

    // ---- Draw Bauhaus label row + split rounded rail ----------------------
    let p = ui.painter();
    let h = rect.height();
    let tight = h < 26.0;
    let font_sz: f32 = if tight { 10.0 } else if h < 34.0 { 11.0 } else { 12.0 };
    let val_sz = (font_sz - 0.5).max(9.5);

    let dim: f32 = if asleep { 0.45 } else { 1.0 };
    let active = resp.hovered() || resp.dragged();
    let label_col = if asleep {
        blend(k.muted, k.card, 0.42)
    } else if active {
        k.ink
    } else {
        k.muted
    };
    let val_col = if asleep { blend(k.muted, k.card, 0.45) } else { k.ink };
    let fill_col = if asleep {
        alpha(k.blue, 0.35)
    } else if active {
        blend(k.blue, k.ink, 0.12)
    } else {
        k.blue
    };

    // Label row sits cleanly in the top half, rail in the bottom half
    let text_h = (h * 0.54).clamp(11.0, 18.0);
    let split_x = rect.min.x + rect.width() * 0.54;
    let left_box = Rect::from_min_max(rect.min, pos2(split_x, rect.min.y + text_h));
    let right_box = Rect::from_min_max(pos2(split_x, rect.min.y), pos2(rect.max.x, rect.min.y + text_h));

    text_fit(p, left_box, Align2::LEFT_CENTER, label, font_sz, label_col, active && !asleep);
    text_fit(p, right_box, Align2::RIGHT_CENTER, &val_text, val_sz, val_col, false);

    // Rail geometry
    let rail_h = if tight { 4.5 } else { 5.5 };
    let rail_y = (rect.min.y + text_h + (h - text_h) * 0.52).min(rect.max.y - rail_h * 0.5 - 2.0);
    let rx0 = rect.min.x + 4.0;
    let rx1 = (rect.max.x - 4.0).max(rx0 + 4.0);
    let rail_rect = Rect::from_min_max(pos2(rx0, rail_y - rail_h * 0.5), pos2(rx1, rail_y + rail_h * 0.5));
    let r_round = rail_h * 0.5;
    slab(p, rail_rect, r_round, alpha(k.rail, dim.max(0.55)), Stroke::NONE);

    let tx = rx0 + (rx1 - rx0) * norm;

    match kind {
        SliderKind::Slide => {
            if tx > rx0 + 1.0 {
                let fill_r = Rect::from_min_max(pos2(rx0, rail_rect.min.y), pos2(tx, rail_rect.max.y));
                slab(p, fill_r, r_round, fill_col, Stroke::NONE);
            }
        }
        SliderKind::Lean(anchor_milli) => {
            let anchor = f32::from(anchor_milli) * 0.001;
            let ax = rx0 + (rx1 - rx0) * anchor;
            let f0 = ax.min(tx);
            let f1 = ax.max(tx);
            if f1 - f0 > 1.0 {
                let fill_r = Rect::from_min_max(pos2(f0, rail_rect.min.y), pos2(f1, rail_rect.max.y));
                slab(p, fill_r, r_round, fill_col, Stroke::NONE);
            }
            // Crisp center-zero reference tick
            line(p, pos2(ax, rail_y - rail_h * 1.05), pos2(ax, rail_y + rail_h * 1.05), stroke(1.2, alpha(k.muted, 0.75)));
        }
        SliderKind::ReverseMark(mark_milli) => {
            let mx = rx0 + (rx1 - rx0) * (f32::from(mark_milli) * 0.001);
            let fill_r = Rect::from_min_max(pos2(rx0, rail_rect.min.y), pos2(tx, rail_rect.max.y));
            let col = if norm < f32::from(mark_milli) * 0.001 && !asleep { k.sage } else { fill_col };
            if tx > rx0 + 1.0 {
                slab(p, fill_r, r_round, col, Stroke::NONE);
            }
            line(p, pos2(mx, rail_y - rail_h * 0.95), pos2(mx, rail_y + rail_h * 0.95), stroke(1.2, alpha(k.muted, 0.7)));
        }
    }

    // Crisp Bauhaus circular thumb
    let thumb_r = if active { rail_h * 1.05 } else { rail_h * 0.85 };
    disc(p, pos2(tx, rail_y), thumb_r + 1.2, k.card);
    disc(p, pos2(tx, rail_y), thumb_r, fill_col);

    changed
}

/// Bauhaus boolean toggle switch (`Freeze`).
/// Filled yellow (`k.yellow`) with dark ink + alive vermilion dot when active.
pub fn switch(
    ui: &mut Ui,
    rect: Rect,
    id: P,
    label: &str,
    k: &Look,
    ctx: &PluginContext<EmilieParams>,
) -> bool {
    let pid: u32 = id.into();
    let mut on = ctx.params().get_plain(pid).unwrap_or(0.0) >= 0.5;
    let egui_id = ui.make_persistent_id(("emilie_sw", pid));
    let resp = ui.interact(rect, egui_id, Sense::click());

    let mut changed = false;
    if resp.clicked() {
        on = !on;
        ctx.automate(pid, if on { 1.0 } else { 0.0 });
        changed = true;
    }

    let p = ui.painter();
    let tight = rect.height() < 26.0;
    let font_sz = if tight { 10.0 } else { 11.5 };

    let pill_h = (rect.height() - 4.0).clamp(16.0, 26.0);
    let pill = Rect::from_min_max(
        pos2(rect.min.x, rect.center().y - pill_h * 0.5),
        pos2(rect.max.x, rect.center().y + pill_h * 0.5),
    );

    let fill = if on {
        k.yellow
    } else if resp.hovered() {
        blend(k.rail, k.card, 0.45)
    } else {
        alpha(k.rail, 0.65)
    };
    let border = if on { k.yellow } else { k.rule };
    let text_col = if on { k.on_yellow } else { k.ink };

    slab(p, pill, pill_h * 0.35, fill, stroke(1.0, border));

    // Left alive indicator dot
    let dot_r = if tight { 3.0 } else { 3.6 };
    let dot_c = pos2(pill.min.x + 11.0, pill.center().y);
    disc(p, dot_c, dot_r, if on { k.red } else { alpha(k.muted, 0.4) });

    let lbl_rect = Rect::from_min_max(pos2(dot_c.x + 8.0, pill.min.y), pos2(pill.max.x - 6.0, pill.max.y));
    let status = if on { format!("{label} · ON") } else { label.to_owned() };
    text_fit(p, lbl_rect, Align2::LEFT_CENTER, &status, font_sz, text_col, on);

    changed
}

/// Multi-position Bauhaus segmented pill selector (`Media`, `Body`, `Seed`, `Curve`).
/// Supports BOTH direct click on any segment AND vertical drag stepping
/// (one detent per ~18 pt, obeying `jardimsonoro/references/plugins.md` line 86).
pub fn words(
    ui: &mut Ui,
    rect: Rect,
    id: P,
    label: Option<&str>,
    options: &[&str],
    k: &Look,
    ctx: &PluginContext<EmilieParams>,
) -> bool {
    let pid: u32 = id.into();
    let count = options.len().max(2);
    let max_idx = (count - 1) as f64;
    let cur = (ctx.params().get_plain(pid).unwrap_or(0.0).round() as usize).min(count - 1);

    let h = rect.height();
    let tight = h < 28.0;

    let (bar_rect, lbl_rect) = if let Some(lbl) = label {
        let lh: f32 = if tight { 10.5 } else { 14.0 };
        let bar_h = (h - lh - 2.0).clamp(14.0, 26.0);
        let group_h = lh + 2.0 + bar_h;
        let top_y = rect.center().y - group_h * 0.5;
        let lr = Rect::from_min_max(pos2(rect.min.x, top_y), pos2(rect.max.x, top_y + lh));
        let br = Rect::from_min_max(pos2(rect.min.x, lr.max.y + 2.0), pos2(rect.max.x, lr.max.y + 2.0 + bar_h));
        (br, Some((lr, lbl)))
    } else {
        let bar_h = rect.height().clamp(16.0, 28.0);
        let cy = rect.center().y;
        (Rect::from_min_max(pos2(rect.min.x, cy - bar_h * 0.5), pos2(rect.max.x, cy + bar_h * 0.5)), None)
    };

    // Whole bar interacts for click + vertical step-drag
    let egui_id = ui.make_persistent_id(("emilie_words", pid));
    let resp = ui.interact(bar_rect, egui_id, Sense::click_and_drag());

    let drag_acc_id = ui.make_persistent_id(("emilie_words_acc", pid));
    let mut changed = false;
    let mut next_idx = cur;

    if resp.drag_started() {
        ctx.begin_edit(pid);
        ui.data_mut(|d| d.insert_temp(drag_acc_id, 0.0f32));
    }
    if resp.dragged() {
        let dy = resp.drag_delta().y;
        let mut acc = ui.data(|d| d.get_temp::<f32>(drag_acc_id).unwrap_or(0.0)) + dy;
        let detent = 18.0f32;
        let mut step = 0isize;
        while acc <= -detent {
            acc += detent;
            step += 1;
        }
        while acc >= detent {
            acc -= detent;
            step -= 1;
        }
        ui.data_mut(|d| d.insert_temp(drag_acc_id, acc));
        if step != 0 {
            next_idx = (cur as isize + step).clamp(0, (count - 1) as isize) as usize;
            if next_idx != cur {
                ctx.set_param(pid, next_idx as f64 / max_idx);
                changed = true;
            }
        }
    }
    if resp.drag_stopped() {
        ctx.end_edit(pid);
    }
    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let frac = ((pos.x - bar_rect.min.x) / bar_rect.width().max(1.0)).clamp(0.0, 0.9999);
        let idx = (frac * count as f32) as usize;
        if idx != cur {
            next_idx = idx;
            ctx.automate(pid, next_idx as f64 / max_idx);
            changed = true;
        }
    }

    let p = ui.painter();
    if let Some((lr, lbl)) = lbl_rect {
        let fsz = if tight { 9.5 } else { 11.0 };
        text_fit(p, lr, Align2::LEFT_CENTER, lbl, fsz, k.muted, false);
    }

    // Draw segmented Bauhaus container
    let radius = (bar_rect.height() * 0.25).clamp(3.0, 6.0);
    slab(p, bar_rect, radius, alpha(k.rail, 0.65), stroke(1.0, k.rule));

    let seg_w = bar_rect.width() / count as f32;
    let opt_sz = if bar_rect.height() < 18.0 {
        9.0
    } else if seg_w < 42.0 || tight {
        9.5
    } else {
        10.5
    };
    let inner_shrink = if bar_rect.height() < 18.0 { 0.8 } else { 1.2 };

    for (i, &opt) in options.iter().enumerate() {
        let x0 = bar_rect.min.x + i as f32 * seg_w;
        let x1 = if i + 1 == count { bar_rect.max.x } else { x0 + seg_w };
        let seg = Rect::from_min_max(pos2(x0, bar_rect.min.y), pos2(x1, bar_rect.max.y));
        let chosen = i == next_idx;
        if chosen {
            let inner = seg.shrink(inner_shrink);
            slab(p, inner, (radius - 0.8).max(2.0), k.yellow, Stroke::NONE);
        } else if i > 0 && i != next_idx + 1 {
            line(p, pos2(x0, bar_rect.min.y + 3.0), pos2(x0, bar_rect.max.y - 3.0), stroke(0.8, alpha(k.rule, 0.65)));
        }
        let col = if chosen { k.on_yellow } else { k.ink };
        let text_r = seg.shrink2(egui::vec2(1.5, 0.0));
        text_fit(p, text_r, Align2::CENTER_CENTER, opt, opt_sz, col, chosen);
    }

    changed
}

/// Compact inline slider used in the Scene Rail (`Trajectory` with live measured cursor, or `Depth`).
pub fn rail_slider(
    ui: &mut Ui,
    rect: Rect,
    id: P,
    label: &str,
    live_cursor: Option<f32>,
    k: &Look,
    ctx: &PluginContext<EmilieParams>,
) -> bool {
    let pid: u32 = id.into();
    let mut norm = ctx.params().get_normalized(pid).unwrap_or(0.0) as f32;
    let val_text = ctx.format_param(pid);
    let egui_id = ui.make_persistent_id(("emilie_rail_sl", pid));
    let resp = ui.interact(rect, egui_id, Sense::click_and_drag());

    let mut changed = false;
    if resp.double_clicked() {
        let def = default_norm(id);
        ctx.automate(pid, def);
        norm = def as f32;
        changed = true;
    } else if resp.drag_started() {
        ctx.begin_edit(pid);
    }

    let rx0 = rect.min.x + 5.0;
    let rx1 = (rect.max.x - 5.0).max(rx0 + 16.0);

    if resp.dragged() {
        let shift = ui.input(|i| i.modifiers.shift);
        let sens = if shift { 6.0 } else { 1.0 };
        let d = resp.drag_delta().x / ((rx1 - rx0).max(32.0) * sens);
        let next = (norm + d).clamp(0.0, 1.0);
        if (next - norm).abs() > 1e-5 {
            norm = next;
            ctx.set_param(pid, f64::from(norm));
            changed = true;
        }
    } else if resp.clicked()
        && !resp.double_clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let next = ((pos.x - rx0) / (rx1 - rx0)).clamp(0.0, 1.0);
        ctx.automate(pid, f64::from(next));
        norm = next;
        changed = true;
    }
    if resp.drag_stopped() {
        ctx.end_edit(pid);
    }

    let p = ui.painter();
    let tight = rect.height() < 28.0;
    let lbl_h = if tight { 10.5 } else { 14.5 };
    let fsz = if tight { 9.0 } else { 10.5 };
    let split = rect.min.x + rect.width() * 0.60;
    text_fit(p, Rect::from_min_max(rect.min, pos2(split, rect.min.y + lbl_h)), Align2::LEFT_CENTER, label, fsz, k.muted, true);
    text_fit(
        p,
        Rect::from_min_max(pos2(split, rect.min.y), pos2(rect.max.x, rect.min.y + lbl_h)),
        Align2::RIGHT_CENTER,
        &val_text,
        fsz,
        k.ink,
        false,
    );

    let rail_h = if tight { 4.5 } else { 6.0 };
    let ry = (rect.min.y + lbl_h + (rect.height() - lbl_h) * 0.56).min(rect.max.y - rail_h * 0.85 - 1.0);
    let rr = Rect::from_min_max(pos2(rx0, ry - rail_h * 0.5), pos2(rx1, ry + rail_h * 0.5));
    slab(p, rr, rail_h * 0.5, k.rail, Stroke::NONE);

    // Subtle scene-slot ticks (A, B, C, D) on Trajectory rail
    if live_cursor.is_some() {
        for s in 0..4 {
            let sx = rx0 + (rx1 - rx0) * (s as f32 / 3.0);
            line(p, pos2(sx, ry - rail_h * 0.85), pos2(sx, ry + rail_h * 0.85), stroke(1.0, alpha(k.muted, 0.5)));
        }
    }

    let tx = rx0 + (rx1 - rx0) * norm;
    if tx > rx0 + 1.0 {
        slab(p, Rect::from_min_max(pos2(rx0, rr.min.y), pos2(tx, rr.max.y)), rail_h * 0.5, k.blue, Stroke::NONE);
    }

    // User thumb (blue Bauhaus circle)
    let tr = if resp.hovered() || resp.dragged() { rail_h * 0.96 } else { rail_h * 0.84 };
    disc(p, pos2(tx, ry), tr + 1.1, k.card);
    disc(p, pos2(tx, ry), tr, k.blue);

    // Live measured effective trajectory cursor (alive red Bauhaus diamond!)
    if let Some(eff) = live_cursor {
        let ex = rx0 + (rx1 - rx0) * eff.clamp(0.0, 1.0);
        let d = tr * 0.72;
        let pts: Vec<Pos2> = vec![pos2(ex, ry - d - 1.4), pos2(ex + d, ry), pos2(ex, ry + d + 1.4), pos2(ex - d, ry)];
        p.add(egui::Shape::convex_polygon(pts, k.red, stroke(0.8, k.card)));
    }

    changed
}
