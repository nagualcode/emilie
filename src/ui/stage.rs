//! Clean central Bauhaus kinetic sculpture driven purely by measured DSP telemetry.
//!
//! Strictly obeys `jardimsonoro/references/plugins.md` line 107:
//! **ZERO overlaid interactive controls or hit areas inside the central art.**
//! Controls live outside it in the Scene Rail and parameter cards.

use crate::dsp::engine::Settings;
use crate::dsp::fracture::{MAX_GRAINS, MediaMode};
use crate::dsp::matter::{BodyMode, TELEMETRY_BANDS};
use crate::params::{UiShared, load_f32, take_f32};
use crate::ui::paint::{Look, alpha, blend, disc, line, ring, slab, stroke};
use egui::{Painter, Pos2, Rect, Stroke, pos2};
use std::sync::atomic::Ordering;

/// Smoothly tracked visual state of measured DSP telemetry for 30 fps drawing.
#[derive(Clone, Debug)]
pub struct SculptureState {
    pub bands: [f32; TELEMETRY_BANDS],
    pub vactrol_open: f32,
    pub effective_trajectory: f32,
    pub listen_env: f32,
    pub pulse_val: f32,
    pub peak: f32,
    pub grain_pos: [f32; MAX_GRAINS],
    pub grain_pan: [f32; MAX_GRAINS],
    pub grain_energy: [f32; MAX_GRAINS],
    pub grain_flags: [u32; MAX_GRAINS],
    pub phase: f32,
}

impl Default for SculptureState {
    fn default() -> Self {
        Self {
            bands: [0.0; TELEMETRY_BANDS],
            vactrol_open: 0.72,
            effective_trajectory: 0.0,
            listen_env: 0.0,
            pulse_val: 0.5,
            peak: 0.0,
            grain_pos: [0.0; MAX_GRAINS],
            grain_pan: [0.0; MAX_GRAINS],
            grain_energy: [0.0; MAX_GRAINS],
            grain_flags: [0; MAX_GRAINS],
            phase: 0.0,
        }
    }
}

impl SculptureState {
    /// Pull latest lock-free measured telemetry from the audio thread and apply
    /// gentle visual persistence so fast transients remain legible.
    /// Returns `true` if the sculpture is actively moving and needs repaints.
    pub fn poll(&mut self, ui: &UiShared, demo: bool) -> bool {
        if demo {
            self.fill_demo_telemetry();
            return false;
        }
        let mut moving = false;
        let pk_l = take_f32(&ui.peak[0]);
        let pk_r = take_f32(&ui.peak[1]);
        let pk = pk_l.max(pk_r);
        self.peak = if pk > self.peak { pk } else { self.peak * 0.86 };
        if self.peak > 1e-3 {
            moving = true;
        }

        for i in 0..TELEMETRY_BANDS {
            let b = load_f32(&ui.bands[i]).clamp(0.0, 2.0);
            self.bands[i] = if b > self.bands[i] { b * 0.7 + self.bands[i] * 0.3 } else { self.bands[i] * 0.84 + b * 0.16 };
            if self.bands[i] > 2e-3 {
                moving = true;
            }
        }

        let vac = load_f32(&ui.vactrol_open).clamp(0.0, 1.0);
        if (vac - self.vactrol_open).abs() > 2e-3 {
            moving = true;
        }
        self.vactrol_open += (vac - self.vactrol_open) * 0.35;

        let traj = load_f32(&ui.effective_trajectory).clamp(0.0, 1.0);
        if (traj - self.effective_trajectory).abs() > 1e-3 {
            moving = true;
        }
        self.effective_trajectory += (traj - self.effective_trajectory) * 0.45;

        let le = load_f32(&ui.listen_env).clamp(0.0, 1.0);
        self.listen_env = if le > self.listen_env { le } else { self.listen_env * 0.85 };
        if self.listen_env > 5e-3 {
            moving = true;
        }

        let pv = load_f32(&ui.pulse_val).clamp(0.0, 1.0);
        if (pv - self.pulse_val).abs() > 2e-3 {
            moving = true;
        }
        self.pulse_val = pv;

        for i in 0..MAX_GRAINS {
            let flags = ui.grain_flags[i].load(Ordering::Relaxed);
            let en = load_f32(&ui.grain_energy[i]).clamp(0.0, 1.0);
            self.grain_flags[i] = flags;
            self.grain_pos[i] = load_f32(&ui.grain_pos[i]).clamp(0.0, 1.0);
            self.grain_pan[i] = load_f32(&ui.grain_pan[i]).clamp(-1.0, 1.0);
            self.grain_energy[i] = en;
            if (flags & 1) != 0 && en > 0.01 {
                moving = true;
            }
        }

        if moving {
            self.phase = (self.phase + 0.085) % std::f32::consts::TAU;
        }
        moving
    }

