#!/usr/bin/env python3
"""Generate the 12 factory `.preset` files for EMILIE and verify key completeness."""

from __future__ import annotations
import os
import uuid
from pathlib import Path

NAMESPACE = uuid.UUID("7f3b5e10-8a42-4c69-9f21-1c0a3e91b802")

DEFAULTS = {
    "trajectory": 0.0,
    "scene_depth": 0.65,
    "scene_curve": 0.0,
    "density": 0.42,
    "time": 0.35,
    "size": 0.56,
    "shape": 0.62,
    "pitch": 0.0,
    "scatter": 0.25,
    "media": 1.0,
    "freeze": 0.0,
    "matter": 0.52,
    "body": 1.0,
    "tune": 57.0,
    "structure": 0.28,
    "brightness": 0.58,
    "damping": 0.52,
    "position": 0.42,
    "filter": 9500.0,
    "filter_morph": 0.12,
    "drive": 0.18,
    "seed": 0.0,
    "seed_level": 0.55,
    "feedback": 0.28,
    "fold": 0.15,
    "pulse_rate": 1.6,
    "deja_vu": 0.50,
    "pulse_depth": 0.18,
    "listen_depth": 0.35,
    "vactrol": 0.25,
    "vactrol_decay": 0.48,
    "space": 0.30,
    "mix": 0.65,
    "output": 0.0,
    "panic": 0.0,
}

# Each scene is [density, size, pitch_norm, matter, structure, filter_norm, drive, feedback]
DEFAULT_SCENES = [
    [0.22, 0.58, 0.50, 0.25, 0.28, 0.72, 0.08, 0.12],
    [0.48, 0.52, 0.50, 0.62, 0.30, 0.58, 0.22, 0.36],
    [0.74, 0.38, 0.75, 0.80, 0.56, 0.48, 0.45, 0.58],
    [0.85, 0.20, 0.25, 0.68, 0.78, 0.36, 0.72, 0.80],
]

