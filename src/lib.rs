//! EMILIE: an electroacoustic organism by Jardim Sonoro.
//!
//! Five coupled real-time DSP layers live in [`dsp`]:
//! 1. `seed`     — optional 4-voice polyphonic micro-source / autonomous Ghost Wave + Listen analyzer
//! 2. `fracture` — 16-grain stereo granular engine with attenurandomizers & 4 media patinas
//! 3. `matter`   — physical modal / sympathetic / dispersive string / 20-band formant + 2x-OS dual morphing filter
//! 4. `skin`     — 2nd-order physical Vactrol LPG + 2x-OS living dub feedback + cavity space + safety limiter
//! 5. `maestro`  — 4-scene continuous keyframer (`Trajectory`) + 16-step `Déjà Vu` segment pulse

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

pub mod denormals;
pub mod dsp;
pub mod params;
pub mod presets;
pub mod ui;

use denormals::NoDenormals;
use dsp::engine::Engine;
use dsp::maestro::SceneBank;
use dsp::math::sanitize;
use params::{EmilieParams, UiShared, raise_f32, store_f32};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use truce::prelude::*;
use truce_core::bus::BusLayout;
use truce_egui::EguiEditor;

const MAX_CHUNK: usize = 512;

pub struct EmilieState {
    engine: Option<Engine>,
    in_l: [f32; MAX_CHUNK],
    in_r: [f32; MAX_CHUNK],
    out_l: [f32; MAX_CHUNK],
    out_r: [f32; MAX_CHUNK],
    ui: Option<Arc<UiShared>>,
    scenes: SceneBank,
    theme: u8,
    last_scenes_ver: u64,
    last_panic_epoch: u32,
    last_panic_param: bool,
    snapshot_ver: u64,
    swell_seen: bool,
}

impl Default for EmilieState {
    fn default() -> Self {
        Self {
            engine: None,
            in_l: [0.0; MAX_CHUNK],
            in_r: [0.0; MAX_CHUNK],
            out_l: [0.0; MAX_CHUNK],
            out_r: [0.0; MAX_CHUNK],
            ui: None,
            scenes: SceneBank::default(),
            theme: 0,
            last_scenes_ver: 0,
            last_panic_epoch: 0,
            last_panic_param: false,
            snapshot_ver: 1,
            swell_seen: false,
        }
    }
}

pub struct Emilie;

fn unit32(v: u32) -> f32 {
    (f64::from(v) / f64::from(u32::MAX)) as f32
}

fn bend32(v: u32) -> f32 {
    ((f64::from(v) - 2_147_483_648.0) / 2_147_483_648.0) as f32
}

impl Emilie {
    fn handle_event(state: &mut EmilieState, body: &EventBody) {
        let Some(e) = state.engine.as_mut() else { return };
        match *body {
            EventBody::NoteOn { note, velocity, .. } if velocity > 0 => e.note_on(note, f32::from(velocity) / 127.0),
            EventBody::NoteOn2 { note, velocity, .. } => e.note_on(note, (f32::from(velocity) / 65535.0).max(0.01)),
            EventBody::NoteOn { note, .. } | EventBody::NoteOff { note, .. } | EventBody::NoteOff2 { note, .. } => e.note_off(note),
            EventBody::PitchBend { value, .. } => e.set_pitch_bend((f32::from(value) - 8192.0) / 8192.0),
            EventBody::PitchBend2 { value, .. } => e.set_pitch_bend(bend32(value)),
            EventBody::ChannelPressure { pressure, .. } => e.set_aftertouch(f32::from(pressure) / 127.0),
            EventBody::ChannelPressure2 { pressure, .. } => e.set_aftertouch(unit32(pressure)),
            EventBody::Aftertouch { pressure, .. } => e.set_aftertouch(f32::from(pressure) / 127.0),
            EventBody::PolyPressure2 { pressure, .. } => e.set_aftertouch(unit32(pressure)),
            EventBody::ControlChange { cc, value, .. } => Self::controller(state, cc, f32::from(value) / 127.0),
            EventBody::ControlChange2 { cc, value, .. } => Self::controller(state, cc, unit32(value)),
            _ => {}
        }
    }

