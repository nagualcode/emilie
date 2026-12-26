//! Layer 3 — Matter (Physical Resonator + 20-Band Formant Bank + Dual Morphing Filter & Wavefolder).
//!
//! Combines:
//! - Modal Resonator (`rings/dsp/resonator.cc`, `rings/resources/lookup_tables.py`):
//!   32 ZDF bandpass SVFs, exact piecewise stiffness law with harmonic dead-zone
//!   at `[0.25, 0.30]`, 4-decade damping Q law, low-structure brightness overload
//!   guard `(1 - 0.2*(1-g)^8)`, high-partial shimmer lift, and raised-cosine
//!   `cos^2(pi*i*p)` odd/even stereo modal comb (preserving fundamental at all
//!   strike positions).
//! - Sympathetic Strings (`rings/dsp/part.cc`, `rings/dsp/string.cc`):
//!   7 coupled Hermite waveguide strings tuned via 16th-power `Squash(x)` over
//!   Just-Intonation fifths/octaves, 3-tap symmetric FIR + Q=0.5 SVF damping
//!   with exact phase-lag pitch compensation `1 - atan(2^(-c/12))/pi`, subtle
//!   beating detunings, and slow pickup LFOs.
//! - Dispersive String (`rings/dsp/string.cc`):
//!   Stereo waveguide strings with Schroeder allpass dispersion (`d > 0`) and
//!   curved sitar-like nonlinear bridge (`d < 0`) + comb pickup.
//! - 20-Band Formant / Spectral Bank (`warps/dsp/vocoder.cc`):
//!   1/3-octave ZDF bandpass filterbank (`87.31 * 2^(i/3)` Hz), band-proportional
//!   asymmetric envelope followers with freeze at high damping, and continuous
//!   formant warp (`±2 octaves`).
//! - Clean-room Dual Morphing ZDF Filter & 2x-Oversampled Bipolar Wavefolder
//!   (inspired by V2164 + 1N4148/Zener SVF topology and `warps` analytic fold).

use crate::dsp::math::{DcBlocker, Rng, Svf, crossfade, hermite, midi_to_hz, sanitize, semitones_to_ratio, soft_clip, soft_limit};
use std::f32::consts::{PI, TAU};

pub const NUM_MODES: usize = 32;
pub const NUM_SYMPATHETIC: usize = 7;
pub const NUM_FORMANT_BANDS: usize = 20;
pub const TELEMETRY_BANDS: usize = 8;

const MAX_STRING_LEN: usize = 8192; // Supports down to ~24 Hz even at 192 kHz
const MAX_AP_LEN: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BodyMode {
    Modal = 0,
    Sympathetic = 1,
    String = 2,
    Formant = 3,
}

impl BodyMode {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Sympathetic,
            2 => Self::String,
            3 => Self::Formant,
            _ => Self::Modal,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MatterParams {
    pub body: BodyMode,
    pub matter_mix: f32,
    pub tune_note: f32,
    pub structure: f32,
    pub brightness: f32,
    pub damping: f32,
    pub position: f32,
    pub filter_hz: f32,
    pub filter_morph: f32,
    pub drive: f32,
}

/// Exact piecewise stiffness law (`rings/resources/lookup_tables.py:75-95`).
#[inline]
fn rings_stiffness(g: f32) -> f32 {
    let g = g.clamp(0.0, 1.0);
    if g < 0.25 {
        -(0.25 - g) * 0.25
    } else if g < 0.30 {
        0.0
    } else if g < 0.90 {
        let u = (g - 0.30) / 0.60;
        0.01 * 10.0f32.powf(u * 2.005) - 0.01
    } else {
        let u = ((g - 0.90) / 0.10).min(1.0);
        1.5 - 0.5 * (u * u * PI).cos()
    }
}

/// 16th-power S-curve for magnetic snapping on Just-Intonation intervals
/// (`rings/dsp/part.h:127-144`).
#[inline]
fn squash_16(x: f32) -> f32 {
    if x < 0.5 {
        let mut t = 2.0 * x;
        t *= t;
        t *= t;
        t *= t;
        t *= t;
        0.5 * t
    } else {
        let mut t = 2.0 - 2.0 * x;
        t *= t;
        t *= t;
        t *= t;
        t *= t;
        1.0 - 0.5 * t
    }
}

/// Analytic Warps/Tides-inspired bipolar wavefolder (`warps/resources/lookup_tables.py:70-77`),
/// designed to run at 2x oversampling so folded upper harmonics remain alias-free.
#[inline(always)]
fn wavefold_sample(x: f32, amount: f32) -> f32 {
    if amount <= 0.002 {
        return x;
    }
    let gain = 1.0 + 4.5 * amount * amount;
    let u = x * gain;
    let xc = u / (1.0 + u.abs() * 0.35);
    let w = (-1.6 * xc * xc).exp();
    let folded = (PI * 1.65 * xc).sin() * w + soft_clip(xc * 1.4) * (1.0 - w);
    crossfade(x, folded * 0.85, (amount * 1.25).min(1.0))
}

/// Waveguide string with exact 3-tap symmetric FIR damping, Q=0.5 SVF damping
/// with phase-lag pitch compensation, optional Schroeder allpass dispersion,
/// and curved sitar bridge (`rings/dsp/string.cc`).
struct WaveguideString {
    line: Vec<f32>,
    ap_line: Vec<f32>,
    write: usize,
    ap_write: usize,
    fir_prev: [f32; 2],
    iir_damp: Svf,
    dc: DcBlocker,
    curved_bridge: f32,
    disp_noise: f32,
    delay: f32,
    // Cached filter params to avoid per-sample transcendental recalculation
    last_freq: f32,
    last_damp: f32,
    last_bright: f32,
    damping_coeff: f32,
    bright_sq: f32,
    svf_comp: f32,
    noise_filter: f32,
}

impl WaveguideString {
    fn new(sr: f32) -> Self {
        Self {
            line: vec![0.0; MAX_STRING_LEN],
            ap_line: vec![0.0; MAX_AP_LEN],
            write: 0,
            ap_write: 0,
            fir_prev: [0.0; 2],
            iir_damp: Svf::new(),
            dc: DcBlocker::new(sr),
            curved_bridge: 0.0,
            disp_noise: 0.0,
            delay: 200.0,
            last_freq: -1.0,
            last_damp: -1.0,
            last_bright: -1.0,
            damping_coeff: 0.99,
            bright_sq: 0.5,
            svf_comp: 1.0,
            noise_filter: 0.1,
        }
    }

