//! Quality gates and DSP verification tests for EMILIE (`jardimsonoro/references/quality-gates.md`).
#![allow(clippy::field_reassign_with_default)]

use super::*;
use crate::dsp::engine::{Engine, Settings};
use crate::dsp::fracture::MediaMode;
use crate::dsp::maestro::{Scene, SceneBank, SceneCurve};
use crate::dsp::matter::BodyMode;
use crate::dsp::math::midi_to_hz;
use crate::dsp::seed::SeedMode;
use crate::params::{EmilieParams, EmilieParamsParamId as P, IDS, KEYS};
use std::time::Duration;
use truce_test::{InputSource, assert_no_audio_alloc, assertions, driver};

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// Autocorrelation pitch estimator (Hz) around `guess` for concert-pitch verification.
fn estimate_pitch(x: &[f32], fs: f64, guess: f64) -> f64 {
    let p = fs / guess;
    let n = (x.len() / 2).min((40.0 * p) as usize).max(256);
    let like = |lag: usize| x[..n].iter().zip(&x[lag..lag + n]).map(|(a, b)| f64::from(a * b)).sum::<f64>();
    let lo = (p * 0.85).max(8.0) as usize;
    let hi = ((p * 1.15) as usize + 2).min(x.len().saturating_sub(n + 2));
    let j = (lo..hi).max_by(|a, b| like(*a).total_cmp(&like(*b))).expect("lag");
    let (a, b, c) = (like(j - 1), like(j), like(j + 1));
    let denom = a - 2.0 * b + c;
    let lag = if denom.abs() > 1e-12 { j as f64 + 0.5 * (a - c) / denom } else { j as f64 };
    fs / lag
}

// ---------------------------------------------------------------------------
// 1. Metadata, Buses, Parameters & State
// ---------------------------------------------------------------------------

#[test]
fn info_and_buses_are_valid() {
    truce_test::assert_valid_info::<Plugin>();
    truce_test::assert_no_duplicate_param_ids::<Plugin>();
    truce_test::assert_param_defaults_match::<Plugin>();
    truce_test::assert_param_normalized_clamped::<Plugin>();
    truce_test::assert_param_normalized_roundtrip::<Plugin>();
    truce_test::assert_au_type_codes_ascii::<Plugin>();
    truce_test::assert_fourcc_roundtrip::<Plugin>();
    let info = <Plugin as truce_core::plugin::PluginRuntime>::info();
    assert!(info.accepts_midi_in, "EMILIE must accept MIDI input (aumf)");
}

#[test]
fn state_round_trips_and_survives_garbage() {
    truce_test::assert_state_round_trip::<Plugin>();
    truce_test::assert_corrupt_state_no_crash::<Plugin>();
    truce_test::assert_empty_state_no_crash::<Plugin>();

    // Verify custom SceneBank + Theme binary codec round-trip and corruption rejection
    let custom = SceneBank {
        scenes: [
            Scene::new([0.11, 0.22, 0.33, 0.44, 0.55, 0.66, 0.77, 0.88]),
            Scene::new([0.90, 0.80, 0.70, 0.60, 0.50, 0.40, 0.30, 0.20]),
            Scene::new([0.05, 0.95, 0.15, 0.85, 0.25, 0.75, 0.35, 0.65]),
            Scene::new([0.50, 0.50, 0.50, 0.50, 0.50, 0.50, 0.50, 0.50]),
        ],
    };
    let mut blob = Vec::new();
    custom.encode_state(2, &mut blob);
    let (decoded, theme) = SceneBank::decode_state(&blob).expect("valid state decodes");
    assert_eq!(theme, 2);
    assert_eq!(decoded, custom);

    // Flip a checksum byte -> must reject cleanly
    let mut bad = blob.clone();
    bad[10] ^= 0xFF;
    assert!(SceneBank::decode_state(&bad).is_none());
    assert!(SceneBank::decode_state(&[1, 2, 3]).is_none());
}