    /// Populate realistic measured-shape telemetry solely for offline `EMILIE_DEMO=1` screenshots.
    fn fill_demo_telemetry(&mut self) {
        self.bands = [0.68, 0.92, 0.74, 0.56, 0.82, 0.48, 0.36, 0.24];
        self.vactrol_open = 0.78;
        self.effective_trajectory = 0.36;
        self.listen_env = 0.58;
        self.pulse_val = 0.64;
        self.peak = 0.46;
        self.phase = 0.9;
        let demo_grains: [(f32, f32, f32, u32); 10] = [
            (0.14, -0.62, 0.85, 1),
            (0.24, 0.38, 0.68, 1),
            (0.32, -0.18, 0.92, 3), // reverse triangle
            (0.41, 0.72, 0.55, 1),
            (0.50, -0.45, 0.78, 1),
            (0.58, 0.14, 0.95, 1),
            (0.66, -0.70, 0.62, 3), // reverse triangle
            (0.75, 0.44, 0.80, 1),
            (0.83, -0.22, 0.52, 1),
            (0.90, 0.58, 0.40, 1),
        ];
        for i in 0..MAX_GRAINS {
            if i < demo_grains.len() {
                let (gp, pan, en, fl) = demo_grains[i];
                self.grain_pos[i] = gp;
                self.grain_pan[i] = pan;
                self.grain_energy[i] = en;
                self.grain_flags[i] = fl;
            } else {
                self.grain_flags[i] = 0;
                self.grain_energy[i] = 0.0;
            }
        }
    }
}

