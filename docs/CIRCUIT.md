# EMILIE — Engineering & DSP Circuit Record

This document records the mathematical design, source provenance, and engineering
decisions behind **EMILIE**, following Jardim Sonoro's evidence-tagging convention.

## Evidence Tags

| Tag | Meaning |
|---|---|
| **[DUMP]** | Verified directly from MIT-licensed STM32F firmware/DSP C++ sources in `reference/eurorack/` (gitignored, not redistributed) |
| **[BOM]** | Verified from open hardware BOM/design spreadsheets in `reference/eurorack/` |
| **[ART]** | Published DSP algorithm / paper (e.g., Julian Parker DAFx-11 diode ring modulator, Cytomic ZDF SVF) |
| **[INFER]** | Derived from hardware topology and circuit physics |
| **[DESIGN]** | Original architectural / musical decision in EMILIE |

> **License boundary:** Every firmware algorithm studied comes strictly from MIT-licensed
> STM32F modules (`beads`, `rings`, `elements`, `warps`, `streams`, `frames`, `marbles`,
> `stages`, `plaits`, `stmlib`). Zero code was copied or adapted from GPL-3.0 AVR
> directories (`grids`, `branches`, `edges`). Analog filter/rectifier stages are clean-room
> Rust implementations informed by component topology.

---

## 1. Unified Five-Layer Signal Graph `[DESIGN]`

```
Stereo Input ──┐
               ├──► [1. Seed & Listen] ──► [2. Fracture] ──► [3. Matter] ──► [4. Skin & Memory] ──► Dry/Wet ──► Out
MIDI / Ghost ──┘          │                     ▲                                     │
                          │ (env, centroid,     └───── Living Dub Feedback Loop ──────┘
                          │  onset, harmony)           (45 Hz HP + LP + 2x-OS Fold + DC Block + SoftClip)
                          ▼
                    [5. Maestro]
             (4-Scene Frames Keyframer +
              Marbles 16-step Déjà Vu +
              Stages WarpPhase Ramp)
```

Key architectural inversions compared to discrete modular racks `[DESIGN]`:
1. **Granular as Mallet (`Fracture -> Matter`):** Each active grain carries its own stereo pan and resonator strike coordinate `strike_pos in [0.05, 0.95]`, exciting the physical modal or waveguide body across stereo space rather than merely smearing its tail.
2. **Single-Gesture Trajectory (`Maestro`):** Rather than automating 30+ controls, four photographed physical states (`A`, `B`, `C`, `D`) interpolate continuously along `Trajectory` (`0..1`), pushed simultaneously by manual gesture, MIDI Mod Wheel / Expression / Aftertouch, `Listen` input dynamics, and the `Pulse / Déjà Vu` segment loop.
3. **Zero-Cable Modulation:** Input envelope, spectral brightness, and transient onsets couple directly into `Trajectory`, grain triggers, and the Vactrol photocell without routing matrices.

---

## 2. Core Primitives (`src/dsp/math.rs`)

- **Zero-Delay-Feedback SVF `[DUMP]`:** Cytomic/Simper trapezoidal SVF (`stmlib/dsp/filter.h:177-247`), computing `hp`, `bp`, and `lp` simultaneously with minimax `tan(pi * f)` approximation (`stmlib/dsp/filter.h:124-133`, falling back to exact `tan` above `0.38 * fs`).
- **Rational Soft Limiter / Clipper `[DUMP]`:** `x * (27 + x^2) / (27 + 9 * x^2)` clamped to `±1` for `|x| > 3` (`stmlib/dsp/dsp.h:101-113`), avoiding transcendental calls in hot inner loops.
- **Cubic Hermite Interpolation `[DUMP]`:** 4-point Catmull-Rom/Hermite polynomial (`stmlib/dsp/dsp.h:52-66`) used in both granular playback and fractional-delay waveguide strings.
- **Parameter Smoothers `[DESIGN]`:** One-pole smoothers that snap cleanly to target (`|target - value| < 1e-6`), reducing settled cost to one branch and eliminating subnormal creep.
- **Subnormal & Non-Finite Protection `[DESIGN]`:** `NoDenormals` (`src/denormals.rs`) sets FTZ+DAZ on x86-64 (`MXCSR |= 0x8040`) and FZ on aarch64 (`FPCR |= 1 << 24`), restoring on drop; `sanitize()` maps any host `NaN`/`Inf` to exact `0.0`.

