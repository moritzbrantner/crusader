"""Who wears what. Each function dresses one class and returns its pieces."""

import numpy as np

import drape
import dress as d
from dress import (BLACK, BRASS, BROWN, DARK_BROWN, DARK_IRON, GOLD, IRON, LINEN, TAN, Tailor)
from kit import TAU, ease, merge, srgb

# Legs end here under a coat: closer to the belt they would only come through it.
THIGH = 0.83
COAT = (0.30, 1.55)  # the heights the upper part of a livery image spans, metres
RED = srgb(0x9C2A22)
MADDER = srgb(0x8A3A2E)
TEAL = srgb(0x23625A)
DEEP_TEAL = srgb(0x174F4C)
OCHRE = srgb(0xC29A55)
OLIVE = np.array([0.72, 0.58, 0.47])
UNDYED = srgb(0xD9CCAE)
INDIGO = srgb(0x35456B)
BUFF = srgb(0xB79A6C)


def livery_uv(p):
    """Round the body, front in the middle, over the upper part of the image."""
    p.mat = "livery"

    def fn(x):
        u = np.arctan2(x[:, 0], -x[:, 2]) / TAU + 0.5
        return np.c_[u, 0.4 + 0.6 * (x[:, 1] - COAT[0]) / (COAT[1] - COAT[0])]

    fn.turn = 1.0
    return p.project_uv(fn)


def held(body, joint, pieces, offset=(0, 0, 0)):
    for p in pieces:
        name = getattr(p, "joint", None) or joint
        p.v = p.v + body.rest[body.index["bow" if name.startswith("limb") else name]] + offset
        p.rigid(body, name)
        p.held = True
    return pieces


def string(body, tip, rest):
    """A bowstring in two halves from the limb tips to the fingers' joint."""
    from kit import tube

    at = body.rest[body.index["bow"]]
    out = []
    for s, joint in ((1, "limb.u"), (-1, "limb.l")):
        end = tip * ((1, s, 1) if tip[1] > 0.1 else (s, 1, 1))
        p = tube([end, rest], 0.0016, 4, caps=False, mat="cloth", color=LINEN)
        p.v += at
        w = np.zeros((len(p.v), len(body.names)))
        far = np.linalg.norm(p.v - at - rest, axis=1) > np.linalg.norm(end - rest) / 2
        w[far, body.index[joint]] = 1
        w[~far, body.index["string"]] = 1
        p.w, p.held = w, True
        out.append(p)
    return out


def coat(t, name, hem, flare, folds=0.02, split=(0, 180), sleeve=0.12, seed=1, livery=True, mat="cloth",
         color=(1, 1, 1), waist=1.03, thick=0.0, n=88, over=0.012, cloth="wool", room=0.045, rows=22, cuff=0.012, fall=None):
    """A coat: body to the waist and a skirt from under the belt, both as they fall."""
    top = t.garment(name + ".top", mat, color, room, sleeve, waist - 0.04, over, cloth, cuff=cuff)
    # Belts and sashes go round the waist, not round sleeves that hang beside it.
    t.wear(top.where(lambda c: abs(c[0]) < 0.2))
    low = t.skirt(waist + 0.012, hem, over + 0.012, flare, folds, seed=seed, split=split, mat=mat, color=color, n=n, rows=rows,
                  fall=(fall or name) + ".skirt", over=over, cloth=cloth)
    if livery:
        for p in (top, low):
            livery_uv(p)
    if thick:
        top = d.thicken(top, thick)
        low = d.thicken(low, thick)
    return [top, low]


def armed(t, high=THIGH):
    """Mail from the wrists to the feet, for men who can afford it."""
    sleeves = t.cut(lambda c, arm: arm > 0.12 and t.along_arm(c)[0] < 1.97, 0.0095, 3, "mail", cuff=1.97)
    legs = t.legs("mail", 0.007, low=0.05, high=high)
    shoes = t.boots(0.1, DARK_BROWN, 0.012)
    return [sleeves, legs, shoes, t.hands("leather", DARK_BROWN * 1.2, 0.0035)]


