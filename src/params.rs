//! Automatable parameters, plain-value preset bridge, and lock-free audio <-> UI channel.

use crate::dsp::engine::Settings;
use crate::dsp::fracture::{MAX_GRAINS, MediaMode};
use crate::dsp::maestro::{NUM_SCENES, SCENE_CHANNELS, Scene, SceneBank, SceneCurve};
use crate::dsp::matter::{BodyMode, TELEMETRY_BANDS};
use crate::dsp::seed::SeedMode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use truce::prelude::*;

#[derive(ParamEnum)]
pub enum MediaP {
    #[name = "Clear"]
    Clear,
    #[name = "Warm Tape"]
    WarmTape,
    #[name = "Cassette"]
    Cassette,
    #[name = "12-Bit"]
    TwelveBit,
}

#[derive(ParamEnum)]
pub enum BodyP {
    #[name = "Modal"]
    Modal,
    #[name = "Sympathetic"]
    Sympathetic,
    #[name = "String"]
    String,
    #[name = "Formant"]
    Formant,
}

#[derive(ParamEnum)]
pub enum SeedP {
    #[name = "Off"]
    Off,
    #[name = "Pluck"]
    Pluck,
    #[name = "Formant"]
    Formant,
    #[name = "FM"]
    Fm,
    #[name = "Ghost"]
    Ghost,
}

#[derive(ParamEnum)]
pub enum CurveP {
    #[name = "Smooth"]
    Smooth,
    #[name = "Linear"]
    Linear,
    #[name = "Snap"]
    Snap,
}

impl EmilieParams {
    fn fmt_pct(&self, v: f64) -> String {
        format!("{:.0}%", v * 100.0)
    }

    fn fmt_size(&self, v: f64) -> String {
        if v < 0.30 {
            format!("rev {:.0}%", (0.30 - v) / 0.30 * 100.0)
        } else {
            format!("{:.0}%", (v - 0.30) / 0.70 * 100.0)
        }
    }

    fn fmt_st(&self, v: f64) -> String {
        if v.abs() < 0.05 { "0 st".into() } else { format!("{v:+.1} st") }
    }

    fn fmt_note(&self, v: f64) -> String {
        const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        let n = v.round() as i32;
        let pc = n.rem_euclid(12) as usize;
        let oct = n / 12 - 1;
        let cents = ((v - n as f64) * 100.0).round() as i32;
        if cents == 0 {
            format!("{}{oct}", NAMES[pc])
        } else {
            format!("{}{oct} {cents:+}c", NAMES[pc])
        }
    }

    fn fmt_hz(&self, v: f64) -> String {
        if v >= 1000.0 { format!("{:.2} kHz", v * 0.001) } else { format!("{:.0} Hz", v) }
    }

    fn fmt_rate(&self, v: f64) -> String {
        if v < 1.0 { format!("{v:.2} Hz") } else { format!("{v:.1} Hz") }
    }

    fn fmt_morph(&self, v: f64) -> String {
        if v < 0.15 {
            "LP".into()
        } else if (v - 0.5).abs() < 0.12 {
            "BP".into()
        } else if v > 0.85 {
            "HP".into()
        } else if v < 0.5 {
            format!("LP/BP {:.0}%", v * 200.0)
        } else {
            format!("BP/HP {:.0}%", (v - 0.5) * 200.0)
        }
    }

    fn fmt_deja_vu(&self, v: f64) -> String {
        if (0.47..=0.53).contains(&v) {
            "Lock".into()
        } else if v < 0.47 {
            format!("New {:.0}%", (1.0 - v / 0.47) * 100.0)
        } else {
            format!("Jump {:.0}%", ((v - 0.53) / 0.47) * 100.0)
        }
    }
}