#[test]
fn preset_keys_and_files_match_parameters() {
    let infos = EmilieParams::new().param_infos();
    assert_eq!(infos.len(), KEYS.len());
    let mut ids: Vec<u32> = IDS.iter().map(|i| (*i).into()).collect();
    assert!(ids.iter().all(|id| infos.iter().any(|i| i.id == *id)));
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), KEYS.len());

    // Every .preset file on disk is compiled into presets::library()
    let mut on_disk = 0usize;
    for cat in std::fs::read_dir("presets").unwrap() {
        let p = cat.unwrap().path();
        if p.is_dir() {
            on_disk += std::fs::read_dir(p)
                .unwrap()
                .filter(|f| f.as_ref().unwrap().path().extension().is_some_and(|e| e == "preset"))
                .count();
        }
    }
    let lib = crate::presets::library();
    assert_eq!(lib.len(), on_disk, "run tools/gen_presets.py");
    assert_eq!(lib.len(), 12);
}

#[test]
fn a_fresh_instance_is_the_first_preset() {
    let p = EmilieParams::new();
    let first = &crate::presets::library()[0];
    assert_eq!(first.name, "Ghost Strings Room");
    for (k, v) in &first.values {
        let id: u32 = IDS[KEYS.iter().position(|q| q == k).unwrap()].into();
        let have = p.get_plain(id).unwrap();
        assert!((have - v).abs() < 1e-3 * v.abs().max(1.0), "{k}: {have} in plugin vs {v} in preset");
    }
}

// ---------------------------------------------------------------------------
// 2. Silence, Sleep, Transparency, Panic, Host Safety
// ---------------------------------------------------------------------------

#[test]
fn untouched_it_is_quiet() {
    let r = driver!(Plugin)
        .sample_rate(48_000.0)
        .channels(2)
        .block_size(256)
        .duration(Duration::from_millis(500))
        .input(InputSource::Silence)
        .run();
    assertions::assert_no_nans(&r);
    assert!(peak(&r.output[0]) < 1e-6, "unexpected noise: {}", peak(&r.output[0]));
    assert!(peak(&r.output[1]) < 1e-6, "unexpected noise: {}", peak(&r.output[1]));
}

#[test]
fn dry_mix_is_transparent() {
    let sr = 48_000.0;
    let mut eng = Engine::new(sr);
    let mut s = Settings::default();
    s.mix = 0.0;
    s.seed = SeedMode::Off;
    s.output_db = 0.0;
    eng.set(&s);
    eng.snap_smoothers();

    let n = 4096;
    let in_l: Vec<f32> = (0..n).map(|i| 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / sr as f32).sin()).collect();
    let in_r: Vec<f32> = (0..n).map(|i| 0.4 * (std::f32::consts::TAU * 660.0 * i as f32 / sr as f32).sin()).collect();
    let mut out_l = vec![0.0f32; n];
    let mut out_r = vec![0.0f32; n];
    eng.process(&in_l, &in_r, &mut out_l, &mut out_r);

    let err_l: Vec<f32> = in_l.iter().zip(&out_l).map(|(a, b)| a - b).collect();
    let err_r: Vec<f32> = in_r.iter().zip(&out_r).map(|(a, b)| a - b).collect();
    assert!(db(rms(&err_l)) < -140.0, "L not transparent: {:.1} dB", db(rms(&err_l)));
    assert!(db(rms(&err_r)) < -140.0, "R not transparent: {:.1} dB", db(rms(&err_r)));
}

#[test]
fn a_silent_organism_sleeps_and_wakes_on_input() {
    let sr = 48_000.0;
    let mut eng = Engine::new(sr);
    let mut s = Settings::default();
    s.seed = SeedMode::Off;
    eng.set(&s);
    eng.snap_smoothers();

    let z = vec![0.0f32; 256];
    let mut ol = vec![0.0f32; 256];
    let mut or = vec![0.0f32; 256];
    for _ in 0..200 {
        eng.process(&z, &z, &mut ol, &mut or);
    }
    assert!(eng.is_sleeping(), "engine should sleep after >0.5 s of silence");
    assert_eq!(peak(&ol), 0.0);

    // Wake on audio impulse
    let mut imp = vec![0.0f32; 256];
    imp[0] = 0.8;
    eng.process(&imp, &imp, &mut ol, &mut or);
    assert!(!eng.is_sleeping(), "engine must wake immediately on audio input");
    assert!(peak(&ol) > 0.01);
}

