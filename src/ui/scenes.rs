//! The Scene Rail (`A · B · C · D` + continuous `Trajectory` + `Capture` + `Depth` + `Curve`).
//! Lives directly underneath the clean central sculpture so a single gesture
//! morphs across four photographed sonic worlds.

use crate::dsp::maestro::NUM_SCENES;
use crate::params::{EmilieParams, EmilieParamsParamId as P, load_f32};
use crate::ui::controls::{rail_slider, words};
use crate::ui::paint::{Look, alpha, blend, disc, slab, stroke, text_fit};
use egui::{Align2, Rect, Sense, Ui, pos2};
use std::time::Instant;
use truce::prelude::Params;
use truce_core::editor::PluginContext;

const SCENE_LABELS: [&str; NUM_SCENES] = ["A", "B", "C", "D"];
const CURVE_WORDS: [&str; 3] = ["Smooth", "Linear", "Snap"];

#[derive(Default)]
pub struct SceneRailState {
    pub capture_flash_until: Option<Instant>,
    pub last_captured_slot: usize,
}

impl SceneRailState {
    pub fn is_flashing(&self) -> bool {
        self.capture_flash_until.is_some_and(|t| Instant::now() < t)
    }

    /// Capture current live parameters into the nearest scene slot (`0..=3`).
    pub fn capture_nearest(&mut self, params: &EmilieParams) -> usize {
        let traj = params.get_normalized(P::Trajectory.into()).unwrap_or(0.0) as f32;
        let slot = ((traj * 3.0).round() as usize).min(NUM_SCENES - 1);
        let snap = params.capture_current_scene();
        params.ui.store_one_scene(slot, snap);
        self.last_captured_slot = slot;
        self.capture_flash_until = Some(Instant::now() + std::time::Duration::from_millis(420));
        slot
    }
}