---

## 3. Layer 1 — Seed & Listen (`src/dsp/seed.rs`)

### 3.1 Optional 4-Voice Polyphonic Seed & Autonomous Ghost Wave `[DUMP][DESIGN]`
- **Off:** Pure stereo audio processor (MIDI still tunes Matter and modulates Trajectory).
- **Pluck `[INFER][DESIGN]`:** Filtered noise + sine mallet burst (12 ms decay) calibrated to strike modal/string resonators cleanly.
- **Formant `[INFER][DESIGN]`:** Twin bandpass-filtered saw/reed voice with timbre-coupled formant sweep.
- **Organic FM `[DUMP][DESIGN]`:** 2-operator linear FM (`plaits/dsp/engine/fm_engine.cc` idiom) with dynamic burst-modulated index.
- **Ghost Wave `[DUMP][DESIGN]`:** Autonomous 4-partial drifting stereo harmonic chord (`[1, 3/2, 2, 3]` ratios with slow breath LFO), inspired by the internal wavetable synthesizer in `beads/dsp/synth.cc` so EMILIE generates living soundscapes with zero external input.

### 3.2 Listen Analyzer & Harmonic Memory `[DUMP][DESIGN]`
- **Asymmetric Envelope Follower:** 3 ms attack / 140 ms release.
- **Spectral Brightness:** 2-band ZDF OnePole energy split (600 Hz LP vs 2.2 kHz HP) yielding a low-CPU centroid proxy in `[0, 1]`.
- **Transient Onset Detector:** Fast (4 ms) vs slow (60 ms) envelope differential with 45 ms refractory guard; triggers extra grains and Vactrol plucks.
- **Pitch-Class Histogram `[DUMP][DESIGN]`:** Decaying 12-bin pitch-class histogram inspired by `marbles/scale_recorder.h`, updated on incoming MIDI notes and used to musically bias granular pitch scatter.

---

## 4. Layer 2 — Fracture (`src/dsp/fracture.rs`)

- **Buffer & Clickless Freeze `[DUMP][DESIGN]`:** Pre-allocated 4.0-second stereo circular buffer sized at `Engine::new(sr)` (zero audio-thread allocations). Engaging `Freeze` ramps the write gate smoothly over 15 ms (`freeze_fade`) to avoid circular splice clicks (`beads/dsp/delay_line.h:296-323` idiom).
- **16-Grain Stereo Scheduler `[DUMP]`:**
  - Reverse playback below `size = 0.30` (`beads/dsp/granular_player.h:97-104`); forward windows span 14 ms to ~1.55 s.
  - Morphing 3-stage ASR grain envelope (`beads/dsp/grain_envelope.h:56-129`): `Shape` in `[0, 1]` sweeps Square -> Quartic Decay (`t^4`) -> SmoothStep Bell -> Reverse Swell.
  - Equal-power grain normalization `1 / sqrt(active + 1)` and bounded stereo pan scatter (`beads/dsp/granular_player.h:116-127`, `randomized_parameter.h:50-54`).
  - Preemptive voice-stealing fade envelope (5 ms) prevents clicks under dense overlap (`beads/dsp/granular_player.h:135-202`).
  - Per-grain `PseudoGaussian(u) = u*(u*(4u - 6) + 4) - 1` (`beads/dsp/randomized_parameter.h:45-48`) scatters time, pitch, size, pan, and resonator strike position.