#[test]
fn a_key_sounds_and_fades() {
    let r = driver!(Plugin)
        .sample_rate(48_000.0)
        .channels(2)
        .block_size(128)
        .duration(Duration::from_millis(3000))
        .input(InputSource::Silence)
        .script(|s| {
            s.set_param(P::Seed, 3.0); // Organic FM
            s.set_param(P::SeedLevel, 0.75);
            s.set_param(P::Mix, 1.0);
            s.set_param(P::Feedback, 0.05);
            s.set_param(P::Damping, 0.25);
            s.set_param(P::Space, 0.0);
            s.set_param(P::SceneDepth, 0.0);
            s.wait_ms(40);
            s.note_on(60, 0.85);
            s.wait_ms(500);
            s.note_off(60);
        })
        .run();
    assertions::assert_no_nans(&r);
    let sr = 48_000;
    let on = db(rms(&r.output[0][sr / 10..sr / 2]));
    let late = db(rms(&r.output[0][sr * 25 / 10..]));
    assert!(on > -30.0, "MIDI note too quiet: {on:.1} dBFS");
    assert!(late < on - 30.0, "MIDI note did not decay: {on:.1} -> {late:.1} dBFS");
}

#[test]
fn keys_are_in_tune() {
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for key in [45u8, 57, 64, 69] {
            let mut eng = Engine::new(fs);
            let mut s = Settings::default();
            // Pure modal harmonic sweet spot (structure 0.28 -> stiffness 0.0)
            s.seed = SeedMode::Pluck;
            s.seed_level = 0.85;
            s.density = 0.0; // Direct excitation into resonator
            s.matter = 1.0;
            s.body = BodyMode::Modal;
            s.structure = 0.28;
            s.brightness = 0.35;
            s.damping = 0.72;
            s.position = 0.5;
            s.filter_hz = 16_000.0;
            s.filter_morph = 0.0;
            s.drive = 0.0;
            s.feedback = 0.0;
            s.vactrol = 0.0;
            s.space = 0.0;
            s.mix = 1.0;
            s.scene_depth = 0.0;
            eng.set(&s);
            eng.snap_smoothers();
            eng.note_on(key, 0.9);

            let n = (fs * 0.6) as usize;
            let z = vec![0.0f32; n];
            let mut l = vec![0.0f32; n];
            let mut r = vec![0.0f32; n];
            eng.process(&z, &z, &mut l, &mut r);
            let mono: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
            let start = (fs * 0.12) as usize;
            let want = f64::from(midi_to_hz(f32::from(key)));
            let got = estimate_pitch(&mono[start..], fs, want);
            let cents = 1200.0 * (got / want).log2();
            assert!(cents.abs() < 8.0, "key {key} @ {fs} Hz: got {got:.2} Hz vs {want:.2} Hz ({cents:+.1} cents)");
        }
    }
}

#[test]
fn panic_silences_everything_at_once() {
    let r = driver!(Plugin)
        .sample_rate(48_000.0)
        .channels(2)
        .block_size(64)
        .duration(Duration::from_millis(1200))
        .input(InputSource::Silence)
        .script(|s| {
            s.set_param(P::Seed, 4.0); // Ghost autonomous
            s.set_param(P::SeedLevel, 0.9);
            s.set_param(P::Feedback, 0.90);
            s.set_param(P::Damping, 0.90);
            s.set_param(P::Space, 0.80);
            s.set_param(P::Mix, 1.0);
            s.wait_ms(600);
            s.cc(120, 0.0); // Panic CC 120
            s.wait_ms(120);
        })
        .run();
    assertions::assert_no_nans(&r);
    let sr = 48_000;
    let before = rms(&r.output[0][sr * 4 / 10..sr * 6 / 10]);
    let during_panic = peak(&r.output[0][sr * 62 / 100..sr * 70 / 100]);
    assert!(before > 0.01, "expected autonomous sound before panic, got {before}");
    assert!(during_panic < 1e-5, "panic did not silence immediately: {during_panic}");
}

