//! EMILIE responsive Bauhaus GUI (`truce-egui` + `egui 0.34`).
//!
//! Architecture:
//! - `paint`    — 3-mode Wada pigment palette (`Paper`, `Lamp`, `Night`), Jost OFL lettering, measured text helpers
//! - `plan`     — 5-arrangement dynamic responsive layout (`320×320` iOS minimum to `2800×1900`)
//! - `stage`    — Clean central kinetic Bauhaus sculpture driven purely by measured DSP telemetry (zero overlaid controls)
//! - `scenes`   — Scene Rail (`A..D`, `Trajectory` with live red cursor, `Capture`, `Depth`, `Curve`)
//! - `controls` — Custom `Slide`, `Lean`, `Switch`, and vertical-drag `Words` selectors
//! - `library`  — Header bar (`EMILIE`, preset pill, 3-mode theme button, fixed-proportion `Panic`) + z-ordered preset overlay
//! - `clock`    — Demand-driven 30 fps repaint thread (0% CPU when quiet)

pub mod clock;
pub mod controls;
pub mod library;
pub mod paint;
pub mod plan;
pub mod scenes;
pub mod stage;

use crate::dsp::seed::SeedMode;
use crate::params::{EmilieParams, EmilieParamsParamId as P};
use clock::Clock;
use controls::{SliderKind, slider, switch, words};
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};
use library::{LibraryState, draw_drawer, draw_header, resolve_theme};
use paint::{ThemeMode, alpha, blend, line, load_letters, look, slab, stroke, text_fit};
use plan::{GROUPS, Insets, Plan};
use scenes::SceneRailState;
use stage::SculptureState;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use truce_core::editor::PluginContext;
use truce_egui::EditorUi;

pub const WINDOW_W: u32 = 1180;
pub const WINDOW_H: u32 = 760;
pub const MIN_W: u32 = if cfg!(target_os = "ios") { 320 } else { 480 };
pub const MIN_H: u32 = if cfg!(target_os = "ios") { 320 } else { 380 };
pub const MAX_W: u32 = 2800;
pub const MAX_H: u32 = 1900;

// Safe-area insets (set by iOS host or responsive screenshot tests)
static INSET_TOP: AtomicU32 = AtomicU32::new(0);
static INSET_LEFT: AtomicU32 = AtomicU32::new(0);
static INSET_BOTTOM: AtomicU32 = AtomicU32::new(0);
static INSET_RIGHT: AtomicU32 = AtomicU32::new(0);

/// Set safe-area insets in logical points (used on iOS and in responsive layout tests).
pub fn set_insets(top: f32, left: f32, bottom: f32, right: f32) {
    INSET_TOP.store(top.max(0.0).to_bits(), Ordering::Relaxed);
    INSET_LEFT.store(left.max(0.0).to_bits(), Ordering::Relaxed);
    INSET_BOTTOM.store(bottom.max(0.0).to_bits(), Ordering::Relaxed);
    INSET_RIGHT.store(right.max(0.0).to_bits(), Ordering::Relaxed);
}

pub fn current_insets() -> Insets {
    Insets {
        top: f32::from_bits(INSET_TOP.load(Ordering::Relaxed)),
        left: f32::from_bits(INSET_LEFT.load(Ordering::Relaxed)),
        bottom: f32::from_bits(INSET_BOTTOM.load(Ordering::Relaxed)),
        right: f32::from_bits(INSET_RIGHT.load(Ordering::Relaxed)),
    }
}

pub fn visuals() -> egui::Visuals {
    paint::visuals(ThemeMode::Paper)
}

const MEDIA_WORDS: [&str; 4] = ["Clear", "Tape", "Cass", "12-Bit"];
const BODY_WORDS: [&str; 4] = ["Modal", "Symp", "String", "Form"];
const SEED_WORDS: [&str; 5] = ["Off", "Pluck", "Form", "FM", "Ghost"];

pub struct Window {
    _params: Arc<EmilieParams>,
    pub lib: LibraryState,
    pub scene_rail: SceneRailState,
    pub sculpture: SculptureState,
    pub active_tab: usize,
    clock: Clock,
    env_applied: bool,
}

impl Window {
    pub fn new(params: Arc<EmilieParams>) -> Self {
        Self {
            _params: params,
            lib: LibraryState::default(),
            scene_rail: SceneRailState::default(),
            sculpture: SculptureState::default(),
            active_tab: 0,
            clock: Clock::new(),
            env_applied: false,
        }
    }