    fn reset(&mut self) {
        self.line.fill(0.0);
        self.ap_line.fill(0.0);
        self.write = 0;
        self.ap_write = 0;
        self.fir_prev = [0.0; 2];
        self.iir_damp.reset();
        self.dc.reset();
        self.curved_bridge = 0.0;
        self.disp_noise = 0.0;
    }

    fn configure(&mut self, freq_norm: f32, damping: f32, brightness: f32, sr: f32) {
        if (freq_norm - self.last_freq).abs() < 1e-6 && (damping - self.last_damp).abs() < 1e-4 && (brightness - self.last_bright).abs() < 1e-4 {
            return;
        }
        self.last_freq = freq_norm;
        self.last_damp = damping;
        self.last_bright = brightness;

        let delay = (1.0 / freq_norm.max(1e-4)).clamp(4.0, (MAX_STRING_LEN - 6) as f32);
        self.delay = delay;

        let lf_damp = damping * (2.0 - damping);
        let rt60 = 0.07 * semitones_to_ratio(lf_damp * 96.0) * sr;
        let rt60_st = (-120.0 * delay / rt60.max(1.0)).max(-127.0);
        let mut damp_c = semitones_to_ratio(rt60_st);
        let mut bright_sq = brightness * brightness;
        let mut damp_cut = (24.0 + damping * damping * 48.0 + bright_sq * 24.0).min(84.0);
        let mut damp_f = (freq_norm * semitones_to_ratio(damp_cut)).min(0.495);

        // Smooth crossfade to near-infinite sustain above 0.95 (capped safely below 1.0)
        if damping >= 0.95 {
            let to_inf = ((damping - 0.95) * 20.0).clamp(0.0, 0.94);
            damp_c += to_inf * (0.9992 - damp_c);
            bright_sq += to_inf * (1.0 - bright_sq);
            damp_f += to_inf * (0.495 - damp_f);
            damp_cut += to_inf * (120.0 - damp_cut);
        }

        self.damping_coeff = damp_c.min(0.9994);
        self.bright_sq = bright_sq;
        self.noise_filter = semitones_to_ratio((brightness - 1.0) * 48.0).clamp(0.002, 0.8);
        self.iir_damp.set_f_q(damp_f, 0.5);

        // Exact Q=0.5 SVF phase-lag pitch compensation (`rings/resources/lookup_tables.py:65-67`)
        let ratio = semitones_to_ratio(damp_cut);
        let svf_shift = (1.0 / ratio).atan() / PI;
        self.svf_comp = (1.0 - svf_shift).clamp(0.85, 1.0);
    }

    #[inline(always)]
    fn read_hermite(&self, delay: f32) -> f32 {
        let len = MAX_STRING_LEN as isize;
        let rd = self.write as f32 - delay;
        let i0 = (rd.floor() as isize).rem_euclid(len);
        let frac = rd - rd.floor();
        let xm1 = self.line[(i0 - 1).rem_euclid(len) as usize];
        let x0 = self.line[i0 as usize];
        let x1 = self.line[(i0 + 1).rem_euclid(len) as usize];
        let x2 = self.line[(i0 + 2).rem_euclid(len) as usize];
        hermite(xm1, x0, x1, x2, frac)
    }