#[test]
fn a_bad_sample_from_the_host_does_not_silence_the_plugin() {
    let sr = 48_000.0;
    let mut eng = Engine::new(sr);
    let mut s = Settings::default();
    s.feedback = 0.65;
    s.matter = 0.7;
    s.mix = 0.8;
    eng.set(&s);
    eng.snap_smoothers();

    // Feed a block containing NaN, +Inf, -Inf
    let mut bad_l = vec![0.25f32; 256];
    let mut bad_r = vec![0.25f32; 256];
    bad_l[10] = f32::NAN;
    bad_l[11] = f32::INFINITY;
    bad_r[20] = f32::NEG_INFINITY;
    let mut ol = vec![0.0f32; 256];
    let mut or = vec![0.0f32; 256];
    eng.process(&bad_l, &bad_r, &mut ol, &mut or);
    assert!(ol.iter().all(|v| v.is_finite()) && or.iter().all(|v| v.is_finite()));

    // Subsequent normal sine blocks must keep sounding cleanly
    let sine: Vec<f32> = (0..1024).map(|i| 0.5 * (std::f32::consts::TAU * 330.0 * i as f32 / sr as f32).sin()).collect();
    let mut o2l = vec![0.0f32; 1024];
    let mut o2r = vec![0.0f32; 1024];
    eng.process(&sine, &sine, &mut o2l, &mut o2r);
    assert!(o2l.iter().all(|v| v.is_finite()) && o2r.iter().all(|v| v.is_finite()));
    assert!(rms(&o2l) > 0.05, "plugin stayed muted after bad host sample");
}

// ---------------------------------------------------------------------------
// 3. Real-Time Safety (`--features rt-paranoid`)
// ---------------------------------------------------------------------------

#[test]
fn process_is_allocation_free() {
    assert!(truce_core::rt::is_active(), "run with --features rt-paranoid");
    truce_core::rt::set_check_dealloc(true);
    assert_no_audio_alloc(|| {
        driver!(Plugin)
            .sample_rate(48_000.0)
            .channels(2)
            .block_size(128)
            .duration(Duration::from_millis(600))
            .input(InputSource::Generator(Box::new(|i, sr| 0.4 * (std::f64::consts::TAU * 220.0 * i as f64 / sr).sin() as f32)))
            .script(|s| {
                s.note_on(60, 0.9);
                s.set_param(P::Seed, 4.0);
                s.set_param(P::Trajectory, 0.25);
                s.set_param(P::Feedback, 0.75);
                s.set_param(P::Fold, 0.60);
                s.wait_ms(120);
                s.set_param(P::Body, 0.0);
                s.set_param(P::Media, 2.0);
                s.set_param(P::Trajectory, 0.85);
                s.wait_ms(120);
                s.set_param(P::Body, 3.0);
                s.set_param(P::Freeze, 1.0);
                s.wait_ms(120);
                s.cc(1, 0.8);
                s.cc(120, 0.0);
                s.wait_ms(120);
                s.note_off(60);
            })
            .run()
    });
    truce_core::rt::set_check_dealloc(false);
}

/// Negative control: proves the RT checker actually catches an allocation.
#[test]
fn the_rt_checker_catches_an_allocation() {
    assert!(truce_core::rt::is_active(), "run with --features rt-paranoid");
    truce_test::assert_audio_alloc(|| {
        let _rt = truce_core::rt::RtSection::enter();
        let v: Vec<u8> = std::hint::black_box(Vec::with_capacity(64));
        std::hint::black_box(v);
    });
}

// ---------------------------------------------------------------------------
// 4. DSP Stress, 60-Second Stability, Autonomous Mode & All 12 Presets
// ---------------------------------------------------------------------------

