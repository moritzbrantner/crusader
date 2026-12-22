"""Signal helpers for the Crusader foley build: decoding, take splitting, synthesis, mastering.

Everything is float64 mono at 44.1 kHz unless a name says otherwise; all randomness comes from
the generator passed in, so a rebuild gives the same samples.
"""

import subprocess
import numpy as np
from scipy import signal

SR = 44100


def db(x):
    return 10 ** (x / 20)


def n(seconds):
    return int(round(seconds * SR))


# ------------------------------------------------------------------------------------ files


def decode(path, channels=1, start=None, length=None):
    """Any file ffmpeg reads, as (samples,) or (samples, 2)."""
    cut = [] if start is None else ["-ss", str(start)]
    cut += [] if length is None else ["-t", str(length)]
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", *cut, "-i", str(path), "-f", "f32le", "-ac", str(channels),
         "-ar", str(SR), "-"],
        capture_output=True, check=True).stdout
    x = np.frombuffer(raw, np.float32).astype(float)
    return x if channels == 1 else x.reshape(-1, channels)


def encode(path, x, quality):
    """Ogg Vorbis without tags or a random stream serial, so rebuilds are byte-identical."""
    ch = 1 if x.ndim == 1 else x.shape[1]
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", str(ch), "-i", "-",
         "-c:a", "libvorbis", "-q:a", str(quality), "-map_metadata", "-1", "-fflags", "+bitexact",
         "-flags:a", "+bitexact", "-serial_offset", "1", str(path)],
        input=x.astype(np.float32).tobytes(), check=True)


# ---------------------------------------------------------------------------------- filters


def _sos(x, sos):
    return signal.sosfilt(sos, x, axis=0)


def hp(x, f, order=2):
    return _sos(x, signal.butter(order, f, "high", fs=SR, output="sos"))


def lp(x, f, order=2):
    return _sos(x, signal.butter(order, min(f, SR * 0.49), "low", fs=SR, output="sos"))


def bp(x, lo, hi, order=2):
    return lp(hp(x, lo, order), hi, order)


def _biquad(x, b, a):
    return signal.lfilter(np.array(b) / a[0], np.array(a) / a[0], x, axis=0)


def peak(x, f, gain, q=1.0):
    a = db(gain / 2)
    w = 2 * np.pi * f / SR
    al = np.sin(w) / (2 * q)
    c = np.cos(w)
    return _biquad(x, [1 + al * a, -2 * c, 1 - al * a], [1 + al / a, -2 * c, 1 - al / a])


def shelf(x, f, gain, high=True):
    a = db(gain / 2)
    w = 2 * np.pi * f / SR
    c = np.cos(w) * (1 if high else -1)
    s = 2 * np.sqrt(a) * np.sin(w) / np.sqrt(2)
    sg = 1 if high else -1
    b = [a * ((a + 1) + (a - 1) * c + s), -2 * a * sg * ((a - 1) + (a + 1) * c),
         a * ((a + 1) + (a - 1) * c - s)]
    d = [(a + 1) - (a - 1) * c + s, 2 * sg * ((a - 1) - (a + 1) * c), (a + 1) - (a - 1) * c - s]
    return _biquad(x, b, d)


# --------------------------------------------------------------------------------- editing


def env(x, ms=3.0):
    """Smoothed RMS envelope."""
    y = x if x.ndim == 1 else x.mean(1)
    k = max(1, n(ms / 1000))
    return np.sqrt(np.maximum(0, np.convolve(y * y, np.ones(k) / k, "same")))


def onset(x, below=26.0):
    """First sample whose fast envelope comes within `below` dB of the peak."""
    e = env(x, 1.0)
    return int(np.argmax(e > e.max() * db(-below)))


