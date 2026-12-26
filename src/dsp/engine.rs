//! Top-level real-time DSP Engine for EMILIE.
//!
//! Coordinates all five physical layers:
//!   1. `SeedAndListen`  (optional internal voice/autonomous cloud + Listen analyzer)
//!   2. `Fracture`       (16-grain stereo granular engine + 4 media patinas)
//!   3. `Matter`         (Modal / Sympathetic / Dispersive String / 20-Band Formant + 2x-OS Dual Filter/Folder)
//!   4. `SkinAndMemory`  (2nd-order Vactrol LPG + 2x-OS living dub feedback + Cavity Space + Limiter)
//!   5. `Maestro`        (4-Scene Keyframer Trajectory + Pulse/Déjà Vu + Listen/MIDI gesture)
//!
//! Includes:
//! - Parameter smoothing (`Smoother`, snaps cleanly to target for zero idle CPU).
//! - Clean 150 ms Panic fade & full state discharge (MIDI CC 120, Panic button, or preset switch).
//! - Sleep-on-silence (`< -110 dBFS` for 0.5 s when idle and not autonomous).
//! - Zero heap allocations, zero locks, and finite-input guards in `process`.

use crate::dsp::fracture::{Fracture, FractureParams, GrainTelemetry, MAX_GRAINS, MediaMode};
use crate::dsp::maestro::{
    CH_DENSITY, CH_DRIVE, CH_FEEDBACK, CH_FILTER, CH_MATTER, CH_PITCH, CH_SIZE, CH_STRUCTURE, Maestro, SceneBank, SceneCurve,
};
use crate::dsp::math::{Smoother, crossfade, db_to_gain, sanitize};
use crate::dsp::matter::{BodyMode, Matter, MatterParams, TELEMETRY_BANDS};
use crate::dsp::seed::{SeedAndListen, SeedMode};
use crate::dsp::skin::SkinAndMemory;

/// Plain-value parameter snapshot passed from `Params` into `Engine` once per block.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    // Group 1 — Time (Fracture)
    pub density: f32,
    pub time: f32,
    pub size: f32,
    pub shape: f32,
    pub pitch_st: f32,
    pub scatter: f32,
    pub media: MediaMode,
    pub freeze: bool,

    // Group 2 — Matter (Resonator, Formant & Dual Filter)
    pub matter: f32,
    pub body: BodyMode,
    pub tune_note: f32,
    pub structure: f32,
    pub brightness: f32,
    pub damping: f32,
    pub position: f32,
    pub filter_hz: f32,
    pub filter_morph: f32,
    pub drive: f32,

    // Group 3 — Memory (Seed, Feedback & Pulse)
    pub seed: SeedMode,
    pub seed_level: f32,
    pub feedback: f32,
    pub fold: f32,
    pub pulse_rate: f32,
    pub deja_vu: f32,
    pub pulse_depth: f32,
    pub listen_depth: f32,

    // Group 4 — Body (Skin / Vactrol, Space & Mix)
    pub vactrol: f32,
    pub vactrol_decay: f32,
    pub space: f32,
    pub mix: f32,
    pub output_db: f32,

    // Maestro — Scene Rail
    pub trajectory: f32,
    pub scene_depth: f32,
    pub scene_curve: SceneCurve,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            density: 0.42,
            time: 0.35,
            size: 0.56,
            shape: 0.62,
            pitch_st: 0.0,
            scatter: 0.25,
            media: MediaMode::WarmTape,
            freeze: false,
            matter: 0.52,
            body: BodyMode::Modal,
            tune_note: 57.0, // A3 = 220 Hz
            structure: 0.28,
            brightness: 0.58,
            damping: 0.52,
            position: 0.42,
            filter_hz: 9500.0,
            filter_morph: 0.12,
            drive: 0.18,
            seed: SeedMode::Off,
            seed_level: 0.55,
            feedback: 0.28,
            fold: 0.15,
            pulse_rate: 1.6,
            deja_vu: 0.50,
            pulse_depth: 0.18,
            listen_depth: 0.35,
            vactrol: 0.25,
            vactrol_decay: 0.48,
            space: 0.30,
            mix: 0.65,
            output_db: 0.0,
            trajectory: 0.0,
            scene_depth: 0.65,
            scene_curve: SceneCurve::Smooth,
        }
    }
}