#[test]
fn extreme_settings_60s_stability_and_bounded_ceiling() {
    let sr = 48_000.0;
    let mut eng = Engine::new(sr);
    let mut s = Settings::default();
    s.density = 1.0;
    s.size = 0.15; // reverse dense cloud
    s.pitch_st = 12.0;
    s.scatter = 1.0;
    s.media = MediaMode::Cassette;
    s.matter = 1.0;
    s.body = BodyMode::Modal;
    s.structure = 0.98;
    s.brightness = 1.0;
    s.damping = 1.0;
    s.filter_hz = 3200.0;
    s.filter_morph = 0.5;
    s.drive = 1.0;
    s.seed = SeedMode::Ghost;
    s.seed_level = 1.0;
    s.feedback = 1.0;
    s.fold = 1.0;
    s.pulse_rate = 12.0;
    s.deja_vu = 0.85;
    s.pulse_depth = 1.0;
    s.listen_depth = 1.0;
    s.vactrol = 0.8;
    s.vactrol_decay = 0.9;
    s.space = 1.0;
    s.mix = 1.0;
    s.output_db = 0.0;
    s.scene_depth = 1.0;
    eng.set(&s);
    eng.snap_smoothers();

    let block = 512usize;
    let total_blocks = (60.0 * sr) as usize / block; // full 60 seconds!
    let mut in_l = [0.0f32; 512];
    let mut in_r = [0.0f32; 512];
    let mut out_l = [0.0f32; 512];
    let mut out_r = [0.0f32; 512];
    let mut max_peak = 0.0f32;

    for b in 0..total_blocks {
        // Rapidly sweep Trajectory and switch body modes mid-stream
        s.trajectory = ((b as f32 * 0.073).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        s.body = BodyMode::from_index((b / 1400) % 4);
        s.media = MediaMode::from_index((b / 1000) % 4);
        eng.set(&s);
        for i in 0..block {
            let t = (b * block + i) as f32 / sr as f32;
            in_l[i] = 0.6 * (std::f32::consts::TAU * 110.0 * t).sin();
            in_r[i] = 0.6 * (std::f32::consts::TAU * 165.0 * t).sin();
        }
        eng.process(&in_l, &in_r, &mut out_l, &mut out_r);
        for i in 0..block {
            assert!(out_l[i].is_finite() && out_r[i].is_finite(), "non-finite at block {b}");
            max_peak = max_peak.max(out_l[i].abs()).max(out_r[i].abs());
        }
    }
    assert!(max_peak > 0.05 && max_peak <= 1.05, "unexpected ceiling: {max_peak}");
}

#[test]
fn autonomous_mode_breathes_with_silent_input() {
    let sr = 48_000.0;
    let mut eng = Engine::new(sr);
    let mut vals = EmilieParams::new().values();
    let drone = crate::presets::library().iter().find(|p| p.name == "Memory Eroded Drone").unwrap();
    for (k, v) in &drone.values {
        assert!(vals.set(k, *v));
    }
    eng.set_scenes(drone.scenes);
    eng.set(&vals.settings());
    eng.snap_smoothers();

    let n = 48_000 * 2;
    let z = vec![0.0f32; n];
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    eng.process(&z, &z, &mut l, &mut r);

    assert!(l.iter().all(|v| v.is_finite()) && r.iter().all(|v| v.is_finite()));
    let level_db = db(rms(&l[12_000..]));
    let diff_db = db(rms(&l[12_000..].iter().zip(&r[12_000..]).map(|(a, b)| a - b).collect::<Vec<_>>()));
    assert!(level_db > -36.0 && peak(&l) <= 1.02, "autonomous drone level out of bounds: {level_db:.1} dBFS, peak {}", peak(&l));
    assert!(diff_db > -48.0, "autonomous drone should have stereo width: L-R {diff_db:.1} dBFS");
}

#[test]
fn every_preset_parses_sounds_and_stays_bounded() {
    let sr = 48_000.0;
    let n = 48_000;
    // Test signal: impulse + warm dual sine
    let mut in_l = vec![0.0f32; n];
    let mut in_r = vec![0.0f32; n];
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let burst = if i < 200 { (-t * 250.0).exp() * 0.7 } else { 0.0 };
        let tone = 0.25 * (std::f32::consts::TAU * 220.0 * t).sin() * (-t * 1.8).exp();
        in_l[i] = burst + tone;
        in_r[i] = burst + tone * 0.9;
    }

    for p in crate::presets::library() {
        let mut vals = EmilieParams::new().values();
        for (k, v) in &p.values {
            assert!(vals.set(k, *v), "{}: unknown key {k}", p.name);
        }
        let mut eng = Engine::new(sr);
        eng.set_scenes(p.scenes);
        eng.set(&vals.settings());
        eng.snap_smoothers();
        eng.note_on(60, 0.8);

        let mut ol = vec![0.0f32; n];
        let mut or = vec![0.0f32; n];
        eng.process(&in_l, &in_r, &mut ol, &mut or);

        assert!(ol.iter().all(|v| v.is_finite()) && or.iter().all(|v| v.is_finite()), "{}: NaN/Inf", p.name);
        let pk = peak(&ol).max(peak(&or));
        let r_db = db(rms(&ol));
        assert!(r_db > -45.0, "{}: too quiet ({r_db:.1} dBFS)", p.name);
        assert!(pk <= 1.05, "{}: peak too hot ({pk:.3})", p.name);
    }
}

