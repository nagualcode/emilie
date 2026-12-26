//! Core real-time DSP primitives: ZDF filters, parameter smoothers that snap
//! cleanly to target, rational soft clipping, DC blocking, fast PRNG, and
//! Hermite interpolation.
//!
//! Derived from MIT-licensed `stmlib/dsp` idioms (`dsp.h`, `filter.h`) adapted
//! to idiomatic, allocation-free Rust with Jardim Sonoro performance rules.

use std::f32::consts::PI;

/// Replace NaN / Inf from a host or feedback loop with exact zero.
#[inline(always)]
pub fn sanitize(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

/// Rational soft limiter (`stmlib/dsp/dsp.h:101-103`):
/// `x * (27 + x^2) / (27 + 9 * x^2)`. Unity slope at 0, saturates smoothly
/// toward ±1 without transcendental calls.
#[inline(always)]
pub fn soft_limit(x: f32) -> f32 {
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

/// Hard-bounded rational soft clipper (`stmlib/dsp/dsp.h:105-113`), guaranteed
/// in `[-1.0, 1.0]` for any finite input.
#[inline(always)]
pub fn soft_clip(x: f32) -> f32 {
    if x < -3.0 {
        -1.0
    } else if x > 3.0 {
        1.0
    } else {
        soft_limit(x)
    }
}

/// Asymmetric warm tape/diode clipper: adds subtle 2nd-harmonic warmth before
/// limiting smoothly within `[-1.0, 1.0]`.
#[inline(always)]
pub fn warm_clip(x: f32, asym: f32) -> f32 {
    let biased = x + asym * x * x * 0.18;
    soft_clip(biased) - asym * 0.0 // DC removed downstream by DcBlocker
}

/// Smoothstep `3t^2 - 2t^3` for `t in [0, 1]`.
#[inline(always)]
pub fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Linear crossfade `a + (b - a) * t`.
#[inline(always)]
pub fn crossfade(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Fast `tan(pi * f)` approximation optimized for `f in [0, 0.49]`
/// (`stmlib/dsp/filter.h:124-133`, `FREQUENCY_ACCURATE`).
#[inline(always)]
pub fn fast_tan_pi(f: f32) -> f32 {
    let f = f.clamp(1e-5, 0.492);
    if f > 0.38 {
        return (PI * f).tan();
    }
    const PI2: f32 = PI * PI;
    const PI3: f32 = PI2 * PI;
    const PI5: f32 = PI3 * PI2;
    const PI7: f32 = PI5 * PI2;
    const A: f32 = 3.333_314e-1 * PI3;
    const B: f32 = 1.333_924e-1 * PI5;
    const C: f32 = 5.337_406e-2 * PI7;
    let f2 = f * f;
    f * (PI + f2 * (A + f2 * (B + f2 * C)))
}

/// Convert semitones to frequency ratio (`2^(st/12)`).
#[inline(always)]
pub fn semitones_to_ratio(st: f32) -> f32 {
    (st * (1.0 / 12.0)).exp2()
}

/// Convert MIDI note (continuous) to Hz (A4 = 440 Hz).
#[inline(always)]
pub fn midi_to_hz(note: f32) -> f32 {
    440.0 * ((note - 69.0) * (1.0 / 12.0)).exp2()
}

/// Convert Hz to continuous MIDI note.
#[inline(always)]
pub fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz.max(1.0) / 440.0).log2()
}

/// Convert dB to linear gain.
#[inline(always)]
pub fn db_to_gain(db: f32) -> f32 {
    10.0f32.powf(db * 0.05)
}

/// 4-point cubic Hermite interpolation (`stmlib/dsp/dsp.h:52-66`).
#[inline(always)]
pub fn hermite(xm1: f32, x0: f32, x1: f32, x2: f32, f: f32) -> f32 {
    let c = (x1 - xm1) * 0.5;
    let v = x0 - x1;
    let w = c + v;
    let a = w + v + (x2 - x0) * 0.5;
    let b_neg = w + a;
    (((a * f) - b_neg) * f + c) * f + x0
}

/// One-pole parameter smoother that snaps cleanly to its target so settled
/// parameters cost a single branch and never decay into subnormals.
#[derive(Clone, Copy, Debug)]
pub struct Smoother {
    value: f32,
    target: f32,
    coeff: f32,
    settled: bool,
}

impl Smoother {
    pub fn new(initial: f32, time_ms: f32, sample_rate: f32) -> Self {
        let mut s = Self { value: initial, target: initial, coeff: 1.0, settled: true };
        s.set_time_ms(time_ms, sample_rate);
        s
    }

    pub fn set_time_ms(&mut self, time_ms: f32, sample_rate: f32) {
        let samples = (time_ms * 0.001 * sample_rate).max(1.0);
        self.coeff = 1.0 - (-1.0 / samples).exp();
    }

    #[inline(always)]
    pub fn set_target(&mut self, target: f32) {
        let target = sanitize(target);
        if (target - self.target).abs() > 1e-7 {
            self.target = target;
            self.settled = false;
        }
    }

    #[inline(always)]
    pub fn reset(&mut self, value: f32) {
        let v = sanitize(value);
        self.value = v;
        self.target = v;
        self.settled = true;
    }

    #[inline(always)]
    pub fn is_settled(&self) -> bool {
        self.settled
    }

    #[inline(always)]
    pub fn current(&self) -> f32 {
        self.value
    }

    #[inline(always)]
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f32 {
        if self.settled {
            return self.value;
        }
        let diff = self.target - self.value;
        if diff.abs() < 1e-6 {
            self.value = self.target;
            self.settled = true;
        } else {
            self.value += self.coeff * diff;
        }
        self.value
    }

    /// Advance by `n` samples (for control-rate or block-rate smoothing).
    #[inline]
    pub fn advance(&mut self, n: usize) -> f32 {
        if self.settled {
            return self.value;
        }
        for _ in 0..n {
            self.next();
            if self.settled {
                break;
            }
        }
        self.value
    }
}

/// First-order DC blocker (`stmlib/dsp/filter.h:62-90`) with sample-rate
/// calibrated ~10 Hz cutoff.
#[derive(Clone, Copy, Debug)]
pub struct DcBlocker {
    pole: f32,
    x1: f32,
    y1: f32,
}

impl DcBlocker {
    pub fn new(sample_rate: f32) -> Self {
        let pole = (-2.0 * PI * 10.0 / sample_rate.max(8000.0)).exp();
        Self { pole, x1: 0.0, y1: 0.0 }
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let x = sanitize(x);
        let y = self.pole * self.y1 + x - self.x1;
        self.x1 = x;
        self.y1 = if y.abs() < 1e-24 { 0.0 } else { y };
        self.y1
    }
}

/// Zero-delay-feedback one-pole filter (`stmlib/dsp/filter.h:92-173`).
#[derive(Clone, Copy, Debug)]
pub struct OnePole {
    g: f32,
    gi: f32,
    state: f32,
}

impl OnePole {
    pub fn new() -> Self {
        let mut f = Self { g: 0.0, gi: 1.0, state: 0.0 };
        f.set_f(0.1);
        f
    }

    pub fn reset(&mut self) {
        self.state = 0.0;
    }

    #[inline(always)]
    pub fn set_f(&mut self, f_norm: f32) {
        self.g = fast_tan_pi(f_norm);
        self.gi = 1.0 / (1.0 + self.g);
    }

    #[inline(always)]
    pub fn process_lp(&mut self, x: f32) -> f32 {
        let lp = (self.g * x + self.state) * self.gi;
        self.state = self.g * (x - lp) + lp;
        lp
    }

    #[inline(always)]
    pub fn process_hp(&mut self, x: f32) -> f32 {
        x - self.process_lp(x)
    }
}

impl Default for OnePole {
    fn default() -> Self {
        Self::new()
    }
}

/// Zero-delay-feedback State Variable Filter (`stmlib/dsp/filter.h:177-474`).
/// Computes LP, BP, and HP simultaneously with unconditional stability.
#[derive(Clone, Copy, Debug)]
pub struct Svf {
    g: f32,
    r: f32,
    h: f32,
    s1: f32,
    s2: f32,
}

impl Svf {
    pub fn new() -> Self {
        let mut f = Self { g: 0.1, r: 1.0, h: 1.0, s1: 0.0, s2: 0.0 };
        f.set_f_q(0.1, 0.707);
        f
    }

    pub fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }

    #[inline(always)]
    pub fn set_f_q(&mut self, f_norm: f32, q: f32) {
        let g = fast_tan_pi(f_norm);
        let r = 1.0 / q.max(0.5);
        self.g = g;
        self.r = r;
        self.h = 1.0 / (1.0 + r * g + g * g);
    }

    /// Set normalized frequency `f_norm` and damping `r = 1/Q` directly
    /// (allowing self-oscillation down to `r = 0.02` when paired with saturation).
    #[inline(always)]
    pub fn set_f_r(&mut self, f_norm: f32, r: f32) {
        let g = fast_tan_pi(f_norm);
        let r = r.max(0.015);
        self.g = g;
        self.r = r;
        self.h = 1.0 / (1.0 + r * g + g * g);
    }

    #[inline(always)]
    pub fn process_all(&mut self, x: f32) -> (f32, f32, f32) {
        let hp = (x - self.r * self.s1 - self.g * self.s1 - self.s2) * self.h;
        let bp = self.g * hp + self.s1;
        self.s1 = self.g * hp + bp;
        let lp = self.g * bp + self.s2;
        self.s2 = self.g * bp + lp;
        (lp, bp, hp)
    }

    /// Nonlinear ZDF SVF with smooth diode-style resonance limiting in the
    /// bandpass state, modelling the V2164 + 1N4148/Zener SVF feedback loop.
    #[inline(always)]
    pub fn process_nonlinear(&mut self, x: f32, drive: f32) -> (f32, f32, f32) {
        let driven = soft_clip(x * drive);
        let sat_s1 = soft_limit(self.s1 * 0.55) * (1.0 / 0.55);
        let hp = (driven - self.r * sat_s1 - self.g * self.s1 - self.s2) * self.h;
        let bp = self.g * hp + self.s1;
        self.s1 = soft_limit((self.g * hp + bp) * 0.35) * (1.0 / 0.35);
        let lp = self.g * bp + self.s2;
        self.s2 = self.g * bp + lp;
        (lp, bp, hp)
    }

    #[inline(always)]
    pub fn process_lp(&mut self, x: f32) -> f32 {
        self.process_all(x).0
    }

    #[inline(always)]
    pub fn process_bp(&mut self, x: f32) -> f32 {
        self.process_all(x).1
    }

    #[inline(always)]
    pub fn process_bp_norm(&mut self, x: f32) -> f32 {
        self.process_all(x).1 * self.r
    }

    #[inline(always)]
    pub fn process_hp(&mut self, x: f32) -> f32 {
        self.process_all(x).2
    }

    /// Continuous LP -> BP -> HP morph (`mode in [0, 1]`, `stmlib/dsp/filter.h:400-423`).
    #[inline(always)]
    pub fn process_morph(&mut self, x: f32, mode: f32, drive: f32) -> f32 {
        let (lp, bp, hp) = if drive > 1.02 { self.process_nonlinear(x, drive) } else { self.process_all(x) };
        let m = mode.clamp(0.0, 1.0);
        let lp_g = (1.0 - 2.0 * m).max(0.0);
        let bp_g = 1.0 - 2.0 * (m - 0.5).abs();
        let hp_g = (2.0 * m - 1.0).max(0.0);
        lp_g * lp + bp_g * bp + hp_g * hp
    }
}

impl Default for Svf {
    fn default() -> Self {
        Self::new()
    }
}

/// Fast deterministic XorShift32 PRNG (1 operation per sample, RT-safe).
#[derive(Clone, Copy, Debug)]
pub struct Rng {
    state: u32,
}

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self { state: if seed == 0 { 0x6D2B_79F5 } else { seed } }
    }

    #[inline(always)]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Uniform float in `[0.0, 1.0)`.
    #[inline(always)]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Bipolar uniform float in `[-1.0, 1.0)`.
    #[inline(always)]
    pub fn next_bipolar(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }

    /// Cheap triangular-bell noise in `[-1.0, 1.0]` from a single u32 draw
    /// (`performance.md` #6).
    #[inline(always)]
    pub fn next_triangular(&mut self) -> f32 {
        let r = self.next_u32();
        let a = (r & 0xFFFF) as f32 * (1.0 / 65536.0);
        let b = (r >> 16) as f32 * (1.0 / 65536.0);
        a - b
    }
}
