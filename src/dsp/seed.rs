//! Layer 1 — Seed & Listen.
//!
//! Combines:
//! - Optional 4-voice polyphonic internal sound source (4 compact musical modes
//!   derived from MIT-licensed `plaits/dsp` & `beads/dsp/synth.cc` idioms:
//!   Pluck exciter, Formant voice, Organic 2-op FM, and autonomous Ghost Wave).
//! - Real-time input listener (`Listen`): asymmetric envelope follower,
//!   lightweight spectral brightness (centroid proxy), onset transient trigger,
//!   and pitch-class harmony memory (inspired by `marbles` scale learning).

use crate::dsp::math::{DcBlocker, OnePole, Rng, Svf, midi_to_hz, sanitize, semitones_to_ratio, soft_clip};
use std::f32::consts::TAU;

pub const MAX_SEED_VOICES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SeedMode {
    /// Audio processor only; MIDI still tunes the resonator and modulates Trajectory.
    Off = 0,
    /// Filtered mallet/string burst exciter.
    Pluck = 1,
    /// Twin-formant / grainlet reed voice.
    Formant = 2,
    /// 2-operator warm linear FM with index decay.
    Fm = 3,
    /// Autonomous evolving wavetable / harmonic chord cloud (breathes with no input).
    Ghost = 4,
}

impl SeedMode {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Pluck,
            2 => Self::Formant,
            3 => Self::Fm,
            4 => Self::Ghost,
            _ => Self::Off,
        }
    }
}

/// Real-time features extracted from the input signal (and/or internal seed).
#[derive(Clone, Copy, Debug, Default)]
pub struct ListenState {
    /// Smoothed amplitude envelope in `[0, 1]`.
    pub envelope: f32,
    /// Spectral brightness proxy in `[0, 1]` (high vs low band energy).
    pub brightness: f32,
    /// Single-block transient trigger (true on rising onset edge).
    pub onset: bool,
    /// Onset strength in `[0, 1]`.
    pub onset_strength: f32,
}

#[derive(Clone, Copy, Debug)]
struct SeedVoice {
    active: bool,
    gate: bool,
    note: u8,
    freq: f32,
    velocity: f32,
    phase: f64,
    mod_phase: f64,
    sub_phase: f64,
    env: f32,
    burst: f32,
    age: u32,
    pan: f32,
    formant_a: Svf,
    formant_b: Svf,
}

impl SeedVoice {
    fn new() -> Self {
        Self {
            active: false,
            gate: false,
            note: 60,
            freq: 261.6256,
            velocity: 0.0,
            phase: 0.0,
            mod_phase: 0.0,
            sub_phase: 0.0,
            env: 0.0,
            burst: 0.0,
            age: 0,
            pan: 0.0,
            formant_a: Svf::new(),
            formant_b: Svf::new(),
        }
    }

    fn reset(&mut self) {
        self.active = false;
        self.gate = false;
        self.env = 0.0;
        self.burst = 0.0;
        self.formant_a.reset();
        self.formant_b.reset();
    }
}

/// Layer 1 processor: optional internal polyphonic seed + input listener.
pub struct SeedAndListen {
    sr: f32,
    inv_sr: f32,
    voices: [SeedVoice; MAX_SEED_VOICES],
    voice_counter: u32,
    rng: Rng,

    // Autonomous Ghost Wave state (4 harmonic oscillators gently drifting)
    ghost_phases: [f64; 4],
    ghost_lfo_phase: f32,
    ghost_chord_root: f32,

    // Harmonic scale memory (12 pitch classes, updated by MIDI notes)
    pitch_histogram: [f32; 12],
    last_midi_note: f32,
    has_midi_note: bool,
    pitch_bend_semitones: f32,

    // Listen analyzer state
    env_fast: f32,
    env_slow: f32,
    env_follow: f32,
    low_split: OnePole,
    high_split: OnePole,
    low_energy: f32,
    high_energy: f32,
    onset_refractory: u32,
    attack_coeff: f32,
    release_coeff: f32,
    fast_coeff: f32,
    slow_coeff: f32,
    dc_l: DcBlocker,
    dc_r: DcBlocker,
}

impl SeedAndListen {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let mut low_split = OnePole::new();
        let mut high_split = OnePole::new();
        low_split.set_f((600.0 / sr).clamp(0.002, 0.45));
        high_split.set_f((2200.0 / sr).clamp(0.005, 0.45));

