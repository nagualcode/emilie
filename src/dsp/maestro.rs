//! Layer 5 — Maestro (4-Scene Keyframer + Pulse/Déjà Vu + Segment Ramp).
//!
//! Derived from MIT-licensed `frames/keyframer.cc`, `marbles/random/random_sequence.h`,
//! and `stages/segment_generator.cc`:
//! - 4 Scenes (A, B, C, D), each storing 8 normalized core morph targets
//!   (`[density, size, pitch, matter, structure, filter, drive, feedback]`).
//! - Single continuous `Trajectory` axis (`0..1`) interpolating smoothly across
//!   all 4 scenes with `Frames` easing curves (Smooth Sine ease-in-out, Linear,
//!   or Step).
//! - 16-step `Déjà Vu` circular sequence (`p(d) = (2d - 1)^2` with 12-o'clock
//!   deadband `[0.47, 0.53]` locking a hypnotic loop, and `d > 0.53` permuting
//!   within the frozen loop) shaped by `Stages` rational `WarpPhase` curves.

use crate::dsp::math::{Rng, sanitize};
use std::f32::consts::PI;

pub const NUM_SCENES: usize = 4;
pub const SCENE_CHANNELS: usize = 8;
const DEJA_VU_BUF: usize = 16;

/// Indices into a Scene's 8 morph channels (all normalized `[0.0, 1.0]`).
pub const CH_DENSITY: usize = 0;
pub const CH_SIZE: usize = 1;
pub const CH_PITCH: usize = 2; // 0.5 = 0 st, 0.0 = -24 st, 1.0 = +24 st
pub const CH_MATTER: usize = 3;
pub const CH_STRUCTURE: usize = 4;
pub const CH_FILTER: usize = 5;
pub const CH_DRIVE: usize = 6;
pub const CH_FEEDBACK: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SceneCurve {
    /// Sine ease-in-out `0.5 * (1 - cos(pi * t))` (`frames/resources/lookup_tables.py`).
    Smooth = 0,
    /// Straight linear interpolation.
    Linear = 1,
    /// Crisp keyframe step at midpoint (`frames/keyframer.cc:131`).
    Snap = 2,
}

impl SceneCurve {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Linear,
            2 => Self::Snap,
            _ => Self::Smooth,
        }
    }
}

/// One photographed physical state of the organism (`[0, 1]` per channel).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub values: [f32; SCENE_CHANNELS],
}

impl Scene {
    pub const fn new(values: [f32; SCENE_CHANNELS]) -> Self {
        Self { values }
    }
}

/// 4-scene musical arc (`A -> B -> C -> D`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneBank {
    pub scenes: [Scene; NUM_SCENES],
}

impl Default for SceneBank {
    /// Default 4-scene arc mirroring EMILIE's physical states:
    /// - A: Intimate dry resonant chamber (sparse grains, warm filter)
    /// - B: Sympathetic bloom (medium density, harmonic resonance)
    /// - C: Dense spectral cloud (rich granulation, higher structure & drive)
    /// - D: Living dub feedback (saturating wavefold & recursive tape memory)
    fn default() -> Self {
        Self {
            scenes: [
                Scene::new([0.22, 0.58, 0.50, 0.25, 0.28, 0.72, 0.08, 0.12]),
                Scene::new([0.48, 0.52, 0.50, 0.62, 0.30, 0.58, 0.22, 0.36]),
                Scene::new([0.74, 0.38, 0.75, 0.80, 0.56, 0.48, 0.45, 0.58]),
                Scene::new([0.85, 0.20, 0.25, 0.68, 0.78, 0.36, 0.72, 0.80]),
            ],
        }
    }
}

impl SceneBank {
    /// Evaluate the 4-scene keyframer at `trajectory in [0, 1]` using `Frames` easing.
    #[inline]
    pub fn evaluate(&self, trajectory: f32, curve: SceneCurve) -> [f32; SCENE_CHANNELS] {
        let pos = trajectory.clamp(0.0, 1.0) * (NUM_SCENES - 1) as f32;
        let idx = (pos.floor() as usize).min(NUM_SCENES - 2);
        let t = (pos - idx as f32).clamp(0.0, 1.0);
        let shaped = match curve {
            SceneCurve::Smooth => 0.5 * (1.0 - (PI * t).cos()),
            SceneCurve::Linear => t,
            SceneCurve::Snap => if t < 0.5 { 0.0 } else { 1.0 },
        };
        let a = &self.scenes[idx].values;
        let b = &self.scenes[idx + 1].values;
        let mut out = [0.0f32; SCENE_CHANNELS];
        for i in 0..SCENE_CHANNELS {
            out[i] = a[i] + (b[i] - a[i]) * shaped;
        }
        out
    }