def spurs(t):
    out = []
    for s in "rl":
        a = t.b.landmarks[f"{s}-ankle"]
        p = d.flat_uv(d.tube([a + (0.036, -0.012, 0.0), a + (0.03, -0.016, 0.055), a + (0, -0.018, 0.072), a + (-0.03, -0.016, 0.055), a + (-0.036, -0.012, 0.0)], 0.004, 6, mat="steel", color=BRASS))
        q = d.flat_uv(d.tube([a + (0, -0.018, 0.07), a + (0, -0.02, 0.105)], [0.0045, 0.001], 6, mat="steel", color=BRASS))
        m = merge(p, q)
        m.w = np.tile(t.bone(f"foot.{s}"), (len(m.v), 1))
        out.append(m)
    return out


def knight(b):
    t = Tailor(b)
    out = armed(t)
    out += coat(t, "knight", 0.4, 0.2, seed=3)
    out += t.belt(1.035) + t.scabbard(0.8) + spurs(t)
    out += [t.mantle()] + t.hood(0.011, low=-57, face=(38, 1.55, 1.70))
    out += t.rigid(*d.great_helm())
    out += held(b, "weapon", d.arming_sword(trim=BRASS)) + held(b, "shield", d.kite_shield(), (0, 0, -0.075))
    return out


def templar(b):
    t = Tailor(b)
    out = armed(t)
    out += coat(t, "templar", 0.42, 0.2, seed=8)
    out += t.belt(1.035, color=BROWN) + t.scabbard(0.8) + spurs(t)
    out += [t.mantle()] + t.hood(0.011, low=-57, face=(38, 1.55, 1.70))
    out += t.rigid(*d.great_helm(trim=IRON, color=srgb(0xC9CBCD)))
    out += [mantle(t)]
    out += held(b, "weapon", d.spear(3.0, -0.62, srgb(0xB68C58), pennon=srgb(0xF2ECDC))) + held(b, "shield", d.kite_shield(), (0, 0, -0.075))
    return out


def mantle(t, color=(1, 1, 1)):
    """A cloak from the shoulders to the calves, fallen down the back, on the three chains behind."""
    b = t.b
    n, rows = 44, 40
    out = []
    for i in range(rows + 1):
        s = i / rows
        y = 1.53 - 1.13 * s
        half = np.radians(88 - 20 * ease(s * 3) + 8 * s)
        a = np.linspace(-half, half, n)
        r = []
        for q in a:
            hit = t.dressed.ray((0, max(min(y, 1.44), 0.95), 0.02), np.array([np.sin(q), 0, np.cos(q)]), 0.6) or 0.1
            r.append(min(hit, 0.26) + 0.075)
        r = np.array(r)
        for _ in range(12):
            r = np.maximum(r, np.r_[r[0], (r[:-2] + r[2:]) / 2, r[-1]])
        r += 0.16 * s + 0.02 * ease(s * 1.7) * np.sin(a * 11 + 0.6 * np.sin(a * 3)) * (0.5 + s)
        out.append(np.c_[np.sin(a) * r, np.full(n, y), 0.02 + np.cos(a) * r])
    p = d.orient_out(d.grid(out, closed=False, mat="livery", color=color), np.array([0, 0.9, 0.0]))
    for k, f in enumerate(p.f):
        x = p.v[f]
        u = 0.45 + 0.55 * np.clip((x[:, 0] + 0.45) / 0.9, 0, 1)
        p.uv[k] = np.c_[u, 0.02 + 0.36 * np.clip((x[:, 1] - 0.35) / 1.15, 0, 1)]
    t.hang("templar.cloak", p, 0.052, {"collar": 0.135}, gap=0.012)
    w = np.zeros((len(p.v), len(b.names)))
    down = ease((1.42 - p.v[:, 1]) / 0.2)
    for i, x in enumerate(p.v):
        lat = np.clip((x[0] + 0.17) / 0.17, 0, 2)
        c = {"l": max(0, 1 - lat), "c": 1 - abs(lat - 1), "r": max(0, lat - 1)}
        g = np.clip((1.17 - x[1]) / 0.38, 0, 2)
        lv = [max(0, 1 - g), 1 - abs(g - 1), max(0, g - 1)]
        for s, cs in c.items():
            for k in range(3):
                w[i, b.index[f"cape{k + 1}.{s}"]] += cs * lv[k] * down[i]
        w[i, b.index["chest"]] += 1 - down[i]
    p.w = w
    p.sharp = 180
    return p