- **4 Media Patinas `[DUMP][DESIGN]`:**
  - **Clear:** Full-rate linear 32-bit stereo.
  - **Warm Tape:** Asymmetric tape saturation (`warm_clip`), gentle 8.8 kHz head roll-off, subtle wow/flutter (`amount = 0.22`).
  - **Scorched Cassette:** Exact 256-entry 8-bit ITU-T G.711 mu-law table (`beads/dsp/mu_law.cc:70-135`), authentic modulated wow (`0.23 Hz * random_fm`, 88 smp @ 48 kHz scaled to host SR) + flutter (`1.99 Hz`, 15 smp @ 48 kHz) (`beads/dsp/fx/wow_and_flutter.h:73-101`), 95 Hz cassette HPF, and signal-coupled subtle tape hiss (note: hardware cassette hiss arose from 24 kHz codec clocking per `beads/dsp/processor.h:39-46`; here it is gated by signal energy so idle silence stays clean).
  - **12-Bit Digital:** Effective ~30 kHz sample-and-hold decimation + 12-bit quantization (`4096` levels) with smooth reconstruction filtering (`beads/dsp/processor.cc:174-180`).

---

## 5. Layer 3 — Matter (`src/dsp/matter.rs`)

### 5.1 Modal Resonator (`BodyMode::Modal`) `[DUMP]`
Direct port of `rings/dsp/resonator.cc:56-120` and `rings/resources/lookup_tables.py:75-95` (32 active ZDF bandpass modes):
- **Piecewise Stiffness Law `s0(g)`:**
  - `g < 0.25`: `-(0.25 - g) * 0.25` (compressed wood/membrane)
  - `0.25 <= g < 0.30`: `0.0` (exact harmonic dead-zone)
  - `0.30 <= g < 0.90`: `0.01 * 10^(2.005 * (g - 0.30) / 0.60) - 0.01` (bar/glass/plate)
  - `g >= 0.90`: `1.5 - 0.5 * cos(pi * ((g - 0.90) / 0.10)^2)` (metallic bell)
- **Recurrence:** `f_i = (i+1)*f0*stretch_i`, `stretch_{i+1} = stretch_i + s_i`, `s_{i+1} = s_i * (0.93 if s_i < 0 else 0.98)`.
- **Damping & Brightness Guard:** `q0 = 480 * (sr / 48000) * 10^(3.6 * d)`, `b_eff = b^2 * (1 - 0.2 * (1 - g)^8)`, `q_loss = 0.85 * b_eff * (2 - b_eff) + 0.15`, lifting upper-partial sustain via `q_loss += 0.1 * g * (2 - g) * (1 - q_loss)`.
- **Raised-Cosine Stereo Modal Comb:** Exact Chebyshev recurrence yielding `A_i(p) = 0.5 + 0.5 * cos(2 * pi * i * p) = cos^2(pi * i * p)` (`A_0 === 1.0`, fundamental never cancels!), splitting odd/even partials to L/R (`rings/dsp/resonator.cc:106-119`).

### 5.2 Sympathetic Strings (`BodyMode::Sympathetic`) `[DUMP]`
7 coupled Hermite waveguide strings (`rings/dsp/part.cc:242-297`, `rings/dsp/string.cc:103-196`):
- Tuned across Just-Intonation fifths (`±7.01955` st, `+19.01955` st) and octaves (`-12, 0, +12, +24`) via 16th-power magnetic snapping curve `Squash(x)` plus subtle beating detunes `[0.013, 0.011, 0.007, 0.017]` st.
- 3-tap symmetric linear-phase FIR damping (exact 1.0-sample delay) + `Q = 0.5` ZDF SVF damping with exact phase-lag pitch compensation `delay *= 1 - atan(2^(-c/12)) / pi` (`rings/resources/lookup_tables.py:65-67`).
- Sympathetic cross-coupling `(0.20 / 7) * (out_0 - aux_0)` and 7 slow pickup-position LFOs (`[0.50, 0.40, 0.35, 0.23, 0.211, 0.20, 0.171]` Hz).