/// Paint the clean central Bauhaus kinetic sculpture (zero interactive widgets).
pub fn draw(p: &Painter, rect: Rect, s: &Settings, st: &SculptureState, k: &Look) {
    let radius = 8.0f32.min(rect.height() * 0.16);
    slab(p, rect, radius, k.stage, stroke(1.0, k.rule));

    let clip = rect.shrink(2.0);
    if clip.width() < 24.0 || clip.height() < 24.0 {
        return;
    }
    let cp = p.with_clip_rect(clip);
    let cx = clip.center().x;
    let cy = clip.center().y;
    let w = clip.width();
    let h = clip.height();
    let min_dim = w.min(h);

    // 1. Subtle Media patina architectural backdrop
    draw_media_backdrop(&cp, clip, s.media, k);

    // 2. Delicate Bauhaus drafting crosshairs & corner registration marks
    let rule_soft = alpha(k.rule, 0.55);
    line(&cp, pos2(clip.min.x + 12.0, cy), pos2(clip.max.x - 12.0, cy), stroke(0.75, rule_soft));
    line(&cp, pos2(cx, clip.min.y + 8.0), pos2(cx, clip.max.y - 8.0), stroke(0.75, rule_soft));

    let tick = (min_dim * 0.06).clamp(4.0, 9.0);
    let corner_s = stroke(1.0, alpha(k.muted, 0.45));
    // Top-left & bottom-right architectural registration brackets
    line(&cp, pos2(clip.min.x + 8.0, clip.min.y + 8.0), pos2(clip.min.x + 8.0 + tick, clip.min.y + 8.0), corner_s);
    line(&cp, pos2(clip.min.x + 8.0, clip.min.y + 8.0), pos2(clip.min.x + 8.0, clip.min.y + 8.0 + tick), corner_s);
    line(&cp, pos2(clip.max.x - 8.0, clip.max.y - 8.0), pos2(clip.max.x - 8.0 - tick, clip.max.y - 8.0), corner_s);
    line(&cp, pos2(clip.max.x - 8.0, clip.max.y - 8.0), pos2(clip.max.x - 8.0, clip.max.y - 8.0 - tick), corner_s);

    // 3. Filter morph horizon curve along bottom subtle strip (LP / BP / HP tilt)
    draw_filter_horizon(&cp, clip, s, k);

    // 4. Outer Vactrol photocell aperture ring (breathes with measured vactrol_open)
    let base_r = (min_dim * 0.36).max(12.0);
    let vac_scale = 0.64 + 0.36 * st.vactrol_open;
    let vac_r = base_r * vac_scale;
    let vac_col = if s.vactrol > 0.02 {
        blend(alpha(k.sage, 0.55), alpha(k.yellow, 0.80), st.vactrol_open * s.vactrol)
    } else {
        alpha(k.rule, 0.6)
    };
    ring(&cp, pos2(cx, cy), base_r, stroke(0.9, alpha(k.rule, 0.65)));
    ring(&cp, pos2(cx, cy), vac_r, stroke(1.6, vac_col));

    // 5. Central Physical Matter sculpture (distinct per BodyMode, driven by 8 measured bands)
    match s.body {
        BodyMode::Modal => draw_modal_sculpture(&cp, pos2(cx, cy), base_r * 0.90, s, st, k),
        BodyMode::Sympathetic => draw_sympathetic_sculpture(&cp, clip, s, st, k),
        BodyMode::String => draw_string_sculpture(&cp, clip, s, st, k),
        BodyMode::Formant => draw_formant_sculpture(&cp, clip, s, st, k),
    }

    // 6. Live Fracture stereo grain bodies across the horizontal time field
    draw_grains(&cp, clip, s, st, k);

    // 7. Alive vermilion heartbeat indicators (Listen + Pulse + Effective Trajectory tick)
    if h >= 58.0 {
        let dot_r = (min_dim * 0.026).clamp(2.2, 4.2);
        // Top-right: Pulse & Listen alive dots (red only when alive)
        let rx = clip.max.x - 14.0;
        let ry = clip.min.y + 13.0;
        let listen_a = (st.listen_env * s.listen_depth * 2.2).clamp(0.12, 1.0);
        disc(&cp, pos2(rx, ry), dot_r, alpha(k.red, listen_a));
        let pulse_a = if s.pulse_depth > 0.01 { (0.20 + 0.80 * st.pulse_val).clamp(0.15, 1.0) } else { 0.12 };
        disc(&cp, pos2(rx - dot_r * 3.2, ry), dot_r * 0.88, alpha(k.blue, pulse_a));

        // Bottom subtle trajectory alive marker on the horizontal drafting line
        let tx = clip.min.x + 14.0 + (w - 28.0) * st.effective_trajectory.clamp(0.0, 1.0);
        let ty = clip.max.y - 6.0;
        line(&cp, pos2(clip.min.x + 14.0, ty), pos2(clip.max.x - 14.0, ty), stroke(0.8, alpha(k.rule, 0.5)));
        disc(&cp, pos2(tx, ty), 2.5, if s.scene_depth > 0.01 { k.red } else { alpha(k.muted, 0.4) });
    }
}