#[test]
fn variable_block_sizes_and_sample_rates_are_stable() {
    for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let mut eng = Engine::new(sr);
        let s = Settings::default();
        eng.set(&s);
        eng.snap_smoothers();
        for &blk in &[17usize, 32, 64, 128, 333, 512, 1024] {
            let in_l = vec![0.3f32; blk];
            let in_r = vec![-0.2f32; blk];
            let mut out_l = vec![0.0f32; blk];
            let mut out_r = vec![0.0f32; blk];
            eng.process(&in_l, &in_r, &mut out_l, &mut out_r);
            assert!(out_l.iter().all(|v| v.is_finite()) && out_r.iter().all(|v| v.is_finite()), "sr={sr} blk={blk}");
        }
    }
}

#[test]
fn keyframer_curves_and_deja_vu_behave_accurately() {
    let bank = SceneBank::default();
    let a = bank.evaluate(0.0, SceneCurve::Smooth);
    let d = bank.evaluate(1.0, SceneCurve::Smooth);
    assert_eq!(a, bank.scenes[0].values);
    assert_eq!(d, bank.scenes[3].values);

    // Midpoint between A and B at 1/6 should be exact average for both Smooth and Linear
    let mid_lin = bank.evaluate(1.0 / 6.0, SceneCurve::Linear);
    let mid_sm = bank.evaluate(1.0 / 6.0, SceneCurve::Smooth);
    for i in 0..8 {
        let avg = 0.5 * (bank.scenes[0].values[i] + bank.scenes[1].values[i]);
        assert!((mid_lin[i] - avg).abs() < 1e-4);
        assert!((mid_sm[i] - avg).abs() < 1e-4);
    }

    // Déjà Vu at 0.50 (12 o'clock lock) must repeat identically every 8 steps!
    let mut pulse = crate::dsp::maestro::PulseDejaVu::new(8000.0);
    let mut vals = Vec::new();
    for _ in 0..24_000 {
        let (v, trig) = pulse.process_sample(10.0, 0.50);
        if trig {
            vals.push(v);
        }
    }
    assert!(vals.len() >= 24, "expected >= 24 triggers, got {}", vals.len());
    for k in 8..16 {
        assert!((vals[k] - vals[k + 8]).abs() < 1e-3, "Déjà Vu lock drifted at step {k}: {} vs {}", vals[k], vals[k + 8]);
    }
}

// ---------------------------------------------------------------------------
// 5. Headless GUI Screenshots (`-- --ignored`, inspected visually!)
// ---------------------------------------------------------------------------

#[cfg(test)]
fn render_editor_png(path: &str, w: u32, h: u32, scale: f64, theme: u8, drawer: bool, tab: usize, insets: (f32, f32, f32, f32)) {
    // Safety: screenshot tests run single-threaded or sequentially inside a single test fn.
    unsafe {
        std::env::set_var("EMILIE_DEMO", "1");
        std::env::set_var("EMILIE_THEME", theme.to_string());
        std::env::set_var("EMILIE_DRAWER", if drawer { "1" } else { "0" });
        std::env::set_var("EMILIE_TAB", tab.to_string());
    }
    crate::ui::set_insets(insets.0, insets.1, insets.2, insets.3);

    let params = Arc::new(EmilieParams::new());
    params.ui.set_theme_mode(theme);
    params.set_plain(P::Trajectory.into(), 0.34);
    let mut editor = Emilie::editor(params.clone());
    editor.set_scale_factor(scale);
    editor.set_size(w, h);
    let (pixels, pw, ph) = editor.screenshot(params as Arc<dyn Params>).expect("headless screenshot");
    if let Some(parent) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    truce_core::screenshot::save_png(std::path::Path::new(path), &pixels, pw, ph);

    crate::ui::set_insets(0.0, 0.0, 0.0, 0.0);
    unsafe {
        std::env::remove_var("EMILIE_DEMO");
        std::env::remove_var("EMILIE_THEME");
        std::env::remove_var("EMILIE_DRAWER");
        std::env::remove_var("EMILIE_TAB");
    }
}