### 5.3 Dispersive String (`BodyMode::String`) `[DUMP]`
Stereo waveguide strings with `[0.24, 0.26]` linear dead-zone (`rings/dsp/string.cc:145-189`):
- Positive structure (`> 0.26`): Schroeder allpass dispersion `ap_gain = -0.618 * d / (0.15 + |d|)` plus subtle filtered noise FM above `0.75`.
- Negative structure (`< 0.24`): Asymmetric curved sitar/tanpura bridge nonlinearity modulating delay length + AC-coupling blend.

### 5.4 20-Band Formant Bank (`BodyMode::Formant`) `[DUMP]`
Derived from `warps/dsp/vocoder.cc:69-128` & `filter_bank.py:63-74`:
- 20 geometric 1/3-octave ZDF bandpass filters (`87.31 * 2^(i/3)` Hz, `Q = 4.32`).
- Band-proportional asymmetric AR envelope followers (`f_env_i = 80 * 2^(-6r) * 1.2599^i`), freezing band levels when `damping > 0.96`.
- Continuous formant warp (`±2 octaves`, stride `4 * 2^(-4s)`) with quartic crossfade `1 - (1 - 2|s - 0.5|)^4`.

### 5.5 Dual Morphing Filter & Wavefolder `[BOM][ART][INFER][DESIGN]`
- Clean-room stereo nonlinear ZDF SVF pair (`±1.5%` stereo cutoff spread) informed by `blades` BOM (`CoolAudio V2164M` integrators + `1N4148WT` / `BZT585B5V1T` Zener feedback limiting) with continuous `LP -> BP -> HP` morph (`stmlib/dsp/filter.h:400-423`).
- **2x oversampled** analytic bipolar wavefolder (`warps/resources/lookup_tables.py:70-77` idiom) engages smoothly as `Drive` passes 25%, keeping folded overtones alias-free at light CPU cost.

---

## 6. Layer 4 — Skin & Memory (`src/dsp/skin.rs`)

- **Physical Vactrol LPG `[DUMP]`:** Port of `streams/vactrol.cc:110-184` & `waveforms.py:39-45`:
  - Pulse-stretching input rectifier + 2nd-order state `(s0, s1)` with fast reversal coefficients + photocell light-memory sensitization `s2` (~0.8 s light / 60 s dark, scaled to host sample rate) + overshoot `0.35 * s3 * s1`.
  - Exact normalized **Gompertz S-curve** VCA `exp(-10*exp(-13u)) + 0.1*exp(-10*exp(-13u))^0.05` coupled with **quadratic** VCF cutoff `u^2` (90 Hz -> 16 kHz) so brightness closes before amplitude decays.
- **Living Dub Feedback Loop `[BOM][ART][DESIGN]`:**
  - 45 Hz HPF + 5.2 kHz head damper + **2x oversampled** clean-room full-wave rectifier / Parker silicon-diode fold (`kinks` `OPA4171` + `1N4148WT` BOM; `warps/dsp/modulator.cc:347-356`) + mandatory `DcBlocker` + subtle stereo ping-pong weave (`82%/18%`) + `soft_clip` ceiling (`0.82`).
- **Cavity Space & Safety Limiter `[DUMP]`:**
  - 4-allpass diffuser + figure-8 modulated delay tank (`beads/dsp/fx/reverb.h` topology, lengths scaled to host SR) + dual-envelope limiter tracking `max(|L|, |R|, 0.707|L - R|)` (`rings/dsp/limiter.h` + `beads/dsp/limiter.h`).

---

## 7. Layer 5 — Maestro (`src/dsp/maestro.rs`)