/// Lock-free telemetry snapshot published once per audio block for the sculpture UI.
#[derive(Clone, Copy, Debug)]
pub struct TelemetrySnapshot {
    pub grains: [GrainTelemetry; MAX_GRAINS],
    pub bands: [f32; TELEMETRY_BANDS],
    pub vactrol_open: f32,
    pub effective_trajectory: f32,
    pub listen_env: f32,
    pub pulse_val: f32,
    pub peak_l: f32,
    pub peak_r: f32,
    pub sleeping: bool,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            grains: [GrainTelemetry::default(); MAX_GRAINS],
            bands: [0.0; TELEMETRY_BANDS],
            vactrol_open: 1.0,
            effective_trajectory: 0.0,
            listen_env: 0.0,
            pulse_val: 0.5,
            peak_l: 0.0,
            peak_r: 0.0,
            sleeping: false,
        }
    }
}

/// Complete real-time EMILIE DSP engine.
pub struct Engine {
    sr: f32,
    settings: Settings,

    seed: SeedAndListen,
    fracture: Fracture,
    matter: Matter,
    skin: SkinAndMemory,
    pub maestro: Maestro,

    // Smoothed controls (snap cleanly when settled)
    sm_density: Smoother,
    sm_time: Smoother,
    sm_size: Smoother,
    sm_shape: Smoother,
    sm_pitch: Smoother,
    sm_scatter: Smoother,
    sm_matter: Smoother,
    sm_tune: Smoother,
    sm_structure: Smoother,
    sm_brightness: Smoother,
    sm_damping: Smoother,
    sm_position: Smoother,
    sm_filter_log: Smoother,
    sm_filter_morph: Smoother,
    sm_drive: Smoother,
    sm_seed_level: Smoother,
    sm_feedback: Smoother,
    sm_fold: Smoother,
    sm_vactrol: Smoother,
    sm_vactrol_decay: Smoother,
    sm_space: Smoother,
    sm_mix: Smoother,
    sm_output: Smoother,
    sm_trajectory: Smoother,
    sm_scene_depth: Smoother,

    // MIDI pitch override tracking (note_on locks resonator pitch; moving Tune knob returns to manual)
    midi_pitch_active: bool,
    last_tune_knob: f32,
    midi_gate_env: f32,

    // Panic discharge state (~5 ms fade-out + ~145 ms silence hold)
    panic_fade_samples: u32,
    panic_hold_samples: u32,
    panic_fade_len: u32,
    panic_hold_len: u32,

    // Sleep-on-silence detector (`performance.md` #10)
    quiet_samples: u32,
    sleep_threshold_samples: u32,
    sleeping: bool,

    // Control-rate caches (`performance.md` #3)
    ctrl_tick: u32,
    cached_scene_vals: [f32; 8],
    cached_pulse_val: f32,
    last_filt_log_in: f32,
    cached_filt_hz: f32,