    #[inline(always)]
    fn read_linear(&self, delay: f32) -> f32 {
        let len = MAX_STRING_LEN as isize;
        let rd = self.write as f32 - delay;
        let i0 = (rd.floor() as isize).rem_euclid(len) as usize;
        let i1 = (i0 + 1) % MAX_STRING_LEN;
        let frac = rd - rd.floor();
        self.line[i0] + (self.line[i1] - self.line[i0]) * frac
    }

    #[inline]
    fn process_sample(&mut self, input: f32, position: f32, dispersion: f32, enable_dispersion: bool, rng: &mut Rng) -> (f32, f32) {
        let clamped_pos = 0.5 - 0.98 * (position - 0.5).abs();
        let mut delay = (self.delay * self.svf_comp - 1.0).clamp(4.0, (MAX_STRING_LEN - 6) as f32);
        let comb_delay = (self.delay * clamped_pos).clamp(2.0, (MAX_STRING_LEN - 4) as f32);

        let mut s = if enable_dispersion && dispersion.abs() > 0.005 {
            let n = rng.next_bipolar() / (0.2 + self.noise_filter);
            self.disp_noise += self.noise_filter * (n - self.disp_noise);

            let stretch_pt = if dispersion <= 0.0 { 0.0 } else { dispersion * (2.0 - dispersion) * 0.45 };
            let noise_amt = if dispersion > 0.75 {
                let t = 4.0 * (dispersion - 0.75);
                t * t * 0.020
            } else {
                0.0
            };
            let bridge_curv = if dispersion < 0.0 { -dispersion } else { 0.0 };
            let ap_gain = -0.618 * dispersion / (0.15 + dispersion.abs());

            let delay_fm = (1.0 + self.disp_noise * noise_amt - self.curved_bridge * bridge_curv * bridge_curv * 0.01).clamp(0.75, 1.25);
            delay = (delay * delay_fm).clamp(4.0, (MAX_STRING_LEN - 6) as f32);

            let ap_delay = (delay * stretch_pt).min((MAX_AP_LEN - 4) as f32);
            let main_delay = delay - ap_delay;
            let mut val = if ap_delay >= 4.0 && main_delay >= 4.0 {
                let d_sig = self.read_hermite(main_delay);
                // Schroeder allpass dispersion filter
                let ap_i = (self.ap_write as isize - ap_delay as isize).rem_euclid(MAX_AP_LEN as isize) as usize;
                let ap_delayed = self.ap_line[ap_i];
                let v = d_sig + ap_gain * ap_delayed;
                self.ap_line[self.ap_write] = v;
                self.ap_write = (self.ap_write + 1) % MAX_AP_LEN;
                ap_delayed - ap_gain * v
            } else {
                self.read_hermite(delay)
            };

            if bridge_curv > 0.0 {
                let ac = self.dc.process(val);
                val += bridge_curv * (ac - val);
                let v = val.abs() - 0.025;
                let sign = if val > 0.0 { 1.0 } else { -1.5 };
                self.curved_bridge = (v.abs() + v) * sign;
            }
            val
        } else {
            self.read_hermite(delay)
        };

        s = soft_clip((s + input) * 0.85) * (1.0 / 0.85);

        // 3-tap symmetric linear-phase FIR damping filter (exact 1.0-sample group delay)
        let b_mid = 0.5 * (1.0 + self.bright_sq);
        let b_side = 0.25 * (1.0 - self.bright_sq);
        let fir = self.damping_coeff * (b_mid * self.fir_prev[0] + b_side * (s + self.fir_prev[1]));
        self.fir_prev[1] = self.fir_prev[0];
        self.fir_prev[0] = s;

        let damped = self.iir_damp.process_lp(fir);
        self.line[self.write] = sanitize(damped);
        let aux = self.read_linear(comb_delay);
        self.write = (self.write + 1) % MAX_STRING_LEN;
        (damped, aux)
    }
}

/// 20-band 1/3-octave formant filterbank (`warps/dsp/vocoder.cc`).
struct FormantBank {
    sr: f32,
    mod_svf: [Svf; NUM_FORMANT_BANDS],
    car_svf_l: [Svf; NUM_FORMANT_BANDS],
    car_svf_r: [Svf; NUM_FORMANT_BANDS],
    env: [f32; NUM_FORMANT_BANDS],
    band_gain: [f32; NUM_FORMANT_BANDS],
    // Cached follower & formant shift coefficients (`performance.md` #3)
    last_release: f32,
    att_c: [f32; NUM_FORMANT_BANDS],
    rel_c: [f32; NUM_FORMANT_BANDS],
    frozen: bool,
    last_shift: f32,
    warp: f32,
    stride: f32,
}

impl FormantBank {
    fn new(sr: f32) -> Self {
        let mut mod_svf = [Svf::new(); NUM_FORMANT_BANDS];
        let mut car_svf_l = [Svf::new(); NUM_FORMANT_BANDS];
        let mut car_svf_r = [Svf::new(); NUM_FORMANT_BANDS];

        // 1/3-octave geometric spacing from 87.31 Hz up to 7040 Hz (`warps/resources/filter_bank.py`)
        let f0 = 110.0 / 2.0f32.powf(1.0 / 3.0);
        for i in 0..NUM_FORMANT_BANDS {
            let f_hz = (f0 * 2.0f32.powf(i as f32 / 3.0)).min(sr * 0.44);
            let fn_ = (f_hz / sr).clamp(0.001, 0.44);
            // Q ~ 4.32 matches 1/3-octave Butterworth bandwidth
            mod_svf[i].set_f_q(fn_, 4.32);
            car_svf_l[i].set_f_q(fn_, 4.32);
            car_svf_r[i].set_f_q(fn_, 4.32);
        }

        Self {
            sr,
            mod_svf,
            car_svf_l,
            car_svf_r,
            env: [0.0; NUM_FORMANT_BANDS],
            band_gain: [0.0; NUM_FORMANT_BANDS],
            last_release: -1.0,
            att_c: [0.01; NUM_FORMANT_BANDS],
            rel_c: [0.002; NUM_FORMANT_BANDS],
            frozen: false,
            last_shift: -1.0,
            warp: 0.0,
            stride: 1.0,
        }
    }