#[derive(Params)]
pub struct EmilieParams {
    // ---- Maestro — Scene Trajectory --------------------------------------
    /// Single-gesture continuous morph across Scenes A -> B -> C -> D.
    #[param(name = "Trajectory", group = "Maestro", range = "linear(0, 1)", default = 0.0, format = "fmt_pct")]
    pub trajectory: FloatParam,
    /// How strongly the 4 photographed scenes steer the core DSP.
    #[param(name = "Scene Depth", short_name = "Depth", group = "Maestro", range = "linear(0, 1)", default = 0.65, format = "fmt_pct")]
    pub scene_depth: FloatParam,
    #[param(name = "Scene Curve", short_name = "Curve", group = "Maestro", default = 0)]
    pub scene_curve: EnumParam<CurveP>,

    // ---- Time — Fracture (Granular & Media) ------------------------------
    #[param(name = "Density", group = "Time", range = "linear(0, 1)", default = 0.42, format = "fmt_pct")]
    pub density: FloatParam,
    #[param(name = "Time", group = "Time", range = "linear(0, 1)", default = 0.35, format = "fmt_pct")]
    pub time: FloatParam,
    #[param(name = "Size", group = "Time", range = "linear(0, 1)", default = 0.56, format = "fmt_size")]
    pub size: FloatParam,
    #[param(name = "Shape", group = "Time", range = "linear(0, 1)", default = 0.62, format = "fmt_pct")]
    pub shape: FloatParam,
    #[param(name = "Pitch", group = "Time", range = "linear(-24, 24)", default = 0.0, format = "fmt_st")]
    pub pitch: FloatParam,
    #[param(name = "Scatter", group = "Time", range = "linear(0, 1)", default = 0.25, format = "fmt_pct")]
    pub scatter: FloatParam,
    #[param(name = "Media", group = "Time", default = 1)]
    pub media: EnumParam<MediaP>,
    #[param(name = "Freeze", group = "Time", default = 0)]
    pub freeze: BoolParam,

    // ---- Matter — Resonator, Formants & Dual Filter ----------------------
    #[param(name = "Matter", group = "Matter", range = "linear(0, 1)", default = 0.52, format = "fmt_pct")]
    pub matter: FloatParam,
    #[param(name = "Body", group = "Matter", default = 1)]
    pub body: EnumParam<BodyP>,
    #[param(name = "Tune", group = "Matter", range = "linear(24, 96)", default = 57.0, format = "fmt_note")]
    pub tune: FloatParam,
    #[param(name = "Structure", group = "Matter", range = "linear(0, 1)", default = 0.28, format = "fmt_pct")]
    pub structure: FloatParam,
    #[param(name = "Brightness", short_name = "Bright", group = "Matter", range = "linear(0, 1)", default = 0.58, format = "fmt_pct")]
    pub brightness: FloatParam,
    #[param(name = "Damping", short_name = "Damp", group = "Matter", range = "linear(0, 1)", default = 0.52, format = "fmt_pct")]
    pub damping: FloatParam,
    #[param(name = "Position", short_name = "Pos", group = "Matter", range = "linear(0, 1)", default = 0.42, format = "fmt_pct")]
    pub position: FloatParam,
    #[param(name = "Filter", group = "Matter", range = "skewed(20, 18000, 0.32)", default = 9500.0, format = "fmt_hz")]
    pub filter: FloatParam,
    #[param(name = "Filter Morph", short_name = "Morph", group = "Matter", range = "linear(0, 1)", default = 0.12, format = "fmt_morph")]
    pub filter_morph: FloatParam,
    #[param(name = "Drive", group = "Matter", range = "linear(0, 1)", default = 0.18, format = "fmt_pct")]
    pub drive: FloatParam,

