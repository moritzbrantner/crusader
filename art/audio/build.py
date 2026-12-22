#!/usr/bin/env python3
"""Builds every clip of Crusader's sound from CC0 recordings and synthesis.

    python3 art/audio/build.py            # everything, plus manifest.json and CREDITS.md
    python3 art/audio/build.py parry step # only these cues

Needs ffmpeg, 7z, numpy and scipy. Recordings are fetched once into ~/.cache/crusader-audio
(about 700 MB; CRUSADER_AUDIO_CACHE moves it). A cue is a list of variants; a variant is a mix
of (samples, dB relative to the loudest layer, seconds late): transient, body, tail.
"""

import json
import re
import sys
import zlib
from pathlib import Path

import numpy as np

import sources
from dsp import *
from sources import stereo, wav

OUT = Path(__file__).parents[2] / "crates/crusader-client/assets/sounds"
RECIPES = {}


def cue(name, lufs=-16, most=9.0, quality=5, window=0.4, lead=0.002, **mix):
    """Registers a recipe. `lufs` is the loudest 400 ms; `mix` goes to manifest.json."""
    def add(make):
        RECIPES[name] = dict(make=make, lufs=lufs, most=most, quality=quality, window=window,
                             lead=lead, mix=mix)
        return make
    return add


# --------------------------------------------------------------------------- shared layers


def hit(ref, at, length, low=60, high=None, rate_=1.0, pre=0.003, gate=True, r=None, snap=False):
    """One take out of a recording, freed of its hiss, high-passed, repitched and faded. `snap`
    starts it right at the blow: film takes often begin with cloth or a creak."""
    if snap:
        at = near_onset(sources._load(ref)[0], at, 0.25, -13)
    x = wav(ref, max(0, at - pre), length * rate_ + pre)
    loudest = np.abs(sources._load(ref)[0]).max()
    if np.abs(x).max() < loudest * db(-30):
        raise SystemExit(f"{ref} is all but silent at {at:.2f} s")
    if gate:
        whole = sources._load(ref)[0]
        x = denoise(x, quietest(ref, whole), 0.9, 0.05)
    x = hp(x, low)
    if high:
        x = lp(x, high)
    x = rate(x, rate_)
    return fade(x, 0.0008, r if r is not None else min(0.12, length * 0.4))


_quiet = {}


