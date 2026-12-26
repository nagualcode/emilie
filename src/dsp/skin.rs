//! Layer 4 — Skin & Memory (Physical Vactrol LPG + Living Dub Feedback + Cavity Space + Limiter).
//!
//! Combines:
//! - Digital Vactrol / Low-Pass Gate (`streams/vactrol.cc:110-184`, `waveforms.py:39-45`):
//!   2nd-order nonlinear attack/decay core `(s0, s1)`, photocell sensitization
//!   memory `s2` (~1 s light / ~60 s dark time constants scaled to host rate),
//!   overshoot term, Gompertz S-curve VCA gain, and quadratic VCF cutoff `u^2`
//!   so brightness closes ahead of the amplitude tail.
//! - Living Dub Feedback Loop (fed back into Layer 2 Fracture):
//!   40 Hz HPF + tilt damper + 2x-oversampled clean-room harmonic fold / Parker
//!   diode rectifier (`kinks` OPA4171+1N4148 / `warps` diode approximation) +
//!   mandatory DC blocker + soft limiter for musical self-oscillation that never
//!   escapes 0 dBFS.
//! - Cavity Diffusion Space (compact stereo allpass diffuser + figure-8 tank
//!   derived from `beads/dsp/fx/reverb.h` / `rings/dsp/fx/reverb.h`).
//! - Dual-envelope stereo safety limiter (`beads/dsp/limiter.h` + `rings/dsp/limiter.h`).

use crate::dsp::math::{DcBlocker, OnePole, Svf, crossfade, sanitize, soft_clip, soft_limit};
use std::f32::consts::TAU;

/// 257-entry Gompertz VCA LUT (`streams/resources/waveforms.py:39-45`),
/// eliminating per-sample `exp()` and `powf(0.05)` in the hot audio loop.
fn build_gompertz_lut() -> [f32; 257] {
    let mut lut = [0.0f32; 257];
    let raw = |u: f32| {
        let e = (-10.0 * (-13.0 * u).exp()).exp();
        e + 0.1 * e.powf(0.05)
    };
    let g0 = raw(0.0);
    let inv = 1.0 / (raw(1.0) - g0);
    for (i, slot) in lut.iter_mut().enumerate() {
        let u = i as f32 / 256.0;
        *slot = ((raw(u) - g0) * inv).clamp(0.0, 1.0);
    }
    lut
}

#[inline(always)]
fn gompertz_lookup(lut: &[f32; 257], u: f32) -> f32 {
    let x = u.clamp(0.0, 1.0) * 256.0;
    let i = (x as usize).min(255);
    let f = x - i as f32;
    lut[i] + (lut[i + 1] - lut[i]) * f
}

/// Julian Parker (DAFx-11) silicon diode approximation (`warps/dsp/modulator.cc:347-356`),
/// modelling the 1N4148 rectifier/fold knee in the living feedback path.
#[inline(always)]
fn diode_knee(x: f32) -> f32 {
    let sign = if x > 0.0 { 1.0 } else { -1.0 };
    let mut dz = x.abs() - 0.45;
    dz += dz.abs();
    0.11 * dz * dz * sign
}

/// Clean-room Kinks-inspired full-wave rectifier + diode fold for the dub feedback loop.
/// Guaranteed `feedback_fold(0.0, amount) == 0.0` (DC blocker removes rectified offset on active signal).
#[inline(always)]
fn feedback_fold(x: f32, amount: f32) -> f32 {
    if amount <= 0.002 || x.abs() < 1e-12 {
        return x;
    }
    let rect = x.abs() * 1.15 - 0.25 * x * x;
    let folded = soft_clip(x * (1.0 + 1.8 * amount) + diode_knee(x * 1.9) * 1.4);
    let mix = crossfade(folded, soft_clip(rect * 1.25), amount * 0.40);
    crossfade(x, mix, amount)
}