    fn apply_test_env_once(&mut self) {
        if self.env_applied {
            return;
        }
        self.env_applied = true;
        if let Ok(v) = std::env::var("EMILIE_DRAWER")
            && (v == "1" || v.eq_ignore_ascii_case("true"))
        {
            self.lib.open = true;
        }
        if let Ok(v) = std::env::var("EMILIE_TAB")
            && let Ok(tab) = v.parse::<usize>()
        {
            self.active_tab = tab.min(3);
        }
    }

    fn draw_card(&mut self, ui: &mut Ui, group_idx: usize, card: Rect, show_title: bool, k: &paint::Look, ctx: &PluginContext<EmilieParams>) {
        let p = ui.painter();
        slab(p, card, 7.0, k.card, stroke(1.0, k.rule));

        let spec = GROUPS[group_idx];
        let (title_rect, cells) = Plan::card_cells(card, spec.count, show_title);
        if let Some(tr) = title_rect {
            let fsz = if tr.height() < 18.0 { 10.0 } else { 11.5 };
            text_fit(p, tr, Align2::LEFT_CENTER, spec.name, fsz, k.ink, true);
            line(p, pos2(tr.min.x, tr.max.y), pos2(tr.max.x, tr.max.y), stroke(0.8, alpha(k.rule, 0.7)));
        }

        let s = ctx.params().settings();
        match group_idx {
            // ---- Group 0: TIME (Fracture — 8 controls) -------------------
            0 => {
                slider(ui, cells[0], P::Density, "Density", SliderKind::Slide, false, k, ctx);
                slider(ui, cells[1], P::Time, "Time", SliderKind::Slide, false, k, ctx);
                slider(ui, cells[2], P::Size, "Size", SliderKind::ReverseMark(300), false, k, ctx);
                slider(ui, cells[3], P::Shape, "Shape", SliderKind::Slide, false, k, ctx);
                slider(ui, cells[4], P::Pitch, "Pitch", SliderKind::Lean(500), false, k, ctx);
                slider(ui, cells[5], P::Scatter, "Scatter", SliderKind::Slide, false, k, ctx);
                words(ui, cells[6], P::Media, Some("Media"), &MEDIA_WORDS, k, ctx);
                switch(ui, cells[7], P::Freeze, "Freeze", k, ctx);
            }
            // ---- Group 1: MATTER (Resonator & Dual Filter — 10 controls) -
            1 => {
                let no_matter = s.matter < 0.01;
                slider(ui, cells[0], P::Matter, "Matter", SliderKind::Slide, false, k, ctx);
                words(ui, cells[1], P::Body, Some("Body"), &BODY_WORDS, k, ctx);
                slider(ui, cells[2], P::Tune, "Tune", SliderKind::Slide, no_matter, k, ctx);
                slider(ui, cells[3], P::Structure, "Structure", SliderKind::Slide, no_matter, k, ctx);
                slider(ui, cells[4], P::Brightness, "Bright", SliderKind::Slide, no_matter, k, ctx);
                slider(ui, cells[5], P::Damping, "Damp", SliderKind::Slide, no_matter, k, ctx);
                slider(ui, cells[6], P::Position, "Position", SliderKind::Slide, no_matter, k, ctx);
                slider(ui, cells[7], P::Filter, "Filter", SliderKind::Slide, false, k, ctx);
                slider(ui, cells[8], P::FilterMorph, "Morph", SliderKind::Slide, false, k, ctx);
                slider(ui, cells[9], P::Drive, "Drive", SliderKind::Slide, false, k, ctx);
            }
            // ---- Group 2: MEMORY (Seed, Feedback & Pulse — 8 controls) ---
            2 => {
                let no_seed = s.seed == SeedMode::Off;
                let no_fb = s.feedback < 0.01;
                let no_pulse = s.pulse_depth < 0.01;
                words(ui, cells[0], P::Seed, Some("Seed"), &SEED_WORDS, k, ctx);
                slider(ui, cells[1], P::SeedLevel, "Seed Level", SliderKind::Slide, no_seed, k, ctx);
                slider(ui, cells[2], P::Feedback, "Feedback", SliderKind::Slide, false, k, ctx);
                slider(ui, cells[3], P::Fold, "Fold", SliderKind::Slide, no_fb, k, ctx);
                slider(ui, cells[4], P::PulseRate, "Rate", SliderKind::Slide, no_pulse, k, ctx);
                slider(ui, cells[5], P::DejaVu, "Deja Vu", SliderKind::Lean(500), no_pulse, k, ctx);
                slider(ui, cells[6], P::PulseDepth, "Pulse", SliderKind::Slide, false, k, ctx);
                slider(ui, cells[7], P::ListenDepth, "Listen", SliderKind::Slide, false, k, ctx);
            }
            // ---- Group 3: BODY (Vactrol Skin, Space & Output — 5 controls)
            _ => {
                let no_vac = s.vactrol < 0.01;
                slider(ui, cells[0], P::Vactrol, "Vactrol", SliderKind::Slide, false, k, ctx);
                slider(ui, cells[1], P::VactrolDecay, "Decay", SliderKind::Slide, no_vac, k, ctx);
                slider(ui, cells[2], P::Space, "Space", SliderKind::Slide, false, k, ctx);
                slider(ui, cells[3], P::Mix, "Mix", SliderKind::Slide, false, k, ctx);
                // Output is -24..+12 dB -> 0 dB sits at 24/36 = 0.667
                slider(ui, cells[4], P::Output, "Output", SliderKind::Lean(667), false, k, ctx);
            }
        }
    }