/// Draw the Scene Rail strip (either 1 spacious horizontal row or 2 compact stacked rows).
pub fn draw(
    ui: &mut Ui,
    rect: Rect,
    two_row: bool,
    state: &mut SceneRailState,
    eff_traj: f32,
    k: &Look,
    ctx: &PluginContext<EmilieParams>,
) {
    let p = ui.painter();
    slab(p, rect, 7.0, k.card, stroke(1.0, k.rule));

    let pad_x = if rect.width() < 360.0 { 6.0 } else { 10.0 };
    let pad_y = if rect.height() < 54.0 { 4.0 } else { 6.0 };
    let inner = Rect::from_min_max(pos2(rect.min.x + pad_x, rect.min.y + pad_y), pos2(rect.max.x - pad_x, rect.max.y - pad_y));
    let gap = if rect.width() < 360.0 { 5.0 } else { 8.0 };

    if !two_row {
        // Single spacious row: [A B C D] | [Trajectory (wide)] | [Capture] | [Depth] | [Curve]
        let btn_d = inner.height().clamp(24.0, 32.0);
        let slots_w = btn_d * 4.0 + 4.0 * 3.0;
        let cap_w = (inner.width() * 0.085).clamp(62.0, 78.0);
        let depth_w = (inner.width() * 0.13).clamp(84.0, 128.0);
        let curve_w = (inner.width() * 0.17).clamp(112.0, 158.0);
        let traj_w = (inner.width() - slots_w - cap_w - depth_w - curve_w - gap * 4.0).max(90.0);

        let mut x = inner.min.x;
        let slots_r = Rect::from_min_max(pos2(x, inner.min.y), pos2(x + slots_w, inner.max.y));
        x += slots_w + gap;
        let traj_r = Rect::from_min_max(pos2(x, inner.min.y), pos2(x + traj_w, inner.max.y));
        x += traj_w + gap;
        let cap_r = Rect::from_min_max(pos2(x, inner.min.y), pos2(x + cap_w, inner.max.y));
        x += cap_w + gap;
        let depth_r = Rect::from_min_max(pos2(x, inner.min.y), pos2(x + depth_w, inner.max.y));
        x += depth_w + gap;
        let curve_r = Rect::from_min_max(pos2(x, inner.min.y), pos2(inner.max.x, inner.max.y));

        draw_scene_buttons(ui, slots_r, state, k, ctx);
        rail_slider(ui, traj_r, P::Trajectory, "TRAJECTORY", Some(eff_traj), k, ctx);
        draw_capture_button(ui, cap_r, state, k, ctx);
        rail_slider(ui, depth_r, P::SceneDepth, "DEPTH", None, k, ctx);
        words(ui, curve_r.shrink2(egui::vec2(0.0, 4.0)), P::SceneCurve, None, &CURVE_WORDS, k, ctx);
    } else {
        // Two compact rows for narrow/side layouts:
        // Row 1: [A B C D] + [Capture] + [Curve]
        // Row 2: [Trajectory (wide)] + [Depth]
        let rh = ((inner.height() - 4.0) * 0.5).max(18.0);
        let row1 = Rect::from_min_max(inner.min, pos2(inner.max.x, inner.min.y + rh));
        let row2 = Rect::from_min_max(pos2(inner.min.x, row1.max.y + 4.0), inner.max);

        let btn_d = rh.clamp(18.0, 26.0);
        let slots_w = (btn_d * 4.0 + 3.0 * 3.0).min(row1.width() * 0.44);
        let cap_w = (row1.width() * 0.22).clamp(48.0, 68.0);
        let slots_r = Rect::from_min_max(row1.min, pos2(row1.min.x + slots_w, row1.max.y));
        let cap_r = Rect::from_min_max(pos2(slots_r.max.x + gap, row1.min.y), pos2(slots_r.max.x + gap + cap_w, row1.max.y));
        let curve_r = Rect::from_min_max(pos2(cap_r.max.x + gap, row1.min.y), row1.max);

        draw_scene_buttons(ui, slots_r, state, k, ctx);
        draw_capture_button(ui, cap_r, state, k, ctx);
        if curve_r.width() >= 68.0 {
            let short_curves = if curve_r.width() < 110.0 { ["Sm", "Lin", "Snp"] } else { CURVE_WORDS };
            words(ui, curve_r, P::SceneCurve, None, &short_curves, k, ctx);
        } else if curve_r.width() >= 26.0 {
            draw_curve_cycle_pill(ui, curve_r, k, ctx);
        }

        let depth_w = (row2.width() * 0.30).clamp(62.0, 108.0);
        let traj_r = Rect::from_min_max(row2.min, pos2(row2.max.x - depth_w - gap, row2.max.y));
        let depth_r = Rect::from_min_max(pos2(traj_r.max.x + gap, row2.min.y), row2.max);
        rail_slider(ui, traj_r, P::Trajectory, "TRAJECTORY", Some(eff_traj), k, ctx);
        rail_slider(ui, depth_r, P::SceneDepth, "DEPTH", None, k, ctx);
    }
}