    // ---- Memory — Seed, Living Feedback & Pulse --------------------------
    #[param(name = "Seed", group = "Memory", default = 0)]
    pub seed: EnumParam<SeedP>,
    #[param(name = "Seed Level", short_name = "Seed Lvl", group = "Memory", range = "linear(0, 1)", default = 0.55, format = "fmt_pct")]
    pub seed_level: FloatParam,
    #[param(name = "Feedback", group = "Memory", range = "linear(0, 1)", default = 0.28, format = "fmt_pct")]
    pub feedback: FloatParam,
    #[param(name = "Fold", group = "Memory", range = "linear(0, 1)", default = 0.15, format = "fmt_pct")]
    pub fold: FloatParam,
    #[param(name = "Pulse Rate", short_name = "Rate", group = "Memory", range = "skewed(0.05, 16, 0.35)", default = 1.6, format = "fmt_rate")]
    pub pulse_rate: FloatParam,
    #[param(name = "Deja Vu", group = "Memory", range = "linear(0, 1)", default = 0.50, format = "fmt_deja_vu")]
    pub deja_vu: FloatParam,
    #[param(name = "Pulse Depth", short_name = "Pulse", group = "Memory", range = "linear(0, 1)", default = 0.18, format = "fmt_pct")]
    pub pulse_depth: FloatParam,
    #[param(name = "Listen", group = "Memory", range = "linear(0, 1)", default = 0.35, format = "fmt_pct")]
    pub listen_depth: FloatParam,

    // ---- Body — Vactrol Skin, Space & Output -----------------------------
    #[param(name = "Vactrol", group = "Body", range = "linear(0, 1)", default = 0.25, format = "fmt_pct")]
    pub vactrol: FloatParam,
    #[param(name = "Vactrol Decay", short_name = "Decay", group = "Body", range = "linear(0, 1)", default = 0.48, format = "fmt_pct")]
    pub vactrol_decay: FloatParam,
    #[param(name = "Space", group = "Body", range = "linear(0, 1)", default = 0.30, format = "fmt_pct")]
    pub space: FloatParam,
    #[param(name = "Mix", group = "Body", range = "linear(0, 1)", default = 0.65, format = "fmt_pct")]
    pub mix: FloatParam,
    #[param(name = "Output", group = "Body", range = "linear(-24, 12)", default = 0.0, unit = "dB")]
    pub output: FloatParam,
    /// Immediately discharges voices, buffers, and feedback for ~150 ms.
    #[param(name = "Panic", group = "Body", default = 0)]
    pub panic: BoolParam,

    #[skip]
    pub ui: Arc<UiShared>,
}

/// Ordered parameter keys for preset serialization and round-trip testing.
pub const KEYS: [&str; 35] = [
    "trajectory",
    "scene_depth",
    "scene_curve",
    "density",
    "time",
    "size",
    "shape",
    "pitch",
    "scatter",
    "media",
    "freeze",
    "matter",
    "body",
    "tune",
    "structure",
    "brightness",
    "damping",
    "position",
    "filter",
    "filter_morph",
    "drive",
    "seed",
    "seed_level",
    "feedback",
    "fold",
    "pulse_rate",
    "deja_vu",
    "pulse_depth",
    "listen_depth",
    "vactrol",
    "vactrol_decay",
    "space",
    "mix",
    "output",
    "panic",
];

pub const IDS: [EmilieParamsParamId; 35] = [
    EmilieParamsParamId::Trajectory,
    EmilieParamsParamId::SceneDepth,
    EmilieParamsParamId::SceneCurve,
    EmilieParamsParamId::Density,
    EmilieParamsParamId::Time,
    EmilieParamsParamId::Size,
    EmilieParamsParamId::Shape,
    EmilieParamsParamId::Pitch,
    EmilieParamsParamId::Scatter,
    EmilieParamsParamId::Media,
    EmilieParamsParamId::Freeze,
    EmilieParamsParamId::Matter,
    EmilieParamsParamId::Body,
    EmilieParamsParamId::Tune,
    EmilieParamsParamId::Structure,
    EmilieParamsParamId::Brightness,
    EmilieParamsParamId::Damping,
    EmilieParamsParamId::Position,
    EmilieParamsParamId::Filter,
    EmilieParamsParamId::FilterMorph,
    EmilieParamsParamId::Drive,
    EmilieParamsParamId::Seed,
    EmilieParamsParamId::SeedLevel,
    EmilieParamsParamId::Feedback,
    EmilieParamsParamId::Fold,
    EmilieParamsParamId::PulseRate,
    EmilieParamsParamId::DejaVu,
    EmilieParamsParamId::PulseDepth,
    EmilieParamsParamId::ListenDepth,
    EmilieParamsParamId::Vactrol,
    EmilieParamsParamId::VactrolDecay,
    EmilieParamsParamId::Space,
    EmilieParamsParamId::Mix,
    EmilieParamsParamId::Output,
    EmilieParamsParamId::Panic,
];

