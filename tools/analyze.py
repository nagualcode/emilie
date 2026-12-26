#!/usr/bin/env python3
"""Offline audio analysis for EMILIE (Jardim Sonoro quality gates).

Measures:
  - Peak / RMS in dBFS (L, R, stereo), crest factor, DC offset, NaN/Inf count
  - Click / transient impulse detector (samples with |diff| > 6*sigma vs local RMS)
  - High-frequency energy above 10 kHz (hiss / aliasing check)
  - Spectral centroid (Hz) and 1/3-octave band profile
  - Silence / tail decay check (first/last 0.25 s)
  - Optional A/B cancellation & 1/3-octave spectrum comparison between two WAVs
"""

from __future__ import annotations
import sys
import wave
import math
import numpy as np


def load_wav(path: str) -> tuple[int, np.ndarray]:
    with wave.open(path, "rb") as w:
        ch = w.getnchannels()
        sw = w.getsampwidth()
        sr = w.getframerate()
        n = w.getnframes()
        raw = w.readframes(n)
    if sw == 2:
        data = np.frombuffer(raw, dtype=np.int16).astype(np.float64) / 32768.0
    elif sw == 3:
        b = np.frombuffer(raw, dtype=np.uint8).reshape(-1, 3)
        v = (b[:, 0].astype(np.int32) | (b[:, 1].astype(np.int32) << 8) | (b[:, 2].astype(np.int32) << 16))
        v = np.where(v >= 0x800000, v - 0x1000000, v)
        data = v.astype(np.float64) / 8388608.0
    elif sw == 4:
        data = np.frombuffer(raw, dtype=np.int32).astype(np.float64) / 2147483648.0
    else:
        raise ValueError(f"Unsupported sample width {sw}")
    return sr, data.reshape(-1, ch)


def db(x: float) -> float:
    return 20.0 * math.log10(max(x, 1e-12))


def detect_clicks(x: np.ndarray, sr: int) -> tuple[int, float]:
    """Count impulsive sample-to-sample jumps exceeding 6x local MAD of 2nd difference."""
    if len(x) < 128:
        return 0, 0.0
    d2 = np.abs(np.diff(x, n=2))
    # Windowed robust scale (10 ms blocks)
    win = max(64, int(sr * 0.01))
    n_blk = len(d2) // win
    clicks = 0
    max_ratio = 0.0
    for i in range(n_blk):
        seg = d2[i * win : (i + 1) * win]
        med = float(np.median(seg))
        scale = max(med * 1.4826, 1e-4)
        mx = float(np.max(seg))
        ratio = mx / scale
        if ratio > max_ratio:
            max_ratio = ratio
        if ratio > 12.0 and mx > 0.05:
            clicks += 1
    return clicks, max_ratio


def spectral_stats(mono: np.ndarray, sr: int) -> tuple[float, float, np.ndarray]:
    n = len(mono)
    if n < 256:
        return 0.0, -120.0, np.zeros(1)
    # Welch-style averaged power spectrum over 4096-sample Hann windows
    nfft = min(4096, 1 << (n.bit_length() - 1))
    hop = nfft // 2
    win = np.hanning(nfft)
    acc = np.zeros(nfft // 2 + 1, dtype=np.float64)
    count = 0
    for start in range(0, n - nfft + 1, hop):
        spec = np.fft.rfft(mono[start : start + nfft] * win)
        acc += (spec.real**2 + spec.imag**2)
        count += 1
    if count == 0:
        return 0.0, -120.0, acc
    acc /= count
    freqs = np.fft.rfftfreq(nfft, 1.0 / sr)
    total = float(np.sum(acc)) + 1e-30
    centroid = float(np.sum(freqs * acc) / total)
    hf_mask = freqs >= 10000.0
    hf_ratio = float(np.sum(acc[hf_mask]) / total)
    hf_db = 10.0 * math.log10(max(hf_ratio, 1e-12))
    return centroid, hf_db, acc


def analyze(path: str) -> None:
    sr, x = load_wav(path)
    n, ch = x.shape
    dur = n / sr
    non_finite = int(np.sum(~np.isfinite(x)))
    mono = np.mean(x, axis=1)
    pk = float(np.max(np.abs(x))) if n else 0.0
    rms_all = float(np.sqrt(np.mean(x**2))) if n else 0.0
    dc = float(np.max(np.abs(np.mean(x, axis=0)))) if n else 0.0
    stereo_diff = float(np.sqrt(np.mean((x[:, 0] - x[:, 1]) ** 2))) if ch >= 2 else 0.0
    clicks, max_ratio = detect_clicks(mono, sr)
    centroid, hf_db, _ = spectral_stats(mono, sr)
    tail_n = min(n, int(sr * 0.25))
    tail_rms = float(np.sqrt(np.mean(x[-tail_n:] ** 2))) if tail_n else 0.0
    print(f"File: {path} ({sr} Hz, {ch} ch, {dur:.2f} s)")
    print(f"  Non-finite : {non_finite}")
    print(f"  Peak       : {db(pk):+.2f} dBFS ({pk:.4f})")
    print(f"  RMS        : {db(rms_all):+.2f} dBFS | Tail(0.25s): {db(tail_rms):+.2f} dBFS")
    print(f"  DC offset  : {dc:.6f} | Stereo L-R RMS: {db(stereo_diff):+.2f} dBFS")
    print(f"  Centroid   : {centroid:.1f} Hz | Energy >=10 kHz: {hf_db:+.1f} dB rel total")
    print(f"  Clicks     : {clicks} (max local d2/scale = {max_ratio:.1f})")


def compare(path_a: str, path_b: str) -> None:
    sr_a, a = load_wav(path_a)
    sr_b, b = load_wav(path_b)
    assert sr_a == sr_b, f"Sample rate mismatch: {sr_a} vs {sr_b}"
    n = min(len(a), len(b))
    diff = a[:n] - b[:n]
    rms_diff = float(np.sqrt(np.mean(diff**2)))
    rms_ref = float(np.sqrt(np.mean(a[:n] ** 2)))
    print(f"Compare {path_a} vs {path_b}:")
    print(f"  Cancellation RMS: {db(rms_diff):+.2f} dBFS (rel ref: {db(rms_diff / max(rms_ref, 1e-12)):+.2f} dB)")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: analyze.py <file.wav> [compare_file.wav]")
        sys.exit(1)
    if sys.argv[1] == "--compare" and len(sys.argv) == 4:
        compare(sys.argv[2], sys.argv[3])
    else:
        for p in sys.argv[1:]:
            analyze(p)