/// Physical 2nd-order Vactrol LPG (`streams/vactrol.cc:110-184`).
pub struct VactrolLpg {
    sr: f32,
    gompertz: [f32; 257],
    excite_lp: f32,
    s0: f32, // 1st-order photocell conductance
    s1: f32, // 2nd-order velocity
    s2: f32, // Photocell light-memory sensitization (1 s attack / 60 s decay)
    s3: f32, // Fast input tracker (1 ms) for overshoot
    lpg_l: Svf,
    lpg_r: Svf,
    fast_in_c: f32,
    sens_up_c: f32,
    sens_dn_c: f32,
    // Cached decay/attack coefficients & SVF cutoff (`performance.md` #3)
    last_decay: f32,
    c_dec: f32,
    c_att: f32,
    c_fast_att: f32,
    c_fast_dec: f32,
    last_cutoff: f32,
    last_q: f32,
    pub openness: f32,
}

impl VactrolLpg {
    pub fn new(sr: f32) -> Self {
        let mut v = Self {
            sr,
            gompertz: build_gompertz_lut(),
            excite_lp: 0.0,
            s0: 0.0,
            s1: 0.0,
            s2: 0.0,
            s3: 0.0,
            lpg_l: Svf::new(),
            lpg_r: Svf::new(),
            fast_in_c: 1.0 - (-1.0 / (0.001 * sr)).exp(),
            sens_up_c: 1.0 - (-1.0 / (0.80 * sr)).exp(),
            sens_dn_c: 1.0 - (-1.0 / (60.0 * sr)).exp(),
            last_decay: -1.0,
            c_dec: 0.001,
            c_att: 0.01,
            c_fast_att: 0.08,
            c_fast_dec: 0.008,
            last_cutoff: -1.0,
            last_q: -1.0,
            openness: 1.0,
        };
        v.lpg_l.set_f_q(0.42, 0.72);
        v.lpg_r.set_f_q(0.42, 0.72);
        v
    }

    pub fn reset(&mut self) {
        self.excite_lp = 0.0;
        self.s0 = 0.0;
        self.s1 = 0.0;
        self.s2 = 0.0;
        self.s3 = 0.0;
        self.lpg_l.reset();
        self.lpg_r.reset();
        self.openness = 0.0;
    }

    /// Process one stereo sample through the vactrol LPG.
    /// When `depth <= 0.001`, acts as a transparent wire (`openness = 1.0`).
    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32, excite_raw: f32, depth: f32, decay_norm: f32) -> (f32, f32) {
        let depth = depth.clamp(0.0, 1.0);
        if depth <= 0.001 {
            self.openness = 1.0;
            return (l, r);
        }

        // Recalculate attack/decay poles only when decay_norm actually moves
        let d = decay_norm.clamp(0.0, 1.0);
        if (d - self.last_decay).abs() > 1e-4 {
            self.last_decay = d;
            let tau_dec = 0.025 * (d * 6.45).exp2();
            let tau_att = 0.006 + 0.028 * d * d;
            self.c_dec = 1.0 - (-1.0 / (tau_dec * self.sr)).exp();
            self.c_att = 1.0 - (-1.0 / (tau_att * self.sr)).exp();
            self.c_fast_att = (self.c_att * 8.0).min(0.65);
            self.c_fast_dec = (self.c_dec * 8.0).min(0.65);
        }

        // Pulse-stretching asymmetric input rectifier (`streams/vactrol.cc:114-117`)
        let ex = excite_raw.clamp(0.0, 1.5);
        let ex_err = ex - self.excite_lp;
        let ex_c = if ex_err > 0.0 { 0.45 } else { (self.c_dec * 2.0).min(0.35) };
        self.excite_lp += ex_c * ex_err;

        // Fast 1 ms tracker for overshoot
        self.s3 += self.fast_in_c * (self.excite_lp - self.s3);

        // 2nd-order nonlinear photocell dynamics (`streams/vactrol.cc:126-147`)
        let err = self.excite_lp - self.s0;
        let coeff = if err > 0.0 {
            if self.s1 > 0.0 {
                (self.c_att * (1.0 + 3.2 * (1.0 - self.s2))).min(0.8)
            } else {
                self.c_fast_att
            }
        } else if self.s1 < 0.0 {
            self.c_dec
        } else {
            self.c_fast_dec
        };
        self.s0 += coeff * err;
        self.s1 += coeff * (err - self.s1);

        // Photocell light-memory sensitization (`1 s` light / `60 s` dark)
        let target_sens = (self.s0 * 6.0).min(1.0);
        let sens_err = target_sens - self.s2;
        self.s2 += if sens_err > 0.0 { self.sens_up_c } else { self.sens_dn_c } * sens_err;

        // Combine conductance + subtle overshoot, mapped through Gompertz VCA LUT & quadratic VCF
        let idx = (self.s0 + 0.35 * self.s3 * self.s1).clamp(0.0, 1.0);
        let u = (idx * 1.85).min(1.0);
        let vca = gompertz_lookup(&self.gompertz, u);
        let vcf = u * u;
        self.openness = crossfade(1.0, vca, depth);

        let cutoff_hz = 90.0 + 15_910.0 * crossfade(1.0, vcf, depth);
        let q = 0.72 + 0.38 * depth * (4.0 * vcf * (1.0 - vcf));
        if (cutoff_hz - self.last_cutoff).abs() > 1.5 || (q - self.last_q).abs() > 1e-3 {
            self.last_cutoff = cutoff_hz;
            self.last_q = q;
            let f_norm = (cutoff_hz / self.sr).clamp(0.001, 0.44);
            self.lpg_l.set_f_q(f_norm, q);
            self.lpg_r.set_f_q(f_norm, q);
        }

        let fl = self.lpg_l.process_lp(l);
        let fr = self.lpg_r.process_lp(r);
        let gain = crossfade(1.0, vca, depth);
        (crossfade(l, fl * gain, depth), crossfade(r, fr * gain, depth))
    }
}

