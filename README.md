# EMILIE

*An electroacoustic organism: stereo granular mallets, physical resonance, spectral formants, vactrol skin, and a single trajectory across four photographed worlds.*

<a class="bmc" href="https://buymeacoffee.com/jardimsonoro" rel="noopener">
    <img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Buy Me a Coffee" width="217" height="60" loading="lazy">
</a>

**AU (macOS Apple Silicon) · VST3 & CLAP (macOS, Windows, Linux) · Standalone**

![EMILIE running in Paper mode](docs/screenshot.png)

---

## What is it, exactly?

Most ambient processors take a dry track, smear it into polite fog, and call it a day. EMILIE reverses the order of operations.

Audio enters a four-second stereo recording buffer (**Time**) where up to sixteen grains break it apart across tape, scorched cassette, or 12-bit memory. Instead of floating loose, every grain strikes a physical body (**Matter**) at its own stereo coordinate: a 32-mode plate, seven sympathetic strings, a dispersive bowed string with a curved bridge, or a 20-band vocal formant bank, followed by a dual morphing filter and 2×-oversampled wavefolder.

From there, the signal passes through a physical optical vactrol gate (**Body**), a diode-folded dub feedback loop, and a cavity diffuser. Watching the whole chain is **Maestro**: four photographed sonic states (**A, B, C, D**) bridged by a single continuous **Trajectory** control that moves under your hand, MIDI expression, incoming audio dynamics (**Listen**), or a self-remembering 16-step **Déjà Vu** pulse.

It is an audio effect (`aumf` / VST3 Fx / CLAP with MIDI input) that also knows how to play itself. Feed it a piano, a drum bus, a microphone, MIDI chords, or nothing at all.

Named in quiet gratitude for the open-source hardware ethos that showed a generation of builders how to make silicon behave like wood, tape, glass, and light. For the full circuit record, math notes, and measured benchmarks, see [`docs/CIRCUIT.md`](docs/CIRCUIT.md).

---

## Installing