/// Plain parameter value bag for offline rendering and preset evaluation.
#[derive(Clone, Debug)]
pub struct Values(pub [f64; KEYS.len()]);

impl Values {
    pub fn set(&mut self, key: &str, val: f64) -> bool {
        if let Some(idx) = KEYS.iter().position(|&k| k == key) {
            self.0[idx] = val;
            true
        } else {
            false
        }
    }

    pub fn get(&self, key: &str) -> f64 {
        let idx = KEYS.iter().position(|&k| k == key).expect("known key");
        self.0[idx]
    }

    pub fn settings(&self) -> Settings {
        let f = |i: usize| self.0[i] as f32;
        let u = |i: usize| self.0[i].round().max(0.0) as usize;
        let b = |i: usize| self.0[i] >= 0.5;
        Settings {
            trajectory: f(0),
            scene_depth: f(1),
            scene_curve: SceneCurve::from_index(u(2)),
            density: f(3),
            time: f(4),
            size: f(5),
            shape: f(6),
            pitch_st: f(7),
            scatter: f(8),
            media: MediaMode::from_index(u(9)),
            freeze: b(10),
            matter: f(11),
            body: BodyMode::from_index(u(12)),
            tune_note: f(13),
            structure: f(14),
            brightness: f(15),
            damping: f(16),
            position: f(17),
            filter_hz: f(18),
            filter_morph: f(19),
            drive: f(20),
            seed: SeedMode::from_index(u(21)),
            seed_level: f(22),
            feedback: f(23),
            fold: f(24),
            pulse_rate: f(25),
            deja_vu: f(26),
            pulse_depth: f(27),
            listen_depth: f(28),
            vactrol: f(29),
            vactrol_decay: f(30),
            space: f(31),
            mix: f(32),
            output_db: f(33),
        }
    }
}

impl EmilieParams {
    pub fn values(&self) -> Values {
        let mut out = [0.0f64; KEYS.len()];
        for (i, &id) in IDS.iter().enumerate() {
            out[i] = self.get_plain(id.into()).unwrap_or(0.0);
        }
        Values(out)
    }

    /// Snapshot live parameter values directly on the audio thread (allocation-free).
    #[inline]
    pub fn settings(&self) -> Settings {
        self.values().settings()
    }

    /// Capture current live parameters into an 8-channel `Scene` snapshot.
    pub fn capture_current_scene(&self) -> Scene {
        let s = self.settings();
        let filt_hz = s.filter_hz.clamp(80.0, 18_000.0);
        let filt_norm = ((filt_hz.log2() - 6.321_928) / (14.135_709 - 6.321_928)).clamp(0.0, 1.0);
        let pitch_norm = ((s.pitch_st + 24.0) / 48.0).clamp(0.0, 1.0);
        Scene::new([
            s.density,
            s.size,
            pitch_norm,
            s.matter,
            s.structure,
            filt_norm,
            s.drive,
            s.feedback,
        ])
    }
}

/// Lock-free audio <-> UI channel: measured DSP telemetry, 4 custom scenes,
/// 3-mode Wada palette index (0 = Paper, 1 = Lamp, 2 = Night), and panic/preset epoch.
pub struct UiShared {
    // Measured live grain telemetry (packed into Atomics, zero alloc)
    pub grain_pos: [AtomicU32; MAX_GRAINS],
    pub grain_pan: [AtomicU32; MAX_GRAINS],
    pub grain_energy: [AtomicU32; MAX_GRAINS],
    pub grain_flags: [AtomicU32; MAX_GRAINS], // bit0 = active, bit1 = reverse