    /// Encode custom scenes + theme byte into a compact, versioned binary state
    /// blob (`4 + 1 + 4*8*4 + 4 = 137` bytes with FNV checksum).
    pub fn encode_state(&self, theme: u8, out: &mut Vec<u8>) {
        out.clear();
        out.extend_from_slice(b"EMI1");
        out.push(theme);
        for s in &self.scenes {
            for &v in &s.values {
                out.extend_from_slice(&v.clamp(0.0, 1.0).to_le_bytes());
            }
        }
        let crc = fnv1a_32(out);
        out.extend_from_slice(&crc.to_le_bytes());
    }

    /// Decode versioned binary state blob, rejecting corrupt/truncated bytes safely.
    pub fn decode_state(data: &[u8]) -> Option<(Self, u8)> {
        const EXPECTED_LEN: usize = 4 + 1 + NUM_SCENES * SCENE_CHANNELS * 4 + 4;
        if data.len() != EXPECTED_LEN || &data[0..4] != b"EMI1" {
            return None;
        }
        let payload = &data[..EXPECTED_LEN - 4];
        let want = u32::from_le_bytes([data[EXPECTED_LEN - 4], data[EXPECTED_LEN - 3], data[EXPECTED_LEN - 2], data[EXPECTED_LEN - 1]]);
        if fnv1a_32(payload) != want {
            return None;
        }
        let theme = data[4].min(2);
        let mut bank = Self::default();
        let mut off = 5;
        for s in &mut bank.scenes {
            for v in &mut s.values {
                let f = f32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
                if !f.is_finite() {
                    return None;
                }
                *v = f.clamp(0.0, 1.0);
                off += 4;
            }
        }
        Some((bank, theme))
    }
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut h = 0x811c_9dc5u32;
    for &b in bytes {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Rational phase curvature warp (`stages/segment_generator.cc:118-130`).
#[inline(always)]
fn stages_warp_phase(t: f32, curve: f32) -> f32 {
    let mut t = t.clamp(0.0, 1.0);
    let c = curve - 0.5;
    let flip = c < 0.0;
    if flip {
        t = 1.0 - t;
    }
    let a = 128.0 * c * c;
    t = (1.0 + a) * t / (1.0 + a * t);
    if flip { 1.0 - t } else { t }
}

/// Exact `Marbles` Déjà Vu circular random sequence (`marbles/random/random_sequence.h:160-206`)
/// combined with a `Stages`-curved interpolating segment ramp.
pub struct PulseDejaVu {
    sr: f32,
    rng: Rng,
    loop_buf: [f32; DEJA_VU_BUF],
    write_head: usize,
    length: usize,
    step: usize,
    phase: f32,
    from_val: f32,
    to_val: f32,
    pub current: f32,
    pub gate_pulse: bool,
}

impl PulseDejaVu {
    pub fn new(sample_rate: f32) -> Self {
        let mut rng = Rng::new(0xFA11_DA7A);
        let mut loop_buf = [0.5f32; DEJA_VU_BUF];
        for v in &mut loop_buf {
            *v = rng.next_f32();
        }
        Self {
            sr: sample_rate.max(8000.0),
            rng,
            loop_buf,
            write_head: 0,
            length: 8,
            step: 0,
            phase: 0.0,
            from_val: loop_buf[0],
            to_val: loop_buf[1],
            current: loop_buf[0],
            gate_pulse: false,
        }
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.step = 0;
        self.from_val = self.loop_buf[0];
        self.to_val = self.loop_buf[1];
        self.current = self.from_val;
        self.gate_pulse = false;
    }

    fn next_deja_vu_value(&mut self, deja_vu_raw: f32) -> f32 {
        // 12 o'clock deadband `[0.47, 0.53] -> 0.5` (`marbles/marbles.cc:245-257`)
        let dv = if (0.47..=0.53).contains(&deja_vu_raw) {
            0.5
        } else if deja_vu_raw < 0.47 {
            deja_vu_raw * (0.5 / 0.47)
        } else {
            0.5 + (deja_vu_raw - 0.53) * (0.5 / 0.47)
        };

        let p_sqrt = 2.0 * dv - 1.0;
        let p = p_sqrt * p_sqrt;
        let mutate = self.rng.next_f32() < p;

        if mutate && dv <= 0.5 {
            // Write fresh random draw into loop buffer
            self.loop_buf[self.write_head] = self.rng.next_f32();
            self.write_head = (self.write_head + 1) % DEJA_VU_BUF;
            self.step = self.length - 1;
        } else if mutate {
            // Permute: uniform random jump within the frozen loop
            self.step = ((self.rng.next_f32() * self.length as f32) as usize).min(self.length - 1);
        } else {
            // Advance sequentially through the locked loop
            self.step = (self.step + 1) % self.length;
        }

        let idx = (self.write_head + DEJA_VU_BUF - self.length + self.step) % DEJA_VU_BUF;
        self.loop_buf[idx]
    }

    /// Advance one sample at `rate_hz` with `deja_vu in [0, 1]`.
    /// Returns `(value in [0, 1], step_trigger)`.
    #[inline]
    pub fn process_sample(&mut self, rate_hz: f32, deja_vu: f32) -> (f32, bool) {
        let rate = rate_hz.clamp(0.05, 24.0);
        self.phase += rate / self.sr;
        let mut triggered = false;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.from_val = self.to_val;
            self.to_val = self.next_deja_vu_value(deja_vu.clamp(0.0, 1.0));
            triggered = true;
        }
        // Stages-style curved ramp: softer S/log transitions at low Déjà Vu,
        // sharper rhythmic steps at high Déjà Vu
        let curve = 0.25 + 0.50 * (1.0 - deja_vu.clamp(0.0, 1.0));
        let w = stages_warp_phase(self.phase, curve);
        self.current = self.from_val + (self.to_val - self.from_val) * w;
        self.gate_pulse = triggered;
        (self.current, triggered)
    }
}

/// Top-level Maestro coordinating Scene Keyframing, Listen modulation,
/// Pulse/Déjà Vu, and MIDI performance gesture (`ModWheel`/`Aftertouch`/`Expr`).
pub struct Maestro {
    pub bank: SceneBank,
    pub pulse: PulseDejaVu,
    pub effective_trajectory: f32,
    pub mod_wheel: f32,
    pub aftertouch: f32,
    pub expression: f32,
}

impl Maestro {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            bank: SceneBank::default(),
            pulse: PulseDejaVu::new(sample_rate),
            effective_trajectory: 0.0,
            mod_wheel: 0.0,
            aftertouch: 0.0,
            expression: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.pulse.reset();
        self.mod_wheel = 0.0;
        self.aftertouch = 0.0;
        self.expression = 0.0;
    }