def quietest(ref, x, length=0.25):
    """The stillest quarter second of a recording that is not digital silence."""
    if ref not in _quiet:
        k = n(length)
        e = np.array([np.sqrt((x[i:i + k] ** 2).mean()) for i in range(0, max(1, len(x) - k), k // 2)])
        e[e < 1e-5] = 9
        i = int(e.argmin()) * (k // 2)
        _quiet[ref] = x[i:i + k] if e.min() < 9 else np.full(k, 1e-6)
    return _quiet[ref]


def ring_on(x, rng, t60=1.1, count=9, lo=900, hi=9000, length=1.4):
    """Lets a recorded clash ring on: its own strongest partials, resynthesised to decay
    slowly. The film and field takes were choked by hand; a free blade is not."""
    seg = x[n(0.012):n(0.012) + 8192]
    seg = np.pad(seg, (0, 8192 - len(seg))) * np.hanning(8192)
    m = np.abs(np.fft.rfft(seg, 32768))
    f = np.fft.rfftfreq(32768, 1 / SR)
    found = []
    m[(f < lo) | (f > hi)] = 0
    for _ in range(count):
        k = int(m.argmax())
        if m[k] <= 0:
            break
        found.append((f[k], m[k]))
        m[(f > f[k] * 0.94) & (f < f[k] * 1.06)] = 0
    fs, a = np.array(found).T
    a = (a / a.max()) ** 0.7
    y = modes(rng, fs, t60 / (1 + (fs / 4200) ** 1.3) * 1.6, a, length, spread=0.0005)
    swell = 1 - np.exp(-np.arange(len(y)) / SR / 0.004)
    return fade(y * swell, 0.001, 0.15)


def outdoors(x, rng, wet=0.16, t60=0.7, bright=3200):
    """A little open-air slap and tail baked into a big sound; the engine adds the rest."""
    k = n(t60)
    ir = lp(noise(rng, t60), bright) * decay(t60, t60)[:k]
    ir[: n(0.02)] = 0
    ir /= np.sqrt((ir ** 2).sum())
    tail = signal.fftconvolve(x, ir)
    y = np.pad(x, (0, len(tail) - len(x)))
    return fade(y + wet * tail, 0, 0.12)


def tile(ref, spans, length, rng, piece=7.0, cross=1.2, high=None, low=70):
    """A steady stretch of any length: pieces of the good spans of a recording, laid end over
    end with equal-power crossfades."""
    out = np.zeros(n(length + 2 * piece))
    at = 0
    while at < n(length):
        a, b = spans[rng.integers(len(spans))]
        size = min(piece * rng.uniform(0.8, 1.2), b - a)
        x = wav(ref, a + rng.uniform(0, b - a - size), size)
        w = np.ones(len(x))
        k = n(min(cross, size / 3))
        ramp = np.sin(np.linspace(0, np.pi / 2, k))
        w[:k], w[-k:] = ramp, ramp[::-1]
        x = x / np.sqrt((x ** 2).mean())
        out[at:at + len(x)] += x * w
        at += len(x) - k
    out = hp(out[: n(length)], low)
    return lp(out, high) if high else out


def wide(mid, side, amount=0.55):
    k = min(len(mid), len(side))
    return np.stack([mid[:k] + amount * side[:k], mid[:k] - amount * side[:k]], 1)


# Recordings that several cues share.
THUMPS = "usc:Red_Library_Fights/R24-08-Single Thumps or Whacks.flac"
PADDED = "usc:Red_Library_Fights/R15-20-Padded Hits.flac"
SINGLE = "usc:Red_Library_Weapons_Swords/R26-32-Single Sword Hits.flac"
LARGE = "usc:Red_Library_Weapons_Swords/R26-33-Single Large Sword Hits.flac"
RINGS = "usc:Red_Library_Weapons_Swords/R27-03-Large Sword Rings.flac"
SLIDES = "usc:Red_Library_Weapons_Swords/R28-04-Sword Hits ans Slides.flac"
ONWOOD = "usc:Red_Library_Weapons_Swords/R19-45-Sword or Metal Objects hit Wood.flac"
STABS = "usc:Red_Library_Weapons_Swords/R26-30-Sword Stabs or Scrapes.flac"
CHAINS = "usc:SSE_Library_CHAINS/MOVEMENT/CHAINMvmt_Rattling chains or spurs; high metal clinks_CS_USC.flac"
AXEDOOR = "usc:Red_Library_Impacts/R27-18-Axe Hits Wood Door.flac"
HELMET = "usc:SSE_Library_WEAPONS/ARMOR/WEAPArmr_metal armor helmet open & close; hinges and_CS_USC.flac"
DIRTFALL = "usc:GOLD_TAPE_24_Body_Falls/G24-02-Body Fall on Dirt.flac"
COWHORN = "usc:Red_Library_Bells_Horns_Whistles/R12-46-Blowing Note on Cow Horn.flac"


def sword(name, at, length=0.4, **k):
    return hit(f"impacts:{name}.wav", at, length, gate=False, **k)


def mails(rng, amount=1.0, spread=0.06):
    """Mail under a blow: dense synthetic ring noise with a real rattle of light chain inside it."""
    at = [5.11, 11.47, 14.0, 18.4, 19.92, 23.97, 25.05, 28.1][rng.integers(8)]
    real = hit(CHAINS, at, 0.3, low=1800, r=0.15, rate_=rng.uniform(0.85, 1.25))
    return mix((mail(rng, 0.36, int(280 * amount), spread), 0, 0), (real, -6, 0.003))


# ------------------------------------------------------------------------------ the swings


@cue("swing", lufs=-20, gain=-9, level=2, pitch=0.09, voices=7, priority=34, near=2.6, reach=26,
     cooldown=35, reverb=0.08)
def swing(rng):
    a, b = ("usc:Red_Library_Weapons_Swords/R26-28-Sword Whooshes.flac",
            "usc:Red_Library_Weapons_Swords/R26-29-Sword Whooshes.flac")
    for ref, at, r in ((a, 2.48, 1.0), (a, 4.68, 0.94), (a, 14.47, 1.04), (a, 17.24, 0.97),
                       (a, 19.98, 1.06), (b, 10.76, 0.95)):
        real = hit(ref, at - 0.06, 0.42, low=140, rate_=r)
        real *= np.interp(np.arange(len(real)), [0, n(0.05), len(real)], [0, 1, 1])
        peak_at = int(env(real, 12).argmax()) / SR
        air = whoosh(rng, 0.34, 300 * r, 1900 * r, 0.5)
        yield mix((real, 0, 0), (air, -8, max(0, peak_at - 0.17)))


@cue("swing-heavy", lufs=-18, gain=-6, level=2, pitch=0.07, voices=5, priority=42, near=3.2,
     reach=32, cooldown=40, reverb=0.1)
def swing_heavy(rng):
    ref = "usc:Red_Library_Weapons_Swords/R26-31-Large Sword Whooshes.flac"
    for at, r in ((5.93, 0.88), (9.96, 0.84), (12.05, 0.8), (15.68, 0.9)):
        real = hit(ref, at - 0.1, 0.62, low=70, rate_=r)
        real *= np.interp(np.arange(len(real)), [0, n(0.08), len(real)], [0, 1, 1])
        peak_at = int(env(real, 12).argmax()) / SR
        air = whoosh(rng, 0.5, 130, 900, 0.55, sharp=2.2, q=1.3, air=0.25)
        yield mix((real, 0, 0), (air, -4, max(0, peak_at - 0.27)))


# ------------------------------------------------------------------------------- the blows


@cue("hit-mail", gain=-1, level=1.5, pitch=0.07, voices=8, priority=70, near=4, reach=55,
     cooldown=25, reverb=0.22, duck=3)
def hit_mail(rng):
    edge = [("Axe Sabre Blade on Hilt", 0.10), ("Axe Norse Sword Haft on Blade", 1.0),
            ("Mace Seax Blade", 2.49), ("Seax Axe Blade on Haft", 0.9),
            ("Mace Katana Blade", 7.99), ("Mace Spear Blade", 2.69)]
    body = [21.60, 12.98, 18.56, 8.50, 24.50, 19.86]
    for (name, near_), b in zip(edge, body):
        whole = sources._load(f"impacts:{name}.wav")[0]
        at = near_onset(whole, near_)
        yield mix((sword(name, at, 0.16, low=900, high=9000), -5, 0),
                  (hit(THUMPS, b, 0.3, snap=True, low=55, high=2600), 0, 0.001),
                  (thump(rng, 120, 58, 0.2, 0.16), -4, 0),
                  (mails(rng), -6, 0.003),
                  (mail(rng, 0.5, 130, 0.16, lo=3400, t60=0.03), -17, 0.06))


@cue("hit-flesh", gain=-2, level=1.5, pitch=0.08, voices=7, priority=70, near=4, reach=50,
     cooldown=25, reverb=0.18, duck=3)
def hit_flesh(rng):
    for k, (pad, stab, wet) in enumerate(((5.78, 4.03, 7), (7.04, 14.35, 12), (8.83, 23.29, 19),
                                          (10.83, 5.62, 26), (12.51, 9.72, 33))):
        cloth = wav(f"towel:wet_towel_on_body-{wet:02d}.flac")
        cloth = fade(hp(trim(cloth)[: n(0.25)], 200), 0.0005, 0.1)
        yield mix((hit(PADDED, pad, 0.32, snap=True, low=55), 0, 0),
                  (cloth, -5, 0),
                  (thump(rng, 105, 50, 0.22, 0.17), -4, 0),
                  (hit(STABS, stab, 0.26, low=1200), -13, 0.012))


@cue("hit-heavy", lufs=-14, most=11, gain=1, level=1, pitch=0.06, voices=5, priority=80, near=5,
     reach=70, cooldown=30, reverb=0.3, duck=6)
def hit_heavy(rng):
    steel = [("Axe Norse Sword Blade on Blade", 5.87), ("Axe Katana Blade on Blade", 5.96),
             ("Mace Spear Blade", 5.18), ("Axe Spear Blade on Blade", 0.84),
             ("Mace Norse Sword Blade", 5.77)]
    for (name, at), big, b in zip(steel, (27.48, 23.42, 5.06, 31.95, 14.26),
                                  (26.59, 17.17, 21.6, 19.86, 12.98)):
        x = mix((sword(name, at, 0.3, low=500, rate_=0.86), -4, 0),
                (hit(LARGE, big, 0.6, snap=True, low=300, rate_=0.84, r=0.35), -10, 0),
                (hit(THUMPS, b, 0.36, snap=True, low=40, rate_=0.8), 0, 0.001),
                (thump(rng, 105, 38, 0.36, 0.3, 0.25), 0, 0),
                (mails(rng, 1.3, 0.09), -8, 0.004),
                (mail(rng, 0.7, 170, 0.22, lo=3400, t60=0.035), -19, 0.1))
        yield outdoors(saturate(x, 3), rng, 0.1, 0.5)


@cue("hit-head", lufs=-15, gain=0, level=1, pitch=0.05, voices=4, priority=82, near=4.5, reach=60,
     reverb=0.28, duck=6)
def hit_head(rng):
    for at, name, st, f0 in ((11.57, "Mace Axe Blade and Haft", 6.25, 640),
                             (10.65, "Mace Sabre Blade", 8.09, 560),
                             (38.78, "Mace Axe Blade and Haft", 7.94, 720),
                             (13.44, "Mace Seax Blade", 4.47, 600)):
        at = near_onset(sources._load(HELMET)[0], at)
        yield mix((sword(name, st, 0.26, low=700), -3, 0),
                  (hit(HELMET, at, 0.3, snap=True, low=120), 0, 0),
                  (bowl(rng, f0, 0.8, 0.8), -3, 0.0005),
                  (thump(rng, 130, 62, 0.2, 0.15), -3, 0),
                  (hit(THUMPS, 18.56, 0.22, snap=True, high=1500), -6, 0.002))


# ------------------------------------------------------------------------------ the guards


@cue("block-shield", lufs=-15, gain=0, level=1.5, pitch=0.07, voices=7, priority=68, near=4.5,
     reach=65, cooldown=25, reverb=0.28, duck=3)
def block_shield(rng):
    for at, name, st, f0 in ((33.29, "Axe Spear Blade on haft", 0.1, 150),
                             (17.66, "Spear Sabre Haft on Blade", 0.12, 135),
                             (18.81, "Spear Spear Blade on Haft", 0.12, 165),
                             (23.42, "Mace Spear Haft", 0.9, 142),
                             (11.85, "Axe Katana Haft on Blade", 0.1, 128),
                             (26.67, "Spear Spear Haft on Haft", 0.9, 172)):
        t = near_onset(sources._load(f"impacts:{name}.wav")[0], st)
        yield mix((hit(ONWOOD, at, 0.45, snap=True, low=70, r=0.25), 0, 0),
                  (sword(name, t, 0.2, low=250), -4, 0),
                  (plank(rng, f0, 0.32, 0.17), -5, 0.0005),
                  (thump(rng, 115, 60, 0.2, 0.15), -4, 0))


BLADES = [("Norse Sword Katana Blade on Blade", 22.08), ("Seax Norse Sword Blade on Blade", 6.05),
          ("Sabre Katana Blade on Blade", 2.65), ("Sabre Norse Sword Blade on Blade", 12.46),
          ("Seax Norse Sword Blade on Blade", 0.16), ("Norse Sword Katana Blade on Blade", 13.86),
          ("Sabre Norse Sword Blade on Blade", 15.26)]


@cue("block-steel", lufs=-16, gain=-1, level=1.5, pitch=0.06, voices=7, priority=72, near=4.5,
     reach=75, cooldown=25, reverb=0.3, duck=3)
def block_steel(rng):
    film = (3.45, 15.32, 22.49, 19.88, 28.03, 6.28, 25.34)
    for (name, at), f in zip(BLADES, film):
        clash = sword(name, at, 0.42, low=350, r=0.2)
        yield mix((clash, 0, 0),
                  (hit(SINGLE, f, 0.4, snap=True, low=250, r=0.25), -3, 0.001),
                  (ring_on(clash, rng, 0.9, 8, length=0.9), -12, 0),
                  (hit(ONWOOD, 29.52, 0.12, snap=True, low=150, high=1800), -7, 0),
                  (thump(rng, 170, 78, 0.12, 0.09), -4, 0))


@cue("parry", lufs=-15, gain=1, level=1, pitch=0.04, voices=4, priority=88, near=5, reach=85,
     reverb=0.42, duck=7)
def parry(rng):
    steel = [("Spear Sabre Blade on Blade", 0.31), ("Spear Spear Blade on Blade", 6.11),
             ("Seax Norse Sword Blade on Blade", 1.38), ("Spear Katana Blade on Blade", 2.07),
             ("Spear Norse Sword Blade on Blade", 5.40)]
    for (name, at), big, sl in zip(steel, (0.73, 46.57, 18.58, 27.48, 31.95),
                                   (2.62, 17.19, 27.47, 30.08, 37.73)):
        clash = sword(name, at, 0.5, low=500, r=0.25)
        x = mix((clash, 0, 0),
                (hit(LARGE, big, 1.0, snap=True, low=600, r=0.6), -5, 0),
                (hit(RINGS, sl, 0.7, low=1500, r=0.4), -8, 0.012),
                (ring_on(clash, rng, 1.5, 9, 1100, 9500, 1.6), -7, 0),
                (thump(rng, 150, 75, 0.14, 0.1), -7, 0))
        yield outdoors(x, rng, 0.08, 0.6, 6000)


@cue("clang", lufs=-17, gain=-3, level=2, pitch=0.08, voices=4, priority=52, near=3.5, reach=50,
     cooldown=40, reverb=0.35)
def clang(rng):
    rocks = ["bfh1_rock_hit_01.ogg", "bfh1_rock_falling_04.ogg", "bfh1_rock_falling_08.ogg",
             "bfh1_rock_falling_06.ogg"]
    tap = "usc:Red_Library_Weapons_Swords/R27-02-Swords Taps and Hits Metal.flac"
    for rock, w, (name, at), t in zip(rocks, (29.52, 33.29, 18.81, 23.42), (("Mace Spear Blade", 3.81), ("Axe Spear Blade on Blade", 3.0),
                                           ("Seax Spear Blade on Blade", 3.2), ("Mace Dagger Blade", 2.05)),
                                   (26.96, 13.41, 24.03, 16.17)):
        grit = fade(hp(trim(wav("breaking:" + rock)), 300)[: n(0.4)], 0.0003, 0.15)
        # Duller than steel on steel: the wall swallows the ring and gives back a knock.
        yield mix((sword(name, at, 0.35, low=350, high=7000, rate_=0.8), 0, 0),
                  (rate(grit, 0.75), -3, 0.001),
                  (hit(ONWOOD, w, 0.3, snap=True, low=120, high=3500), -4, 0),
                  (hit(tap, t, 0.35, low=900, high=8000, r=0.2), -13, 0),
                  (thump(rng, 170, 85, 0.12, 0.08), -3, 0))


@cue("kick", lufs=-17, gain=-2, level=1.5, pitch=0.08, voices=3, priority=60, near=3.5, reach=35,
     reverb=0.15, duck=2)
def kick(rng):
    for t, p, boot in ((26.59, 9.58, 1), (17.17, 13.38, 2), (24.50, 5.78, 3), (8.50, 7.04, 4)):
        leather = trim(wav(f"apparel:boots-leather-step-{boot:02d}.wav"))[: n(0.2)]
        yield mix((hit(THUMPS, t, 0.28, snap=True, low=50, high=2200, rate_=0.88), 0, 0),
                  (hit(PADDED, p, 0.28, snap=True), -4, 0.002), (fade(hp(leather, 400), 0.0005, 0.08), -9, 0),
                  (thump(rng, 95, 46, 0.24, 0.2), -2, 0), (mail(rng, 0.3, 60, 0.07), -19, 0.01))


@cue("shield-break", lufs=-14, most=11, gain=1, level=1, pitch=0.05, voices=2, priority=84, near=5,
     reach=70, reverb=0.34, duck=6)
def shield_break(rng):
    for ax, crack, snaps, fall in (
            (1.27, "metalwood:wood_breaking_01.ogg", "breaking:bfh1_wood_breaking_04.ogg", "bfh1_wood_falling_01.ogg"),
            (11.62, "metalwood:wood_breaking_02.ogg", "breaking:bfh1_wood_breaking_03.ogg", "wood_falling_06.ogg"),
            (19.82, "breaking:bfh1_wood_breaking_03.ogg", "metalwood:wood_breaking_01.ogg", "wood_falling_05.ogg")):
        # Slowed down, a snapped slat becomes a split board.
        split = fade(hp(rate(trim(wav(crack), 18), 0.66), 130), 0.0005, 0.3)
        slats = fade(hp(rate(trim(wav(snaps), 20), 0.85), 250), 0.0005, 0.15)
        pack = "breaking" if fall.startswith("bfh") else "metalwood"
        chips = fade(hp(trim(wav(f"{pack}:{fall}")), 250), 0.001, 0.2)
        x = mix((hit(AXEDOOR, ax, 0.4, snap=True, low=70), 0, 0), (split, -1, 0.012), (slats, -6, 0.1),
                (plank(rng, 118, 0.4, 0.25), -6, 0), (chips, -9, 0.22),
                (thump(rng, 100, 45, 0.3, 0.25), -2, 0))
        yield outdoors(saturate(x, 3), rng, 0.1, 0.5)


# -------------------------------------------------------------------- bows, arrows and bolts


@cue("bow-draw", lufs=-25, gain=-13, level=2, pitch=0.06, voices=3, priority=30, near=2, reach=14,
     reverb=0.04)
def bow_draw(rng):
    for ref, at, sq in (("textures:English Longbow Draw.wav", 9.4, 3),
                        ("textures:English Longbow Draw.wav", 22.3, 7),
                        ("textures:Scythian Recurve Draw.wav", 8.7, 11)):
        x = hit(ref, at, 0.95, low=110, high=7000, r=0.25)
        # The odd knock of the arrow on the grip must not tower over the creak.
        x = limit(x / np.percentile(np.abs(x), 99.3) * 0.5, -5)
        creak = hp(trim(wav(f"apparel:quiver-leather-squeeze-{sq:02d}.wav")), 250)[: n(0.8)]
        yield mix((x, 0, 0), (fade(creak, 0.02, 0.2), -7, 0.08))


def string(rng, f=92, length=0.24):
    """The string's thrum after the shot: a low, quickly damped pluck."""
    y = modes(rng, f * np.arange(1, 9), 0.2 / np.arange(1, 9) ** 0.5, 1 / np.arange(1, 9) ** 0.7,
              length, spread=0.003)
    return fade(y, 0.001, 0.05)


@cue("bow-loose", lufs=-19, gain=-5, level=1.5, pitch=0.07, voices=6, priority=48, near=3, reach=45,
     cooldown=30, reverb=0.16)
def bow_loose(rng):
    fly = "textures:Scythian Recurve Arrow Approach.wav"
    for ref, at, f in (("English Longbow Shoot", 1.27, 84), ("English Longbow Shoot", 0.11, 90),
                       ("Scythian Recurve Shoot", 3.41, 104), ("English Longbow Shoot", 3.21, 87),
                       ("Scythian Recurve Shoot", 2.97, 98)):
        whip = hit(fly, near_onset(sources._load(fly)[0], 0.3), 0.32, low=500, gate=False, r=0.25)
        yield mix((hit(f"textures:{ref}.wav", at, 0.3, low=90, gate=False), 0, 0),
                  (string(rng, f), -10, 0.002), (whip, -7, 0.012),
                  (thump(rng, 160, 80, 0.1, 0.07), -13, 0))


@cue("crossbow-loose", lufs=-17, gain=-3, level=1.5, pitch=0.05, voices=6, priority=52, near=3.5,
     reach=55, cooldown=30, reverb=0.2)
def crossbow_loose(rng):
    film = "usc:SSE_Library_WEAPONS/BOW/WEAPBow_Cross bow load and shot_CS_USC.flac"
    for at, f in ((0.34, 8.85), (2.50, 12.04), (1.42, 5.46), (1.94, 8.85)):
        yield mix((hit("textures:Crossbow Shoot.wav", at, 0.34, low=80, gate=False), 0, 0),
                  (hit(film, f, 0.4, low=150, r=0.25), -6, 0.001),
                  (plank(rng, 190, 0.16, 0.09), -7, 0), (string(rng, 120, 0.16), -7, 0.002),
                  (thump(rng, 170, 72, 0.14, 0.1), -4, 0))


@cue("crossbow-span", lufs=-22, gain=-11, level=1.5, pitch=0.04, voices=2, priority=32, near=2,
     reach=16, reverb=0.05)
def crossbow_span(rng):
    trig, nut = "textures:Crossbow Lever Trigger.wav", "textures:Crossbow Set Nut Against Sear.wav"
    place = "textures:Crossbow Place Bolt.wav"
    for a, b, c, sq in ((0.72, 1.92, 2.40, 5), (2.38, 1.59, 3.44, 9)):
        strain = fade(hp(trim(wav(f"apparel:quiver-leather-squeeze-{sq:02d}.wav")), 200)[: n(0.7)], 0.05, 0.2)
        yield mix((strain, -6, 0), (hit(trig, a, 0.3), -5, 0.05), (hit(trig, 0.19, 0.4), -8, 0.42),
                  (hit(nut, b, 0.3), -1, 0.78), (hit(place, c, 0.35), 0, 1.12))


@cue("arrow-ground", lufs=-21, gain=-9, level=2.5, pitch=0.12, voices=4, priority=22, near=3,
     reach=30, cooldown=45, reverb=0.08)
def arrow_ground(rng):
    soft = "usc:SSE_Library_WEAPONS/ARROW/WEAPArro_Hard arrow thuds into soft wood_CS_USC.flac"
    for at, sand, f in ((0.56, "SandL1", 300), (0.06, "SandL3", 340), (0.56, "SandR3", 270),
                        (0.06, "SandL2", 320)):
        at = near_onset(sources._load(soft)[0], at)
        dirt = fade(hp(trim(wav(f"sand:Fantozzi-{sand}.flac")), 500)[: n(0.22)], 0.0005, 0.12)
        shaft = modes(rng, [f, f * 2.76, f * 5.4], [0.07, 0.05, 0.03], [1, 0.6, 0.3], 0.14)
        yield mix((hit(soft, at, 0.26, low=90, gate=False), 0, 0), (dirt, -5, 0),
                  (fade(shaft, 0.001, 0.04), -11, 0.003))


@cue("arrow-shield", lufs=-18, gain=-4, level=2, pitch=0.08, voices=5, priority=50, near=3.5,
     reach=45, cooldown=30, reverb=0.2)
def arrow_shield(rng):
    hard = "usc:SSE_Library_WEAPONS/ARROW/WEAPArro_Arrow being shot into hard wood_CS_USC.flac"
    shake = "usc:SSE_Library_WEAPONS/SWORD/WEAPSwrd_Machete hits door and vibrates_CS_USC.flac"
    for at, r in ((10.05, 1.1), (12.64, 1.0), (0.27, 1.15), (6.02, 1.05), (2.64, 1.08)):
        # The film door sings for six seconds; two dozen milliseconds of quiver are enough.
        quiver = hit(shake, 0.24, 0.3, low=400, rate_=1.7, r=0.25)
        yield mix((hit(hard, at, 0.34, low=90, rate_=r, r=0.22), 0, 0),
                  (plank(rng, 230 * r, 0.14, 0.08), -7, 0), (quiver, -15, 0.02),
                  (thump(rng, 180, 95, 0.1, 0.07), -6, 0))


@cue("arrow-flesh", lufs=-18, gain=-3, level=1.5, pitch=0.09, voices=5, priority=58, near=3.5,
     reach=45, cooldown=30, reverb=0.14, duck=2)
def arrow_flesh(rng):
    film = "usc:SSE_Library_WEAPONS/ARROW/WEAPArro_Shooting person with arrow_CS_USC.flac"
    for at, wet in ((1.09, 3), (2.45, 15), (4.62, 22), (7.67, 30)):
        cloth = fade(hp(trim(wav(f"towel:wet_towel_on_body-{wet:02d}.flac"))[: n(0.16)], 500), 0.0005, 0.08)
        yield mix((hit(film, at, 0.26, snap=True, low=80), 0, 0), (cloth, -6, 0),
                  (thump(rng, 150, 70, 0.13, 0.1), -4, 0), (mail(rng, 0.18, 70, 0.03), -14, 0.001))


@cue("arrow-whizz", lufs=-20, gain=-6, level=2, pitch=0.08, voices=4, priority=46, near=2.5, reach=14,
     cooldown=60, reverb=0.05)
def arrow_whizz(rng):
    film = "usc:SSE_Library_WEAPONS/ARROW/WEAPArro_Five arrows whoosh by_CS_USC.flac"
    takes_ = [("textures:Scythian Recurve Arrow Passby.wav", t) for t in (1.02, 2.12, 3.15)]
    takes_ += [(film, t) for t in (0.52, 1.55, 3.76)]
    for ref, mid in takes_:
        x = hit(ref, mid - 0.17, 0.36, low=350, gate=False, r=0.14)
        # Straight past the ear: a quick swell, a quicker fall.
        t = np.arange(len(x)) / SR
        x *= np.minimum(1, (t / 0.13) ** 1.5)
        yield mix((x, 0, 0), (whoosh(rng, 0.24, 900, 3600, 0.6, q=2.2, air=0.5), -9, 0.03))


# ------------------------------------------------------------------------------ the voices


def voice(take, rate_=1.0, low=90, pack="voices", span=None):
    ref = f"{pack}:{take}.wav"
    x = wav(ref) if span is None else wav(ref, span[0], span[1] - span[0] + 0.12)
    x = trim(hp(x, low), 32, 0.004)
    e = env(x, 12)
    last = np.flatnonzero(e > e.max() * db(-36))[-1]
    x = rate(x[: last + n(0.06)], rate_)
    # A close studio voice, put outdoors: less chest and spit, more throat.
    x = peak(shelf(x, 220, -4, high=False), 2600, 3, 0.8)
    return fade(compress(x), 0.002, 0.07)


def compress(x, threshold=-20, ratio=2.5):
    e = env(x / np.abs(x).max(), 25)
    over = np.maximum(0, 20 * np.log10(e + 1e-6) - threshold)
    return x * db(-over * (1 - 1 / ratio))


@cue("pain", lufs=-17, gain=-4, level=1.5, pitch=0.06, voices=4, priority=62, near=4, reach=45,
     cooldown=140, reverb=0.24)
def pain(rng):
    for take, r in (("1yell2", 0.93), ("1yell5", 0.92), ("2yell2", 0.94), ("3yell3", 0.96),
                    ("3yell4", 0.93), ("3yell5", 0.97), ("yell12", 0.92), ("yell13", 0.94)):
        x = voice(take, r)
        yield fade(x[: n(0.95)], 0, 0.12)


@cue("effort", lufs=-19, gain=-9, level=2, pitch=0.06, voices=3, priority=36, near=3, reach=24,
     cooldown=180, reverb=0.14)
def effort(rng):
    for take, r in (("1yell13", 0.93), ("1yell16", 0.95), ("1yell9", 0.9), ("3grunt1", 0.88),
                    ("3grunt4", 0.9), ("1yell15", 0.94), ("yell7", 0.95)):
        yield fade(voice(take, r)[: n(0.55)], 0, 0.1)


@cue("death", lufs=-17, gain=-2, level=1.5, pitch=0.05, voices=5, priority=74, near=4.5, reach=60,
     cooldown=60, reverb=0.28, duck=3)
def death(rng):
    grunts = "death pain grunts"
    cries = [voice("3yell2", 0.93), voice("3yell11", 0.92), voice("yell2", 0.94),
             voice("3yell14", 0.93), voice(grunts, 0.95, pack="death", span=(35.98, 37.2)),
             voice(grunts, 0.96, pack="death", span=(29.86, 30.3)), voice("yell8", 0.92)]
    falls = [6.84, 10.22, 4.30, 6.84, 10.22, 4.30, 10.22]
    for k, (cry, fall) in enumerate(zip(cries, falls)):
        cry = fade(cry[: n(1.25)], 0, 0.2)
        late = max(0.3, min(0.75, len(cry) / SR * 0.62))
        body = hit(DIRTFALL, fall - 0.05, 0.75, low=45, r=0.3)
        drop = sword("Axe Norse Sword Haft on Blade", 1.0, 0.3, low=600)
        yield mix((cry, 0, 0), (body, -3, late), (thump(rng, 80, 40, 0.3, 0.24), -5, late + 0.05),
                  (mail(rng, 0.6, 330, 0.16, t60=0.045), -12, late + 0.03),
                  (drop, -17 - 2 * (k % 3), late + 0.3))


@cue("warcry", lufs=-16, gain=-3, level=1.5, pitch=0.05, voices=3, priority=66, near=6, reach=90,
     cooldown=350, reverb=0.42)
def warcry(rng):
    # One man leads; two more, further off and a little late, make it a line of men.
    for lead, b, c in (("3yell6", "yell10", "3yell9"), ("yell11", "3yell1", "yell5"),
                       ("3yell1", "yell5", "2yell11"), ("yell10", "3yell9", "3yell6"),
                       ("yell5", "yell11", "3yell10")):
        x = mix((voice(lead, 0.95), 0, 0), (lp(voice(b, 0.89), 3000), -9, 0.09),
                (lp(voice(c, 0.92), 2400), -11, 0.17))
        yield outdoors(fade(x[: n(2.1)], 0, 0.3), rng, 0.14, 0.8, 2600)


# ------------------------------------------------------------------------- feet and horses


@cue("step", lufs=-26, gain=-15, level=2.5, pitch=0.1, voices=8, priority=14, near=2.2, reach=18,
     cooldown=45, reverb=0.05)
def step(rng):
    for k, sand in enumerate(("SandL1", "SandR1", "SandL2", "SandR2", "SandL3", "SandR3", "SandL1", "SandR3")):
        r = 0.9 + 0.03 * (k % 4) - (0.08 if k > 5 else 0)
        grit = fade(hp(trim(wav(f"sand:Fantozzi-{sand}.flac"), 24), 120), 0.001, 0.1)
        boot = fade(lp(wav(f"armorsteps:step_lth{(1, 2, 33, 4)[k % 4]}.ogg"), 1800), 0.001, 0.08)
        yield mix((rate(grit, r)[: n(0.34)], 0, 0), (rate(boot, r), -3, 0),
                  (thump(rng, 90, 55, 0.09, 0.07), -9, 0.002),
                  (mail(rng, 0.26, 34, 0.08, t60=0.03), -18, 0.02))


@cue("step-heavy", lufs=-23, gain=-11, level=2.5, pitch=0.09, voices=6, priority=18, near=2.6,
     reach=24, cooldown=45, reverb=0.07)
def step_heavy(rng):
    for k, sand in enumerate(("SandR1", "SandL1", "SandR3", "SandL2", "SandL3")):
        grit = fade(hp(trim(wav(f"sand:Fantozzi-{sand}.flac"), 24), 90), 0.001, 0.1)
        plate = wav(("armorsteps:step_metal (3).ogg", "armorsteps:step_metal (4).ogg", "armorsteps:step_metal.ogg")[k % 3])
        yield mix((rate(grit, 0.82), 0, 0), (fade(hp(plate, 200), 0.001, 0.08), -8, 0.004),
                  (thump(rng, 82, 44, 0.16, 0.12), -3, 0.001),
                  (mail(rng, 0.34, 110, 0.09, t60=0.035), -12, 0.015))


@cue("hoof", lufs=-20, gain=-9, level=2.5, pitch=0.1, voices=9, priority=26, near=3.5, reach=50,
     cooldown=35, reverb=0.12)
def hoof(rng):
    ground = "usc:Red_Library_Animals_Horses_1/R13-09-Horse on Ground.flac"
    dirt = "usc:Red_Library_Animals_Horses_1/R13-11-Horse on Sand or Dirt.flac"
    for ref, at in ((ground, 11.52), (dirt, 48.58), (ground, 13.66), (dirt, 16.65), (ground, 7.59),
                    (dirt, 34.01), (ground, 18.79)):
        yield mix((hit(ref, at, 0.2, low=60, r=0.1), 0, 0), (thump(rng, 100, 52, 0.15, 0.11), -6, 0),
                  (fade(bp(noise(rng, 0.16), 900, 6500) * decay(0.16, 0.12), 0.002, 0.05), -13, 0.006))


@cue("horse", lufs=-18, gain=-6, level=1.5, pitch=0.05, voices=2, priority=44, near=5, reach=60,
     cooldown=900, reverb=0.26)
def horse(rng):
    tape, red = "usc:GOLD_TAPE_38_Horses/", "usc:Red_Library_Animals_Horses_1/"
    for ref, a, b in ((tape + "G38-12-Horse Whinnies.flac", 14.86, 16.95),
                      (tape + "G38-15-Perfect Horse Whinny.flac", 10.7, 12.6),
                      (tape + "G38-16-Four Horse Snorts.flac", 6.12, 7.1),
                      (red + "R13-04-Horse Snort.flac", 5.6, 6.6),
                      (tape + "G38-17-Many Horse Whinnies.flac", 7.92, 9.6),
                      (tape + "G38-12-Horse Whinnies.flac", 3.48, 5.05)):
        yield hit(ref, a, b - a, low=120, r=0.2)


# --------------------------------------------------------------------- weapons and engines


@cue("draw-weapon", lufs=-20, gain=-8, level=1.5, pitch=0.05, voices=3, priority=40, near=2.5,
     reach=20, reverb=0.12)
def draw_weapon(rng):
    film = "usc:Red_Library_Weapons_Swords/R26-25-Drawing Swords From Sheaths.flac"
    for at, name, t in ((20.3, "Sabre Draw Fast.wav", 11.72), (28.47, "Sabre Draw Fast.wav", 2.9),
                        (12.6, "Sabre Draw Fast.wav", 1.89)):
        slide = hit(film, at, 0.72, low=400, r=0.35)
        yield mix((slide, 0, 0), (hit("textures:" + name, t - 0.1, 0.5, low=300, gate=False), -4, 0.02),
                  (blade(rng, 520, 0.8, 0.5), -17, 0.3))


@cue("stone-impact", lufs=-13, most=12, gain=3, level=1, pitch=0.05, voices=3, priority=86, near=9,
     reach=160, reverb=0.5, duck=9)
def stone_impact(rng):
    for a, b, c in (("bfh1_rock_breaking_01.ogg", "bfh1_rock_falling_01.ogg", "stones_03.ogg"),
                    ("bfh1_rock_breaking_03.ogg", "bfh1_rock_falling_03.ogg", "stones_01.ogg"),
                    ("bfh1_rock_falling_02.ogg", "bfh1_rock_falling_09.ogg", "stones_02.ogg")):
        crack = rate(trim(wav("breaking:" + a)), 0.62)
        rubble = rate(wav("breaking:" + b), 0.7)
        pebbles = rate(wav("rpg:" + c), 0.8)
        blast = lp(noise(rng, 0.9), 700) * decay(0.9, 0.5)
        crack = saturate(crack, 9)
        x = mix((fade(crack, 0.0005, 0.2), 2, 0), (thump(rng, 95, 34, 0.8, 0.6, 0.5), -3, 0),
                (fade(blast, 0.001, 0.2), -5, 0.002), (hit(DIRTFALL, 6.8, 0.6, low=30, rate_=0.6), -4, 0),
                (fade(hp(rubble, 120), 0.02, 0.3), -4, 0.18), (fade(hp(pebbles, 200), 0.05, 0.4), -9, 0.45))
        yield outdoors(saturate(x, 5), rng, 0.2, 1.1, 1800)


# ------------------------------------------------------------------- horns, drums and stings


COW = ((0.2, 3.5, 499.6), (7.5, 8.95, 489.7), (9.1, 10.3, 484.2))


def blow(hz, note_=0, length=None):
    """A note of the cow horn, slowed down until it sounds at `hz`: a longer, deeper horn."""
    a, b, own = COW[note_]
    x = hit(COWHORN, a, b - a, low=90, rate_=1.0, r=0.2)
    x = rate(x, hz / own)
    # Blown hard: the edge that the slowing-down took off comes back as overtones.
    x = 0.55 * x / np.abs(x).max() + 0.45 * hp(saturate(x, 11), 500)
    if length and len(x) > n(length):
        x = fade(x[: n(length)], 0, 0.22)
    return fade(x, 0.02, 0.1)


def horns(rng, hz, note_=0, length=None, men=3):
    """A few hornmen, never quite together or in tune, left to right, and one big horn an
    octave below in the middle."""
    low = lp(blow(hz / 2, 0, length or (COW[note_][1] - COW[note_][0]) * COW[note_][2] / hz), 1500)
    out = np.stack([low, low], 1) / np.abs(low).max() * db(-5)
    for k in range(men):
        x = blow(hz * (1 + 0.005 * (k - (men - 1) / 2) + 0.0015 * rng.standard_normal()), note_, length)
        x = np.pad(x / np.abs(x).max(), (n(0.028 * k + 0.01 * rng.random()), 0))
        pan = (k / max(1, men - 1)) * 0.6 + 0.2
        out = add(out, np.stack([x * np.cos(pan * np.pi / 2), x * np.sin(pan * np.pi / 2)], 1) * db(-3))
    return out / np.abs(out).max()


def add(a, b, late=0.0):
    k = n(late)
    out = np.zeros((max(len(a), len(b) + k), 2))
    out[: len(a)] += a
    out[k:k + len(b)] += b if b.ndim > 1 else b[:, None]
    return out


def valley(x, rng, wet=0.35, t60=2.2, bright=2400):
    """Stereo reverb for the stings: a wide, dark hillside."""
    y = np.zeros((len(x) + n(t60) - 1, 2))
    for c in range(2):
        ir = lp(noise(rng, t60), bright) * decay(t60, t60)
        ir[: n(0.03)] = 0
        # Lows stay in the dry middle: echoing them apart would only cancel on small speakers.
        ir = hp(ir, 170)
        ir /= np.sqrt((ir ** 2).sum())
        y[:, c] = signal.fftconvolve(x[:, c], ir)
    y *= wet
    y[: len(x)] += x
    return y


def drum_hit(rng, f0=78, length=1.1, hard=1.0):
    """A big rope drum: membrane modes over a real knock on a hollow wooden body."""
    skin = modes(rng, f0 * np.array([1, 1.59, 2.14, 2.30, 2.65, 2.92, 3.6]),
                 [0.9, 0.6, 0.42, 0.4, 0.3, 0.26, 0.2], [1, 0.55, 0.4, 0.3, 0.25, 0.2, 0.12], length)
    knock = hit("usc:Red_Library_Impacts/R28-55-Thumps on Large Hollow Wooden Surface.flac", 14.96, 0.5, low=50)
    stick = bp(noise(rng, 0.05), 600, 3200) * decay(0.05, 0.03)
    # Driven a little: the overtones are what a laptop speaker can play of it.
    return saturate(mix((fade(skin, 0.0015, 0.2), 0, 0), (thump(rng, f0 * 1.8, f0, 0.3, 0.25), -5, 0),
                        (knock, -3, 0), (stick, -13 + 4 * hard, 0)), 7)


A3, C4, D4, G4, A4, G3 = 220.0, 261.6, 293.7, 392.0, 440.0, 196.0


@cue("horn", lufs=-15, window=1.5, quality=4, gain=-4, level=0.5, pitch=0, voices=1, priority=90,
     cooldown=3000, dry=True, duck=8)
def horn(rng):
    yield valley(horns(rng, D4, 0, 3.8), rng)
    yield valley(add(horns(rng, A3, 1, 1.0), horns(rng, D4, 0, 3.0), 0.95), rng)


def cheer(at, length, ref="usc:Red_Library_Crowds_Men/R08-07-Men Cheering at Event.flac"):
    x = wav(ref, at, length)
    y = wav(ref, at + 7.3, length)
    w = np.interp(np.arange(len(x)) / SR, [0, 0.8, length * 0.55, length], [0, 1, 0.8, 0]) ** 1.5
    return wide(lp(hp(x, 150), 6000), lp(hp(y, 150), 6000), 0.6) * w[:, None] / np.abs(x).max()


@cue("victory", lufs=-15, window=1.5, quality=4, gain=-2, level=0, pitch=0, voices=1, priority=95,
     dry=True, duck=12)
def victory(rng):
    x = horns(rng, D4, 2, 0.62)
    x = add(x, horns(rng, G4, 2, 0.62), 0.6)
    x = add(x, horns(rng, A4, 0, 3.0, 4), 1.2)
    x = add(x, horns(rng, D4, 0, 3.0) * 0.8, 1.22)
    for at, h in ((0, 0.7), (0.6, 0.8), (1.2, 1.0), (1.8, 0.5), (2.0, 0.6), (2.2, 0.7), (2.4, 1.0)):
        x = add(x, drum_hit(rng, hard=h) * h * 0.75, at)
    x = valley(x, rng, 0.3)
    yield fade(add(x, cheer(10.5, 5.2) * 0.75, 1.1), 0, 0.8)


@cue("defeat", lufs=-16, window=1.5, quality=4, gain=-2, level=0, pitch=0, voices=1, priority=95,
     dry=True, duck=12)
def defeat(rng):
    x = horns(rng, D4, 1, 1.1) * 0.9
    x = add(x, horns(rng, C4, 1, 1.1) * 0.95, 1.1)
    x = add(x, lp(horns(rng, A3, 0, 3.6), 2600), 2.2)
    for at, h in ((0, 0.6), (1.1, 0.7), (2.2, 1.0), (3.7, 0.6)):
        x = add(x, drum_hit(rng, 60, 1.4, 0.3) * h * 0.8, at)
    yield fade(valley(x, rng, 0.45, 2.8, 1700), 0, 1.0)


@cue("captured", lufs=-17, window=0.8, quality=4, gain=-4, level=0, pitch=0, voices=1, priority=86,
     cooldown=600, dry=True, duck=6)
def captured(rng):
    x = add(horns(rng, D4, 2, 0.34, 2) * 0.85, horns(rng, A4, 2, 1.1, 2), 0.3)
    x = add(add(x, drum_hit(rng) * 0.5), drum_hit(rng) * 0.7, 0.3)
    yield fade(valley(x, rng, 0.26, 1.3), 0, 0.4)


@cue("lost", lufs=-18, window=0.8, quality=4, gain=-4, level=0, pitch=0, voices=1, priority=86,
     cooldown=600, dry=True, duck=6)
def lost(rng):
    x = add(horns(rng, C4, 1, 0.45, 2) * 0.9, lp(horns(rng, G3, 1, 1.4, 2), 2600), 0.42)
    x = add(add(x, drum_hit(rng, 64) * 0.5), drum_hit(rng, 60) * 0.7, 0.42)
    yield fade(valley(x, rng, 0.3, 1.5, 1800), 0, 0.4)


@cue("click", lufs=-26, gain=-11, level=0.5, pitch=0.03, voices=2, priority=92, cooldown=30, dry=True)
def click(rng):
    for name in ("wood_hit_05.ogg", "wood_hit_07.ogg"):
        knock = fade(hp(trim(wav("metalwood:" + name)), 180)[: n(0.07)], 0.0005, 0.04)
        latch = fade(hp(trim(wav("textures:Crossbow Set Nut Against Sear.wav", 0.9, 0.2)), 800)[: n(0.05)], 0.0005, 0.03)
        yield mix((knock, 0, 0), (latch, -10, 0.001))


# ----------------------------------------------------------------------------- the ambience


def loop(name, lufs, **mix_):
    return cue(name, lufs=lufs, most=6, window=3.0, quality=3, lead=None, level=0, pitch=0, voices=1,
               priority=10, dry=True, **mix_)


@loop("ambience-day", -26, bed="day", gain=-6)
def ambience_day(rng):
    dunes = "usc:SSE_Library_WIND/GUST/WIND_Gusty desert wind_CS_USC.flac"
    light = "usc:GOLD_TAPE_55_56_Weather-Wind/G56-31-Light Outdoor Wind.flac"
    k = 34
    mid = tile(dunes, [(0.8, 20.6)], k, rng, 8, 2.0, 4200, 60)
    side = tile(dunes, [(0.8, 20.6)], k, rng, 8, 2.0, 4200, 90)
    air = tile(light, [(8, 26)], k, rng, 7, 2.0, 7000, 200)
    # Slow gusts, and grains of sand carried past: sparse, high and quiet.
    t = np.arange(len(mid)) / SR
    gust = 0.7 + 0.3 * np.sin(2 * np.pi * t / 17 + 1) * np.sin(2 * np.pi * t / 6.8)
    grain = hp(noise(rng, k), 5000)[: len(t)] * np.maximum(0, gust - 0.75) * 0.22
    yield looped(wide(mid * gust + 0.4 * air + grain, side * gust, 0.6), 2.0)


@loop("ambience-night", -30, bed="night", gain=-7)
def ambience_night(rng):
    near = "usc:GOLD_TAPE_16_17_18_Ambience/G16-07-Crickets Near and Far.flac"
    dunes = "usc:SSE_Library_WIND/GUST/WIND_Gusty desert wind_CS_USC.flac"
    k = 34
    mid = tile(near, [(20, 80)], k, rng, 9, 2.0, 9000, 500)
    side = tile(near, [(85, 150)], k, rng, 9, 2.0, 9000, 500)
    air = tile(dunes, [(0.8, 20.6)], k, rng, 8, 2.0, 900, 60)
    air2 = tile(dunes, [(0.8, 20.6)], k, rng, 8, 2.0, 900, 60)
    yield looped(wide(mid * 0.7 + 0.6 * air, side * 0.7 + 0.6 * air2, 0.6), 2.0)


@loop("battle-bed", -23, bed="battle", gain=-8)
def battle_bed(rng):
    base = "usc:SSE_Library_CROWDS/BATTLE/CRWDBatl"
    out_, in_ = (base + "-SWORDS_Large crowd fighting outdoors with swords_CS_USC.flac",
                 base + "-SWORDS_Large crowd fighting indoors with swords_CS_USC.flac")
    men = base + "_Group of men yelling with sword fight clicking_CS_USC.flac"
    riot = "usc:SSE_Library_CROWDS/ANGRY/CRWDAngr_Angry crowd yells_CS_USC.flac"
    k = 40
    def far(ref, spans, high):
        x = tile(ref, spans, k + 1, rng, 6, 1.5, high, 120)
        # A furlong of open ground: the direct sound sinks into its own echo, words with it.
        wet = signal.fftconvolve(x, lp(noise(rng, 1.4), 1800) * decay(1.4, 1.3))[: len(x)]
        return 0.45 * x + 0.75 * wet / np.sqrt((wet ** 2).mean())
    mid = far(out_, [(1.5, 16)], 3400) + 0.7 * far(men, [(0.5, 23.5)], 3000) + 0.5 * far(riot, [(12, 40)], 1700)
    side = far(in_, [(0.8, 22)], 3000) + 0.6 * far(riot, [(12, 40)], 1700)
    low = lp(noise(rng, k + 1), 95) * 1.6  # many feet, more felt than heard
    low = hp(low, 35) * (1 + 0.5 * np.sin(2 * np.pi * np.arange(n(k + 1)) / SR / 5.7))
    x = wide(mid + 4 * low[: len(mid)], side, 0.6)
    yield looped(x[n(1):], 2.0)


@loop("sea", -24, bed="sea", gain=-7)
def sea(rng):
    surf = "usc:GOLD_TAPE_53_54_Water/G53-02-Light to Medium Surf.flac"
    slow = "usc:GOLD_TAPE_53_54_Water/G54-07-Slow Waves.flac"
    k = 36
    x = hp(wav(surf, 12, k), 60)
    y = hp(wav(surf, 60.5, k), 90)
    z = tile(slow, [(5, 28)], k, rng, 9, 2.5, 3500, 60)
    scale = lambda q: q / np.sqrt((q ** 2).mean())
    yield looped(wide(lp(scale(x), 8000) + 0.35 * z, lp(scale(y), 8000), 0.5), 2.5)


@cue("drum", lufs=-20, window=3.0, quality=4, lead=None, bed="drums", gain=-9, level=0, pitch=0,
     voices=1, priority=10, dry=True)
def drum(rng):
    beat = 60 / 78
    bars = 4
    size = n(beat * 4 * bars)
    x = np.zeros((size + n(3), 2))
    for bar in range(bars):
        for at, h, f in ((0, 1, 70), (1.5, 0.55, 88), (2, 0.85, 70), (3, 0.6, 80), (3.5, 0.45, 88)):
            if bar == 3 and at == 3:
                continue
            late = (bar * 4 + at) * beat + 0.006 * rng.standard_normal() + 0.01
            d = drum_hit(rng, f, 1.1, h) * h
            pan = 0.42 if f == 70 else 0.62
            x = add(x, np.stack([d * np.cos(pan * np.pi / 2), d * np.sin(pan * np.pi / 2)], 1), late)
    x = lp(valley(x, rng, 0.4, 1.6, 1500), 2600)
    # The tail of the last bar rings into the first: sample-exact loop.
    y = x[:size].copy()
    rest = x[size:2 * size]
    y[: len(rest)] += rest
    yield y


# --------------------------------------------------------------------------------- output


def near_onset(x, at, reach=0.45, rise=-24):
    """The sharpest rise within `reach` seconds after `at` (which may be a little early)."""
    a = max(0, n(at - 0.06))
    y = x[a:a + n(reach)]
    e = env(y, 1.5)
    k = int(e.argmax())
    head = np.flatnonzero(e[: k + 1] < e[k] * db(rise))
    return (a + (int(head[-1]) if len(head) else 0)) / SR


def finish(name, recipe):
    """Trims, levels and writes the variants. All of a cue come out equally loud: if one
    cannot reach the target without crushing its peak, the whole cue steps back."""
    rng = np.random.default_rng(zlib.crc32(name.encode()))
    sources.cue = name
    clips = []
    for x in recipe["make"](rng):
        if recipe["lead"] is not None:
            x = trim(x, 30, recipe["lead"])
            e = env(x, 10)
            last = np.flatnonzero(e > e.max() * db(-54))[-1]
            x = fade(x[: last + n(0.02)], 0.0004, min(0.06, len(x) / SR * 0.2))
        clips.append(x)
    room = min(-1.9 - 20 * np.log10(np.abs(x).max()) + loudness(x, recipe["window"]) for x in clips)
    target = min(recipe["lufs"], room + recipe["most"])
    for old in OUT.glob(f"{name}*.ogg"):
        if re.fullmatch(rf"{name}(-\d+)?\.ogg", old.name):
            old.unlink()
    files = []
    for k, x in enumerate(clips, 1):
        file = f"{name}-{k}.ogg" if len(clips) > 1 else f"{name}.ogg"
        x = master(x, target, -1.9, recipe["window"], 30)
        # Vorbis redraws the wave a little: check the peak that will really be played.
        for _ in range(4):
            encode(OUT / file, x, recipe["quality"])
            over = 20 * np.log10(np.abs(decode(OUT / file, x.ndim)).max()) + 1.1
            if over <= 0:
                break
            x = x * db(-over - 0.1)
        files.append(file)
    print(f"{name:16} {len(files)} clips at {target:.1f} LUFS")
    return files


def main():
    only = set(sys.argv[1:])
    unknown = only - set(RECIPES)
    if unknown:
        raise SystemExit("no such cue: " + ", ".join(sorted(unknown)))
    OUT.mkdir(parents=True, exist_ok=True)
    path = OUT / "manifest.json"
    cues = json.loads(path.read_text())["cues"] if only and path.exists() else {}
    for name, recipe in RECIPES.items():
        if only and name not in only:
            continue
        cues[name] = {"clips": finish(name, recipe), **recipe["mix"]}
    manifest = {"mix": MIX, "cues": {k: cues[k] for k in RECIPES if k in cues}}
    lines = ",\n".join(f"    {json.dumps(k)}: {json.dumps(v)}" for k, v in manifest["cues"].items())
    path.write_text('{\n  "mix": ' + json.dumps(MIX) + ',\n  "cues": {\n' + lines + "\n  }\n}\n")
    if not only:
        (OUT / "CREDITS.md").write_text((Path(__file__).parent / "credits-head.md").read_text() + sources.credits())


MIX = {"voices": 44, "hrtf": 8, "hrtfReach": 14, "soundSpeed": 343, "reverb": 0.34, "air": 420}

if __name__ == "__main__":
    main()