    // Measured 8-band resonator/formant energy
    pub bands: [AtomicU32; TELEMETRY_BANDS],

    // Measured physical envelopes & gesture cursor
    pub vactrol_open: AtomicU32,
    pub effective_trajectory: AtomicU32,
    pub listen_env: AtomicU32,
    pub pulse_val: AtomicU32,
    pub peak: [AtomicU32; 2],

    // 4 Scenes stored lock-free so editor Capture & preset load sync to audio thread
    pub scenes: [[AtomicU32; SCENE_CHANNELS]; NUM_SCENES],
    pub scenes_version: AtomicU64,

    // Palette mode: 0 = Paper, 1 = Lamp, 2 = Night (persisted in state)
    pub theme: AtomicU32,

    // Bumped by editor on Panic button or preset load to discharge tails cleanly
    pub panic_epoch: AtomicU32,
}

impl Default for UiShared {
    fn default() -> Self {
        let bank = SceneBank::default();
        let scenes = std::array::from_fn(|s| std::array::from_fn(|c| AtomicU32::new(bank.scenes[s].values[c].to_bits())));
        Self {
            grain_pos: std::array::from_fn(|_| AtomicU32::new(0)),
            grain_pan: std::array::from_fn(|_| AtomicU32::new(0)),
            grain_energy: std::array::from_fn(|_| AtomicU32::new(0)),
            grain_flags: std::array::from_fn(|_| AtomicU32::new(0)),
            bands: std::array::from_fn(|_| AtomicU32::new(0)),
            vactrol_open: AtomicU32::new(1.0f32.to_bits()),
            effective_trajectory: AtomicU32::new(0.0f32.to_bits()),
            listen_env: AtomicU32::new(0.0f32.to_bits()),
            pulse_val: AtomicU32::new(0.5f32.to_bits()),
            peak: [AtomicU32::new(0), AtomicU32::new(0)],
            scenes,
            scenes_version: AtomicU64::new(1),
            theme: AtomicU32::new(0),
            panic_epoch: AtomicU32::new(0),
        }
    }
}

impl UiShared {
    pub fn store_scenes(&self, bank: &SceneBank) {
        for s in 0..NUM_SCENES {
            for c in 0..SCENE_CHANNELS {
                store_f32(&self.scenes[s][c], bank.scenes[s].values[c].clamp(0.0, 1.0));
            }
        }
        self.scenes_version.fetch_add(1, Ordering::Release);
    }

    pub fn store_one_scene(&self, idx: usize, scene: Scene) {
        if idx >= NUM_SCENES {
            return;
        }
        for c in 0..SCENE_CHANNELS {
            store_f32(&self.scenes[idx][c], scene.values[c].clamp(0.0, 1.0));
        }
        self.scenes_version.fetch_add(1, Ordering::Release);
    }

    pub fn load_scenes(&self) -> SceneBank {
        let scenes = std::array::from_fn(|s| Scene::new(std::array::from_fn(|c| load_f32(&self.scenes[s][c]).clamp(0.0, 1.0))));
        SceneBank { scenes }
    }

    pub fn theme_mode(&self) -> u8 {
        (self.theme.load(Ordering::Relaxed) as u8).min(2)
    }

    pub fn set_theme_mode(&self, mode: u8) {
        self.theme.store(u32::from(mode.min(2)), Ordering::Relaxed);
        self.scenes_version.fetch_add(1, Ordering::Release);
    }

    pub fn trigger_panic(&self) {
        self.panic_epoch.fetch_add(1, Ordering::Release);
    }
}

#[inline(always)]
pub fn store_f32(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

#[inline(always)]
pub fn raise_f32(a: &AtomicU32, v: f32) {
    if v > load_f32(a) {
        store_f32(a, v);
    }
}

#[inline(always)]
pub fn take_f32(a: &AtomicU32) -> f32 {
    f32::from_bits(a.swap(0, Ordering::Relaxed))
}

#[inline(always)]
pub fn load_f32(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}