    fn reset(&mut self) {
        for i in 0..NUM_FORMANT_BANDS {
            self.mod_svf[i].reset();
            self.car_svf_l[i].reset();
            self.car_svf_r[i].reset();
            self.env[i] = 0.0;
            self.band_gain[i] = 0.0;
        }
    }

    #[inline]
    fn process_sample(&mut self, mod_in: f32, car_l: f32, car_r: f32, formant_shift: f32, release: f32, brightness: f32) -> (f32, f32) {
        let r = release.clamp(0.0, 1.0);
        if (r - self.last_release).abs() > 1e-4 {
            self.last_release = r;
            let r_shaped = r * (2.0 - r);
            self.frozen = r > 0.96;
            let mut f_env = 80.0 * semitones_to_ratio(-72.0 * r_shaped);
            for i in 0..NUM_FORMANT_BANDS {
                let dec = (f_env / self.sr).clamp(1e-5, 0.25);
                self.att_c[i] = (dec * 2.5).min(0.5);
                self.rel_c[i] = (dec * 0.5).max(1e-5);
                f_env *= 1.259_921;
            }
        }

        const FOLLOWER_GAIN: f32 = 4.472_136; // sqrt(20)
        if !self.frozen {
            for i in 0..NUM_FORMANT_BANDS {
                let m = self.mod_svf[i].process_bp_norm(mod_in);
                let target = (m.abs() * FOLLOWER_GAIN).min(4.0);
                let err = target - self.env[i];
                let c = if err > 0.0 { self.att_c[i] } else { self.rel_c[i] };
                self.env[i] += c * err;
            }
        }

        let shift = formant_shift.clamp(0.0, 1.0);
        if (shift - self.last_shift).abs() > 1e-4 {
            self.last_shift = shift;
            let mut warp = 2.0 * (shift - 0.5).abs();
            warp *= 2.0 - warp;
            warp *= 2.0 - warp;
            self.warp = warp;
            self.stride = 4.0 * semitones_to_ratio(-48.0 * shift);
        }

        let warp = self.warp;
        let stride = self.stride;
        let last_band = (NUM_FORMANT_BANDS - 1) as f32 - 0.0001;

        let mut env_idx = 0.0f32;
        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        let tilt = (brightness - 0.5) * 1.1;

        for i in 0..NUM_FORMANT_BANDS {
            let src = env_idx.clamp(0.0, last_band);
            let i0 = src as usize;
            let frac = src - i0 as f32;
            let mut g = self.env[i0] + (self.env[i0 + 1] - self.env[i0]) * frac;
            if env_idx > last_band {
                g /= 1.0 + (env_idx - last_band);
            }
            env_idx += stride;

            let eff_g = ((self.env[i] * (1.0 - warp) + g * warp + 0.08 * (1.0 - warp)) * (1.0 + tilt * ((i as f32 * (1.0 / 19.0)) - 0.5))).clamp(0.0, 3.5);
            self.band_gain[i] = eff_g;

            let cl = self.car_svf_l[i].process_bp_norm(car_l);
            let cr = self.car_svf_r[i].process_bp_norm(car_r);
            out_l += cl * eff_g;
            out_r += cr * eff_g;
        }

        (soft_limit(out_l * 0.55), soft_limit(out_r * 0.55))
    }
}

pub struct Matter {
    sr: f32,