fn draw_media_backdrop(p: &Painter, r: Rect, media: MediaMode, k: &Look) {
    let w = r.width();
    let h = r.height();
    match media {
        MediaMode::Clear => {
            // Minimal Bauhaus drafting dot matrix
            let step = (w.min(h) * 0.20).clamp(18.0, 34.0);
            let col = alpha(k.rule, 0.42);
            let mut x = r.min.x + step * 0.5;
            while x < r.max.x - 6.0 {
                let mut y = r.min.y + step * 0.5;
                while y < r.max.y - 6.0 {
                    disc(p, pos2(x, y), 0.9, col);
                    y += step;
                }
                x += step;
            }
        }
        MediaMode::WarmTape => {
            // Warm horizontal magnetic tape oxide tracks
            let step = (h * 0.14).clamp(10.0, 22.0);
            let col = alpha(k.yellow, 0.13);
            let mut y = r.min.y + step * 0.7;
            while y < r.max.y - 6.0 {
                line(p, pos2(r.min.x + 6.0, y), pos2(r.max.x - 6.0, y), stroke(1.0, col));
                y += step;
            }
        }
        MediaMode::Cassette => {
            // Tighter lo-fi cassette stripes + subtle corner oxide patina accent
            let step = (h * 0.095).clamp(7.0, 15.0);
            let col = alpha(k.yellow, 0.16);
            let mut y = r.min.y + step;
            while y < r.max.y - 5.0 {
                line(p, pos2(r.min.x + 6.0, y), pos2(r.max.x - 6.0, y), stroke(1.1, col));
                y += step;
            }
            let cap_w = (w * 0.08).clamp(14.0, 36.0);
            slab(
                p,
                Rect::from_min_max(pos2(r.min.x + 12.0, r.min.y + 10.0), pos2(r.min.x + 12.0 + cap_w, r.min.y + 14.0)),
                1.5,
                alpha(k.yellow, 0.45),
                Stroke::NONE,
            );
        }
        MediaMode::TwelveBit => {
            // Stepped quantized architectural grid
            let step = (w.min(h) * 0.16).clamp(14.0, 26.0);
            let col = alpha(k.sage, 0.16);
            let mut x = r.min.x + step;
            while x < r.max.x - 4.0 {
                line(p, pos2(x, r.min.y + 4.0), pos2(x, r.max.y - 4.0), stroke(0.8, col));
                x += step;
            }
            let mut y = r.min.y + step;
            while y < r.max.y - 4.0 {
                line(p, pos2(r.min.x + 4.0, y), pos2(r.max.x - 4.0, y), stroke(0.8, col));
                y += step;
            }
        }
    }
}

fn draw_filter_horizon(p: &Painter, r: Rect, s: &Settings, k: &Look) {
    let segs = 40usize;
    let norm_cut = ((s.filter_hz.clamp(20.0, 18_000.0).log2() - 4.3219) / (14.1357 - 4.3219)).clamp(0.0, 1.0);
    let m = s.filter_morph.clamp(0.0, 1.0);
    let x0 = r.min.x + 14.0;
    let x1 = r.max.x - 14.0;
    let y_base = r.max.y - 12.0;
    let amp = (r.height() * 0.16).clamp(5.0, 26.0);

    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let dist = u - norm_cut;
        // Measured LP -> BP -> HP spectral silhouette
        let lp = 1.0 / (1.0 + (dist * 6.0).max(0.0).powi(2));
        let bp = (-((dist * 5.2).powi(2))).exp();
        let hp = 1.0 / (1.0 + ((-dist) * 6.0).max(0.0).powi(2));
        let mag = if m <= 0.5 {
            let t = m * 2.0;
            lp * (1.0 - t) + bp * t
        } else {
            let t = (m - 0.5) * 2.0;
            bp * (1.0 - t) + hp * t
        };
        let drive_bump = (-((dist * 9.0).powi(2))).exp() * s.drive * 0.35;
        let y = y_base - (mag + drive_bump).min(1.25) * amp;
        pts.push(pos2(x0 + (x1 - x0) * u, y));
    }
    p.add(egui::Shape::line(pts, stroke(1.3, alpha(k.sage, 0.60))));
}