    fn controller(state: &mut EmilieState, cc: u8, val: f32) {
        // Ignore initial CC 11 = 0 sent by hosts when no expression pedal was touched
        if cc == 11 {
            if val == 0.0 && !state.swell_seen {
                return;
            }
            state.swell_seen = true;
        } else if cc == 121 {
            state.swell_seen = false;
        }
        if let Some(e) = state.engine.as_mut() {
            e.control(cc, val);
        }
    }

    fn sync_ui_scenes(state: &mut EmilieState, ui: &UiShared) {
        let ver = ui.scenes_version.load(Ordering::Acquire);
        if ver != state.last_scenes_ver {
            state.last_scenes_ver = ver;
            state.scenes = ui.load_scenes();
            state.theme = ui.theme_mode();
            state.snapshot_ver = state.snapshot_ver.wrapping_add(1);
            if let Some(e) = state.engine.as_mut() {
                e.set_scenes(state.scenes);
            }
        }
    }

    fn publish(engine: &Engine, ui: &UiShared) {
        let t = engine.telemetry();
        for (i, g) in t.grains.iter().enumerate() {
            store_f32(&ui.grain_pos[i], g.pos_norm);
            store_f32(&ui.grain_pan[i], g.pan);
            store_f32(&ui.grain_energy[i], g.energy);
            let flags = u32::from(g.active) | (u32::from(g.reverse) << 1);
            ui.grain_flags[i].store(flags, Ordering::Relaxed);
        }
        for (a, &v) in ui.bands.iter().zip(&t.bands) {
            store_f32(a, v);
        }
        store_f32(&ui.vactrol_open, t.vactrol_open);
        store_f32(&ui.effective_trajectory, t.effective_trajectory);
        store_f32(&ui.listen_env, t.listen_env);
        store_f32(&ui.pulse_val, t.pulse_val);
        raise_f32(&ui.peak[0], t.peak_l);
        raise_f32(&ui.peak[1], t.peak_r);
    }
}

impl PluginLogic for Emilie {
    type Params = EmilieParams;
    type DspState = EmilieState;

    fn bus_layouts() -> Vec<BusLayout> {
        BusLayout::stereo_and_mono()
    }

    fn reset(state: &mut Self::DspState, params: &Self::Params, config: &AudioConfig) {
        state.ui = Some(Arc::clone(&params.ui));
        let rebuild = state.engine.as_ref().is_none_or(|e| (e.host_rate() - config.sample_rate).abs() > 0.5);
        if rebuild {
            let mut eng = Engine::new(config.sample_rate);
            eng.set_scenes(state.scenes);
            eng.set(&params.settings());
            eng.snap_smoothers();
            state.engine = Some(eng);
        } else if let Some(e) = state.engine.as_mut() {
            e.reset_all();
            e.set_scenes(state.scenes);
            e.set(&params.settings());
            e.snap_smoothers();
        }
        state.last_scenes_ver = params.ui.scenes_version.load(Ordering::Acquire);
        state.last_panic_epoch = params.ui.panic_epoch.load(Ordering::Acquire);
        state.last_panic_param = params.panic.value();
        state.swell_seen = false;
    }

    fn latency(state: &Self::DspState) -> u32 {
        state.engine.as_ref().map_or(0, Engine::latency)
    }

    fn save_state(state: &Self::DspState) -> Vec<u8> {
        let mut buf = Vec::with_capacity(144);
        state.scenes.encode_state(state.theme, &mut buf);
        buf
    }

    fn snapshot_into(state: &Self::DspState, buf: &mut Vec<u8>) -> bool {
        state.scenes.encode_state(state.theme, buf);
        true
    }

    fn snapshot_version(state: &Self::DspState) -> Option<u64> {
        Some(state.snapshot_ver)
    }

    fn load_state(state: &mut Self::DspState, data: &[u8]) -> Result<(), StateLoadError> {
        if data.is_empty() {
            return Ok(());
        }
        if let Some((bank, theme)) = SceneBank::decode_state(data) {
            state.scenes = bank;
            state.theme = theme;
            state.snapshot_ver = state.snapshot_ver.wrapping_add(1);
            if let Some(e) = state.engine.as_mut() {
                e.set_scenes(bank);
            }
            if let Some(ui) = state.ui.as_ref() {
                ui.store_scenes(&bank);
                ui.set_theme_mode(theme);
                state.last_scenes_ver = ui.scenes_version.load(Ordering::Acquire);
            }
        }
        Ok(())
    }