    // Modal resonator bank (32 modes, odd/even stereo split)
    modes: [Svf; NUM_MODES],
    mode_energy: [f32; NUM_MODES],
    num_active_modes: usize,
    last_modal_freq: f32,
    last_modal_struct: f32,
    last_modal_bright: f32,
    last_modal_damp: f32,
    last_pos_cos_in: f32,
    cached_pos_cos: f32,
    exc_lp_l: Svf,
    exc_lp_r: Svf,

    // Sympathetic string bank (7 coupled waveguides + slow pickup LFOs updated at control rate)
    symp: Vec<WaveguideString>,
    symp_lfo_phase: [f32; NUM_SYMPATHETIC],
    symp_lfo_val: [f32; NUM_SYMPATHETIC],
    symp_ctrl_tick: u32,
    last_symp_tune: f32,
    last_symp_struct: f32,
    last_symp_damp: f32,
    last_symp_bright: f32,

    // Stereo dispersive strings
    str_l: WaveguideString,
    str_r: WaveguideString,
    last_tune_note: f32,
    cached_freq_norm: f32,

    // 20-band formant filterbank
    formant: FormantBank,

    // Dual morphing nonlinear ZDF filter (Blades-inspired stereo pair) + 2x oversampler state
    filt_l: Svf,
    filt_r: Svf,
    last_filt_hz: f32,
    last_filt_res: f32,
    os_prev_l: f32,
    os_prev_r: f32,
    os_down_l: f32,
    os_down_r: f32,

    // Smooth mode crossfade + RNG
    rng: Rng,
    dc_l: DcBlocker,
    dc_r: DcBlocker,

    // 8 measured telemetry band levels for the sculpture
    pub bands: [f32; TELEMETRY_BANDS],
}

impl Matter {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let mut symp = Vec::with_capacity(NUM_SYMPATHETIC);
        for _ in 0..NUM_SYMPATHETIC {
            symp.push(WaveguideString::new(sr));
        }

        let mut m = Self {
            sr,
            modes: [Svf::new(); NUM_MODES],
            mode_energy: [0.0; NUM_MODES],
            num_active_modes: NUM_MODES,
            last_modal_freq: -1.0,
            last_modal_struct: -1.0,
            last_modal_bright: -1.0,
            last_modal_damp: -1.0,
            last_pos_cos_in: -1.0,
            cached_pos_cos: 0.0,
            exc_lp_l: Svf::new(),
            exc_lp_r: Svf::new(),
            symp,
            symp_lfo_phase: [0.0, 0.14, 0.29, 0.43, 0.57, 0.71, 0.86],
            symp_lfo_val: [0.0; NUM_SYMPATHETIC],
            symp_ctrl_tick: 0,
            last_symp_tune: -1.0,
            last_symp_struct: -1.0,
            last_symp_damp: -1.0,
            last_symp_bright: -1.0,
            str_l: WaveguideString::new(sr),
            str_r: WaveguideString::new(sr),
            last_tune_note: -1.0,
            cached_freq_norm: 220.0 / sr,
            formant: FormantBank::new(sr),
            filt_l: Svf::new(),
            filt_r: Svf::new(),
            last_filt_hz: -1.0,
            last_filt_res: -1.0,
            os_prev_l: 0.0,
            os_prev_r: 0.0,
            os_down_l: 0.0,
            os_down_r: 0.0,
            rng: Rng::new(0x1219_57A7),
            dc_l: DcBlocker::new(sr),
            dc_r: DcBlocker::new(sr),
            bands: [0.0; TELEMETRY_BANDS],
        };
        m.exc_lp_l.set_f_q((6000.0 / sr).clamp(0.01, 0.45), 0.707);
        m.exc_lp_r.set_f_q((6000.0 / sr).clamp(0.01, 0.45), 0.707);
        m.update_modal_filters(220.0 / sr, 0.28, 0.55, 0.45);
        m
    }

    pub fn reset(&mut self) {
        for f in &mut self.modes {
            f.reset();
        }
        self.mode_energy.fill(0.0);
        self.exc_lp_l.reset();
        self.exc_lp_r.reset();
        for s in &mut self.symp {
            s.reset();
        }
        self.symp_ctrl_tick = 0;
        self.last_symp_tune = -1.0;
        self.str_l.reset();
        self.str_r.reset();
        self.formant.reset();
        self.filt_l.reset();
        self.filt_r.reset();
        self.os_prev_l = 0.0;
        self.os_prev_r = 0.0;
        self.os_down_l = 0.0;
        self.os_down_r = 0.0;
        self.dc_l.reset();
        self.dc_r.reset();
        self.bands.fill(0.0);
    }