/// Compact stereo cavity diffuser + figure-8 modulated delay tank
/// (derived from `beads/dsp/fx/reverb.h` / `rings/dsp/fx/reverb.h`).
struct CavitySpace {
    ap1: Vec<f32>,
    ap2: Vec<f32>,
    ap3: Vec<f32>,
    ap4: Vec<f32>,
    del_l: Vec<f32>,
    del_r: Vec<f32>,
    w1: usize,
    w2: usize,
    w3: usize,
    w4: usize,
    wl: usize,
    wr: usize,
    lp_l: f32,
    lp_r: f32,
    lfo1: f32,
    lfo2: f32,
    sr: f32,
}

impl CavitySpace {
    fn new(sr: f32) -> Self {
        let scale = (sr / 48_000.0).clamp(0.5, 4.0);
        let sz = |base: usize| ((base as f32 * scale) as usize).max(32);
        Self {
            ap1: vec![0.0; sz(157)],
            ap2: vec![0.0; sz(223)],
            ap3: vec![0.0; sz(331)],
            ap4: vec![0.0; sz(541)],
            del_l: vec![0.0; sz(4513) + 64],
            del_r: vec![0.0; sz(6317) + 64],
            w1: 0,
            w2: 0,
            w3: 0,
            w4: 0,
            wl: 0,
            wr: 0,
            lp_l: 0.0,
            lp_r: 0.0,
            lfo1: 0.0,
            lfo2: 0.37,
            sr,
        }
    }

    fn reset(&mut self) {
        self.ap1.fill(0.0);
        self.ap2.fill(0.0);
        self.ap3.fill(0.0);
        self.ap4.fill(0.0);
        self.del_l.fill(0.0);
        self.del_r.fill(0.0);
        self.lp_l = 0.0;
        self.lp_r = 0.0;
    }

    #[inline(always)]
    fn allpass(buf: &mut [f32], w: &mut usize, x: f32, k: f32) -> f32 {
        let d = buf[*w];
        let v = x + k * d;
        buf[*w] = v;
        *w += 1;
        if *w >= buf.len() {
            *w = 0;
        }
        d - k * v
    }

