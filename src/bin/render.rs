//! Offline renderer & benchmark tool for EMILIE (`quality-gates.md` §3, `performance.md`).
//!
//! Usage:
//!   emilie-render <out.wav> <preset-name|default> [script] [seconds] [sample_rate]
//!   emilie-render bench
//!   emilie-render keys
//!
//! Scripts:
//!   impulse     — sharp acoustic clicks every 0.7 s (resonator + vactrol test)
//!   drums       — synthetic kick/snare/hat groove (reactive dub/filter test)
//!   chord       — warm stereo electric-piano-like chord progression (tape/granular test)
//!   midi        — MIDI note sequence driving internal Seed + tuned Resonator
//!   autonomous  — pure silence input (tests autonomous Ghost mode)
//!   sweep       — Trajectory sweep 0 -> 1 over chord input

use emilie::denormals::NoDenormals;
use emilie::dsp::engine::Engine;
use emilie::dsp::math::midi_to_hz;
use emilie::params::{EmilieParams, KEYS};
use emilie::presets;
use std::f32::consts::TAU;
use std::time::Instant;

fn load_preset_or_default(name: &str) -> (emilie::dsp::engine::Settings, emilie::dsp::maestro::SceneBank) {
    let mut vals = EmilieParams::new().values();
    if name.eq_ignore_ascii_case("default") {
        return (vals.settings(), emilie::dsp::maestro::SceneBank::default());
    }
    let needle = name.to_lowercase();
    let p = presets::library()
        .iter()
        .find(|p| p.name.to_lowercase() == needle || p.name.to_lowercase().contains(&needle))
        .unwrap_or_else(|| panic!("Unknown preset '{name}'. Available: {:?}", presets::library().iter().map(|p| p.name.as_str()).collect::<Vec<_>>()));
    for (k, v) in &p.values {
        assert!(vals.set(k, *v), "bad preset key {k}");
    }
    (vals.settings(), p.scenes)
}

fn generate_input(script: &str, sr: f64, total: usize) -> (Vec<f32>, Vec<f32>) {
    let mut l = vec![0.0f32; total];
    let mut r = vec![0.0f32; total];
    let sr_f = sr as f32;
    match script {
        "impulse" => {
            let step = (0.75 * sr) as usize;
            let mut i = (0.05 * sr) as usize;
            while i < total {
                for k in 0..64.min(total - i) {
                    let env = (-(k as f32) / 14.0).exp();
                    let s = ((k as f32 * 0.45).sin() * 0.5 + if k == 0 { 0.8 } else { 0.0 }) * env * 0.7;
                    l[i + k] += s;
                    r[i + k] += s;
                }
                i += step;
            }
        }
        "drums" => {
            // 120 BPM synthetic groove: kick on 1/3, snare on 2/4, subtle hat on 8ths
            let eighth = (0.25 * sr) as usize;
            let mut rng = emilie::dsp::math::Rng::new(0xD201_5EED);
            let mut beat = 0usize;
            let mut pos = (0.05 * sr) as usize;
            while pos < total {
                let is_kick = beat.is_multiple_of(4) || beat % 8 == 5;
                let is_snare = beat % 4 == 2;
                for k in 0..((0.22 * sr) as usize).min(total - pos) {
                    let t = k as f32 / sr_f;
                    let mut s = 0.0f32;
                    if is_kick {
                        let f = 46.0 + 130.0 * (-t * 32.0).exp();
                        s += (TAU * f * t).sin() * (-t * 11.0).exp() * 0.65;
                    }
                    if is_snare {
                        let body = (TAU * 185.0 * t).sin() * (-t * 22.0).exp() * 0.35;
                        let snap = rng.next_triangular() * (-t * 35.0).exp() * 0.45;
                        s += body + snap;
                    }
                    // Soft 8th-note hat
                    let hat = rng.next_triangular() * (-t * 90.0).exp() * 0.14;
                    l[pos + k] += s + hat * 0.85;
                    r[pos + k] += s + hat * 1.15;
                }
                pos += eighth;
                beat += 1;
            }
        }
        "chord" | "sweep" => {
            // Two-bar warm electric-piano-like chords: Am9 -> Fmaj7
            let chords: [[f32; 4]; 2] = [[57.0, 60.0, 64.0, 71.0], [53.0, 57.0, 60.0, 64.0]];
            let bar = (2.0 * sr) as usize;
            for i in 0..total {
                let c = (i / bar) % 2;
                let t_in = (i % bar) as f32 / sr_f;
                let env = (1.0 - (-t_in * 80.0).exp()) * (-t_in * 0.95).exp();
                let mut sl = 0.0f32;
                let mut sr_s = 0.0f32;
                for (vi, &note) in chords[c].iter().enumerate() {
                    let f = midi_to_hz(note);
                    let ph = TAU * f * t_in;
                    let tine = (ph + 0.45 * (-t_in * 5.0).exp() * (2.0 * ph).sin()).sin();
                    let w = 0.16 * env;
                    let pan = -0.35 + 0.23 * vi as f32;
                    sl += tine * w * (0.5 - 0.5 * pan);
                    sr_s += tine * w * (0.5 + 0.5 * pan);
                }
                l[i] = sl;
                r[i] = sr_s;
            }
        }
        _ => {} // autonomous / midi: silent audio input
    }
    (l, r)
}