def hospitaller(b):
    t = Tailor(b)
    out = armed(t)
    out += coat(t, "hospitaller", 0.36, 0.22, seed=5)
    out += t.belt(1.035, color=TAN)
    out += [t.mantle()] + t.hood(0.011, low=-57, face=(46, 1.533, 1.70))
    out += t.face(1.5) + [t.beard(srgb(0x4A3524), 0.022)]
    out += t.rigid(*d.nasal_helm(trim=srgb(0xC9C4B8)))
    out += held(b, "weapon", d.great_sword())
    return out


def sergeant(b):
    t = Tailor(b)
    sleeves = t.cut(lambda c, arm: arm > 0.35 and t.along_arm(c)[0] < 1.95, 0.011, 4, "quilt", MADDER * 1.1)
    out = [sleeves, t.legs("cloth", 0.008, BUFF, smooth=3, high=THIGH), t.boots(0.3, BROWN)]
    skirt = dict(split=(0, 180), rows=14, n=72)
    quilt = t.skirt(1.03, 0.55, 0.02, 0.1, 0.01, seed=4, mat="quilt", color=MADDER * 1.1, fall="sergeant.quilt", over=0.008, cloth="quilt", **skirt)
    out += [t.beneath(quilt, 0.62, 0.02, slits=(0, 180))]
    mail = t.garment("sergeant.mail", "mail", ease_=0.036, sleeve=0.92, low=0.99, over=0.012, cloth="mail")
    t.wear(mail)
    hauberk = t.skirt(1.045, 0.62, 0.028, 0.1, 0.012, seed=2, mat="mail", fall="sergeant.hauberk", over=0.016, cloth="mail", **skirt)
    out += [mail, t.beneath(hauberk, 0.7, 0.02, slits=(90, 270))]
    tabard = coat(t, "sergeant", 0.7, 0.12, 0.01, room=0.055, sleeve=0.05, seed=6, split=(90, 270), n=80, rows=14, over=0.024)
    out += tabard + t.belt(1.035, color=BROWN)
    out += [t.hands("leather", BROWN, 0.003), t.mantle(over=0.042, name="mantle.wide")] + t.hood(0.01, low=-57, face=(50, 1.528, 1.705), mat="mail")
    out += t.face(1.49) + [t.beard(srgb(0x6A4526), 0.012)]
    out += t.rigid(*d.kettle_hat(srgb(0xC4C3BF)))
    out += held(b, "weapon", d.spear()) + held(b, "shield", d.kite_shield(), (0, 0, -0.075))
    return out


def crossbowman(b):
    t = Tailor(b)
    out = [t.legs("cloth", 0.008, srgb(0x6B5B45), smooth=3, high=THIGH), t.boots(0.26, BROWN)]
    out += coat(t, "crossbowman", 0.63, 0.12, 0.012, seed=2, split=(0,), mat="quilt", color=UNDYED, livery=False, sleeve=1.93, rows=14, n=80,
                over=0.012, cloth="quilt", cuff=0.02)
    out += t.belt(1.03, color=BROWN)
    out += [t.hands("skin")]
    out += [t.mantle("cloth", RED, cloth="wool")] + t.hood(0.013, low=-57, face=(52, 1.52, 1.705), mat="cloth", color=RED, smooth=5)
    out += t.face(1.47) + [t.beard(srgb(0x3B2A1C), 0.006)]
    out += t.rigid(*d.kettle_hat(srgb(0xA9A7A2)))
    out += d.quiver(t, bolts=True, color=TAN)
    out += held(b, "weapon", d.falchion()) + held(b, "bow", d.crossbow()) + string(b, d.CROSSBOW_TIP, np.array([0, 0.012, -0.33]))
    out += held(b, "arrow", d.arrow(0.32, srgb(0xB49A6A), bolt=True))
    return out


def lamellar(t, sleeves=True, color=(1, 1, 1), low=0.68, trim=srgb(0x5A2A1C)):
    """A cuirass of laced plates over the coat, open skirts, and flaps on the shoulders."""
    body = t.shirt("lamellar", 0.031, color, sleeve=0.02, low=0.99, smooth=10, collar=1.43)
    t.wear(body)
    skirt = t.skirt(1.05, low, 0.008, 0.07, 0.006, seed=9, split=(0, 90, 180, 270), mat="lamellar", color=color, rows=7, n=60)
    for q in t.worn:
        if q.v[:, 1].max() < 1.1 and not drape.STAGE:
            d.Surface(q.v, q.f, q.w).clear(skirt, 0.006)
    out = [d.thicken(body, 0.005), d.thicken(skirt, 0.005)]
    if sleeves:
        flaps = t.cut(lambda c, arm: arm > 0.35 and t.along_arm(c)[0] < 0.8 and t.along_arm(c)[0] > -0.4, 0.03, 8, "lamellar", color)
        out.append(d.thicken(flaps, 0.005))
    return out