- **4-Scene Keyframer `[DUMP][DESIGN]`:** Inspired by `frames/keyframer.cc:125-248`, interpolating 8 normalized DSP channels across Scenes `A..D` with Sine ease-in-out (`0.5*(1 - cos(pi*t))`), Linear, or Step curves. Custom scenes and palette preference serialize into a 137-byte `EMI1` state blob with FNV-1a checksum (`save_state` / `load_state` + lock-free `snapshot_into`).
- **Pulse & Déjà Vu `[DUMP]`:**
  - Exact 16-step circular `RandomSequence` (`marbles/random/random_sequence.h:160-206`) with 12-o'clock lock deadband `[0.47, 0.53] -> 0.5` (`marbles/marbles.cc:245-257`) and quadratic mutation/jump law `p(d) = (2d - 1)^2`.
  - Transitions shaped by `stages/segment_generator.cc:118-130` rational curvature warp `w(t; c) = (1 + a)*t / (1 + a*t)` where `a = 128*(c - 0.5)^2`.

---

## 8. Performance & Real-Time Guarantees `[DESIGN]`

- Zero heap allocations, zero mutexes, zero I/O in `process()` (verified by `rt-paranoid` positive and negative control tests).
- Modal filter banks, waveguide damping filters, formant band followers, and dual SVF coefficients recalculate only on parameter delta.
- 257-entry Gompertz VCA LUT (`skin.rs`), 16-sample control-rate Sympathetic tuning & Wow/Flutter LFOs, and 8-sample control-rate Maestro modulation.
- Sleep-on-silence engages after `0.5 s` below `-110 dBFS` when no MIDI voices or autonomous Ghost seed are active, outputting exact `0.0` at near-zero CPU and waking instantaneously on input/MIDI/parameter change.

### 8.1 Measured Offline Benchmark (`emilie-render bench`, 48 kHz, 128-sample blocks, 6.0 s, x86_64 Linux)

| Scenario | Before (× RT) | After (× RT) | CPU % (After) | Speedup | Peak dBFS |
|---|---:|---:|---:|---:|---:|
| Ghost Strings Room (chord) | 24.8× | **38.8×** | 2.58% | +56% | -14.6 |
| Glass Bell Cathedral (impulse) | 39.9× | **45.0×** | 2.22% | +13% | -16.3 |
| Vactrol Dub Matrix (drums) | 32.2× | **37.8×** | 2.64% | +17% | -5.1 |
| Scorched Cassette (chord) | 24.6× | **28.0×** | 3.57% | +14% | -14.0 |
| Memory Eroded Drone (self) | 19.0× | **26.0×** | 3.85% | +37% | -5.7 |
| Idle Sleep (silence) | 7,959.7× | **10,014.4×** | 0.01% | +26% | -180.0 |

### 8.2 Measured Offline Audio Metrics (`tools/analyze.py`, 48 kHz Stereo, 5.00 s)

| Render | Non-finite | Peak dBFS | RMS dBFS | DC Offset | L−R RMS | Centroid | Energy ≥10 kHz | Clicks |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `01_ghost_strings.wav` | 0 | -14.58 | -27.78 | 0.000005 | -31.15 dBFS | 282 Hz | -69.8 dB | 0 |
| `02_vactrol_dub.wav` | 0 | -5.12 | -23.09 | 0.000335 | -36.21 dBFS | 400 Hz | -20.2 dB | 8 (dry drums) |
| `03_glass_bells.wav` | 0 | -16.30 | -47.75 | 0.000010 | -48.52 dBFS | 4,383 Hz | -16.2 dB | 15 (dry impulses) |
| `04_autonomous_drone.wav` | 0 | -5.71 | -15.53 | 0.000121 | -22.37 dBFS | 281 Hz | -97.2 dB | 0 |
| `05_trajectory_sweep.wav` | 0 | -5.22 | -25.45 | 0.000011 | -31.63 dBFS | 555 Hz | -75.0 dB | 0 |

