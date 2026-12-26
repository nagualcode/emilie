//! Layer 2 — Fracture (Stereo Granular Engine + 4 Media Patinas).
//!
//! Derived from MIT-licensed `beads/dsp` (`granular_player.h`, `grain_envelope.h`,
//! `randomized_parameter.h`, `mu_law.cc`, `fx/wow_and_flutter.h`, `processor.cc`):
//! - Pre-allocated 4-second stereo circular buffer with clickless Freeze.
//! - 16 overlapping stereo grains with voice-stealing crossfade envelopes,
//!   reverse playback below 30% Size, morphing Square->Decay->Bell->Reverse
//!   grain envelopes, equal-power density scaling (`1 / sqrt(active)`), and
//!   per-grain attenurandomizers (time, pitch, pan, and resonator strike position).
//! - 4 Media Patinas: Clear (full-rate 32-bit), Warm Tape (asymmetric tape
//!   saturation + gentle roll-off + slow drift), Scorched Cassette (exact 8-bit
//!   mu-law companding + wow & flutter + cassette bandlimit + subtle tape hiss),
//!   and 12-Bit Digital (sample-rate decimation + 12-bit quantization).

use crate::dsp::math::{OnePole, Rng, crossfade, hermite, sanitize, semitones_to_ratio, smoothstep, soft_clip, warm_clip};
use std::f32::consts::TAU;

pub const MAX_GRAINS: usize = 16;
const MAX_BUFFER_SECS: f32 = 4.0;
const WOW_BUF_LEN: usize = 512;

/// Exact 8-bit mu-law decode table (`beads/dsp/mu_law.cc:70-135`).
#[rustfmt::skip]
#[allow(clippy::approx_constant)]
const LUT_ULAW: [f32; 256] = [
    -0.98035, -0.94910, -0.91785, -0.88660, -0.85535, -0.82410, -0.79285, -0.76160,
    -0.73035, -0.69910, -0.66785, -0.63660, -0.60535, -0.57410, -0.54285, -0.51160,
    -0.48816, -0.47253, -0.45691, -0.44128, -0.42566, -0.41003, -0.39441, -0.37878,
    -0.36316, -0.34753, -0.33191, -0.31628, -0.30066, -0.28503, -0.26941, -0.25378,
    -0.24207, -0.23425, -0.22644, -0.21863, -0.21082, -0.20300, -0.19519, -0.18738,
    -0.17957, -0.17175, -0.16394, -0.15613, -0.14832, -0.14050, -0.13269, -0.12488,
    -0.11902, -0.11511, -0.11121, -0.10730, -0.10339, -0.09949, -0.09558, -0.09167,
    -0.08777, -0.08386, -0.07996, -0.07605, -0.07214, -0.06824, -0.06433, -0.06042,
    -0.05750, -0.05554, -0.05359, -0.05164, -0.04968, -0.04773, -0.04578, -0.04382,
    -0.04187, -0.03992, -0.03796, -0.03601, -0.03406, -0.03210, -0.03015, -0.02820,
    -0.02673, -0.02576, -0.02478, -0.02380, -0.02283, -0.02185, -0.02087, -0.01990,
    -0.01892, -0.01794, -0.01697, -0.01599, -0.01501, -0.01404, -0.01306, -0.01208,
    -0.01135, -0.01086, -0.01038, -0.00989, -0.00940, -0.00891, -0.00842, -0.00793,
    -0.00745, -0.00696, -0.00647, -0.00598, -0.00549, -0.00500, -0.00452, -0.00403,
    -0.00366, -0.00342, -0.00317, -0.00293, -0.00269, -0.00244, -0.00220, -0.00195,
    -0.00171, -0.00146, -0.00122, -0.00098, -0.00073, -0.00049, -0.00024,  0.00000,
     0.98035,  0.94910,  0.91785,  0.88660,  0.85535,  0.82410,  0.79285,  0.76160,
     0.73035,  0.69910,  0.66785,  0.63660,  0.60535,  0.57410,  0.54285,  0.51160,
     0.48816,  0.47253,  0.45691,  0.44128,  0.42566,  0.41003,  0.39441,  0.37878,
     0.36316,  0.34753,  0.33191,  0.31628,  0.30066,  0.28503,  0.26941,  0.25378,
     0.24207,  0.23425,  0.22644,  0.21863,  0.21082,  0.20300,  0.19519,  0.18738,
     0.17957,  0.17175,  0.16394,  0.15613,  0.14832,  0.14050,  0.13269,  0.12488,
     0.11902,  0.11511,  0.11121,  0.10730,  0.10339,  0.09949,  0.09558,  0.09167,
     0.08777,  0.08386,  0.07996,  0.07605,  0.07214,  0.06824,  0.06433,  0.06042,
     0.05750,  0.05554,  0.05359,  0.05164,  0.04968,  0.04773,  0.04578,  0.04382,
     0.04187,  0.03992,  0.03796,  0.03601,  0.03406,  0.03210,  0.03015,  0.02820,
     0.02673,  0.02576,  0.02478,  0.02380,  0.02283,  0.02185,  0.02087,  0.01990,
     0.01892,  0.01794,  0.01697,  0.01599,  0.01501,  0.01404,  0.01306,  0.01208,
     0.01135,  0.01086,  0.01038,  0.00989,  0.00940,  0.00891,  0.00842,  0.00793,
     0.00745,  0.00696,  0.00647,  0.00598,  0.00549,  0.00500,  0.00452,  0.00403,
     0.00366,  0.00342,  0.00317,  0.00293,  0.00269,  0.00244,  0.00220,  0.00195,
     0.00171,  0.00146,  0.00122,  0.00098,  0.00073,  0.00049,  0.00024,  0.00000,
];