    #[inline]
    fn process_sample(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        let amt = amount.clamp(0.0, 1.0);
        if amt <= 0.002 {
            return (l, r);
        }

        let mono = 0.5 * (l + r) * 0.5;
        let mut d = Self::allpass(&mut self.ap1, &mut self.w1, mono, 0.625);
        d = Self::allpass(&mut self.ap2, &mut self.w2, d, 0.625);
        d = Self::allpass(&mut self.ap3, &mut self.w3, d, 0.60);
        d = Self::allpass(&mut self.ap4, &mut self.w4, d, 0.60);

        self.lfo1 = (self.lfo1 + 0.47 / self.sr) % 1.0;
        self.lfo2 = (self.lfo2 + 0.31 / self.sr) % 1.0;
        let mod_l = 16.0 + 12.0 * (self.lfo1 * TAU).sin();
        let mod_r = 16.0 + 12.0 * (self.lfo2 * TAU).sin();

        let len_l = self.del_l.len();
        let len_r = self.del_r.len();
        let rd_l = (self.wl as f32 - (len_l as f32 - 36.0) + mod_l).rem_euclid(len_l as f32);
        let rd_r = (self.wr as f32 - (len_r as f32 - 36.0) + mod_r).rem_euclid(len_r as f32);
        let il0 = (rd_l as usize) % len_l;
        let ir0 = (rd_r as usize) % len_r;
        let tap_l = self.del_l[il0] + (self.del_l[(il0 + 1) % len_l] - self.del_l[il0]) * (rd_l - rd_l.floor());
        let tap_r = self.del_r[ir0] + (self.del_r[(ir0 + 1) % len_r] - self.del_r[ir0]) * (rd_r - rd_r.floor());

        let rt = 0.35 + 0.54 * amt * amt;
        let lp_c = 0.55 - 0.18 * amt;
        self.lp_l += lp_c * (tap_l - self.lp_l);
        self.lp_r += lp_c * (tap_r - self.lp_r);

        // Figure-8 cross-coupled tank
        self.del_l[self.wl] = soft_limit(d + rt * self.lp_r);
        self.del_r[self.wr] = soft_limit(d - rt * self.lp_l);
        self.wl = (self.wl + 1) % len_l;
        self.wr = (self.wr + 1) % len_r;

        let wet = amt * amt * 0.65;
        (l + wet * self.lp_l, r + wet * self.lp_r)
    }
}

pub struct SkinAndMemory {
    pub vactrol: VactrolLpg,
    space: CavitySpace,

    // Feedback conditioning (40 Hz HPF + tilt LP + 2x-OS fold + DC blocker)
    fb_hp_l: OnePole,
    fb_hp_r: OnePole,
    fb_lp_l: OnePole,
    fb_lp_r: OnePole,
    fb_dc_l: DcBlocker,
    fb_dc_r: DcBlocker,
    fb_prev_l: f32,
    fb_prev_r: f32,
    fb_last_l: f32,
    fb_last_r: f32,

    // Dual-envelope output safety limiter (`beads/dsp/limiter.h` + `rings/dsp/limiter.h`)
    lim_peak: f32,
    lim_peak_lp: f32,
    lim_decay: f32,
}

impl SkinAndMemory {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let mut fb_hp_l = OnePole::new();
        let mut fb_hp_r = OnePole::new();
        fb_hp_l.set_f((45.0 / sr).clamp(0.0005, 0.1));
        fb_hp_r.set_f((45.0 / sr).clamp(0.0005, 0.1));

        let mut fb_lp_l = OnePole::new();
        let mut fb_lp_r = OnePole::new();
        fb_lp_l.set_f((5200.0 / sr).clamp(0.01, 0.42));
        fb_lp_r.set_f((5200.0 / sr).clamp(0.01, 0.42));