/// Renders primary README / documentation screenshots in all 3 Wada palettes.
#[test]
#[ignore]
fn screenshots() {
    render_editor_png("docs/screenshot.png", ui::WINDOW_W, ui::WINDOW_H, 2.0, 0, false, 0, (0.0, 0.0, 0.0, 0.0));
    render_editor_png("docs/screenshot-lamp.png", ui::WINDOW_W, ui::WINDOW_H, 2.0, 1, false, 0, (0.0, 0.0, 0.0, 0.0));
    render_editor_png("docs/screenshot-night.png", ui::WINDOW_W, ui::WINDOW_H, 2.0, 2, false, 0, (0.0, 0.0, 0.0, 0.0));
}

struct ShotCase {
    name: &'static str,
    w: u32,
    h: u32,
    theme: u8,
    drawer: bool,
    tab: usize,
    insets: (f32, f32, f32, f32),
}

/// Renders the full Jardim Sonoro responsive size matrix into `target/sizes/` for visual inspection.
#[test]
#[ignore]
fn screenshot_sizes() {
    let cases = [
        ShotCase { name: "01_desktop_paper.png", w: 1180, h: 760, theme: 0, drawer: false, tab: 0, insets: (0.0, 0.0, 0.0, 0.0) },
        ShotCase { name: "02_desktop_drawer.png", w: 1180, h: 760, theme: 0, drawer: true, tab: 0, insets: (0.0, 0.0, 0.0, 0.0) },
        ShotCase { name: "03_daw_strip_1400x420.png", w: 1400, h: 420, theme: 1, drawer: false, tab: 0, insets: (0.0, 0.0, 0.0, 0.0) },
        ShotCase { name: "04_ipad_portrait_820x1180.png", w: 820, h: 1180, theme: 0, drawer: false, tab: 0, insets: (0.0, 0.0, 0.0, 0.0) },
        ShotCase { name: "05_square_900x900.png", w: 900, h: 900, theme: 2, drawer: false, tab: 0, insets: (0.0, 0.0, 0.0, 0.0) },
        ShotCase { name: "06_mac_small_480x380.png", w: 480, h: 380, theme: 0, drawer: false, tab: 1, insets: (0.0, 0.0, 0.0, 0.0) },
        ShotCase { name: "07_mac_narrow_600x1000.png", w: 600, h: 1000, theme: 1, drawer: false, tab: 1, insets: (0.0, 0.0, 0.0, 0.0) },
        ShotCase { name: "08_ipad_split_375x1180.png", w: 375, h: 1180, theme: 0, drawer: false, tab: 2, insets: (0.0, 0.0, 0.0, 0.0) },
        ShotCase { name: "09_ipad_split_320x1180.png", w: 320, h: 1180, theme: 2, drawer: false, tab: 0, insets: (0.0, 0.0, 0.0, 0.0) },
        ShotCase { name: "10_iphone_15_portrait_393x852.png", w: 393, h: 852, theme: 0, drawer: false, tab: 1, insets: (59.0, 0.0, 34.0, 0.0) },
        ShotCase { name: "11_iphone_15_landscape_852x393.png", w: 852, h: 393, theme: 1, drawer: false, tab: 1, insets: (0.0, 59.0, 21.0, 59.0) },
        ShotCase { name: "12_iphone_13_mini_375x812.png", w: 375, h: 812, theme: 2, drawer: false, tab: 0, insets: (50.0, 0.0, 34.0, 0.0) },
        ShotCase { name: "13_iphone_13_mini_land_812x375.png", w: 812, h: 375, theme: 0, drawer: false, tab: 2, insets: (0.0, 50.0, 21.0, 50.0) },
        ShotCase { name: "14_ios_min_320x320.png", w: 320, h: 320, theme: 0, drawer: false, tab: 1, insets: (0.0, 0.0, 0.0, 0.0) },
    ];
    for c in cases {
        render_editor_png(&format!("target/sizes/{}", c.name), c.w, c.h, 2.0, c.theme, c.drawer, c.tab, c.insets);
    }
}