    // Latest measured UI telemetry
    telemetry: TelemetrySnapshot,
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        let sr = (sample_rate as f32).clamp(8000.0, 384_000.0);
        let d = Settings::default();
        let sm = |v: f32| Smoother::new(v, 14.0, sr);
        Self {
            sr,
            settings: d,
            seed: SeedAndListen::new(sr),
            fracture: Fracture::new(sr),
            matter: Matter::new(sr),
            skin: SkinAndMemory::new(sr),
            maestro: Maestro::new(sr),
            sm_density: sm(d.density),
            sm_time: sm(d.time),
            sm_size: sm(d.size),
            sm_shape: sm(d.shape),
            sm_pitch: sm(d.pitch_st),
            sm_scatter: sm(d.scatter),
            sm_matter: sm(d.matter),
            sm_tune: Smoother::new(d.tune_note, 6.0, sr),
            sm_structure: sm(d.structure),
            sm_brightness: sm(d.brightness),
            sm_damping: sm(d.damping),
            sm_position: sm(d.position),
            sm_filter_log: sm(d.filter_hz.max(20.0).log2()),
            sm_filter_morph: sm(d.filter_morph),
            sm_drive: sm(d.drive),
            sm_seed_level: sm(d.seed_level),
            sm_feedback: sm(d.feedback),
            sm_fold: sm(d.fold),
            sm_vactrol: sm(d.vactrol),
            sm_vactrol_decay: sm(d.vactrol_decay),
            sm_space: sm(d.space),
            sm_mix: sm(d.mix),
            sm_output: sm(db_to_gain(d.output_db)),
            sm_trajectory: Smoother::new(d.trajectory, 18.0, sr),
            sm_scene_depth: sm(d.scene_depth),
            midi_pitch_active: false,
            last_tune_knob: d.tune_note,
            midi_gate_env: 0.0,
            panic_fade_samples: 0,
            panic_hold_samples: 0,
            panic_fade_len: (0.005 * sr).max(16.0) as u32,
            panic_hold_len: (0.145 * sr).max(64.0) as u32,
            quiet_samples: 0,
            sleep_threshold_samples: (0.50 * sr) as u32,
            sleeping: false,
            ctrl_tick: 0,
            cached_scene_vals: SceneBank::default().scenes[0].values,
            cached_pulse_val: 0.5,
            last_filt_log_in: -1.0,
            cached_filt_hz: d.filter_hz,
            telemetry: TelemetrySnapshot::default(),
        }
    }

    pub fn host_rate(&self) -> f64 {
        f64::from(self.sr)
    }

    pub fn latency(&self) -> u32 {
        0
    }

    pub fn is_sleeping(&self) -> bool {
        self.sleeping
    }

    pub fn set_scenes(&mut self, bank: SceneBank) {
        self.maestro.bank = bank;
        self.ctrl_tick = 0;
        self.wake();
    }

    pub fn scenes(&self) -> SceneBank {
        self.maestro.bank
    }

    pub fn wake(&mut self) {
        self.sleeping = false;
        self.quiet_samples = 0;
    }

    /// Update target settings (called once per audio block, zero allocation).
    pub fn set(&mut self, s: &Settings) {
        if (s.tune_note - self.last_tune_knob).abs() > 0.05 {
            self.last_tune_knob = s.tune_note;
            self.midi_pitch_active = false;
        }
        // Wake if switching into autonomous Ghost mode or unfreezing / moving core controls
        if s.seed == SeedMode::Ghost && s.seed_level > 0.005 {
            self.wake();
        }
        if (s.mix - self.settings.mix).abs() > 1e-4
            || (s.trajectory - self.settings.trajectory).abs() > 1e-4
            || (s.matter - self.settings.matter).abs() > 1e-4
            || (s.feedback - self.settings.feedback).abs() > 1e-4
        {
            self.wake();
        }

        self.settings = *s;
        self.sm_density.set_target(s.density);
        self.sm_time.set_target(s.time);
        self.sm_size.set_target(s.size);
        self.sm_shape.set_target(s.shape);
        self.sm_pitch.set_target(s.pitch_st);
        self.sm_scatter.set_target(s.scatter);
        self.sm_matter.set_target(s.matter);
        if !self.midi_pitch_active {
            self.sm_tune.set_target(s.tune_note);
        }
        self.sm_structure.set_target(s.structure);
        self.sm_brightness.set_target(s.brightness);
        self.sm_damping.set_target(s.damping);
        self.sm_position.set_target(s.position);
        self.sm_filter_log.set_target(s.filter_hz.clamp(20.0, 20_000.0).log2());
        self.sm_filter_morph.set_target(s.filter_morph);
        self.sm_drive.set_target(s.drive);
        self.sm_seed_level.set_target(s.seed_level);
        self.sm_feedback.set_target(s.feedback);
        self.sm_fold.set_target(s.fold);
        self.sm_vactrol.set_target(s.vactrol);
        self.sm_vactrol_decay.set_target(s.vactrol_decay);
        self.sm_space.set_target(s.space);
        self.sm_mix.set_target(s.mix);
        self.sm_output.set_target(db_to_gain(s.output_db.clamp(-24.0, 12.0)));
        self.sm_trajectory.set_target(s.trajectory);
        self.sm_scene_depth.set_target(s.scene_depth);
    }

    /// Snap all smoothers immediately (used in reset / offline test initialization).
    pub fn snap_smoothers(&mut self) {
        let s = self.settings;
        self.sm_density.reset(s.density);
        self.sm_time.reset(s.time);
        self.sm_size.reset(s.size);
        self.sm_shape.reset(s.shape);
        self.sm_pitch.reset(s.pitch_st);
        self.sm_scatter.reset(s.scatter);
        self.sm_matter.reset(s.matter);
        self.sm_tune.reset(if self.midi_pitch_active { self.seed.midi_note().unwrap_or(s.tune_note) } else { s.tune_note });
        self.sm_structure.reset(s.structure);
        self.sm_brightness.reset(s.brightness);
        self.sm_damping.reset(s.damping);
        self.sm_position.reset(s.position);
        self.sm_filter_log.reset(s.filter_hz.clamp(20.0, 20_000.0).log2());
        self.sm_filter_morph.reset(s.filter_morph);
        self.sm_drive.reset(s.drive);
        self.sm_seed_level.reset(s.seed_level);
        self.sm_feedback.reset(s.feedback);
        self.sm_fold.reset(s.fold);
        self.sm_vactrol.reset(s.vactrol);
        self.sm_vactrol_decay.reset(s.vactrol_decay);
        self.sm_space.reset(s.space);
        self.sm_mix.reset(s.mix);
        self.sm_output.reset(db_to_gain(s.output_db.clamp(-24.0, 12.0)));
        self.sm_trajectory.reset(s.trajectory);
        self.sm_scene_depth.reset(s.scene_depth);
        self.ctrl_tick = 0;
        self.last_filt_log_in = -1.0;
    }

    pub fn note_on(&mut self, note: u8, velocity: f32) {
        self.wake();
        self.seed.note_on(note, velocity);
        self.midi_pitch_active = true;
        let target = self.seed.midi_note().unwrap_or(f32::from(note));
        self.sm_tune.reset(target);
        self.midi_gate_env = velocity.clamp(0.15, 1.0);
    }

    pub fn note_off(&mut self, note: u8) {
        self.seed.note_off(note);
        if !self.seed.has_active_voices() {
            self.midi_gate_env = 0.0;
        }
    }

    pub fn set_pitch_bend(&mut self, norm_bipolar: f32) {
        self.seed.set_pitch_bend(norm_bipolar * 2.0);
        if self.midi_pitch_active
            && let Some(n) = self.seed.midi_note()
        {
            self.sm_tune.set_target(n);
        }
    }

    pub fn set_aftertouch(&mut self, pressure: f32) {
        self.maestro.aftertouch = sanitize(pressure).clamp(0.0, 1.0);
        if pressure > 0.01 {
            self.wake();
        }
    }

    pub fn control(&mut self, cc: u8, val: f32) {
        let v = sanitize(val).clamp(0.0, 1.0);
        match cc {
            1 => {
                self.maestro.mod_wheel = v;
                self.wake();
            }
            11 => {
                self.maestro.expression = v;
                self.wake();
            }
            120 | 123 => self.panic(),
            _ => {}
        }
    }

    /// Discharge all voices, buffers, resonators, and feedback loops, holding
    /// silence for ~150 ms (`plugins.md` Panic rule).
    pub fn panic(&mut self) {
        self.seed.reset();
        self.fracture.reset();
        self.matter.reset();
        self.skin.reset();
        self.maestro.reset();
        self.midi_gate_env = 0.0;
        self.panic_fade_samples = self.panic_fade_len;
        self.panic_hold_samples = self.panic_hold_len;
        self.quiet_samples = 0;
        self.sleeping = false;
        self.ctrl_tick = 0;
    }

    /// Hard reset (host `reset` / sample-rate init).
    pub fn reset_all(&mut self) {
        self.seed.reset();
        self.fracture.reset();
        self.matter.reset();
        self.skin.reset();
        self.maestro.reset();
        self.midi_pitch_active = false;
        self.midi_gate_env = 0.0;
        self.panic_fade_samples = 0;
        self.panic_hold_samples = 0;
        self.quiet_samples = 0;
        self.sleeping = false;
        self.snap_smoothers();
    }

    pub fn telemetry(&self) -> &TelemetrySnapshot {
        &self.telemetry
    }

    /// Process a stereo block (`in_l/in_r -> out_l/out_r`, 100% RT-safe).
    pub fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len().min(out_r.len()).min(in_l.len()).min(in_r.len());
        if n == 0 {
            return;
        }

        // Check if external audio wakes a sleeping engine
        let autonomous = self.settings.seed == SeedMode::Ghost && self.settings.seed_level > 0.005;
        if self.sleeping {
            let mut input_peak = 0.0f32;
            for i in 0..n {
                let il = sanitize(in_l[i]).abs();
                let ir = sanitize(in_r[i]).abs();
                input_peak = input_peak.max(il).max(ir);
            }
            if input_peak > 1e-5 || autonomous || self.seed.has_active_voices() || self.panic_fade_samples > 0 || self.panic_hold_samples > 0 {
                self.wake();
            } else {
                out_l[..n].fill(0.0);
                out_r[..n].fill(0.0);
                self.telemetry.peak_l = 0.0;
                self.telemetry.peak_r = 0.0;
                self.telemetry.sleeping = true;
                return;
            }
        }

        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;
        let mut last_listen_env = 0.0f32;
        let mut last_pulse_val = self.cached_pulse_val;

        let media = self.settings.media;
        let freeze = self.settings.freeze;
        let body = self.settings.body;
        let seed_mode = self.settings.seed;
        let pulse_rate = self.settings.pulse_rate;
        let deja_vu = self.settings.deja_vu;
        let pulse_depth = self.settings.pulse_depth;
        let listen_depth = self.settings.listen_depth;
        let scene_curve = self.settings.scene_curve;

        for i in 0..n {
            let dry_l = sanitize(in_l[i]);
            let dry_r = sanitize(in_r[i]);

            // Panic silence window (~150 ms total)
            if self.panic_fade_samples > 0 {
                self.panic_fade_samples -= 1;
                out_l[i] = 0.0;
                out_r[i] = 0.0;
                continue;
            }
            if self.panic_hold_samples > 0 {
                self.panic_hold_samples -= 1;
                out_l[i] = 0.0;
                out_r[i] = 0.0;
                continue;
            }

            // Advance smoothers (O(1) branch when settled)
            let base_density = self.sm_density.next();
            let time = self.sm_time.next();
            let base_size = self.sm_size.next();
            let shape = self.sm_shape.next();
            let base_pitch = self.sm_pitch.next();
            let scatter = self.sm_scatter.next();
            let base_matter = self.sm_matter.next();
            let tune_note = self.sm_tune.next();
            let base_structure = self.sm_structure.next();
            let brightness = self.sm_brightness.next();
            let damping = self.sm_damping.next();
            let position = self.sm_position.next();
            let base_filter_log = self.sm_filter_log.next();
            let filter_morph = self.sm_filter_morph.next();
            let base_drive = self.sm_drive.next();
            let seed_level = self.sm_seed_level.next();
            let base_feedback = self.sm_feedback.next();
            let fold = self.sm_fold.next();
            let vactrol = self.sm_vactrol.next();
            let vactrol_decay = self.sm_vactrol_decay.next();
            let space = self.sm_space.next();
            let mix = self.sm_mix.next();
            let output_gain = self.sm_output.next();
            let base_traj = self.sm_trajectory.next();
            let scene_depth = self.sm_scene_depth.next();

            // Pure transparent bypass when fully dry and seed is silent
            if mix <= 1e-5 && seed_mode == SeedMode::Off {
                let ol = dry_l * output_gain;
                let or = dry_r * output_gain;
                out_l[i] = ol;
                out_r[i] = or;
                peak_l = peak_l.max(ol.abs());
                peak_r = peak_r.max(or.abs());
                continue;
            }

            // Layer 1: Seed & Listen
            let (entered_l, entered_r, listen) = self.seed.process_sample(dry_l, dry_r, seed_mode, seed_level, base_structure);
            last_listen_env = listen.envelope;

            // Layer 5: Maestro evaluated at 8-sample control rate (~6 kHz @ 48 kHz)
            let mut pulse_trig = false;
            if (self.ctrl_tick & 7) == 0 {
                let (sv, pv, pt) = self.maestro.evaluate(
                    base_traj,
                    listen.envelope,
                    listen.brightness,
                    listen_depth,
                    pulse_rate * 8.0,
                    deja_vu,
                    pulse_depth,
                    scene_curve,
                );
                self.cached_scene_vals = sv;
                self.cached_pulse_val = pv;
                pulse_trig = pt;
            }
            self.ctrl_tick = self.ctrl_tick.wrapping_add(1);
            let scene_vals = self.cached_scene_vals;
            let pulse_val = self.cached_pulse_val;
            last_pulse_val = pulse_val;

            // Blend direct knobs with active Scene Keyframe via `scene_depth`
            let eff_density = crossfade(base_density, scene_vals[CH_DENSITY], scene_depth).clamp(0.0, 1.0);
            let eff_size = crossfade(base_size, scene_vals[CH_SIZE], scene_depth).clamp(0.0, 1.0);
            let scene_pitch = (scene_vals[CH_PITCH] - 0.5) * 48.0;
            let eff_pitch = crossfade(base_pitch, scene_pitch, scene_depth * 0.65).clamp(-24.0, 24.0);
            let eff_matter = crossfade(base_matter, scene_vals[CH_MATTER], scene_depth).clamp(0.0, 1.0);
            let eff_structure = crossfade(base_structure, scene_vals[CH_STRUCTURE], scene_depth).clamp(0.0, 1.0);
            let scene_filt_log = 6.321_928 + scene_vals[CH_FILTER] * (14.135_709 - 6.321_928);
            let filt_log = crossfade(base_filter_log, scene_filt_log, scene_depth);
            if (filt_log - self.last_filt_log_in).abs() > 1e-4 {
                self.last_filt_log_in = filt_log;
                self.cached_filt_hz = filt_log.exp2().clamp(20.0, 19_000.0);
            }
            let eff_filter_hz = self.cached_filt_hz;
            let eff_drive = crossfade(base_drive, scene_vals[CH_DRIVE], scene_depth).clamp(0.0, 1.0);
            let eff_feedback = crossfade(base_feedback, scene_vals[CH_FEEDBACK], scene_depth).clamp(0.0, 0.96);

            // Inject living dub feedback return into Layer 2 Fracture
            let (fb_l, fb_r) = self.skin.feedback_return();
            let frac_in_l = entered_l + fb_l;
            let frac_in_r = entered_r + fb_r;

            // Layer 2: Fracture (stereo granular + media patina)
            let fp = FractureParams {
                density: eff_density,
                time,
                size: eff_size,
                shape,
                pitch_st: eff_pitch,
                scatter,
                media,
                freeze,
            };
            let ext_trig = listen.onset || (pulse_trig && pulse_depth > 0.15);
            let (frac_l, frac_r, strike_pos) = self.fracture.process_sample(frac_in_l, frac_in_r, &fp, ext_trig, |st| self.seed.quantize_interval(st));

            // Blend direct entered signal with fractured grains when density is near zero
            let grain_blend = (eff_density * 4.5).clamp(0.0, 1.0);
            let mat_in_l = crossfade(entered_l, frac_l, grain_blend);
            let mat_in_r = crossfade(entered_r, frac_r, grain_blend);

            // Layer 3: Matter (physical resonator / formant + 2x-OS dual morphing filter/folder)
            let mp = MatterParams {
                body,
                matter_mix: eff_matter,
                tune_note,
                structure: eff_structure,
                brightness,
                damping,
                position,
                filter_hz: eff_filter_hz,
                filter_morph,
                drive: eff_drive,
            };
            let (mat_l, mat_r) = self.matter.process_sample(mat_in_l, mat_in_r, strike_pos, &mp);

            // Layer 4: Skin & Memory (Vactrol LPG + living dub feedback + cavity space + limiter)
            // Vactrol excitation merges Listen envelope, MIDI gate, autonomous presence, and Pulse
            let vactrol_excite = listen
                .envelope
                .max(self.midi_gate_env)
                .max(if autonomous { 0.45 + 0.35 * pulse_val } else { 0.0 })
                .max(if pulse_depth > 0.05 { pulse_val * pulse_depth } else { 0.0 })
                .max((mat_l.abs() + mat_r.abs()) * 0.45);
            let (wet_l, wet_r) = self.skin.process_sample(mat_l, mat_r, vactrol_excite, vactrol, vactrol_decay, eff_feedback, fold, space);

            // Equal-musicality dry/wet balance + output trim
            let final_l = crossfade(dry_l, wet_l, mix) * output_gain;
            let final_r = crossfade(dry_r, wet_r, mix) * output_gain;

            let ol = sanitize(final_l);
            let or = sanitize(final_r);
            out_l[i] = ol;
            out_r[i] = or;
            peak_l = peak_l.max(ol.abs());
            peak_r = peak_r.max(or.abs());
        }

        // Sleep-on-silence bookkeeping (`-110 dBFS ≈ 3.16e-6`)
        let block_peak = peak_l.max(peak_r);
        let smoothers_busy = !self.sm_mix.is_settled() || !self.sm_trajectory.is_settled() || !self.sm_output.is_settled();
        if block_peak < 3.16e-6 && !autonomous && !self.seed.has_active_voices() && !self.settings.freeze && !smoothers_busy && self.panic_hold_samples == 0 {
            self.quiet_samples = self.quiet_samples.saturating_add(n as u32);
            if self.quiet_samples >= self.sleep_threshold_samples {
                self.sleeping = true;
            }
        } else {
            self.quiet_samples = 0;
        }

        // Update measured telemetry snapshot (allocation-free)
        self.fracture.telemetry(&mut self.telemetry.grains);
        self.telemetry.bands = self.matter.bands;
        self.telemetry.vactrol_open = self.skin.vactrol.openness;
        self.telemetry.effective_trajectory = self.maestro.effective_trajectory;
        self.telemetry.listen_env = last_listen_env;
        self.telemetry.pulse_val = last_pulse_val;
        self.telemetry.peak_l = peak_l;
        self.telemetry.peak_r = peak_r;
        self.telemetry.sleeping = self.sleeping;
    }
}