def mamluk(b):
    t = Tailor(b)
    out = [t.legs("cloth", 0.011, UNDYED, smooth=6, low=0.28, high=THIGH), t.boots(0.37, srgb(0x8A5A30))]
    robe, tails = coat(t, "mamluk", 0.42, 0.22, seed=11, color=TEAL, livery=False, sleeve=1.9, over=0.006, room=0.036)
    # Under the plates only its sleeves and tails are to be seen.
    t.under = t.dressed
    out += [robe.where(lambda c: abs(c[0]) > 0.2), t.beneath(tails, 0.68, slits=(0, 180))]
    out += lamellar(t)
    out += t.belt(1.04, color=srgb(0x6A3A22), buckle=GOLD) + t.scabbard(0.78, srgb(0x3A2420), GOLD, curve=0.09)
    out += [t.hands("leather", TAN, 0.003)]
    out += t.face(1.5, OLIVE) + [t.beard(srgb(0x17110D), 0.018)]
    out += t.rigid(*d.spired_helm(plume=srgb(0xD8CDB4))) + d.veil(t)
    out += held(b, "weapon", d.sabre()) + held(b, "shield", d.round_shield(), (0, 0, -0.1))
    return out


def ghulam(b):
    t = Tailor(b)
    out = [t.legs("cloth", 0.011, srgb(0x7A2F28), smooth=6, low=0.28, high=THIGH), t.boots(0.38, DARK_BROWN)]
    sleeves = t.cut(lambda c, arm: arm > 0.35 and t.along_arm(c)[0] < 1.5, 0.017, 4, "mail")
    under = t.cut(lambda c, arm: arm > 0.35 and 1.2 < t.along_arm(c)[0] < 1.95, 0.0085, 3, "cloth", DEEP_TEAL)
    out += [sleeves, under]
    base = t.shirt("cloth", 0.018, DEEP_TEAL, sleeve=0.1, low=0.98)
    t.wear(base)
    tails = t.skirt(1.045, 0.4, 0.02, 0.22, 0.02, seed=13, split=(0, 180), mat="cloth", color=DEEP_TEAL, n=88, rows=22, fall="ghulam.robe", over=0.008)
    mail = t.skirt(1.05, 0.58, 0.03, 0.12, 0.01, seed=14, split=(0, 180), mat="mail", rows=14, n=72, fall="ghulam.mail", over=0.018, cloth="mail")
    out += [t.beneath(tails, 0.58, 0.02), t.beneath(mail, 0.76, slits=(0, 180))]
    out += lamellar(t, color=srgb(0xF5D9A0), low=0.76)
    out += t.belt(1.04, color=BLACK * 6, buckle=GOLD)
    out += [t.hands("leather", DARK_BROWN * 1.3, 0.003)]
    out += t.face(1.5, OLIVE) + [t.beard(srgb(0x100C0A), 0.026)]
    out += t.rigid(*d.spired_helm(trim=GOLD, height=1.16)) + d.veil(t, face=(28, 1.555))
    out += held(b, "weapon", d.axe())
    return out


def spearman(b):
    t = Tailor(b)
    out = [t.legs("cloth", 0.012, srgb(0xB9A98A), smooth=6, low=0.2, high=THIGH), t.boots(0.24, BROWN)]
    out += coat(t, "spearman", 0.5, 0.17, 0.014, seed=21, split=(0,), mat="quilt", color=TEAL * 1.15, livery=False, sleeve=1.88, rows=16, n=80,
                over=0.012, cloth="quilt", cuff=0.02)
    out += sash(t, OCHRE)
    out += [t.hands("skin", OLIVE)]
    out += t.face(1.44, OLIVE) + []
    helm = d.spired_helm(trim=srgb(0xC9A24E), color=srgb(0xC0BFBB), height=0.92)
    wrap = d.turban(UNDYED, UNDYED, 0.75, seed=9)[0]
    wrap.v[:, 1] += 0.016
    out += t.rigid(helm[0], helm[1], wrap)
    out += d.veil(t, face=(50, 1.5), low=1.47)
    out += held(b, "weapon", d.spear(color=srgb(0xB08850))) + held(b, "shield", d.round_shield(0.33, srgb(0xB9B4AA)), (0, 0, -0.1))
    return out