def fade(x, a=0.0005, r=0.02):
    x = x.copy()
    w = np.ones(len(x))
    a, r = min(n(a), len(x) // 2), min(n(r), len(x) // 2)
    if a:
        w[:a] = np.sin(np.linspace(0, np.pi / 2, a)) ** 2
    if r:
        w[-r:] = np.cos(np.linspace(0, np.pi / 2, r)) ** 2
    return x * (w if x.ndim == 1 else w[:, None])


def takes(x, gap=0.35, floor=-34.0, pre=0.004, least=0.03, tail=0.25):
    """Splits a recording of repeated actions into single takes, one per burst.

    A burst starts when the 10 ms envelope rises over `floor` dB of the file's peak and ends
    after `gap` seconds below it."""
    e = env(x, 10)
    hot = np.flatnonzero(e > e.max() * db(floor))
    if not len(hot):
        return []
    cut = np.flatnonzero(np.diff(hot) > n(gap))
    a = np.r_[hot[0], hot[cut + 1]]
    b = np.r_[hot[cut], hot[-1]]
    out = []
    for s, t in zip(a, b):
        if t - s < n(least):
            continue
        s = max(0, s - n(pre))
        out.append(x[s:min(len(x), t + n(tail))])
    return out


def trim(x, below=30.0, lead=0.002):
    """Head trimmed to `lead` seconds before the attack."""
    return x[max(0, onset(x, below) - n(lead)):]


def denoise(x, noise, amount=1.0, floor=0.06):
    """Spectral gate against a noise-only stretch of the same recording."""
    kw = dict(fs=SR, nperseg=1024, noverlap=768)
    _, _, z = signal.stft(x, **kw)
    _, _, v = signal.stft(noise, **kw)
    prof = np.sqrt((np.abs(v) ** 2).mean(1, keepdims=True)) * 2.0 * amount
    mag = np.abs(z)
    g = np.clip((mag - prof) / np.maximum(mag, 1e-12), floor, 1)
    g = signal.convolve2d(g, np.ones((3, 3)) / 9, "same", "symm")
    _, y = signal.istft(z * g, **kw)
    return y[: len(x)]


def rate(x, r):
    """Tape-style speed and pitch."""
    if abs(r - 1) < 1e-6:
        return x
    t = np.arange(0, len(x) - 1, r)
    if r > 1:
        x = lp(x, SR * 0.46 / r, 4)
    # Band-limited enough for foley: 4x oversample, then linear.
    up = signal.resample_poly(x, 4, 1)
    return np.interp(t * 4, np.arange(len(up)), up)


def mix(*layers, length=None):
    """layers: (samples, gain dB, offset seconds). Peak-relative gains: each layer is first
    scaled to unit peak, so the numbers read as a balance."""
    end = max(n(o) + len(x) for x, _, o in layers)
    out = np.zeros(end if length is None else max(end, n(length)))
    for x, g, o in layers:
        p = np.abs(x).max()
        if p > 0:
            out[n(o):n(o) + len(x)] += x / p * db(g)
    return out if length is None else out[: n(length)]


def saturate(x, drive=6.0):
    """Tanh soft clipping: glue and density for impacts, peak-normalised in and out."""
    x = x / max(1e-9, np.abs(x).max())
    return np.tanh(x * db(drive)) / np.tanh(db(drive))


def looped(x, cross=1.5):
    """Equal-power crossfade of the end into the head: a seamless loop."""
    k = n(cross)
    w = np.linspace(0, np.pi / 2, k)
    if x.ndim > 1:
        w = w[:, None]
    y = x[:-k].copy()
    y[:k] = y[:k] * np.sin(w) + x[-k:] * np.cos(w)
    return y


# -------------------------------------------------------------------------------- synthesis


def decay(length, t60):
    return 10 ** (-3 * np.arange(n(length)) / SR / t60)


def noise(rng, length):
    return rng.standard_normal(n(length))


def thump(rng, f0=95, f1=48, length=0.22, t60=0.2, click=0.15):
    """Body mass: a sine falling in pitch, with a little filtered noise at the contact."""
    t = np.arange(n(length)) / SR
    f = f1 + (f0 - f1) * np.exp(-t / 0.025)
    y = np.sin(2 * np.pi * np.cumsum(f) / SR) * decay(length, t60)
    c = lp(noise(rng, length), 900) * decay(length, 0.03)
    return fade(y + click * c / np.abs(c).max(), 0.001, 0.03)


def modes(rng, freqs, t60s, amps, length, spread=0.004, beat=0.0015):
    """Modal synthesis: decaying partials; each is a slightly detuned pair, as in real forged
    steel, which is never symmetric, so the ring beats instead of whistling."""
    t = np.arange(n(length)) / SR
    y = np.zeros(len(t))
    for f, d, a in zip(freqs, t60s, amps):
        f *= 1 + spread * rng.standard_normal()
        if f > SR * 0.45:
            continue
        for g, k in ((1, 0.62), (1 + beat * (1 + rng.random()), 0.38)):
            y += a * k * np.sin(2 * np.pi * f * g * t + rng.random() * 6.28) * 10 ** (-3 * t / d)
    return y


def blade(rng, f0=410, length=1.4, ring=1.0, bright=1.0):
    """Free-bar modes of a blade (ratios 1, 2.76, 5.40, 8.93, 13.3, ...) plus torsional ones."""
    r = np.array([1, 2.756, 5.404, 8.933, 13.345, 18.64, 24.8, 4.1, 8.2, 12.3, 16.5])
    f = f0 * r * (1 + 0.012 * rng.standard_normal(len(r)))
    a = np.array([0.35, 0.8, 1.0, 0.85, 0.6, 0.4, 0.25, 0.4, 0.35, 0.3, 0.2])
    a = a * (0.6 + 0.8 * rng.random(len(r))) * (f / 3000) ** (0.5 * (bright - 1))
    d = ring * 1.5 / (1 + (f / 3800) ** 1.1)
    return fade(modes(rng, f, d, a, length), 0.0003, 0.05)


def bowl(rng, f0=620, length=0.5, ring=0.35):
    """Helmet: a thin damped shell worn on a head; dense inharmonic modes, short decay."""
    k = 16
    f = f0 * np.sort(1 + 7.5 * rng.random(k) ** 1.4)
    d = ring / (1 + f / 4500) * (0.7 + 0.6 * rng.random(k))
    return fade(modes(rng, f, d, (f0 / f) ** 0.4 * rng.random(k), length), 0.0003, 0.03)


def plank(rng, f0=165, length=0.35, ring=0.16):
    """Wood: broad damped modes and a dry knock."""
    r = np.array([1, 1.62, 2.41, 3.2, 4.6, 6.3, 8.1])
    f = f0 * r * (1 + 0.05 * rng.standard_normal(len(r)))
    y = modes(rng, f, ring / (1 + f / 900), 1 / r ** 0.6, length, beat=0.006)
    c = bp(noise(rng, length), 500, 3500) * decay(length, 0.02)
    return fade(y / np.abs(y).max() + 0.5 * c / np.abs(c).max(), 0.0004, 0.03)


def mail(rng, length=0.35, rings=420, spread=0.06, lo=2800, hi=12500, lag=0.004, t60=0.024):
    """Riveted mail: hundreds of tiny ring-on-ring contacts, dense at the blow, thinning out."""
    out = np.zeros(n(length) + n(0.06))
    when = lag + rng.gamma(1.4, spread / 1.4, rings)
    for w in when[when < length]:
        f = np.exp(rng.uniform(np.log(lo), np.log(hi)))
        d = t60 * rng.uniform(0.3, 1.6) * (5000 / f) ** 0.5
        k = n(min(0.06, d * 1.2))
        t = np.arange(k) / SR
        g = rng.pareto(2.2) + 0.25
        g = min(g, 4) * np.exp(-w / (spread * 2.2))
        a = n(w)
        s = np.sin(2 * np.pi * f * t + rng.random() * 6.28)
        s += 0.5 * np.sin(2 * np.pi * f * rng.uniform(1.3, 1.9) * t)
        out[a:a + k] += g * s * 10 ** (-3 * t / d)
    return fade(hp(out, 1800), 0.0005, 0.04)


def whoosh(rng, length=0.34, f_lo=260, f_hi=1500, at=0.55, sharp=2.6, q=1.1, air=0.35):
    """A blade through air: noise through a band-pass whose centre follows the tip speed, with
    the level going as roughly its cube, and a slight doppler fall after the pass."""
    k = n(length)
    t = np.arange(k) / k
    v = np.where(t < at, t / at, (1 - t) / (1 - at)).clip(0, 1)
    v = np.sin(v * np.pi / 2) ** sharp
    x = rng.standard_normal(k)
    fc = f_lo + (f_hi - f_lo) * v * np.where(t < at, 1, 0.88)
    # State-variable filter, two poles, coefficient per sample.
    g = np.tan(np.pi * fc / SR)
    lows = bands = 0.0
    y = np.empty(k)
    r = 1 / q
    for i in range(k):
        gi = g[i]
        h = (x[i] - (r + gi) * bands - lows) / (1 + r * gi + gi * gi)
        b = gi * h + bands
        l = gi * b + lows
        bands = gi * h + b
        lows = gi * b + l
        y[i] = b
    hiss = bp(x, 2500, 9000) * v ** 1.6 * air * 0.25
    return fade(y * v ** 1.3 + hiss, 0.004, 0.02)


# -------------------------------------------------------------------------------- mastering


def _k_weight(x):
    # ITU-R BS.1770 pre-filter and RLB filter, re-derived for 44.1 kHz.
    y = shelf(x, 1681.97, 4.0)
    return hp(y, 38.1, 2)


def loudness(x, window=0.4):
    """Loudest K-weighted window in LUFS: short sounds are judged by their body, not padding."""
    y = _k_weight(x)
    p = y * y if y.ndim == 1 else (y * y).sum(1)
    k = min(len(p), n(window))
    c = np.r_[0, np.cumsum(p)]
    m = (c[k:] - c[:-k]).max() / n(window)
    return -0.691 + 10 * np.log10(max(m, 1e-12))


def limit(x, ceiling=-1.5, look=0.0015, release=0.05):
    """Look-ahead peak limiter (gain follows a sliding minimum, smoothed)."""
    c = db(ceiling)
    a = np.abs(x) if x.ndim == 1 else np.abs(x).max(1)
    k = n(look)
    want = np.minimum(1, c / np.maximum(a, 1e-9))
    held = -signal.convolve(np.zeros(1), [0])[0] + _slide_min(want, 2 * k + 1)
    r = np.exp(-1 / (release * SR))
    g = np.empty(len(held))
    cur = 1.0
    for i, h in enumerate(held):
        cur = h if h < cur else 1 - (1 - cur) * r if 1 - (1 - cur) * r < h else h
        g[i] = cur
    g = np.convolve(np.pad(g, k // 2, "edge"), np.ones(k | 1) / (k | 1), "same")
    g = g[k // 2: k // 2 + len(x)]
    y = x * (g if x.ndim == 1 else g[:, None])
    return np.clip(y, -c, c)


def _slide_min(x, w):
    from scipy.ndimage import minimum_filter1d
    return minimum_filter1d(x, w)


def master(x, lufs, ceiling=-1.5, window=0.4, most=9.0):
    """Brings the loudest window to `lufs`; the limiter may shave at most `most` dB of peak."""
    for _ in range(3):
        g = db(lufs - loudness(x, window))
        over = 20 * np.log10(np.abs(x).max() * g + 1e-12) - ceiling
        if over > most:
            g *= db(most - over)
        x = limit(x * g, ceiling)
    return x