| Platform | Formats | Where to put them |
|---|---|---|
| **macOS** (Apple Silicon) | AU (`.component`), VST3, CLAP, Standalone | Run `./install.sh` (or copy to `~/Library/Audio/Plug-Ins/{Components,VST3,CLAP}`) |
| **Windows** (`x86_64`) | VST3, CLAP, Standalone | `C:\Program Files\Common Files\VST3\` and `C:\Program Files\Common Files\CLAP\` |
| **Linux** (`x86_64`) | VST3, CLAP, Standalone | `~/.vst3/` and `~/.clap/` |

### macOS Gatekeeper note

Pre-built releases are unsigned. If macOS complains on first open, strip the quarantine attribute on the downloaded folder and reset the AU cache:

```bash
xattr -cr ~/Library/Audio/Plug-Ins/Components/EMILIE.component
killall -9 AudioComponentRegistrar
```

Then restart your DAW. In Ableton Live, EMILIE appears under **Audio Units → Jardim Sonoro → EMILIE** (and under VST3 / CLAP if installed). Because it registers as a MIDI-capable audio effect, you can drop it straight onto an audio track and optionally route a MIDI track into it to play the resonator pitch or trigger internal seeds.

### Install from source (macOS AU)

```bash
cargo install cargo-truce --version 6.3.0 --locked
cargo truce install --au2 --user
```

---

## First contact (in five minutes)

1. **Drop EMILIE on an audio track** (piano, Rhodes, electric guitar, or a sparse drum loop). It opens on *Ghost Strings Room*: warm tape grains exciting seven sympathetic strings like an open grand piano standing in the same room.
2. **Drag the `Trajectory` rail** slowly from **A** to **D** underneath the central sculpture. Watch the sculpture breathe and hear the whole organism morph from intimate chamber resonance into fractured reverse shimmer and folded dub feedback in one gesture.
3. **Photograph your own state.** Tweak `Density`, `Matter`, `Structure`, `Filter`, or `Feedback` until something catches your ear, click scene **B**, and press **Capture**. Now sweeping **A → B** interpolates cleanly between the two worlds.
4. **Play harder, then softer.** Raise `Listen` in the **Memory** card. Quiet notes stay intimate; louder phrases push `Trajectory` forward and open the optical vactrol.
5. **Try it with no input at all.** Open the preset drawer (click the preset name in the top bar), switch to **Autonomous**, and pick *Memory Eroded Drone* or *Living Formant Garden*. Hit **Panic** in the top right whenever a feedback experiment grows too enthusiastic.

---

## The panel, explained

The central Bauhaus sculpture is pure telemetry: zero hidden controls sit on top of it. Concentric circles, strings, formant pillars, and orbiting grain shapes are driven directly by measured DSP energy, vactrol aperture, and live grain positions. Click the sun/lamp/moon button in the top bar to switch between **Paper**, **Lamp**, and **Night** palettes (saved with your project).

### Header & Scene Rail

| Control | What it does |
|---|---|
| **Preset bar (`<` name `>`)** | Step through the 12 factory presets or click the pill to open the categorized browser. Loading a preset also loads its bespoke four-scene arc and clears tails cleanly. |
| **Palette toggle** | Cycles **Paper** (daylight drafting stock), **Lamp** (warm tungsten desk), and **Night** (midnight slate). Saved inside DAW session state. |
| **Panic** | Immediately releases notes, clears delay/grain buffers, and silences output for ~150 ms. Also available as an automatable parameter and MIDI **CC 120**. |
| **A · B · C · D** | Click to jump `Trajectory` to each photographed scene slot. |
| **Trajectory** | Continuous single-gesture morph across scenes A → B → C → D. The blue circle shows your manual position; the red diamond shows live effective position after `Listen`, `Pulse`, and MIDI modulation. |
| **Capture** | Photographs eight core live parameters (`Density`, `Size`, `Pitch`, `Matter`, `Structure`, `Filter`, `Drive`, `Feedback`) into the nearest scene slot and persists them in project state. |
| **Depth** | Scales how strongly the photographed scenes steer the DSP relative to manual controls. |
| **Curve** | Interpolation shape between scenes: **Smooth** (cosine ease-in-out), **Linear**, or **Snap** (instant step). |

### Time (Granular Fracture & Media)

| Control | What it does |
|---|---|
| **Density** | Grain spawn rate. At `0%`, signal feeds **Matter** directly with zero granular delay. |
| **Time** | How far back inside the 4-second stereo recording buffer grains read. |
| **Size** | Grain window length. Below `30%`, grains reverse smoothly (marked by the vertical tick and triangular grain particles). |
| **Shape** | Morphs the grain envelope from square through percussive decay and smooth bell to reverse swell. |
| **Pitch** | Bipolar granular pitch transposition (`-24 st` to `+24 st`). Double-click resets to `0 st`; hold `Shift` for 6× fine control. |
| **Scatter** | Stereo pan, delay, size, and subtle harmonic pitch dispersion using a bell-shaped distribution. |
| **Media** | Tape/memory patina: **Clear** (clean 32-bit), **Tape** (asymmetric warmth & gentle wow), **Cass** (8-bit mu-law wobble & oxide crunch), or **12-Bit** (decimated vintage sampler). Click or drag vertically. |
| **Freeze** | Clicklessly locks the 4-second buffer in place (15 ms crossfade) so you can scrub frozen time indefinitely. |

### Matter (Physical Resonators & Dual Filter)

| Control | What it does |
|---|---|
| **Matter** | Crossfades between raw fractured signal (`0%`) and the physical resonant body (`100%`). |
| **Body** | Chooses the acoustic structure: **Modal** (32-mode wooden bar / glass / metallic plate), **Symp** (7 coupled sympathetic strings), **String** (stereo dispersive string with curved bridge), or **Form** (20-band vocal formant bank). |
| **Tune** | Fundamental pitch of the body (`C1`–`C7`). Incoming MIDI notes override and transpose it live. |
| **Structure** | Material geometry: modal stiffness (`0.25–0.30` is exact harmonic; higher turns glassy and metallic), sympathetic chord intervals, dispersive allpass vs curved sitar bridge (`< 0.24`), or formant shift (`±2 octaves`). |
| **Bright** | High-frequency energy and upper-partial sustain inside the body. |
| **Damp** | Decay time of modes/strings, or envelope freeze at the top (`> 96%`) in Formant mode. |
| **Position** | Where the mallet/grain strikes along the resonator, sculpting odd/even stereo overtone cancellation. |
| **Filter** | Stereo dual-filter cutoff (`20 Hz`–`18 kHz`) with subtle left/right analog spread. |
| **Morph** | Continuously morphs the dual filter from **LP** through **BP** to **HP**. |
| **Drive** | Filter saturation and, above `25%`, a 2×-oversampled analytic bipolar wavefolder. |

### Memory (Seed, Living Feedback & Pulse)

| Control | What it does |
|---|---|
| **Seed** | Optional internal 4-voice sound source: **Off** (pure audio effect), **Pluck** (mallet burst), **Form** (reed/vowel voice), **FM** (2-op organic FM), or **Ghost** (autonomous drifting harmonic cloud). |
| **Seed Level** | Gain of the internal seed (dims automatically when `Seed = Off`). |
| **Feedback** | Routes filtered, DC-blocked, soft-clipped post-vactrol output back into **Time** and **Matter**. |
| **Fold** | Engages a 2×-oversampled diode rectifier/folder inside the dub feedback path (dims when `Feedback = 0%`). |
| **Rate** | Clock speed of the internal modulation pulse (`0.05 Hz`–`16 Hz`). |
| **Deja Vu** | Center (`Lock`, `47%–53%`) repeats a locked 8-step phrase; left introduces fresh values; right scrambles step order. |
| **Pulse** | Amount of `Déjà Vu` pulse modulating `Trajectory` and gentle stereo grain shimmer. |
| **Listen** | Couples input loudness and transient onsets directly to `Trajectory`, grain excitation, and the vactrol photocell. |

### Body (Vactrol Skin, Space & Output)

| Control | What it does |
|---|---|
| **Vactrol** | Engages the physical optical low-pass gate: brightness closes ahead of amplitude with genuine photocell light memory. |
| **Decay** | Optical photocell release time (dims when `Vactrol = 0%`). |
| **Space** | 4-allpass diffuser and figure-8 stereo cavity tail. |
| **Mix** | Dry/Wet balance. At `0%`, EMILIE passes dry audio transparently (`< -140 dB` residual). |
| **Output** | Master trim (`-24 dB` to `+12 dB`) before the dual-envelope safety limiter. |

---

## The presets

All 12 factory presets are compiled into the plugin and shipped as individual `.preset` files under `presets/<Category>/`. Each carries its own four-scene trajectory arc (**A → D**).

| Category | Presets |
|---|---|
| **Chambers** | *Ghost Strings Room* · *Wooden Marimba Cloud* · *Glass Bell Cathedral* · *Sitar Bridge Echo* |
| **Textures** | *Scorched Cassette Choir* · *Twelve-Bit Frozen Halo* · *Granular Mallet Swarm* |
| **Reactive** | *Vactrol Dub Matrix* · *Touch-Driven Formants* · *Percussive Metal Reactor* |
| **Autonomous** | *Memory Eroded Drone* · *Living Formant Garden* |

---

## Observations (recipes)

- **Instant dub techno chord machine:** Load *Vactrol Dub Matrix*, feed a dry minor seventh stab every two bars, raise `Fold` to `70%`, and nudge `Trajectory` with your Mod Wheel (`CC 1`) on the off-beats.
- **Frozen cello choir from a single voice:** Sing or play one sustained note into *Scorched Cassette Choir*, click **Freeze** while the note blooms, and drift `Structure` between `35%` and `75%` to sweep vowel formants across two octaves.
- **Drum loop turned tuned percussion:** Insert *Percussive Metal Reactor* on a dry breakbeat, route a silent MIDI clip playing a bassline into EMILIE, and pull `Mix` to `45%`. The resonator tracks your MIDI notes while the original transients punch through the vactrol.
- **Late-night generative tape loop:** Open *Memory Eroded Drone* on an empty channel, set `Deja Vu` to `Lock` (`50%`), nudge `Size` below `30%` for reverse tails, and let it run while you answer emails you have been avoiding since Tuesday.

---

## Questions occasionally asked

**Why is it an audio effect with MIDI input instead of a synthesizer?**
Because half the joy of physical resonators and granular buffers is feeding them real recordings, and the other half is playing their tuning and internal seeds from a keyboard. Registering as a MIDI-capable audio effect (`aumf` / VST3 Fx / CLAP) lets you do both in one plugin slot.

**Does it waste CPU on quiet tracks?**
No. When input stays below `-110 dBFS` for half a second and no MIDI voice or autonomous `Ghost` seed is active, the engine goes to sleep and outputs exact zeros at ~0.01% CPU, waking on the very first sample of incoming audio or MIDI.

**Will extreme feedback blow up my monitors?**
The feedback loop runs through a 45 Hz high-pass filter, a head damper, a DC blocker, and a soft clipper, and the master output ends in a dual-envelope stereo safety limiter. It has been stress-tested for 60 continuous seconds at `100%` feedback, `100%` fold, and `100%` drive with zero `NaN`s and bounded peaks. Still, your ears are finite; that is what **Panic** is for.

**Does the window resize cleanly on small screens?**
Yes. Five layout arrangements adapt automatically from `320×320` up to `2800×1900`, including wide DAW strips (`1400×420`) and portrait split views, with every label measured so nothing clips or overlaps.

---

## Building from source

Requires Rust (edition 2024) and `cargo-truce 6.3.0`:

```bash
# Run the full unit, GUI layout, and real-time allocation safety suite
cargo test --release --lib --no-default-features --features rt-paranoid

# Run Clippy with warnings denied
cargo clippy --all-targets --no-default-features --features rt-paranoid -- -D warnings

# Run the offline audio renderer & CPU benchmark
cargo run --release --no-default-features --bin emilie-render -- bench

# Build VST3 and CLAP bundles (add --au2 on macOS)
cargo truce build --clap --vst3

# Build the standalone desktop app
cargo build --release --no-default-features --features standalone --bin emilie-standalone

# Regenerate headless GUI screenshots (inspect docs/screenshot*.png and target/sizes/)
cargo test --release --lib --no-default-features screenshots -- --ignored --test-threads=1
cargo test --release --lib --no-default-features screenshot_sizes -- --ignored --test-threads=1
```

Bug reports, measured DSP improvements, presets, and pull requests are warmly welcome.

---

## Licence

Released under the **MIT License** ([`LICENSE`](LICENSE)) by **Jardim Sonoro**.

EMILIE is an independent open-source software project by Jardim Sonoro and is not affiliated with, endorsed by, or sponsored by any hardware manufacturer.