    #[inline]
    pub fn evaluate(
        &mut self,
        base_trajectory: f32,
        listen_env: f32,
        listen_bright: f32,
        listen_depth: f32,
        pulse_rate_hz: f32,
        deja_vu: f32,
        pulse_depth: f32,
        curve: SceneCurve,
    ) -> ([f32; SCENE_CHANNELS], f32, bool) {
        let (pulse_val, pulse_trig) = self.pulse.process_sample(pulse_rate_hz, deja_vu);

        // Unified modulation without patch cables:
        // Listen combines envelope + subtle brightness push; Pulse orbits bipolar around Trajectory;
        // ModWheel / Aftertouch / Expression push smoothly along the Scene Rail.
        let listen_push = listen_depth.clamp(0.0, 1.0) * (0.72 * listen_env + 0.28 * listen_bright * listen_env);
        let pulse_push = pulse_depth.clamp(0.0, 1.0) * (pulse_val - 0.5) * 0.90;
        let perf_push = (self.mod_wheel * 0.85 + self.aftertouch * 0.65 + self.expression * 0.75).min(1.0);

        let traj = sanitize(base_trajectory + listen_push + pulse_push + perf_push).clamp(0.0, 1.0);
        self.effective_trajectory = traj;
        (self.bank.evaluate(traj, curve), pulse_val, pulse_trig)
    }
}