def sash(t, color, y=1.03):
    """Cloth wound round the waist and hanging at the hip."""
    w = 0.55 * t.bone("pelvis") + 0.45 * t.bone("belly")
    out = []
    for i, dy in enumerate((-0.022, 0.0, 0.022)):
        loop = t.around(y + dy, 40, 0.012)
        loop[:, 1] += 0.007 * np.sin(np.arange(40) / 40 * TAU * 2 + i * 2)
        loop = np.r_[loop, loop[:1]]
        p = d.tube(loop, 0.0155, 7, flat=1.0, caps=False, mat="cloth", color=color, up=(0, 1, 0))
        d.cylinder_uv(p)
        p.w = np.tile(w, (len(p.v), 1))
        out.append(p)
    s = np.linspace(0, 1, 9)
    at = t.around(y, 40, 0.02)[4]
    rows = []
    for k in s:
        half = 0.022 + 0.03 * k
        x = np.linspace(-1, 1, 6)
        rows.append(np.c_[at[0] + 0.02 * k + x * half, np.full(6, y - 0.36 * k), at[2] - 0.045 * k - 0.007 * np.cos(x * 6)])
    tail = d.thicken(d.orient_out(d.grid(rows, closed=False, mat="cloth", color=color), np.zeros(3)), 0.003)
    t.skirt_weights(tail, top=y)
    d.flat_uv(tail)
    return [merge(*out), tail]


def archer(b, robe=srgb(0x2C6557), wrap=UNDYED, trousers=srgb(0xC9B48E), veiled=False, long=0.46):
    t = Tailor(b)
    out = [t.legs("cloth", 0.012, trousers, smooth=7, low=0.2, high=THIGH), t.boots(0.25, srgb(0x8A5E38))]
    out += coat(t, "archer", long, 0.24, seed=17, split=(0,), color=robe, livery=False, sleeve=1.82, over=0.008, cloth="linen", fall=f"archer-{round(long * 100)}")
    out += sash(t, MADDER * 1.2)
    bracer = t.cut(lambda c, arm: arm > 0.4 and c[0] < 0 and 1.25 < t.along_arm(c)[0] < 1.86, 0.02, 4, "leather", BROWN)
    sleeves = t.worn[0]
    if not drape.STAGE:
        d.Surface(sleeves.v, sleeves.f, sleeves.w).clear(bracer, 0.004)
    out += [bracer, t.hands("skin", OLIVE)]
    out += t.face(1.42, OLIVE)
    if veiled:
        out += d.veil(t, face=(58, 1.565), low=1.46, mat="cloth", color=wrap, gap=0.016)
    else:
        out += [t.beard(srgb(0x120D0A), 0.01)]
    out += t.rigid(*d.turban(wrap, robe * 0.8, 1.0, seed=6))
    out += d.quiver(t, color=srgb(0x7A4A2C))
    return t, out


def bowman(b):
    _, out = archer(b)
    return out + bow(b) + held(b, "weapon", d.dagger())


def bow(b):
    out = held(b, "bow", d.composite_bow()) + string(b, d.BOW_TIP, np.array([0, 0, d.BOW_TIP[2]]))
    return out + held(b, "arrow", d.arrow())


def horse_archer(b):
    t, out = archer(b, robe=srgb(0x2D5168), wrap=srgb(0xB5402F), trousers=srgb(0x8A7552), long=0.52)
    out += t.scabbard(0.78, srgb(0x3A2420), GOLD, curve=0.09)
    return out + bow(b) + held(b, "weapon", d.sabre())


def camel_archer(b):
    t, out = archer(b, robe=srgb(0xD8C49A), wrap=INDIGO, trousers=UNDYED, veiled=True, long=0.36)
    out += t.scabbard(0.78, srgb(0x3A2420), GOLD, curve=0.09)
    return out + bow(b) + held(b, "weapon", d.sabre())


CLASSES = {
    "Knight": knight,
    "Sergeant": sergeant,
    "Crossbowman": crossbowman,
    "Hospitaller": hospitaller,
    "Templar": templar,
    "Mamluk": mamluk,
    "Spearman": spearman,
    "Archer": bowman,
    "Ghulam": ghulam,
    "Horse archer": horse_archer,
    "Camel archer": camel_archer,
}