/// ITU-T G.711 mu-law encode/decode round-trip (`beads/dsp/mu_law.h` idiom).
#[inline(always)]
fn mu_law_quantize(x: f32) -> f32 {
    let s16 = (x.clamp(-1.0, 1.0) * 32767.0) as i32;
    let sign = if s16 < 0 { 0x00u8 } else { 0x80u8 };
    let mut mag = s16.abs().min(32635) + 132;
    let mut exp = 7u8;
    while exp > 0 && (mag & 0x4000) == 0 {
        mag <<= 1;
        exp -= 1;
    }
    let mantissa = ((mag >> 10) & 0x0F) as u8;
    let code = sign | (((7 - exp) << 4) | (15 - mantissa));
    LUT_ULAW[code as usize]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MediaMode {
    Clear = 0,
    WarmTape = 1,
    Cassette = 2,
    TwelveBit = 3,
}

impl MediaMode {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::WarmTape,
            2 => Self::Cassette,
            3 => Self::TwelveBit,
            _ => Self::Clear,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FractureParams {
    pub density: f32,
    pub time: f32,
    pub size: f32,
    pub shape: f32,
    pub pitch_st: f32,
    pub scatter: f32,
    pub media: MediaMode,
    pub freeze: bool,
}

/// Snapshot of a single live grain for UI telemetry.
#[derive(Clone, Copy, Debug, Default)]
pub struct GrainTelemetry {
    pub active: bool,
    pub pos_norm: f32,
    pub pan: f32,
    pub energy: f32,
    pub reverse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvStage {
    Attack,
    Sustain,
    Release,
    Done,
}

/// Morphing grain envelope (`beads/dsp/grain_envelope.h:56-129`).
/// Shape 0..1 sweeps Square -> Decay -> Bell -> Reverse Swell.
#[derive(Clone, Copy, Debug)]
struct GrainEnv {
    stage: EnvStage,
    phase: f32,
    inc_a: f32,
    inc_s: f32,
    inc_r: f32,
    smoothness: f32,
    min_attack: f32,
    min_release: f32,
}

impl GrainEnv {
    fn new(sr: f32) -> Self {
        Self {
            stage: EnvStage::Done,
            phase: 0.0,
            inc_a: 0.5,
            inc_s: 0.5,
            inc_r: 0.5,
            smoothness: 0.0,
            min_attack: 0.001 * sr,
            min_release: 0.010 * sr,
        }
    }

    fn start(&mut self, duration: f32, shape_raw: f32) {
        self.stage = EnvStage::Attack;
        self.phase = 0.0;
        let shape_c = shape_raw.clamp(0.0, 1.0);
        let sustain = (1.0 - 3.0 * shape_c).max(0.0);
        let mut s = (shape_c - 1.0 / 3.0) * 1.5;
        if s < 0.0 {
            s = 0.0;
        } else if s < 0.5 {
            s = s * s * s * 4.0;
        }
        let attack = s;
        let release = (1.0 - attack) * (1.0 - sustain);
        let a_dur = (duration * attack).max(self.min_attack * (1.0 + 3.0 * sustain));
        let s_dur = (duration * sustain).max(2.0);
        let r_dur = (duration * release).max(self.min_release);
        self.inc_a = 1.0 / a_dur;
        self.inc_s = 1.0 / s_dur;
        self.inc_r = 1.0 / r_dur;
        self.smoothness = if attack < 0.5 { 2.0 * attack } else { 2.0 - 2.0 * attack };
    }

    #[inline(always)]
    fn next(&mut self) -> f32 {
        match self.stage {
            EnvStage::Done => 0.0,
            EnvStage::Sustain => {
                self.phase += self.inc_s;
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    self.stage = EnvStage::Release;
                }
                1.0
            }
            EnvStage::Attack => {
                let t = self.phase;
                let v = t + (smoothstep(t) - t) * self.smoothness;
                self.phase += self.inc_a;
                if self.phase >= 1.0 {
                    self.phase = 0.0;
                    self.stage = EnvStage::Sustain;
                }
                v
            }
            EnvStage::Release => {
                let t = 1.0 - self.phase;
                let t2 = t * t;
                let base = t2 * t2;
                let v = base + (smoothstep(t) - base) * self.smoothness;
                self.phase += self.inc_r;
                if self.phase >= 1.0 {
                    self.phase = 0.0;
                    self.stage = EnvStage::Done;
                }
                v
            }
        }
    }

    #[inline(always)]
    fn done(&self) -> bool {
        self.stage == EnvStage::Done
    }
}

#[derive(Clone, Copy, Debug)]
struct Grain {
    active: bool,
    read_pos: f64,
    rate: f64,
    reverse: bool,
    env: GrainEnv,
    steal_env: f32,
    steal_dec: f32,
    gain_l: f32,
    gain_r: f32,
    pan: f32,
    strike_pos: f32,
    remaining: i32,
    last_amp: f32,
    pos_norm: f32,
}

impl Grain {
    fn new(sr: f32) -> Self {
        Self {
            active: false,
            read_pos: 0.0,
            rate: 1.0,
            reverse: false,
            env: GrainEnv::new(sr),
            steal_env: 1.0,
            steal_dec: 0.0,
            gain_l: 0.707,
            gain_r: 0.707,
            pan: 0.0,
            strike_pos: 0.5,
            remaining: 0,
            last_amp: 0.0,
            pos_norm: 0.0,
        }
    }

    fn fade_out(&mut self, samples: f32) {
        if self.active && self.steal_dec == 0.0 {
            self.steal_dec = 1.0 / samples.max(32.0);
        }
    }
}

/// Wow and flutter tape transport modulator (`beads/dsp/fx/wow_and_flutter.h`),
/// updating its slow 0.23 Hz / 1.99 Hz LFOs every 16 samples with linear interpolation.
struct WowAndFlutter {
    buf_l: [f32; WOW_BUF_LEN],
    buf_r: [f32; WOW_BUF_LEN],
    write: usize,
    wow_phase: f32,
    flutter_phase: f32,
    rand_phase: f32,
    rand_freq: f32,
    sr: f32,
    scale_48k: f32,
    lp_l: f32,
    lp_r: f32,
    ctrl_tick: u32,
    cur_delay: f32,
    delay_inc: f32,
}

impl WowAndFlutter {
    fn new(sr: f32) -> Self {
        Self {
            buf_l: [0.0; WOW_BUF_LEN],
            buf_r: [0.0; WOW_BUF_LEN],
            write: 0,
            wow_phase: 0.0,
            flutter_phase: 0.0,
            rand_phase: 0.0,
            rand_freq: 0.125 / sr,
            sr,
            scale_48k: (sr / 48_000.0).min(3.5),
            lp_l: 0.0,
            lp_r: 0.0,
            ctrl_tick: 0,
            cur_delay: 1.0,
            delay_inc: 0.0,
        }
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.lp_l = 0.0;
        self.lp_r = 0.0;
        self.ctrl_tick = 0;
        self.cur_delay = 1.0;
        self.delay_inc = 0.0;
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32, amount: f32, lp_coeff: f32, rng: &mut Rng) -> (f32, f32) {
        if (self.ctrl_tick & 15) == 0 {
            let prev = self.rand_phase;
            self.rand_phase += self.rand_freq * 16.0;
            if self.rand_phase >= 1.0 {
                self.rand_phase -= 1.0;
            }
            if self.rand_phase >= 0.25 && prev < 0.25 {
                self.rand_freq = (0.05 + rng.next_f32() * 0.20) / self.sr;
            }
            let rmod = (self.rand_phase * TAU).sin();
            let fm = 0.5 + 1.5 * rmod * rmod;
            let eff_amt = (1.0 - 0.4 * rmod) * amount;

            self.wow_phase = (self.wow_phase + (0.23 * fm * 16.0) / self.sr) % 1.0;
            self.flutter_phase = (self.flutter_phase + (1.99 * 16.0) / self.sr) % 1.0;
            let wow = 0.5 + 0.5 * (self.wow_phase * TAU).sin();
            let flutter = 0.5 + 0.5 * (self.flutter_phase * TAU).sin();

            let target = (1.0 + (88.0 * wow + 15.0 * flutter) * self.scale_48k * eff_amt).clamp(1.0, (WOW_BUF_LEN - 4) as f32);
            self.delay_inc = (target - self.cur_delay) * (1.0 / 16.0);
        }
        self.ctrl_tick = self.ctrl_tick.wrapping_add(1);
        self.cur_delay = (self.cur_delay + self.delay_inc).clamp(1.0, (WOW_BUF_LEN - 4) as f32);
        let delay = self.cur_delay;

        self.buf_l[self.write] = l;
        self.buf_r[self.write] = r;

        let rd = self.write as f32 - delay;
        let r0 = (rd.floor() as isize).rem_euclid(WOW_BUF_LEN as isize) as usize;
        let r1 = (r0 + 1) % WOW_BUF_LEN;
        let frac = rd - rd.floor();

        let dl = self.buf_l[r0] + (self.buf_l[r1] - self.buf_l[r0]) * frac;
        let dr = self.buf_r[r0] + (self.buf_r[r1] - self.buf_r[r0]) * frac;
        self.write = (self.write + 1) % WOW_BUF_LEN;

        self.lp_l += lp_coeff * (dl - self.lp_l);
        self.lp_r += lp_coeff * (dr - self.lp_r);
        (self.lp_l, self.lp_r)
    }
}

pub struct Fracture {
    sr: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    buf_len: usize,
    write_pos: usize,
    filled_samples: usize,
    freeze_fade: f32,

    grains: [Grain; MAX_GRAINS],
    trigger_phase: f32,
    samples_since_grain: f32,
    last_density: f32,
    cached_rate_hz: f32,
    rng: Rng,

    // Media coloration state
    wow: WowAndFlutter,
    tape_lp_l: OnePole,
    tape_lp_r: OnePole,
    cass_hp_l: OnePole,
    cass_hp_r: OnePole,
    decim_phase: f32,
    hold_l: f32,
    hold_r: f32,

    // Running grain strike coordinate for the Resonator ("Granular as Mallet")
    strike_pos: f32,
}

impl Fracture {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        // Pre-allocate 4 seconds of stereo buffer (zero allocation in process)
        let buf_len = ((sr * MAX_BUFFER_SECS) as usize).max(4096);
        let mut tape_lp_l = OnePole::new();
        let mut tape_lp_r = OnePole::new();
        tape_lp_l.set_f((8800.0 / sr).clamp(0.01, 0.45));
        tape_lp_r.set_f((8800.0 / sr).clamp(0.01, 0.45));

        let mut cass_hp_l = OnePole::new();
        let mut cass_hp_r = OnePole::new();
        cass_hp_l.set_f((95.0 / sr).clamp(0.001, 0.1));
        cass_hp_r.set_f((95.0 / sr).clamp(0.001, 0.1));

        Self {
            sr,
            buf_l: vec![0.0; buf_len],
            buf_r: vec![0.0; buf_len],
            buf_len,
            write_pos: 0,
            filled_samples: 0,
            freeze_fade: 1.0,
            grains: [Grain::new(sr); MAX_GRAINS],
            trigger_phase: 0.99,
            samples_since_grain: 1000.0,
            last_density: -1.0,
            cached_rate_hz: 1.0,
            rng: Rng::new(0xB3AD_5EED),
            wow: WowAndFlutter::new(sr),
            tape_lp_l,
            tape_lp_r,
            cass_hp_l,
            cass_hp_r,
            decim_phase: 0.0,
            hold_l: 0.0,
            hold_r: 0.0,
            strike_pos: 0.5,
        }
    }

    pub fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.write_pos = 0;
        self.filled_samples = 0;
        self.freeze_fade = 1.0;
        for g in &mut self.grains {
            *g = Grain::new(self.sr);
        }
        self.trigger_phase = 0.99;
        self.samples_since_grain = 1000.0;
        self.last_density = -1.0;
        self.wow.reset();
        self.tape_lp_l.reset();
        self.tape_lp_r.reset();
        self.cass_hp_l.reset();
        self.cass_hp_r.reset();
        self.hold_l = 0.0;
        self.hold_r = 0.0;
        self.strike_pos = 0.5;
    }

    #[inline]
    fn read_hermite(&self, buf: &[f32], pos: f64) -> f32 {
        let len = self.buf_len as isize;
        let i0 = (pos.floor() as isize).rem_euclid(len);
        let frac = (pos - pos.floor()) as f32;
        let xm1 = buf[(i0 - 1).rem_euclid(len) as usize];
        let x0 = buf[i0 as usize];
        let x1 = buf[(i0 + 1).rem_euclid(len) as usize];
        let x2 = buf[(i0 + 2).rem_euclid(len) as usize];
        hermite(xm1, x0, x1, x2, frac)
    }

    /// Pseudo-Gaussian draw (`beads/dsp/randomized_parameter.h:45-48`).
    #[inline]
    fn pseudo_gaussian(&mut self) -> f32 {
        let u = self.rng.next_f32();
        u * (u * (4.0 * u - 6.0) + 4.0) - 1.0
    }

    fn spawn_grain(&mut self, p: &FractureParams, quantize_fn: impl Fn(f32) -> f32) {
        // Count active grains for equal-power density scaling (`1 / sqrt(active + 1)`)
        let mut active_count = 0usize;
        let mut free_idx = None;
        let mut steal_idx = 0usize;
        let mut min_rem = i32::MAX;

        for (i, g) in self.grains.iter().enumerate() {
            if g.active {
                active_count += 1;
                if g.remaining < min_rem {
                    min_rem = g.remaining;
                    steal_idx = i;
                }
            } else if free_idx.is_none() {
                free_idx = Some(i);
            }
        }

        // Preemptively fade the oldest nearly-done grain when full to prevent clicks
        if free_idx.is_none() {
            let fade_samples = (0.005 * self.sr).min(self.samples_since_grain.max(48.0));
            self.grains[steal_idx].fade_out(fade_samples);
        }
        let idx = free_idx.unwrap_or(steal_idx);

        let scatter = p.scatter.clamp(0.0, 1.0);
        // Grain duration & reverse law (`beads/dsp/granular_player.h:97-104`)
        let size = (p.size + scatter * 0.28 * self.pseudo_gaussian()).clamp(0.0, 1.0);
        let reverse = size < 0.30;
        let dur_norm = if reverse {
            let u = (0.30 - size) / 0.30;
            u * u
        } else {
            let u = (size - 0.30) / 0.70;
            u * u
        };
        let duration = (0.014 * self.sr + dur_norm * 1.55 * self.sr).clamp(0.014 * self.sr, self.buf_len as f32 * 0.45);

        // Pitch attenurandomizer (with optional musical quantization when scatter is moderate)
        let pitch_rand = if scatter > 0.02 {
            let raw_offset = scatter * 12.0 * self.pseudo_gaussian();
            let q_offset = quantize_fn(p.pitch_st + raw_offset) - p.pitch_st;
            crossfade(raw_offset * 0.25, q_offset, smoothstep((scatter - 0.15) * 1.5))
        } else {
            0.0
        };
        let pitch_st = (p.pitch_st + pitch_rand).clamp(-36.0, 36.0);
        let ratio = f64::from(semitones_to_ratio(pitch_st));
        let rate = if reverse { -ratio } else { ratio };

        // Time / read-head position with scatter; bounded to recorded history so
        // first notes and autonomous drones speak immediately instead of reading
        // empty tape before the buffer fills.
        let max_delay = (self.buf_len as f32 * 0.86).max(256.0);
        let min_delay = (0.006 * self.sr).max(64.0);
        let available = (self.filled_samples as f32 - 32.0).clamp(min_delay, max_delay);
        let time_j = (p.time + scatter * 0.35 * self.pseudo_gaussian()).clamp(0.0, 1.0);
        let mut delay = (min_delay + time_j * time_j * (max_delay - min_delay)).min(available);

        // Ensure forward-pitched grains don't overtake the write head when unfrozen
        if !p.freeze && rate > 1.0 {
            let safety = (rate - 1.0) as f32 * duration + 64.0;
            delay = delay.max(safety).min(available);
        }

        let start_pos = (self.write_pos as f64 - f64::from(delay)).rem_euclid(self.buf_len as f64);

        // Equal-power grain amplitude + stereo spread (`beads/dsp/granular_player.h:116-127`)
        let amp = 1.0 / ((active_count + 1) as f32).sqrt();
        let u = self.rng.next_f32();
        let v = self.rng.next_f32();
        let pan_spread = (0.20 + 0.80 * scatter) * (0.5 + 0.12 * (active_count as f32)).min(1.0);
        let pan = ((u - 0.5) * 2.0 * (pan_spread * v).min(1.0)).clamp(-1.0, 1.0);
        let pan_angle = (pan * 0.5 + 0.5) * std::f32::consts::FRAC_PI_2;
        let gain_l = amp * pan_angle.cos() * std::f32::consts::SQRT_2;
        let gain_r = amp * pan_angle.sin() * std::f32::consts::SQRT_2;

        // Per-grain resonator strike position (`Granular as Mallet`)
        let strike_pos = (0.12 + 0.76 * (pan * 0.5 + 0.5) + 0.12 * self.rng.next_bipolar()).clamp(0.05, 0.95);
        let shape = (p.shape + scatter * 0.25 * self.rng.next_bipolar()).clamp(0.0, 1.0);

        let g = &mut self.grains[idx];
        g.active = true;
        g.read_pos = start_pos;
        g.rate = rate;
        g.reverse = reverse;
        g.env.start(duration, shape);
        g.steal_env = 1.0;
        g.steal_dec = 0.0;
        g.gain_l = gain_l;
        g.gain_r = gain_r;
        g.pan = pan;
        g.strike_pos = strike_pos;
        g.remaining = duration as i32;
        g.last_amp = 0.0;
        g.pos_norm = (start_pos / self.buf_len as f64) as f32;
        self.samples_since_grain = 0.0;
    }

    /// Process one stereo sample through recording buffer, grain scheduler,
    /// and media patina. Returns `(out_l, out_r, strike_position)`.
    #[inline]
    pub fn process_sample(
        &mut self,
        in_l: f32,
        in_r: f32,
        p: &FractureParams,
        external_trigger: bool,
        quantize_fn: impl Fn(f32) -> f32,
    ) -> (f32, f32, f32) {
        let in_l = sanitize(in_l);
        let in_r = sanitize(in_r);

        // Smooth freeze write-gate (15 ms fade prevents buffer seam clicks)
        let target_write = if p.freeze { 0.0 } else { 1.0 };
        let f_coeff = 1.0 / (0.015 * self.sr);
        if self.freeze_fade < target_write {
            self.freeze_fade = (self.freeze_fade + f_coeff).min(1.0);
        } else if self.freeze_fade > target_write {
            self.freeze_fade = (self.freeze_fade - f_coeff).max(0.0);
        }

        // Write incoming signal (with pre-recording media texture) into circular buffer
        if self.freeze_fade > 1e-5 {
            let (rec_l, rec_r) = match p.media {
                MediaMode::Clear => (in_l, in_r),
                MediaMode::WarmTape => (warm_clip(in_l * 1.18, 0.35), warm_clip(in_r * 1.18, 0.35)),
                MediaMode::Cassette => {
                    let cl = mu_law_quantize(soft_clip(in_l * 1.35));
                    let cr = mu_law_quantize(soft_clip(in_r * 1.35));
                    (cl, cr)
                }
                MediaMode::TwelveBit => {
                    let ql = (in_l.clamp(-1.0, 1.0) * 2048.0).round() * (1.0 / 2048.0);
                    let qr = (in_r.clamp(-1.0, 1.0) * 2048.0).round() * (1.0 / 2048.0);
                    (ql, qr)
                }
            };
            let prev_l = self.buf_l[self.write_pos];
            let prev_r = self.buf_r[self.write_pos];
            self.buf_l[self.write_pos] = crossfade(prev_l, rec_l, self.freeze_fade);
            self.buf_r[self.write_pos] = crossfade(prev_r, rec_r, self.freeze_fade);
            self.write_pos = (self.write_pos + 1) % self.buf_len;
            if self.filled_samples < self.buf_len {
                self.filled_samples += 1;
            }
        }

        // Grain scheduler (cached exponential rate from 0.45 Hz to 46 Hz)
        self.samples_since_grain += 1.0;
        let density = p.density.clamp(0.0, 1.0);
        if (density - self.last_density).abs() > 1e-4 {
            self.last_density = density;
            self.cached_rate_hz = 0.45 * (density * 6.65).exp2();
        }
        let jitter = 1.0 + p.scatter * 0.45 * self.rng.next_bipolar();
        self.trigger_phase += (self.cached_rate_hz * jitter.max(0.25)) / self.sr;

        let min_gap = 0.008 * self.sr;
        if (self.trigger_phase >= 1.0 || (external_trigger && self.samples_since_grain > min_gap)) && density > 0.005 {
            if self.trigger_phase >= 1.0 {
                self.trigger_phase -= 1.0;
            }
            self.spawn_grain(p, quantize_fn);
        }

        // Render overlapping stereo grains
        let mut sum_l = 0.0f32;
        let mut sum_r = 0.0f32;
        let mut strike_acc = 0.0f32;
        let mut strike_w = 0.0f32;
        let len_f = self.buf_len as f64;

        for i in 0..MAX_GRAINS {
            if !self.grains[i].active {
                continue;
            }
            let pos = self.grains[i].read_pos;
            let sl = self.read_hermite(&self.buf_l, pos);
            let sr_s = self.read_hermite(&self.buf_r, pos);

            let g = &mut self.grains[i];
            let mut env = g.env.next();
            if g.steal_dec > 0.0 {
                g.steal_env -= g.steal_dec;
                if g.steal_env <= 0.0 {
                    g.active = false;
                    g.last_amp = 0.0;
                    continue;
                }
                env *= g.steal_env;
            }
            if g.env.done() {
                g.active = false;
                g.last_amp = 0.0;
                continue;
            }

            let out_l = sl * env * g.gain_l;
            let out_r = sr_s * env * g.gain_r;
            sum_l += out_l;
            sum_r += out_r;

            let energy = (out_l.abs() + out_r.abs()) * 0.5;
            g.last_amp = energy;
            strike_acc += g.strike_pos * (env + 0.01);
            strike_w += env + 0.01;

            g.read_pos = (g.read_pos + g.rate).rem_euclid(len_f);
            g.pos_norm = (g.read_pos / len_f) as f32;
            g.remaining -= 1;
        }

        if strike_w > 1e-4 {
            let target_strike = strike_acc / strike_w;
            self.strike_pos += 0.008 * (target_strike - self.strike_pos);
        }

        // Apply post-granular media coloration
        let (out_l, out_r) = match p.media {
            MediaMode::Clear => (sum_l, sum_r),
            MediaMode::WarmTape => {
                let (wl, wr) = self.wow.process(sum_l, sum_r, 0.22, 0.82, &mut self.rng);
                let tl = self.tape_lp_l.process_lp(warm_clip(wl * 1.12, 0.30));
                let tr = self.tape_lp_r.process_lp(warm_clip(wr * 1.12, 0.30));
                (tl, tr)
            }
            MediaMode::Cassette => {
                // Scorched Cassette: wow/flutter + cassette bandlimit + gentle hiss + mu-law grit
                let (wl, wr) = self.wow.process(sum_l, sum_r, 0.85, 0.55, &mut self.rng);
                let active_energy = (sum_l.abs() + sum_r.abs()).min(0.25);
                let hiss_gain = 0.0018 * (0.15 + 3.4 * active_energy);
                let hl = self.cass_hp_l.process_hp(wl + self.rng.next_triangular() * hiss_gain);
                let hr = self.cass_hp_r.process_hp(wr + self.rng.next_triangular() * hiss_gain);
                (soft_clip(hl * 1.18), soft_clip(hr * 1.18))
            }
            MediaMode::TwelveBit => {
                // Vintage 32 kHz / 12-bit DAC hold with gentle reconstruction smoothing
                let step = (30_000.0 / self.sr).clamp(0.15, 1.0);
                self.decim_phase += step;
                if self.decim_phase >= 1.0 {
                    self.decim_phase -= 1.0;
                    self.hold_l = (sum_l.clamp(-1.5, 1.5) * 2048.0).round() * (1.0 / 2048.0);
                    self.hold_r = (sum_r.clamp(-1.5, 1.5) * 2048.0).round() * (1.0 / 2048.0);
                }
                let rl = self.tape_lp_l.process_lp(self.hold_l);
                let rr = self.tape_lp_r.process_lp(self.hold_r);
                (rl, rr)
            }
        };

        (out_l, out_r, self.strike_pos)
    }

    /// Copy lightweight particle telemetry for the UI sculpture (allocation-free).
    pub fn telemetry(&self, out: &mut [GrainTelemetry; MAX_GRAINS]) {
        for (dst, g) in out.iter_mut().zip(&self.grains) {
            *dst = GrainTelemetry {
                active: g.active,
                pos_norm: g.pos_norm,
                pan: g.pan,
                energy: g.last_amp.min(1.0),
                reverse: g.reverse,
            };
        }
    }
}