PRESETS = [
    # 1. Default preset — exact match to EmilieParams defaults
    {
        "category": "Chambers",
        "name": "Ghost Strings Room",
        "file": "Ghost Strings Room.preset",
        "comment": "Warm tape grains exciting sympathetic strings like an open piano in the same room.",
        "params": {},
        "scenes": DEFAULT_SCENES,
    },
    # 2. Wooden Marimba Cloud
    {
        "category": "Chambers",
        "name": "Wooden Marimba Cloud",
        "file": "Wooden Marimba Cloud.preset",
        "comment": "Short percussive grains striking a low-stiffness wooden modal body through a vactrol gate.",
        "params": {
            "density": 0.58, "time": 0.22, "size": 0.36, "shape": 0.35, "scatter": 0.42, "media": 0.0,
            "matter": 0.78, "body": 0.0, "tune": 60.0, "structure": 0.18, "brightness": 0.52, "damping": 0.38,
            "position": 0.32, "filter": 7200.0, "filter_morph": 0.08, "drive": 0.12,
            "seed": 1.0, "seed_level": 0.55, "feedback": 0.18, "fold": 0.05,
            "vactrol": 0.45, "vactrol_decay": 0.32, "space": 0.28, "mix": 0.80, "listen_depth": 0.40,
        },
        "scenes": [
            [0.35, 0.36, 0.50, 0.68, 0.16, 0.76, 0.06, 0.12],
            [0.62, 0.34, 0.50, 0.82, 0.24, 0.68, 0.15, 0.24],
            [0.78, 0.32, 0.625, 0.88, 0.36, 0.60, 0.25, 0.38],
            [0.84, 0.18, 0.75, 0.76, 0.52, 0.52, 0.38, 0.52],
        ],
    },
    # 3. Glass Bell Cathedral
    {
        "category": "Chambers",
        "name": "Glass Bell Cathedral",
        "file": "Glass Bell Cathedral.preset",
        "comment": "High-stiffness inharmonic glass bells fed by airy reverse grains and wide diffusion.",
        "params": {
            "density": 0.50, "time": 0.48, "size": 0.22, "shape": 0.72, "pitch": 12.0, "scatter": 0.38, "media": 0.0,
            "matter": 0.74, "body": 0.0, "tune": 64.0, "structure": 0.64, "brightness": 0.76, "damping": 0.76,
            "position": 0.62, "filter": 14000.0, "filter_morph": 0.10, "drive": 0.10,
            "seed": 1.0, "seed_level": 0.45, "feedback": 0.34, "fold": 0.08,
            "pulse_rate": 0.65, "pulse_depth": 0.25, "vactrol": 0.15, "space": 0.68, "mix": 0.75,
        },
        "scenes": [
            [0.34, 0.65, 0.50, 0.55, 0.48, 0.85, 0.05, 0.22],
            [0.52, 0.22, 0.75, 0.76, 0.64, 0.90, 0.12, 0.38],
            [0.68, 0.18, 0.75, 0.85, 0.78, 0.82, 0.20, 0.50],
            [0.80, 0.42, 0.50, 0.90, 0.88, 0.70, 0.30, 0.62],
        ],
    },
    # 4. Sitar Bridge Echo
    {
        "category": "Chambers",
        "name": "Sitar Bridge Echo",
        "file": "Sitar Bridge Echo.preset",
        "comment": "Dispersive string with negative structure engaging the curved nonlinear bridge on warm tape.",
        "params": {
            "density": 0.32, "time": 0.38, "size": 0.62, "shape": 0.58, "scatter": 0.20, "media": 1.0,
            "matter": 0.72, "body": 2.0, "tune": 50.0, "structure": 0.08, "brightness": 0.72, "damping": 0.66,
            "position": 0.26, "filter": 8400.0, "filter_morph": 0.15, "drive": 0.24,
            "seed": 1.0, "seed_level": 0.55, "feedback": 0.32, "fold": 0.18,
            "vactrol": 0.22, "vactrol_decay": 0.55, "space": 0.38, "mix": 0.72,
        },
        "scenes": [
            [0.24, 0.65, 0.50, 0.65, 0.25, 0.78, 0.12, 0.20],
            [0.36, 0.58, 0.50, 0.76, 0.08, 0.70, 0.26, 0.35],
            [0.54, 0.44, 0.625, 0.84, 0.04, 0.62, 0.40, 0.48],
            [0.68, 0.20, 0.50, 0.78, 0.74, 0.50, 0.52, 0.62],
        ],
    },
    # 5. Scorched Cassette Choir
    {
        "category": "Textures",
        "name": "Scorched Cassette Choir",
        "file": "Scorched Cassette Choir.preset",
        "comment": "8-bit mu-law cassette wobble feeding a slow 20-band formant bank that freezes vowels in amber.",
        "params": {
            "density": 0.64, "time": 0.52, "size": 0.66, "shape": 0.68, "pitch": 0.0, "scatter": 0.32, "media": 2.0,
            "matter": 0.76, "body": 3.0, "tune": 55.0, "structure": 0.54, "brightness": 0.60, "damping": 0.84,
            "position": 0.50, "filter": 6800.0, "filter_morph": 0.14, "drive": 0.22,
            "seed": 2.0, "seed_level": 0.50, "feedback": 0.42, "fold": 0.16,
            "pulse_rate": 0.45, "deja_vu": 0.50, "pulse_depth": 0.24, "listen_depth": 0.30,
            "vactrol": 0.18, "vactrol_decay": 0.68, "space": 0.56, "mix": 0.82,
        },
        "scenes": [
            [0.46, 0.72, 0.50, 0.58, 0.48, 0.68, 0.14, 0.28],
            [0.66, 0.64, 0.50, 0.78, 0.56, 0.60, 0.24, 0.44],
            [0.78, 0.24, 0.75, 0.88, 0.68, 0.54, 0.36, 0.58],
            [0.86, 0.18, 0.375, 0.92, 0.34, 0.44, 0.48, 0.70],
        ],
    },
    # 6. Twelve-Bit Frozen Halo
    {
        "category": "Textures",
        "name": "Twelve-Bit Frozen Halo",
        "file": "Twelve-Bit Frozen Halo.preset",
        "comment": "Vintage 12-bit grains with octave shimmer scatter wrapped in sympathetic strings and wide space.",
        "params": {
            "density": 0.68, "time": 0.44, "size": 0.50, "shape": 0.70, "pitch": 12.0, "scatter": 0.48, "media": 3.0,
            "matter": 0.58, "body": 1.0, "tune": 60.0, "structure": 0.60, "brightness": 0.72, "damping": 0.72,
            "position": 0.58, "filter": 11500.0, "filter_morph": 0.10, "drive": 0.14,
            "seed": 0.0, "seed_level": 0.40, "feedback": 0.46, "fold": 0.12,
            "pulse_rate": 0.85, "deja_vu": 0.65, "pulse_depth": 0.28, "listen_depth": 0.25,
            "vactrol": 0.12, "space": 0.74, "mix": 0.70,
        },
        "scenes": [
            [0.44, 0.58, 0.50, 0.42, 0.42, 0.84, 0.08, 0.28],
            [0.68, 0.50, 0.75, 0.60, 0.60, 0.80, 0.16, 0.46],
            [0.80, 0.22, 0.75, 0.76, 0.74, 0.72, 0.28, 0.62],
            [0.88, 0.16, 0.50, 0.84, 0.85, 0.62, 0.40, 0.74],
        ],
    },
    # 7. Granular Mallet Swarm
    {
        "category": "Textures",
        "name": "Granular Mallet Swarm",
        "file": "Granular Mallet Swarm.preset",
        "comment": "Dense micro-grains acting as stereo mallets striking different coordinates of a modal plate.",
        "params": {
            "density": 0.78, "time": 0.18, "size": 0.34, "shape": 0.32, "pitch": 0.0, "scatter": 0.62, "media": 0.0,
            "matter": 0.86, "body": 0.0, "tune": 53.0, "structure": 0.42, "brightness": 0.68, "damping": 0.44,
            "position": 0.50, "filter": 10500.0, "filter_morph": 0.22, "drive": 0.26,
            "seed": 1.0, "seed_level": 0.50, "feedback": 0.26, "fold": 0.22,
            "pulse_rate": 3.4, "deja_vu": 0.50, "pulse_depth": 0.35, "listen_depth": 0.45,
            "vactrol": 0.38, "vactrol_decay": 0.28, "space": 0.36, "mix": 0.85,
        },
        "scenes": [
            [0.48, 0.36, 0.50, 0.72, 0.28, 0.82, 0.12, 0.16],
            [0.76, 0.34, 0.50, 0.88, 0.42, 0.74, 0.28, 0.30],
            [0.90, 0.32, 0.625, 0.92, 0.64, 0.62, 0.48, 0.46],
            [0.82, 0.20, 0.375, 0.80, 0.82, 0.48, 0.64, 0.62],
        ],
    },
    # 8. Vactrol Dub Matrix
    {
        "category": "Reactive",
        "name": "Vactrol Dub Matrix",
        "file": "Vactrol Dub Matrix.preset",
        "comment": "Elastic vactrol gate and diode-folded dub feedback; loud hits drive Trajectory into self-oscillation.",
        "params": {
            "density": 0.38, "time": 0.46, "size": 0.60, "shape": 0.42, "pitch": 0.0, "scatter": 0.16, "media": 1.0,
            "matter": 0.34, "body": 2.0, "tune": 45.0, "structure": 0.30, "brightness": 0.50, "damping": 0.46,
            "position": 0.38, "filter": 4200.0, "filter_morph": 0.28, "drive": 0.46,
            "seed": 0.0, "seed_level": 0.45, "feedback": 0.62, "fold": 0.58,
            "pulse_rate": 2.2, "deja_vu": 0.50, "pulse_depth": 0.22, "listen_depth": 0.72,
            "vactrol": 0.68, "vactrol_decay": 0.52, "space": 0.40, "mix": 0.62,
        },
        "scenes": [
            [0.24, 0.62, 0.50, 0.18, 0.28, 0.66, 0.18, 0.28],
            [0.42, 0.54, 0.50, 0.40, 0.34, 0.52, 0.46, 0.60],
            [0.64, 0.42, 0.375, 0.58, 0.58, 0.42, 0.68, 0.78],
            [0.78, 0.22, 0.25, 0.70, 0.76, 0.34, 0.84, 0.86],
        ],
    },
    # 9. Touch-Driven Formants
    {
        "category": "Reactive",
        "name": "Touch-Driven Formants",
        "file": "Touch-Driven Formants.preset",
        "comment": "Soft playing stays warm and intimate; playing harder sweeps Trajectory into warped vocal formants and fold.",
        "params": {
            "density": 0.34, "time": 0.28, "size": 0.54, "shape": 0.62, "pitch": 0.0, "scatter": 0.22, "media": 1.0,
            "matter": 0.42, "body": 3.0, "tune": 57.0, "structure": 0.50, "brightness": 0.64, "damping": 0.68,
            "position": 0.48, "filter": 8800.0, "filter_morph": 0.18, "drive": 0.20,
            "seed": 3.0, "seed_level": 0.55, "feedback": 0.22, "fold": 0.24,
            "pulse_rate": 1.1, "deja_vu": 0.50, "pulse_depth": 0.10, "listen_depth": 0.88,
            "vactrol": 0.42, "vactrol_decay": 0.42, "space": 0.34, "mix": 0.74, "scene_depth": 0.85,
        },
        "scenes": [
            [0.20, 0.60, 0.50, 0.18, 0.50, 0.82, 0.08, 0.10],
            [0.44, 0.52, 0.50, 0.64, 0.62, 0.64, 0.28, 0.28],
            [0.68, 0.38, 0.625, 0.88, 0.78, 0.50, 0.56, 0.48],
            [0.82, 0.22, 0.75, 0.94, 0.26, 0.38, 0.78, 0.68],
        ],
    },
    # 10. Percussive Metal Reactor
    {
        "category": "Reactive",
        "name": "Percussive Metal Reactor",
        "file": "Percussive Metal Reactor.preset",
        "comment": "Tuned for drums and loops: snare hits ignite a metallic resonator and fold feedback before snapping dry.",
        "params": {
            "density": 0.46, "time": 0.14, "size": 0.35, "shape": 0.30, "pitch": 0.0, "scatter": 0.30, "media": 3.0,
            "matter": 0.62, "body": 0.0, "tune": 52.0, "structure": 0.74, "brightness": 0.72, "damping": 0.34,
            "position": 0.22, "filter": 6400.0, "filter_morph": 0.36, "drive": 0.48,
            "seed": 0.0, "seed_level": 0.40, "feedback": 0.44, "fold": 0.52,
            "pulse_rate": 4.0, "deja_vu": 0.50, "pulse_depth": 0.18, "listen_depth": 0.82,
            "vactrol": 0.74, "vactrol_decay": 0.24, "space": 0.24, "mix": 0.58, "scene_depth": 0.80,
        },
        "scenes": [
            [0.24, 0.40, 0.50, 0.22, 0.35, 0.78, 0.18, 0.14],
            [0.52, 0.36, 0.50, 0.66, 0.72, 0.62, 0.48, 0.44],
            [0.74, 0.32, 0.625, 0.86, 0.86, 0.50, 0.70, 0.66],
            [0.86, 0.18, 0.375, 0.90, 0.94, 0.40, 0.84, 0.76],
        ],
    },
    # 11. Memory Eroded Drone
    {
        "category": "Autonomous",
        "name": "Memory Eroded Drone",
        "file": "Memory Eroded Drone.preset",
        "comment": "Breathes on its own: Ghost wavetable drone eroded by scorched cassette, sympathetic strings, and Deja Vu.",
        "params": {
            "trajectory": 0.28, "scene_depth": 0.75,
            "density": 0.56, "time": 0.62, "size": 0.72, "shape": 0.70, "pitch": 0.0, "scatter": 0.36, "media": 2.0,
            "matter": 0.68, "body": 1.0, "tune": 48.0, "structure": 0.46, "brightness": 0.52, "damping": 0.78,
            "position": 0.46, "filter": 4800.0, "filter_morph": 0.10, "drive": 0.22,
            "seed": 4.0, "seed_level": 0.68, "feedback": 0.48, "fold": 0.20,
            "pulse_rate": 0.28, "deja_vu": 0.50, "pulse_depth": 0.48, "listen_depth": 0.20,
            "vactrol": 0.24, "vactrol_decay": 0.76, "space": 0.66, "mix": 1.0,
        },
        "scenes": [
            [0.42, 0.78, 0.50, 0.54, 0.28, 0.56, 0.14, 0.34],
            [0.58, 0.68, 0.50, 0.70, 0.48, 0.50, 0.24, 0.48],
            [0.72, 0.22, 0.75, 0.82, 0.66, 0.46, 0.38, 0.60],
            [0.64, 0.16, 0.25, 0.76, 0.82, 0.38, 0.50, 0.68],
        ],
    },
    # 12. Living Formant Garden
    {
        "category": "Autonomous",
        "name": "Living Formant Garden",
        "file": "Living Formant Garden.preset",
        "comment": "Autonomous harmonic cloud sculpted by shifting spectral formants, gentle vactrol breath, and Deja Vu jumps.",
        "params": {
            "trajectory": 0.40, "scene_depth": 0.80,
            "density": 0.62, "time": 0.54, "size": 0.58, "shape": 0.68, "pitch": 7.0, "scatter": 0.44, "media": 1.0,
            "matter": 0.78, "body": 3.0, "tune": 55.0, "structure": 0.56, "brightness": 0.64, "damping": 0.80,
            "position": 0.52, "filter": 7600.0, "filter_morph": 0.22, "drive": 0.20,
            "seed": 4.0, "seed_level": 0.72, "feedback": 0.44, "fold": 0.18,
            "pulse_rate": 0.55, "deja_vu": 0.72, "pulse_depth": 0.62, "listen_depth": 0.15,
            "vactrol": 0.36, "vactrol_decay": 0.64, "space": 0.62, "mix": 1.0,
        },
        "scenes": [
            [0.44, 0.64, 0.50, 0.66, 0.36, 0.68, 0.12, 0.32],
            [0.62, 0.56, 0.645, 0.80, 0.58, 0.62, 0.24, 0.46],
            [0.76, 0.24, 0.75, 0.88, 0.74, 0.54, 0.36, 0.56],
            [0.54, 0.68, 0.354, 0.74, 0.28, 0.48, 0.46, 0.64],
        ],
    },
]