    fn process(
        state: &mut Self::DspState,
        params: &Self::Params,
        buffer: &mut AudioBuffer,
        events: &EventList,
        _context: &mut ProcessContext,
    ) -> ProcessStatus {
        let _denorm = NoDenormals::new();
        let total = buffer.num_samples();
        let n_in = buffer.num_input_channels();
        let n_out = buffer.num_output_channels();
        if total == 0 || n_out == 0 {
            return ProcessStatus::Normal;
        }
        if state.engine.is_none() {
            return ProcessStatus::Normal;
        }

        // Sync custom scenes & theme edits from editor (lock-free, zero alloc)
        Self::sync_ui_scenes(state, &params.ui);

        // Check Panic trigger from editor button/preset switch or Panic parameter rising edge
        let epoch = params.ui.panic_epoch.load(Ordering::Acquire);
        let panic_now = params.panic.value();
        let panic_rising = panic_now && !state.last_panic_param;
        state.last_panic_param = panic_now;
        if epoch != state.last_panic_epoch || panic_rising {
            state.last_panic_epoch = epoch;
            if let Some(e) = state.engine.as_mut() {
                e.panic();
            }
        }

        let settings = params.settings();
        if let Some(e) = state.engine.as_mut() {
            e.set(&settings);
        }

        // Sample-accurate event splitting across sub-blocks up to MAX_CHUNK
        let mut ev_idx = 0usize;
        let mut done = 0usize;

        while done < total {
            while let Some(ev) = events.get(ev_idx).filter(|e| (e.sample_offset as usize) <= done) {
                Self::handle_event(state, &ev.body);
                ev_idx += 1;
            }
            let next_ev = events.get(ev_idx).map_or(total, |e| (e.sample_offset as usize).min(total));
            let end = next_ev.min(done + MAX_CHUNK).max(done + 1).min(total);
            let len = end - done;

            // Gather sanitized stereo input (mono input duplicated cleanly to L & R)
            if n_in >= 2 {
                let s0 = &buffer.input(0)[done..end];
                let s1 = &buffer.input(1)[done..end];
                for i in 0..len {
                    state.in_l[i] = sanitize(s0[i]);
                    state.in_r[i] = sanitize(s1[i]);
                }
            } else if n_in == 1 {
                let s0 = &buffer.input(0)[done..end];
                for i in 0..len {
                    let v = sanitize(s0[i]);
                    state.in_l[i] = v;
                    state.in_r[i] = v;
                }
            } else {
                state.in_l[..len].fill(0.0);
                state.in_r[..len].fill(0.0);
            }

            if let Some(e) = state.engine.as_mut() {
                e.process(&state.in_l[..len], &state.in_r[..len], &mut state.out_l[..len], &mut state.out_r[..len]);
            }

            if n_out >= 2 {
                buffer.output(0)[done..end].copy_from_slice(&state.out_l[..len]);
                buffer.output(1)[done..end].copy_from_slice(&state.out_r[..len]);
            } else {
                let out0 = &mut buffer.output(0)[done..end];
                for i in 0..len {
                    out0[i] = 0.5 * (state.out_l[i] + state.out_r[i]);
                }
            }
            done = end;
        }

        // Handle any events sitting on the final boundary
        while let Some(ev) = events.get(ev_idx) {
            Self::handle_event(state, &ev.body);
            ev_idx += 1;
        }

        if let Some(e) = state.engine.as_ref() {
            Self::publish(e, &params.ui);
        }
        ProcessStatus::Normal
    }

    fn editor(params: Arc<Self::Params>) -> Box<dyn Editor> {
        EguiEditor::with_ui(params.clone(), (ui::WINDOW_W, ui::WINDOW_H), ui::Window::new(params))
            .with_font(ui::paint::FONT_REGULAR)
            .with_visuals(ui::visuals())
            .resizable(true)
            .min_size((ui::MIN_W, ui::MIN_H))
            .max_size((ui::MAX_W, ui::MAX_H))
            .into_editor()
    }
}

truce::plugin! {
    logic: Emilie,
    params: EmilieParams,
}

// Makes the allocation gate real under `--features rt-paranoid`; expands to
// nothing in shipped builds (`quality-gates.md`).
truce::enable_rt_paranoid!();

#[cfg(test)]
mod tests;