    /// Recompute the 32 modal SVF bank only when pitch/structure/brightness/damping
    /// actually move (`performance.md` #3 + exact `rings/dsp/resonator.cc:56-99`).
    fn update_modal_filters(&mut self, freq_norm: f32, structure: f32, brightness: f32, damping: f32) {
        if (freq_norm - self.last_modal_freq).abs() < 1e-6
            && (structure - self.last_modal_struct).abs() < 1e-4
            && (brightness - self.last_modal_bright).abs() < 1e-4
            && (damping - self.last_modal_damp).abs() < 1e-4
        {
            return;
        }
        self.last_modal_freq = freq_norm;
        self.last_modal_struct = structure;
        self.last_modal_bright = brightness;
        self.last_modal_damp = damping;

        let mut stiffness = rings_stiffness(structure);
        let mut harmonic = freq_norm.clamp(25.0 / self.sr, 0.45);
        let mut stretch = 1.0f32;
        // Scale 4-decade Q calibrated to host sample rate (Rings native = 48 kHz)
        let sr_scale = self.sr / 48_000.0;
        let mut q = 480.0 * sr_scale * 10.0f32.powf(3.6 * damping.clamp(0.0, 0.99));

        // Low-structure brightness overload guard (`rings/dsp/resonator.cc:64-72`)
        let mut ba = 1.0 - structure;
        ba *= ba;
        ba *= ba;
        ba *= ba;
        let b_sq = brightness * brightness;
        let b_eff = b_sq * (1.0 - 0.2 * ba);
        let mut q_loss = b_eff * (2.0 - b_eff) * 0.85 + 0.15;
        let q_loss_rate = structure * (2.0 - structure) * 0.1;

        let mut active = 0usize;
        for i in 0..NUM_MODES {
            let mut pf = harmonic * stretch;
            if pf >= 0.47 {
                pf = 0.47;
            } else {
                active = i + 1;
            }
            let mode_q = (1.0 + pf * q).min(9000.0);
            self.modes[i].set_f_q(pf, mode_q);

            stretch += stiffness;
            stiffness *= if stiffness < 0.0 { 0.93 } else { 0.98 };
            q_loss += q_loss_rate * (1.0 - q_loss);
            harmonic += freq_norm;
            q *= q_loss;
        }
        self.num_active_modes = active.max(2);
    }

    fn update_sympathetic_tuning(&mut self, tune_note: f32, structure: f32, damping: f32, brightness: f32) {
        if (tune_note - self.last_symp_tune).abs() < 1e-4
            && (structure - self.last_symp_struct).abs() < 1e-4
            && (damping - self.last_symp_damp).abs() < 1e-4
            && (brightness - self.last_symp_bright).abs() < 1e-4
        {
            return;
        }
        self.last_symp_tune = tune_note;
        self.last_symp_struct = structure;
        self.last_symp_damp = damping;
        self.last_symp_bright = brightness;

        let intervals = [-12.0f32, -7.019_55, 0.0, 7.019_55, 12.0, 19.019_55, 24.0, 24.0];
        let detunes = [0.013f32, 0.011, 0.007, 0.017];
        let mut param = structure.clamp(0.0, 1.0);
        let sbright_comp = 1.0 - (1.0 - brightness).powi(3);
        let sdamp_comp = (0.20 + 0.78 * damping).min(0.98);

        for i in 0..NUM_SYMPATHETIC {
            let semi = if i == 0 {
                0.0
            } else if i < 4 {
                let idx = (param * 6.0).clamp(0.0, 6.0);
                param += (1.0 - param) * 0.22;
                let k = (idx.floor() as usize).min(6);
                let frac = squash_16(idx - k as f32);
                intervals[k] + (intervals[k + 1] - intervals[k]) * frac
            } else {
                let idx = (param * 6.0).clamp(0.0, 6.0);
                let k = (idx.floor() as usize).min(6);
                let frac = squash_16(idx - k as f32);
                intervals[k] + (intervals[k + 1] - intervals[k]) * frac + detunes[i & 3]
            };
            let sf = (midi_to_hz((tune_note + semi).clamp(24.0, 102.0)) / self.sr).clamp(24.0 / self.sr, 0.42);
            let sdamp = if i == 0 { damping } else { sdamp_comp };
            let sbright = if i == 0 { brightness } else { sbright_comp };
            self.symp[i].configure(sf, sdamp, sbright, self.sr);
        }
    }

    fn update_dual_filter(&mut self, hz: f32, morph: f32, drive: f32) {
        let res = (0.65 + 4.8 * drive * (1.0 - 0.35 * (morph - 0.5).abs())).clamp(0.65, 6.2);
        if (hz - self.last_filt_hz).abs() < 0.5 && (res - self.last_filt_res).abs() < 1e-3 {
            return;
        }
        self.last_filt_hz = hz;
        self.last_filt_res = res;

        // 2x oversampled filter rate (Blades-inspired stereo spread ~±3%)
        let os_sr = self.sr * 2.0;
        let f_l = (hz * 0.985 / os_sr).clamp(18.0 / os_sr, 0.44);
        let f_r = (hz * 1.015 / os_sr).clamp(18.0 / os_sr, 0.44);
        self.filt_l.set_f_q(f_l, res);
        self.filt_r.set_f_q(f_r, res);
    }