fn run_bench() {
    let _g = NoDenormals::new();
    let sr = 48_000.0;
    let secs = 6.0;
    let total = (sr * secs) as usize;
    let block = 128usize;

    println!("EMILIE DSP Benchmark (48 kHz, 128-sample blocks, {secs:.1} s audio):");
    println!("{:<28} {:>10} {:>10} {:>10}", "Scenario", "x Realtime", "CPU %", "Peak dBFS");
    println!("{}", "-".repeat(62));

    let cases = [
        ("Ghost Strings Room (chord)", "Ghost Strings Room", "chord"),
        ("Glass Bell Cathedral (imp)", "Glass Bell Cathedral", "impulse"),
        ("Vactrol Dub Matrix (drums)", "Vactrol Dub Matrix", "drums"),
        ("Scorched Cassette (chord)", "Scorched Cassette Choir", "chord"),
        ("Memory Eroded Drone (self)", "Memory Eroded Drone", "autonomous"),
        ("Idle Sleep (silence)", "Ghost Strings Room", "autonomous"),
    ];

    for (label, preset, script) in cases {
        let (settings, scenes) = load_preset_or_default(preset);
        let mut eng = Engine::new(sr);
        eng.set_scenes(scenes);
        eng.set(&settings);
        eng.snap_smoothers();

        let (in_l, in_r) = generate_input(script, sr, total);
        let mut out_l = vec![0.0f32; block];
        let mut out_r = vec![0.0f32; block];
        let mut peak = 0.0f32;

        // Warmup for sleep scenario
        if script == "autonomous" && label.contains("Idle") {
            let z = vec![0.0f32; block];
            for _ in 0..((sr * 1.5) as usize / block) {
                eng.process(&z, &z, &mut out_l, &mut out_r);
            }
        }

        let t0 = Instant::now();
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(block);
            eng.process(&in_l[pos..pos + n], &in_r[pos..pos + n], &mut out_l[..n], &mut out_r[..n]);
            for i in 0..n {
                peak = peak.max(out_l[i].abs()).max(out_r[i].abs());
            }
            pos += n;
        }
        let elapsed = t0.elapsed().as_secs_f64().max(1e-9);
        let xrt = secs / elapsed;
        let cpu_pct = 100.0 / xrt;
        let db = 20.0 * peak.max(1e-9).log10();
        println!("{label:<28} {:>9.1}x {:>9.2}% {:>+9.1}", xrt, cpu_pct, db);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage:\n  emilie-render <out.wav> <preset|default> [impulse|drums|chord|midi|autonomous|sweep] [seconds] [rate]\n  emilie-render bench\n  emilie-render keys");
        std::process::exit(1);
    }
    if args[1] == "bench" {
        run_bench();
        return;
    }
    if args[1] == "keys" {
        let p = EmilieParams::new();
        let vals = p.values();
        for (i, k) in KEYS.iter().enumerate() {
            println!("{k:<16} = {}", vals.0[i]);
        }
        return;
    }

    let out_path = &args[1];
    let preset_name = args.get(2).map_or("default", String::as_str);
    let script = args.get(3).map_or("chord", String::as_str);
    let secs: f64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(5.0);
    let sr: f64 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(48_000.0);

    let _g = NoDenormals::new();
    let (mut settings, scenes) = load_preset_or_default(preset_name);
    let mut eng = Engine::new(sr);
    eng.set_scenes(scenes);
    eng.set(&settings);
    eng.snap_smoothers();

    let total = (sr * secs).round() as usize;
    let (in_l, in_r) = generate_input(script, sr, total);
    let mut out_l = vec![0.0f32; total];
    let mut out_r = vec![0.0f32; total];

    let midi_notes: [(f64, u8); 5] = [(0.1, 57), (1.0, 60), (1.9, 64), (2.8, 67), (3.7, 69)];
    let mut next_note = 0usize;
    let mut held_note: Option<(u8, usize)> = None;

    let block = 128usize;
    let mut pos = 0usize;
    while pos < total {
        let n = (total - pos).min(block);
        let t = pos as f64 / sr;
        if script == "sweep" {
            settings.trajectory = (t / secs).clamp(0.0, 1.0) as f32;
            eng.set(&settings);
        }
        if script == "midi" {
            if let Some((note, off_pos)) = held_note
                && pos >= off_pos
            {
                eng.note_off(note);
                held_note = None;
            }
            if next_note < midi_notes.len() && t >= midi_notes[next_note].0 {
                let note = midi_notes[next_note].1;
                eng.note_on(note, 0.85);
                held_note = Some((note, pos + (0.65 * sr) as usize));
                next_note += 1;
            }
        }
        eng.process(&in_l[pos..pos + n], &in_r[pos..pos + n], &mut out_l[pos..pos + n], &mut out_r[pos..pos + n]);
        pos += n;
    }

    let spec = hound::WavSpec { channels: 2, sample_rate: sr as u32, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let mut writer = hound::WavWriter::create(out_path, spec).expect("create wav");
    const SCALE: f32 = 8_388_607.0;
    for i in 0..total {
        writer.write_sample((out_l[i].clamp(-1.0, 1.0) * SCALE).round() as i32).unwrap();
        writer.write_sample((out_r[i].clamp(-1.0, 1.0) * SCALE).round() as i32).unwrap();
    }
    writer.finalize().unwrap();
    println!("Wrote {out_path} ({secs:.2} s @ {sr:.0} Hz, preset='{preset_name}', script='{script}')");
}