        let mut pitch_histogram = [0.0f32; 12];
        // Initialize with an open fifth + ninth harmonic bias (C, D, G, A)
        pitch_histogram[0] = 1.0;
        pitch_histogram[2] = 0.5;
        pitch_histogram[7] = 0.8;
        pitch_histogram[9] = 0.4;

        Self {
            sr,
            inv_sr: 1.0 / sr,
            voices: [SeedVoice::new(); MAX_SEED_VOICES],
            voice_counter: 0,
            rng: Rng::new(0xE111_5EED),
            ghost_phases: [0.0, 0.17, 0.41, 0.73],
            ghost_lfo_phase: 0.0,
            ghost_chord_root: 48.0,
            pitch_histogram,
            last_midi_note: 60.0,
            has_midi_note: false,
            pitch_bend_semitones: 0.0,
            env_fast: 0.0,
            env_slow: 0.0,
            env_follow: 0.0,
            low_split,
            high_split,
            low_energy: 1e-6,
            high_energy: 1e-6,
            onset_refractory: 0,
            attack_coeff: 1.0 - (-1.0 / (0.003 * sr)).exp(),
            release_coeff: 1.0 - (-1.0 / (0.140 * sr)).exp(),
            fast_coeff: 1.0 - (-1.0 / (0.004 * sr)).exp(),
            slow_coeff: 1.0 - (-1.0 / (0.060 * sr)).exp(),
            dc_l: DcBlocker::new(sr),
            dc_r: DcBlocker::new(sr),
        }
    }

    pub fn reset(&mut self) {
        for v in &mut self.voices {
            v.reset();
        }
        self.env_fast = 0.0;
        self.env_slow = 0.0;
        self.env_follow = 0.0;
        self.low_split.reset();
        self.high_split.reset();
        self.low_energy = 1e-6;
        self.high_energy = 1e-6;
        self.onset_refractory = 0;
        self.dc_l.reset();
        self.dc_r.reset();
    }

    pub fn note_on(&mut self, note: u8, velocity: f32) {
        let vel = velocity.clamp(0.05, 1.0);
        self.last_midi_note = f32::from(note);
        self.has_midi_note = true;
        self.ghost_chord_root = f32::from(note).clamp(36.0, 72.0);

        // Update learned pitch-class histogram (Marbles-inspired harmonic memory)
        for h in &mut self.pitch_histogram {
            *h *= 0.88;
        }
        let pc = (note % 12) as usize;
        self.pitch_histogram[pc] = (self.pitch_histogram[pc] + 0.65).min(2.0);

        // Pick a free voice or steal the oldest
        let idx = self
            .voices
            .iter()
            .position(|v| !v.active)
            .or_else(|| self.voices.iter().position(|v| !v.gate))
            .unwrap_or_else(|| self.voices.iter().enumerate().min_by_key(|(_, v)| v.age).map_or(0, |(i, _)| i));

        self.voice_counter = self.voice_counter.wrapping_add(1);
        let v = &mut self.voices[idx];
        v.active = true;
        v.gate = true;
        v.note = note;
        v.freq = midi_to_hz(f32::from(note));
        v.velocity = vel;
        v.env = v.env.max(0.001);
        v.burst = 1.0;
        v.age = self.voice_counter;
        v.pan = match idx {
            0 => -0.35,
            1 => 0.35,
            2 => -0.15,
            _ => 0.15,
        };
    }

    pub fn note_off(&mut self, note: u8) {
        for v in &mut self.voices {
            if v.active && v.note == note {
                v.gate = false;
            }
        }
    }

    pub fn set_pitch_bend(&mut self, semitones: f32) {
        self.pitch_bend_semitones = sanitize(semitones).clamp(-12.0, 12.0);
    }

    pub fn has_active_voices(&self) -> bool {
        self.voices.iter().any(|v| v.active)
    }

    /// Last played MIDI note (with pitch bend), if any.
    pub fn midi_note(&self) -> Option<f32> {
        self.has_midi_note.then_some(self.last_midi_note + self.pitch_bend_semitones)
    }

    /// Quantize a continuous semitone offset to the nearest active pitch class
    /// learned in the harmonic histogram.
    pub fn quantize_interval(&self, semitones: f32) -> f32 {
        let oct = (semitones / 12.0).floor();
        let rem = semitones - oct * 12.0;
        let mut best_pc = rem.round().rem_euclid(12.0);
        let mut best_score = f32::NEG_INFINITY;
        for pc in 0..12 {
            let weight = self.pitch_histogram[pc];
            if weight < 0.08 {
                continue;
            }
            let d = ((pc as f32 - rem + 18.0).rem_euclid(12.0) - 6.0).abs();
            let score = weight * 1.5 - d;
            if score > best_score {
                best_score = score;
                best_pc = pc as f32;
            }
        }
        let candidate = oct * 12.0 + best_pc;
        // Choose closest octave copy
        if (candidate + 12.0 - semitones).abs() < (candidate - semitones).abs() {
            candidate + 12.0
        } else if (candidate - 12.0 - semitones).abs() < (candidate - semitones).abs() {
            candidate - 12.0
        } else {
            candidate
        }
    }

    /// Process one stereo sample of external audio, mix in the optional
    /// internal seed, and update the Listen feature extractor.
    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32, mode: SeedMode, seed_level: f32, timbre: f32) -> (f32, f32, ListenState) {
        let in_l = sanitize(in_l);
        let in_r = sanitize(in_r);

        let mut seed_l = 0.0f32;
        let mut seed_r = 0.0f32;

        if mode != SeedMode::Off && seed_level > 1e-4 {
            let bend_ratio = semitones_to_ratio(self.pitch_bend_semitones);
            let sr = self.sr;
            let inv_sr = self.inv_sr;

            if mode == SeedMode::Ghost {
                // Autonomous wavetable/harmonic chord drone (inspired by Beads internal synth):
                // breathes slowly on its own even with zero external input and zero MIDI notes.
                self.ghost_lfo_phase += 0.11 * inv_sr;
                if self.ghost_lfo_phase >= 1.0 {
                    self.ghost_lfo_phase -= 1.0;
                }
                let breath = 0.5 + 0.5 * (self.ghost_lfo_phase * TAU).sin();
                let root_hz = midi_to_hz(self.ghost_chord_root) * bend_ratio;
                let ratios = [1.0f32, 1.498_307, 2.0, 2.996_614]; // root, fifth, octave, twelfth
                let pans = [-0.55f32, 0.45, -0.25, 0.65];
                let harm = 0.3 + 2.2 * timbre;
                for i in 0..4 {
                    let detune = 1.0 + 0.0025 * ((i as f32 - 1.5) + 0.5 * breath);
                    let f = (root_hz * ratios[i] * detune).clamp(20.0, sr * 0.42);
                    self.ghost_phases[i] = (self.ghost_phases[i] + f64::from(f * inv_sr)) % 1.0;
                    let ph = self.ghost_phases[i] as f32 * TAU;
                    // Soft wavefolded sine + 2nd/3rd partial morph
                    let base = ph.sin() + 0.35 * timbre * (2.0 * ph).sin() + 0.18 * breath * (3.0 * ph).sin();
                    let s = soft_clip(base * (0.45 + 0.35 * harm)) * 0.22;
                    let pan_l = 0.5 * (1.0 - pans[i]);
                    let pan_r = 0.5 * (1.0 + pans[i]);
                    seed_l += s * pan_l;
                    seed_r += s * pan_r;
                }
            }

            // Polyphonic MIDI voices (active in Pluck, Formant, FM, and layered on top in Ghost)
            let attack_r = match mode {
                SeedMode::Pluck => 1.0 - (-1.0 / (0.0015 * sr)).exp(),
                SeedMode::Fm => 1.0 - (-1.0 / (0.004 * sr)).exp(),
                _ => 1.0 - (-1.0 / (0.018 * sr)).exp(),
            };
            let decay_r = match mode {
                SeedMode::Pluck => 1.0 - (-1.0 / (0.045 * sr)).exp(),
                SeedMode::Fm => 1.0 - (-1.0 / (0.350 * sr)).exp(),
                _ => 1.0 - (-1.0 / (0.280 * sr)).exp(),
            };
            let burst_decay = 1.0 - (-1.0 / (0.012 * sr)).exp();

            for v in &mut self.voices {
                if !v.active {
                    continue;
                }
                let target_env = if v.gate && mode != SeedMode::Pluck { 1.0 } else { 0.0 };
                let coeff = if target_env > v.env { attack_r } else { decay_r };
                v.env += coeff * (target_env - v.env);
                v.burst *= 1.0 - burst_decay;

                if mode == SeedMode::Pluck && v.burst < 1e-4 && v.env < 1e-4 {
                    v.active = false;
                    continue;
                }
                if !v.gate && v.env < 1e-4 {
                    v.active = false;
                    continue;
                }

                let f = (v.freq * bend_ratio).clamp(20.0, sr * 0.44);
                let dt = f64::from(f * inv_sr);
                v.phase = (v.phase + dt) % 1.0;
                let ph = v.phase as f32 * TAU;

                let sample = match mode {
                    SeedMode::Pluck => {
                        // Crisp acoustic mallet/pluck burst designed to excite Matter/Fracture
                        let n = self.rng.next_triangular();
                        let click = (ph.sin() * 0.65 + n * (0.45 + 0.55 * timbre)) * v.burst;
                        click * 0.75
                    }
                    SeedMode::Formant => {
                        // Twin-formant resonant vocal/reed impulse train
                        let saw = (v.phase as f32) * 2.0 - 1.0;
                        let f1 = (320.0 + 580.0 * timbre) / sr;
                        let f2 = (900.0 + 1850.0 * (1.0 - 0.5 * timbre)) / sr;
                        v.formant_a.set_f_q(f1.clamp(0.004, 0.42), 5.5);
                        v.formant_b.set_f_q(f2.clamp(0.008, 0.42), 7.5);
                        let y = v.formant_a.process_bp(saw) * 0.7 + v.formant_b.process_bp(saw) * 0.45;
                        soft_clip(y * 1.4) * v.env * 0.48
                    }
                    SeedMode::Fm => {
                        // 2-op warm linear FM (ratio sweeps harmonic ratios with timbre)
                        let ratio = if timbre < 0.33 {
                            1.0
                        } else if timbre < 0.66 {
                            2.0
                        } else {
                            3.0
                        };
                        v.mod_phase = (v.mod_phase + dt * ratio) % 1.0;
                        let mod_sig = (v.mod_phase as f32 * TAU).sin();
                        let index = (0.3 + 3.2 * timbre) * (0.25 + 0.75 * v.burst + 0.4 * v.env);
                        let car = (ph + index * mod_sig).sin();
                        car * v.env * 0.38
                    }
                    SeedMode::Ghost => {
                        // Soft harmonic bell layer for MIDI notes over the ghost drone
                        v.sub_phase = (v.sub_phase + dt * 2.0) % 1.0;
                        let s = ph.sin() * 0.65 + (v.sub_phase as f32 * TAU).sin() * (0.25 + 0.25 * timbre);
                        s * v.env * 0.28
                    }
                    SeedMode::Off => 0.0,
                };

                let s = sample * v.velocity;
                let pl = 0.5 * (1.0 - v.pan);
                let pr = 0.5 * (1.0 + v.pan);
                seed_l += s * pl;
                seed_r += s * pr;
            }

            seed_l = self.dc_l.process(seed_l) * seed_level;
            seed_r = self.dc_r.process(seed_r) * seed_level;
        }

        let out_l = in_l + seed_l;
        let out_r = in_r + seed_r;

        // Listen analyzer on the combined entrance (input + seed)
        let mono = 0.5 * (out_l + out_r);
        let abs_m = mono.abs();

        let env_c = if abs_m > self.env_follow { self.attack_coeff } else { self.release_coeff };
        self.env_follow += env_c * (abs_m - self.env_follow);
        self.env_fast += self.fast_coeff * (abs_m - self.env_fast);
        self.env_slow += self.slow_coeff * (abs_m - self.env_slow);

        // Spectral brightness via 2-band ZDF split
        let lo = self.low_split.process_lp(mono);
        let hi = self.high_split.process_hp(mono);
        self.low_energy += self.slow_coeff * (lo * lo - self.low_energy);
        self.high_energy += self.slow_coeff * (hi * hi - self.high_energy);
        let brightness = (self.high_energy / (self.low_energy + self.high_energy + 1e-7)).sqrt().clamp(0.0, 1.0);

        // Onset detection with 45 ms refractory guard
        let mut onset = false;
        let mut onset_strength = 0.0f32;
        if self.onset_refractory > 0 {
            self.onset_refractory -= 1;
        } else {
            let diff = self.env_fast - self.env_slow * 1.45 - 0.018;
            if diff > 0.0 {
                onset = true;
                onset_strength = (diff * 4.5).clamp(0.15, 1.0);
                self.onset_refractory = (0.045 * self.sr) as u32;
            }
        }

        let listen = ListenState {
            envelope: (self.env_follow * 2.2).clamp(0.0, 1.0),
            brightness,
            onset,
            onset_strength,
        };

        (out_l, out_r, listen)
    }
}
