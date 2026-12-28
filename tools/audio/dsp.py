"""Small signal-processing helpers shared by the audio builders."""

import numpy as np
from scipy import signal


def filt(x, kind, freq, sr, order=2):
    """Butterworth filter: kind is 'low', 'high' or 'band' (freq a pair)."""
    sos = signal.butter(order, freq, btype=kind, fs=sr, output="sos")
    return signal.sosfilt(sos, x, axis=0)


def loop_filt(x, kind, freq, sr, order=2):
    """The same for a loop: the filter has settled before the first sample, so the seam stays silent."""
    return filt(np.concatenate([x, x]), kind, freq, sr, order)[len(x) :]


def pitch(x, ratio):
    """Resamples: higher ratios are higher and shorter."""
    n = max(int(len(x) / ratio), 1)
    at = np.arange(n) * ratio
    base = np.arange(len(x))
    if x.ndim == 1:
        return np.interp(at, base, x)
    return np.stack([np.interp(at, base, x[:, c]) for c in range(x.shape[1])], axis=1)


def stereo(x, pan=0.0):
    """Mono to stereo at `pan` (-1 left, 1 right), at constant power."""
    if x.ndim == 2:
        x = x.mean(axis=1)
    a = (pan + 1) * np.pi / 4
    return np.stack([x * np.cos(a), x * np.sin(a)], axis=1) * np.sqrt(2)


def add(buf, x, at, gain=1.0, wrap=False):
    """Mixes `x` into `buf` from sample `at`. With `wrap`, the tail returns at the start, for loops."""
    at = int(at)
    if x.ndim == 1 and buf.ndim == 2:
        x = stereo(x)
    if wrap:
        np.add.at(buf, (at + np.arange(len(x))) % len(buf), x * gain)
        return
    n = min(len(x), len(buf) - at)
    if n > 0:
        buf[at : at + n] += x[:n] * gain


def reverb(x, sr, rng, seconds=1.8, wet=0.25, bright=4000, wrap=False):
    """Convolves with a decaying noise tail. With `wrap` the convolution is circular, for loops."""
    n = int(seconds * sr)
    t = np.arange(n) / sr
    ir = rng.standard_normal((n, 2)) * np.exp(-6.9 * t / seconds)[:, None]
    ir = filt(filt(ir, "low", bright, sr), "high", 150, sr)
    ir[: int(0.012 * sr)] *= 0.2
    ir /= np.sqrt((ir**2).sum(axis=0))
    if wrap:
        spectrum = np.fft.rfft(np.resize(np.concatenate([ir, np.zeros((max(len(x) - n, 0), 2))]), x.shape), axis=0)
        tail = np.fft.irfft(np.fft.rfft(x, axis=0) * spectrum, n=len(x), axis=0)
        return x + tail * wet
    dry = np.concatenate([x, np.zeros((n, 2))])
    return dry + signal.fftconvolve(dry, ir, axes=0)[: len(dry)] * wet


def level(x, rms_db, peak=0.7):
    """Scales to an RMS level in dBFS, holding rare peaks under `peak` with a soft knee."""
    x = x - x.mean(axis=0)
    x = x * 10 ** (rms_db / 20) / max(np.sqrt((x**2).mean()), 1e-9)
    knee = peak * 0.7
    over = np.abs(x) > knee
    y = x.copy()
    y[over] = np.sign(x[over]) * (knee + (peak - knee) * np.tanh((np.abs(x[over]) - knee) / (peak - knee)))
    return y


def fade(x, sr, start=0.003, end=0.05):
    """Fades the ends of a one-shot, so that it can't click."""
    x = x.copy()
    a, b = max(int(start * sr), 1), max(int(end * sr), 1)
    shape = (-1,) + (1,) * (x.ndim - 1)
    x[:a] *= np.linspace(0, 1, a).reshape(shape)
    x[-b:] *= np.linspace(1, 0, b).reshape(shape)
    return x


def loudness(x, sr):
    """The loudest 0.4 s in LUFS (ITU-R BS.1770), which is how loud a short sound seems."""
    x = x[:, None] if x.ndim == 1 else x
    x = np.concatenate([x, np.zeros((max(int(0.4 * sr) - len(x), 0), x.shape[1]))])
    # The K-weighting: a shelf for the head, and the ear's deafness to lows.
    w = 2 * np.pi * 1681.97 / sr
    a, alpha, root = 10 ** (4 / 40), np.sin(w) / 2 / 0.7072, 2 * np.sqrt(10 ** (4 / 40)) * np.sin(w) / 2 / 0.7072
    b0 = a * ((a + 1) + (a - 1) * np.cos(w) + root)
    b1 = -2 * a * ((a - 1) + (a + 1) * np.cos(w))
    b2 = a * ((a + 1) + (a - 1) * np.cos(w) - root)
    a0 = (a + 1) - (a - 1) * np.cos(w) + root
    a1 = 2 * ((a - 1) - (a + 1) * np.cos(w))
    a2 = (a + 1) - (a - 1) * np.cos(w) - root
    y = signal.lfilter([b0 / a0, b1 / a0, b2 / a0], [1, a1 / a0, a2 / a0], x, axis=0)
    y = filt(y, "high", 38, sr)
    power = np.cumsum(np.concatenate([[0], (y**2).sum(axis=1)]))
    n = int(0.4 * sr)
    # A sound with one channel comes out of both speakers.
    both = 2 if x.shape[1] == 1 else 1
    return -0.691 + 10 * np.log10(max((power[n:] - power[:-n]).max() / n * both, 1e-12))


def denoise(x, sr, strength=1.0):
    """Lowers what is always there (tape hiss, hum) wherever nothing else is: a spectral gate."""
    f, t, s = signal.stft(x, sr, nperseg=1024, noverlap=768, axis=0)
    size = np.abs(s)
    noise = np.percentile(size, 12, axis=-1, keepdims=True) * 2.2
    gate = np.clip((size - noise * strength) / (size + 1e-12), 0.06, 1) ** 1.3
    gate = signal.convolve(gate, np.ones((3,) + (1,) * (s.ndim - 2) + (3,)) / 9, mode="same")
    _, y = signal.istft(s * gate, sr, nperseg=1024, noverlap=768, time_axis=-1, freq_axis=0)
    y = y.T if y.ndim == 2 else y
    return y[: len(x)]


def loop(x, sr, seconds, over=1.5):
    """A seamless loop from a longer recording: its end fades into what came before its start."""
    n, k = int(seconds * sr), int(over * sr)
    assert len(x) >= n + k, f"{len(x) / sr:.1f} s is too short"
    y = x[k : k + n].copy()
    ramp = np.linspace(0, 1, k)[:, None] if x.ndim == 2 else np.linspace(0, 1, k)
    y[-k:] = y[-k:] * np.sqrt(1 - ramp) + x[:k] * np.sqrt(ramp)
    return y