fn draw_modal_sculpture(p: &Painter, c: Pos2, radius: f32, s: &Settings, st: &SculptureState, k: &Look) {
    let matter_vis = 0.25 + 0.75 * s.matter;
    // Concentric Bauhaus modal rings spaced by structure stiffness
    let rings = 4usize;
    for i in 0..rings {
        let frac = (i as f32 + 1.0) / rings as f32;
        let stiff_shift = (s.structure - 0.28) * 0.14 * frac;
        let band_e = st.bands[(i * 2).min(TELEMETRY_BANDS - 1)].min(1.2);
        let rr = (radius * (0.28 + 0.72 * frac + stiff_shift) * (1.0 + band_e * 0.10)).max(4.0);
        let col = if i == 1 {
            alpha(k.yellow, (0.35 + 0.55 * band_e) * matter_vis)
        } else {
            alpha(k.blue, (0.28 + 0.65 * band_e) * matter_vis)
        };
        ring(p, c, rr, stroke(1.1 + band_e * 1.4, col));
    }

    // 8 radial measured-band harmonic spokes
    for i in 0..TELEMETRY_BANDS {
        let ang = (i as f32 / TELEMETRY_BANDS as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2
            + s.position * 0.8;
        let e = st.bands[i].min(1.2);
        let r0 = radius * 0.22;
        let r1 = radius * (0.36 + 0.56 * e * matter_vis);
        let (sa, ca) = ang.sin_cos();
        let a = pos2(c.x + ca * r0, c.y + sa * r0);
        let b = pos2(c.x + ca * r1, c.y + sa * r1);
        let col = if e > 0.55 { k.red } else { alpha(k.ink, 0.35 + 0.55 * e) };
        line(p, a, b, stroke(1.2 + e * 1.6, col));
        disc(p, b, 2.0 + e * 2.4, if e > 0.55 { k.yellow } else { k.blue });
    }

    // Central Bauhaus nucleus
    let core_r = (radius * 0.14 * (1.0 + st.peak * 0.35)).clamp(3.0, 14.0);
    disc(p, c, core_r, blend(k.card, k.yellow, (0.3 + st.peak * 0.7).clamp(0.0, 1.0)));
    ring(p, c, core_r, stroke(1.4, k.ink));
}

fn draw_sympathetic_sculpture(p: &Painter, r: Rect, s: &Settings, st: &SculptureState, k: &Look) {
    let x0 = r.min.x + r.width() * 0.12;
    let x1 = r.max.x - r.width() * 0.12;
    let y0 = r.min.y + r.height() * 0.18;
    let y1 = r.max.y - r.height() * 0.20;
    let strings = 7usize;
    let segs = 28usize;
    let matter_vis = 0.28 + 0.72 * s.matter;

    for idx in 0..strings {
        let t = idx as f32 / (strings - 1) as f32;
        // Chord spread responds subtly to structure
        let spread = (t - 0.5) * (0.72 + 0.28 * s.structure) + 0.5;
        let y_mid = y0 + (y1 - y0) * spread;
        let e = st.bands[idx.min(TELEMETRY_BANDS - 1)].min(1.2);
        let amp = (r.height() * 0.045) * (0.18 + e * 1.6 * matter_vis);
        let harmonic = (idx % 3 + 1) as f32;

        let mut pts = Vec::with_capacity(segs + 1);
        for j in 0..=segs {
            let u = j as f32 / segs as f32;
            let env = (u * std::f32::consts::PI).sin();
            let wave = (u * std::f32::consts::PI * harmonic + st.phase * (1.0 + idx as f32 * 0.25)).sin();
            pts.push(pos2(x0 + (x1 - x0) * u, y_mid + env * wave * amp));
        }

        let col = if idx == 3 {
            blend(k.blue, k.yellow, e.min(1.0))
        } else {
            alpha(k.blue, (0.32 + 0.65 * e) * matter_vis)
        };
        p.add(egui::Shape::line(pts, stroke(1.1 + e * 1.5, col)));

        // Bridge pegs
        disc(p, pos2(x0, y_mid), 2.0, alpha(k.ink, 0.55));
        disc(p, pos2(x1, y_mid), 2.0, alpha(k.ink, 0.55));
    }

    // Strike position marker along strings
    let px = x0 + (x1 - x0) * s.position.clamp(0.05, 0.95);
    line(p, pos2(px, y0 - 4.0), pos2(px, y1 + 4.0), stroke(1.1, alpha(k.red, 0.45 + 0.45 * st.peak)));
}

fn draw_string_sculpture(p: &Painter, r: Rect, s: &Settings, st: &SculptureState, k: &Look) {
    let x0 = r.min.x + r.width() * 0.08;
    let x1 = r.max.x - r.width() * 0.08;
    let cy = r.center().y;
    let amp_max = r.height() * 0.30;
    let segs = 48usize;
    let e_sum = (st.bands.iter().sum::<f32>() / TELEMETRY_BANDS as f32).min(1.2);
    let matter_vis = 0.30 + 0.70 * s.matter;

    // Draw dual stereo dispersive string pair (L in blue, R in yellow/ink)
    for ch in 0..2 {
        let mut pts = Vec::with_capacity(segs + 1);
        let disp = 1.0 + s.structure * 4.5 + ch as f32 * 0.35;
        let phase_off = if ch == 0 { 0.0 } else { 1.1 };
        for j in 0..=segs {
            let u = j as f32 / segs as f32;
            let env = (u * std::f32::consts::PI).sin();
            let fundamental = (u * std::f32::consts::PI + st.phase + phase_off).sin();
            let overtone = (u * std::f32::consts::PI * disp - st.phase * 1.4).sin() * (0.25 + 0.55 * s.brightness);
            let y = cy + env * (fundamental + overtone * 0.5) * amp_max * (0.14 + e_sum * 1.45 * matter_vis);
            pts.push(pos2(x0 + (x1 - x0) * u, y));
        }
        let col = if ch == 0 { k.blue } else { alpha(k.yellow, 0.85) };
        p.add(egui::Shape::line(pts, stroke(if ch == 0 { 2.1 } else { 1.4 }, col)));
    }

    // Pluck node marker at `position`
    let px = x0 + (x1 - x0) * s.position.clamp(0.05, 0.95);
    disc(p, pos2(px, cy), 4.0 + st.peak * 3.0, k.yellow);
    ring(p, pos2(px, cy), 4.0 + st.peak * 3.0, stroke(1.2, k.ink));
}

fn draw_formant_sculpture(p: &Painter, r: Rect, s: &Settings, st: &SculptureState, k: &Look) {
    let x0 = r.min.x + r.width() * 0.12;
    let x1 = r.max.x - r.width() * 0.12;
    let y_bot = r.max.y - r.height() * 0.18;
    let max_h = r.height() * 0.62;
    let step = (x1 - x0) / TELEMETRY_BANDS as f32;
    let bar_w = (step * 0.56).clamp(6.0, 26.0);
    let matter_vis = 0.30 + 0.70 * s.matter;

    let mut crown = Vec::with_capacity(TELEMETRY_BANDS);
    for i in 0..TELEMETRY_BANDS {
        let bx = x0 + step * (i as f32 + 0.5);
        let e = st.bands[i].min(1.2);
        let bh = (max_h * (0.12 + e * 0.95 * matter_vis)).min(max_h);
        let bar = Rect::from_min_max(pos2(bx - bar_w * 0.5, y_bot - bh), pos2(bx + bar_w * 0.5, y_bot));
        let col = if e > 0.68 {
            alpha(k.yellow, 0.88)
        } else {
            alpha(k.blue, 0.35 + 0.55 * e)
        };
        slab(p, bar, 2.5, col, stroke(0.8, alpha(k.ink, 0.25)));
        crown.push(pos2(bx, y_bot - bh));
    }
    p.add(egui::Shape::line(crown, stroke(1.8, k.ink)));
}

fn draw_grains(p: &Painter, r: Rect, s: &Settings, st: &SculptureState, k: &Look) {
    let pad_x = 18.0f32.min(r.width() * 0.08);
    let pad_y = 14.0f32.min(r.height() * 0.14);
    let gx0 = r.min.x + pad_x;
    let gx1 = r.max.x - pad_x;
    let gy0 = r.min.y + pad_y;
    let gy1 = r.max.y - pad_y;
    let max_r = (r.height() * 0.075).clamp(3.0, 9.0);

    for i in 0..MAX_GRAINS {
        let flags = st.grain_flags[i];
        let active = (flags & 1) != 0;
        let reverse = (flags & 2) != 0;
        let en = st.grain_energy[i];
        if !active || en < 0.015 {
            continue;
        }
        let x = gx0 + (gx1 - gx0) * st.grain_pos[i];
        // Pan in [-1, 1] maps cleanly across vertical stereo plane
        let y = gy0 + (gy1 - gy0) * (0.5 - st.grain_pan[i] * 0.44);
        let rad = (2.2 + en * max_r).clamp(2.2, max_r + 2.0);
        let fill = if s.freeze {
            alpha(k.yellow, 0.45 + 0.55 * en)
        } else if reverse {
            alpha(k.red, 0.45 + 0.55 * en)
        } else {
            alpha(k.blue, 0.35 + 0.60 * en)
        };

        if reverse {
            // Crisp left-pointing Bauhaus triangle for reverse grains
            let pts = vec![pos2(x - rad * 1.15, y), pos2(x + rad * 0.9, y - rad * 0.9), pos2(x + rad * 0.9, y + rad * 0.9)];
            p.add(egui::Shape::convex_polygon(pts, fill, stroke(0.8, alpha(k.ink, 0.55))));
        } else {
            disc(p, pos2(x, y), rad, fill);
            ring(p, pos2(x, y), rad, stroke(0.8, alpha(k.ink, 0.45)));
        }
    }
}