fn draw_scene_buttons(ui: &mut Ui, rect: Rect, state: &SceneRailState, k: &Look, ctx: &PluginContext<EmilieParams>) {
    let traj = ctx.params().get_normalized(P::Trajectory.into()).unwrap_or(0.0) as f32;
    let nearest = ((traj * 3.0).round() as usize).min(NUM_SCENES - 1);
    let flashing = state.is_flashing();

    let gap = 3.0;
    let bw = ((rect.width() - gap * 3.0) / 4.0).max(16.0);
    let bh = rect.height().min(bw * 1.15);
    let cy = rect.center().y;

    for i in 0..NUM_SCENES {
        let x0 = rect.min.x + i as f32 * (bw + gap);
        let r = Rect::from_min_max(pos2(x0, cy - bh * 0.5), pos2(x0 + bw, cy + bh * 0.5));
        let resp = ui.interact(r, ui.make_persistent_id(("emilie_scene_slot", i)), Sense::click());
        if resp.clicked() {
            ctx.automate(P::Trajectory, i as f64 / 3.0);
        }

        let selected = i == nearest;
        let just_captured = flashing && i == state.last_captured_slot;
        let p = ui.painter();
        let rad = (bh * 0.45).min(15.0);
        let fill = if just_captured {
            k.red
        } else if selected {
            k.yellow
        } else if resp.hovered() {
            blend(k.rail, k.card, 0.35)
        } else {
            alpha(k.rail, 0.72)
        };
        let stroke = if selected { stroke(1.1, k.yellow) } else { stroke(1.0, k.rule) };
        slab(p, r, rad, fill, stroke);

        let text_col = if just_captured {
            k.on_red
        } else if selected {
            k.on_yellow
        } else {
            k.ink
        };
        let fsz = if bh < 22.0 { 10.0 } else { 11.5 };
        text_fit(p, r, Align2::CENTER_CENTER, SCENE_LABELS[i], fsz, text_col, selected || just_captured);

        // Subtle scene-energy signature dot at bottom of slot (from stored Matter channel 3)
        if bh >= 24.0 {
            let matter_ch = load_f32(&ctx.params().ui.scenes[i][3]).clamp(0.0, 1.0);
            let dot_col = if selected { alpha(k.on_yellow, 0.55) } else { alpha(k.blue, 0.35 + 0.55 * matter_ch) };
            disc(p, pos2(r.center().x, r.max.y - 3.2), 1.4, dot_col);
        }
    }
}

fn draw_capture_button(ui: &mut Ui, rect: Rect, state: &mut SceneRailState, k: &Look, ctx: &PluginContext<EmilieParams>) {
    // Fixed-proportion action pill (`plugins.md` line 109)
    let bh = rect.height().clamp(18.0, 28.0);
    let r = Rect::from_min_max(pos2(rect.min.x, rect.center().y - bh * 0.5), pos2(rect.max.x, rect.center().y + bh * 0.5));
    let resp = ui.interact(r, ui.make_persistent_id("emilie_capture_btn"), Sense::click());
    if resp.clicked() {
        state.capture_nearest(ctx.params());
    }

    let flashing = state.is_flashing();
    let p = ui.painter();
    let fill = if flashing {
        k.yellow
    } else if resp.hovered() {
        blend(k.blue, k.card, 0.80)
    } else {
        k.ground
    };
    let border = if flashing { k.yellow } else if resp.hovered() { k.blue } else { k.rule };
    slab(p, r, 5.0, fill, stroke(1.0, border));

    let fsz = if r.width() < 56.0 || bh < 22.0 { 9.5 } else { 11.0 };
    let label = if flashing { "Saved" } else if r.width() < 54.0 { "Cap" } else { "Capture" };
    let col = if flashing { k.on_yellow } else { k.ink };
    text_fit(p, r.shrink2(egui::vec2(3.0, 0.0)), Align2::CENTER_CENTER, label, fsz, col, true);
}

fn draw_curve_cycle_pill(ui: &mut Ui, rect: Rect, k: &Look, ctx: &PluginContext<EmilieParams>) {
    let pid: u32 = P::SceneCurve.into();
    let cur = (ctx.params().get_plain(pid).unwrap_or(0.0).round() as usize).min(2);
    let bh = rect.height().clamp(18.0, 26.0);
    let r = Rect::from_min_max(pos2(rect.min.x, rect.center().y - bh * 0.5), pos2(rect.max.x, rect.center().y + bh * 0.5));
    let resp = ui.interact(r, ui.make_persistent_id("emilie_curve_cycle"), Sense::click());
    if resp.clicked() {
        let next = (cur + 1) % 3;
        ctx.automate(pid, next as f64 / 2.0);
    }
    let p = ui.painter();
    slab(p, r, 5.0, k.yellow, stroke(1.0, k.yellow));
    let tag = ["Sm", "Lin", "Snp"][cur];
    text_fit(p, r.shrink2(egui::vec2(2.0, 0.0)), Align2::CENTER_CENTER, tag, 9.5, k.on_yellow, true);
}