    /// Process one stereo sample through the active physical/spectral body and
    /// the 2x-oversampled dual morphing filter + wavefolder.
    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32, strike_pos: f32, p: &MatterParams) -> (f32, f32) {
        let in_l = sanitize(in_l);
        let in_r = sanitize(in_r);

        let tune = p.tune_note.clamp(24.0, 96.0);
        if (tune - self.last_tune_note).abs() > 1e-4 {
            self.last_tune_note = tune;
            self.cached_freq_norm = (midi_to_hz(tune) / self.sr).clamp(24.0 / self.sr, 0.42);
        }
        let freq_norm = self.cached_freq_norm;
        let pos = crossfade(p.position, strike_pos, 0.45).clamp(0.02, 0.98);

        // Process the selected resonator / spectral body
        let (body_l, body_r) = if p.matter_mix > 0.002 {
            match p.body {
                BodyMode::Modal => {
                    self.update_modal_filters(freq_norm, p.structure, p.brightness, p.damping);
                    let mono_in = 0.5 * (in_l + in_r) * 0.11;
                    let ex_l = self.exc_lp_l.process_lp(in_l * 0.11);
                    let ex_r = self.exc_lp_r.process_lp(in_r * 0.11);
                    let ex = 0.5 * (ex_l + ex_r) + 0.35 * mono_in;

                    // Raised-cosine modal comb (`cos^2(pi*i*p)`, preserving fundamental A_0 = 1.0)
                    if (pos - self.last_pos_cos_in).abs() > 2e-4 {
                        self.last_pos_cos_in = pos;
                        self.cached_pos_cos = 2.0 * (TAU * pos).cos();
                    }
                    let c = self.cached_pos_cos;
                    let mut y1 = 0.25 * c;
                    let mut y0 = 0.5f32;

                    let mut odd = 0.0f32;
                    let mut even = 0.0f32;
                    let n = self.num_active_modes;
                    for i in 0..n {
                        let amp = (y0 + 0.5).clamp(0.0, 1.0);
                        let next = c * y0 - y1;
                        y1 = y0;
                        y0 = next;

                        let m = self.modes[i].process_bp(ex);
                        self.mode_energy[i] = self.mode_energy[i] * 0.992 + m.abs() * 0.008;
                        if (i & 1) == 0 {
                            odd += amp * m;
                        } else {
                            even += amp * m;
                        }
                    }
                    // Aggregate 32 modes into 8 measured telemetry bands
                    for b in 0..TELEMETRY_BANDS {
                        let base = b * 4;
                        let e = (self.mode_energy[base] + self.mode_energy[base + 1] + self.mode_energy[base + 2] + self.mode_energy[base + 3]) * 0.72;
                        self.bands[b] = e.min(1.0);
                    }
                    let l = soft_limit((odd * 0.85 + even * 0.25) * 0.68);
                    let r = soft_limit((even * 0.85 + odd * 0.25) * 0.68);
                    (l, r)
                }

                BodyMode::Sympathetic => {
                    // Control-rate update (every 16 samples, ~3 kHz @ 48 kHz) matches `rings` block rate
                    if (self.symp_ctrl_tick & 15) == 0 {
                        self.update_sympathetic_tuning(tune, p.structure, p.damping, p.brightness);
                        let lfo_hz = [0.50f32, 0.40, 0.35, 0.23, 0.211, 0.20, 0.171];
                        let step = 16.0 / self.sr;
                        for i in 0..NUM_SYMPATHETIC {
                            self.symp_lfo_phase[i] = (self.symp_lfo_phase[i] + lfo_hz[i] * step) % 1.0;
                            self.symp_lfo_val[i] = 0.5 * (self.symp_lfo_phase[i] * TAU).sin();
                        }
                    }
                    self.symp_ctrl_tick = self.symp_ctrl_tick.wrapping_add(1);

                    let mono_in = 0.5 * (in_l + in_r) * 0.32;
                    let mut sum_l = 0.0f32;
                    let mut sum_r = 0.0f32;
                    let mut master_diff = 0.0f32;
                    let pos_depth = (0.5 - (0.5 - pos).abs()) * 0.45;

                    for i in 0..NUM_SYMPATHETIC {
                        let sp = (pos + self.symp_lfo_val[i] * pos_depth).clamp(0.05, 0.95);
                        let ex = if i == 0 { mono_in } else { mono_in * 0.45 + master_diff };
                        let (out_s, aux_s) = self.symp[i].process_sample(ex, sp, 0.0, false, &mut self.rng);
                        if i == 0 {
                            master_diff = (0.20 / NUM_SYMPATHETIC as f32) * (out_s - aux_s);
                        }
                        let voice_sig = out_s - aux_s * 0.65;
                        if (i & 1) == 0 {
                            sum_l += voice_sig;
                        } else {
                            sum_r += voice_sig;
                        }
                        if i < TELEMETRY_BANDS {
                            self.bands[i] = self.bands[i] * 0.992 + voice_sig.abs().min(1.0) * 0.008;
                        }
                    }
                    self.bands[7] = 0.5 * (self.bands[5] + self.bands[6]);
                    (soft_limit(sum_l * 0.36), soft_limit(sum_r * 0.36))
                }

                BodyMode::String => {
                    // Stereo dispersive waveguide string with curved sitar bridge & Schroeder allpass
                    let disp = if p.structure < 0.24 {
                        (p.structure - 0.24) * (1.0 / 0.24)
                    } else if p.structure > 0.26 {
                        (p.structure - 0.26) * (1.0 / 0.74)
                    } else {
                        0.0
                    };
                    self.str_l.configure(freq_norm, p.damping, p.brightness, self.sr);
                    self.str_r.configure((freq_norm * 1.0022).min(0.42), p.damping, p.brightness, self.sr);
                    let (ol, al) = self.str_l.process_sample(in_l * 0.45, pos, disp, true, &mut self.rng);
                    let (or, ar) = self.str_r.process_sample(in_r * 0.45, (1.0 - pos).clamp(0.05, 0.95), disp, true, &mut self.rng);
                    let l = soft_limit((ol - al * 0.55) * 0.62);
                    let r = soft_limit((or - ar * 0.55) * 0.62);
                    let e = (l.abs() + r.abs()) * 0.5;
                    for b in 0..TELEMETRY_BANDS {
                        let w = 1.0 - 0.08 * b as f32;
                        self.bands[b] = self.bands[b] * 0.99 + (e * w).min(1.0) * 0.01;
                    }
                    (l, r)
                }

                BodyMode::Formant => {
                    // 20-band 1/3-octave freezeable formant/spectral bank (`warps/dsp/vocoder.cc`)
                    let mod_in = 0.5 * (in_l + in_r);
                    let (fl, fr) = self.formant.process_sample(mod_in, in_l, in_r, p.structure, p.damping, p.brightness);
                    for b in 0..TELEMETRY_BANDS {
                        let k = (b * 2).min(NUM_FORMANT_BANDS - 2);
                        let g = 0.5 * (self.formant.band_gain[k] + self.formant.band_gain[k + 1]) * 0.4;
                        self.bands[b] = self.bands[b] * 0.985 + g.min(1.0) * 0.015;
                    }
                    (fl, fr)
                }
            }
        } else {
            for b in &mut self.bands {
                *b *= 0.99;
            }
            (0.0, 0.0)
        };

        // Continuous Matter macro crossfade (dry granular -> physical/spectral body)
        let wet = p.matter_mix.clamp(0.0, 1.0);
        let pre_l = crossfade(in_l, body_l, wet);
        let pre_r = crossfade(in_r, body_r, wet);

        // 2x-oversampled Dual Morphing Filter + Bipolar Wavefolder (Blades-inspired)
        self.update_dual_filter(p.filter_hz, p.filter_morph, p.drive);
        let drive_gain = 1.0 + p.drive * 2.2;
        let fold_amt = (p.drive - 0.25).max(0.0) * 1.333_333;

        // Linear 2x upsample + two-step nonlinear processing + 2-tap averaging downsample
        let mid_l = 0.5 * (self.os_prev_l + pre_l);
        let mid_r = 0.5 * (self.os_prev_r + pre_r);
        self.os_prev_l = pre_l;
        self.os_prev_r = pre_r;

        let y0_l = self.filt_l.process_morph(wavefold_sample(mid_l, fold_amt), p.filter_morph, drive_gain);
        let y0_r = self.filt_r.process_morph(wavefold_sample(mid_r, fold_amt), p.filter_morph, drive_gain);
        let y1_l = self.filt_l.process_morph(wavefold_sample(pre_l, fold_amt), p.filter_morph, drive_gain);
        let y1_r = self.filt_r.process_morph(wavefold_sample(pre_r, fold_amt), p.filter_morph, drive_gain);

        let filt_out_l = 0.25 * self.os_down_l + 0.5 * y0_l + 0.25 * y1_l;
        let filt_out_r = 0.25 * self.os_down_r + 0.5 * y0_r + 0.25 * y1_r;
        self.os_down_l = y1_l;
        self.os_down_r = y1_r;

        (self.dc_l.process(filt_out_l), self.dc_r.process(filt_out_r))
    }
}