def main() -> None:
    root = Path(__file__).resolve().parent.parent
    presets_dir = root / "presets"
    if presets_dir.exists():
        for p in presets_dir.rglob("*.preset"):
            p.unlink()

    rust_entries = []
    for p in PRESETS:
        cat_dir = presets_dir / p["category"]
        cat_dir.mkdir(parents=True, exist_ok=True)
        rel = f"presets/{p['category']}/{p['file']}"
        uid = str(uuid.uuid5(NAMESPACE, f"{p['category']}/{p['name']}"))

        merged = dict(DEFAULTS)
        for k, v in p["params"].items():
            assert k in DEFAULTS, f"Unknown param key {k}"
            merged[k] = float(v)

        lines = [
            f'uuid = "{uid}"',
            f'name = "{p["name"]}"',
            f'category = "{p["category"]}"',
            'author = "Jardim Sonoro"',
            f'comment = "{p["comment"]}"',
            "",
            "[params]",
        ]
        for k in DEFAULTS:
            val = merged[k]
            lines.append(f"{k} = {val:.4f}".rstrip("0").rstrip(".") if "." in f"{val:.4f}" else f"{k} = {val}")
            # Ensure float format stays clean
            if lines[-1].endswith("="):
                lines[-1] += " 0.0"

        lines.append("")
        lines.append("[scenes]")
        for idx, name in enumerate(["a", "b", "c", "d"]):
            vals = ", ".join(f"{x:.3f}" for x in p["scenes"][idx])
            lines.append(f"{name} = [{vals}]")

        (root / rel).write_text("\n".join(lines) + "\n", encoding="utf-8")
        rust_entries.append(f'    include_str!("../{rel}"),')

    gen_rs = [
        "// Generated by tools/gen_presets.py — do not edit by hand.",
        "const FILES: &[&str] = &[",
        *rust_entries,
        "];",
        "",
    ]
    (root / "src" / "preset_files.rs").write_text("\n".join(gen_rs), encoding="utf-8")
    print(f"Generated {len(PRESETS)} factory presets and src/preset_files.rs")


if __name__ == "__main__":
    main()