    fn draw_tabs(&mut self, ui: &mut Ui, tab_rects: [Rect; 4], k: &paint::Look) {
        let p = &ui.painter().clone();
        for (i, r) in tab_rects.iter().enumerate() {
            let resp = ui.interact(*r, ui.make_persistent_id(("emilie_group_tab", i)), Sense::click());
            if resp.clicked() {
                self.active_tab = i;
            }
            let chosen = i == self.active_tab;
            let fill = if chosen {
                k.yellow
            } else if resp.hovered() {
                blend(k.rail, k.card, 0.45)
            } else {
                k.card
            };
            let border = if chosen { k.yellow } else { k.rule };
            let col = if chosen { k.on_yellow } else { k.ink };
            slab(p, *r, 5.0, fill, stroke(1.0, border));
            let fsz = if r.height() < 24.0 || r.width() < 72.0 { 10.0 } else { 11.5 };
            text_fit(p, r.shrink2(vec2(3.0, 0.0)), Align2::CENTER_CENTER, GROUPS[i].short, fsz, col, chosen);
        }
    }
}

impl EditorUi<EmilieParams> for Window {
    fn ui(&mut self, ui: &mut Ui, ctx: &PluginContext<EmilieParams>) {
        load_letters(ui.ctx());
        self.apply_test_env_once();
        self.clock.start(ui.ctx().clone());

        let demo = std::env::var("EMILIE_DEMO").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let moving = self.sculpture.poll(&ctx.params().ui, demo) || self.scene_rail.is_flashing();
        self.clock.set_moving(moving);

        let mode = resolve_theme(ctx.params().ui.theme_mode());
        let k = look(mode);

        // Edge-to-edge architectural paper/lamp/night ground (`responsive-gui.md` §3)
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, k.ground);

        let plan = Plan::solve(full, current_insets(), self.active_tab);
        let settings = ctx.params().settings();

        // 1. Top Header Bar
        draw_header(ui, plan.header, &mut self.lib, self.sculpture.peak, &k, ctx);

        // 2. Clean Central Bauhaus Kinetic Sculpture (ZERO interactive overlays!)
        stage::draw(ui.painter(), plan.stage, &settings, &self.sculpture, &k);

        // 3. Scene Rail (A..D + Trajectory + Capture + Depth + Curve)
        scenes::draw(
            ui,
            plan.scenes,
            plan.scenes_two_row,
            &mut self.scene_rail,
            self.sculpture.effective_trajectory,
            &k,
            ctx,
        );

        // 4. Group Tabs (when in tabbed arrangement) + Visible Group Cards
        let tabbed = plan.tabs.is_some();
        if let Some(tab_rects) = plan.tabs {
            self.draw_tabs(ui, tab_rects, &k);
        }
        for (i, maybe_card) in plan.cards.iter().enumerate() {
            if let Some(card_rect) = maybe_card {
                self.draw_card(ui, i, *card_rect, !tabbed, &k, ctx);
            }
        }

        // 5. Categorized Preset Browser Overlay (drawn & interacted LAST over everything)
        draw_drawer(ui, full, plan.safe, &mut self.lib, &k, ctx);
    }
}

#[cfg(test)]
mod tests;