        Self {
            vactrol: VactrolLpg::new(sr),
            space: CavitySpace::new(sr),
            fb_hp_l,
            fb_hp_r,
            fb_lp_l,
            fb_lp_r,
            fb_dc_l: DcBlocker::new(sr),
            fb_dc_r: DcBlocker::new(sr),
            fb_prev_l: 0.0,
            fb_prev_r: 0.0,
            fb_last_l: 0.0,
            fb_last_r: 0.0,
            lim_peak: 0.0,
            lim_peak_lp: 0.0,
            lim_decay: 1.0 / (sr * 0.45),
        }
    }

    pub fn reset(&mut self) {
        self.vactrol.reset();
        self.space.reset();
        self.fb_hp_l.reset();
        self.fb_hp_r.reset();
        self.fb_lp_l.reset();
        self.fb_lp_r.reset();
        self.fb_dc_l.reset();
        self.fb_dc_r.reset();
        self.fb_prev_l = 0.0;
        self.fb_prev_r = 0.0;
        self.fb_last_l = 0.0;
        self.fb_last_r = 0.0;
        self.lim_peak = 0.0;
        self.lim_peak_lp = 0.0;
    }

    /// Retrieve conditioned feedback sample from the previous step to feed back
    /// into Layer 2 Fracture.
    #[inline(always)]
    pub fn feedback_return(&self) -> (f32, f32) {
        (self.fb_last_l, self.fb_last_r)
    }

    /// Process one stereo sample through Vactrol LPG, update the living feedback
    /// bus, apply Cavity Space, and apply output safety limiting.
    #[inline]
    pub fn process_sample(
        &mut self,
        in_l: f32,
        in_r: f32,
        excite: f32,
        vactrol_depth: f32,
        vactrol_decay: f32,
        feedback: f32,
        fold: f32,
        space_amt: f32,
    ) -> (f32, f32) {
        let in_l = sanitize(in_l);
        let in_r = sanitize(in_r);

        let (vl, vr) = self.vactrol.process_sample(in_l, in_r, excite, vactrol_depth, vactrol_decay);

        // Prepare conditioned living dub feedback return (for next sample into Fracture)
        let fb = feedback.clamp(0.0, 0.98);
        if fb > 0.001 {
            // 2x-oversampled diode fold / rectifier in the feedback path
            let mid_l = 0.5 * (self.fb_prev_l + vl);
            let mid_r = 0.5 * (self.fb_prev_r + vr);
            self.fb_prev_l = vl;
            self.fb_prev_r = vr;
            let f0_l = feedback_fold(mid_l, fold);
            let f0_r = feedback_fold(mid_r, fold);
            let f1_l = feedback_fold(vl, fold);
            let f1_r = feedback_fold(vr, fold);
            let folded_l = 0.5 * (f0_l + f1_l);
            let folded_r = 0.5 * (f0_r + f1_r);

            // Band-limit + DC-block + cross-channel subtle ping-pong + safe ceiling
            let fl = self.fb_dc_l.process(self.fb_lp_l.process_lp(self.fb_hp_l.process_hp(folded_l)));
            let fr = self.fb_dc_r.process(self.fb_lp_r.process_lp(self.fb_hp_r.process_hp(folded_r)));
            let gain = fb * 0.88;
            // Subtle stereo ping-pong weave inside the feedback loop
            let weave_l = fl * 0.82 + fr * 0.18;
            let weave_r = fr * 0.82 + fl * 0.18;
            self.fb_last_l = soft_clip(weave_l * gain * 1.25) * 0.82;
            self.fb_last_r = soft_clip(weave_r * gain * 1.25) * 0.82;
        } else {
            self.fb_last_l = 0.0;
            self.fb_last_r = 0.0;
        }

        // Stereo Cavity Space
        let (sl, sr) = self.space.process_sample(vl, vr, space_amt);

        // Dual-envelope transparent safety limiter (`beads/dsp/limiter.h` + `rings/dsp/limiter.h`)
        let peak = sl.abs().max(sr.abs()).max((sl - sr).abs() * 0.707);
        let p_c = if peak > self.lim_peak { 0.10 } else { self.lim_decay };
        self.lim_peak += p_c * (peak - self.lim_peak);
        let lp_c = if self.lim_peak > self.lim_peak_lp { 0.50 } else { self.lim_decay };
        self.lim_peak_lp += lp_c * (self.lim_peak - self.lim_peak_lp);
        let lim_gain = if self.lim_peak_lp > 0.88 { 0.88 / self.lim_peak_lp } else { 1.0 };

        (soft_clip(sl * lim_gain * 0.96), soft_clip(sr * lim_gain * 0.96))
    }
}
