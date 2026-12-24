"""Where the recordings come from. `wav("pack:member", start, length)` fetches on demand into a
cache, checks the bytes against sources.lock.json and notes the use for CREDITS.md.

Every pack is CC0; the licence was read on the page named here (2026-12-22)."""

import hashlib
import json
import os
import subprocess
import urllib.parse
import urllib.request
from functools import lru_cache
from pathlib import Path

from dsp import decode, n

HERE = Path(__file__).parent
CACHE = Path(
    os.environ.get("CRUSADER_AUDIO_CACHE", Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "crusader-audio")
)
LOCK = HERE / "sources.lock.json"
OGA = "https://opengameart.org/"

# id: title, author, page, archives (each unpacked beside itself)
PACKS = {
    "impacts": ("Medieval sound effects - Weapon impacts",
                "Ben Jaszczak and Brian Nelson (Still North Media), submitted by MedicineStorm",
                "medieval-sound-effects-weapon-impacts",
                ["medieval_sfx_weapon_on_weapon_1_of_2.7z", "medieval_sfx_weapon_on_weapon_2_of_2.7z"]),
    "textures": ("Medieval sound effects - Weapon Textures",
                 "Ben Jaszczak and Brian Nelson (Still North Media), submitted by MedicineStorm",
                 "medieval-sound-effects-weapon-textures",
                 ["medieval_sfx_textures_1_of_2.7z", "medieval_sfx_textures_2_of_2.7z"]),
    "voices": ("Male Grunt/Yelling sounds", "HaelDB (offered under OGA-BY 3.0 or CC0; used under CC0)",
               "male-gruntyelling-sounds", ["yelling%20sounds.zip"]),
    "death": ("grunts of male death and pain", "thebardofblasphemy",
              "grunts-male-death-and-pain", ["death%20pain%20grunts.wav"]),
    "sand": ("Fantozzi's Footsteps (Grass/Sand & Stone)", "Fantozzi, cut by qubodup",
             "fantozzis-footsteps-grasssand-stone", ["Fantozzi-footsteps.7z"]),
    "armorsteps": ("Footsteps Leather, Cloth, Armor",
                   "HaelDB (offered under OGA-BY 3.0 or CC0; used under CC0)",
                   "footsteps-leather-cloth-armor", ["footsteps.zip"]),
    "metalwood": ("100 CC0 metal and wood SFX", "rubberduck", "100-cc0-metal-and-wood-sfx",
                  ["100-CC0-wood-metal-SFX.zip"]),
    "breaking": ("75 CC0 breaking / falling / hit sfx", "rubberduck",
                 "75-cc0-breaking-falling-hit-sfx", ["sfx_breaking_and_falling.zip"]),
    "rpg": ("80 CC0 RPG SFX", "rubberduck", "80-cc0-rpg-sfx", ["80-CC0-RPG-SFX_0.zip"]),
    "towel": ("40 wet towel club/pound/hit/attack sounds", "qubodup",
              "40-wet-towel-clubpoundhitattack-sounds", ["wet_towel_on_body.7z"]),
    "apparel": ("Fantasy Weapons and Apparel SFX Library", "Vehicle",
                "fantasy-weapons-and-apparel-sfx-library", ["weapons-apparel.zip"]),
}
# The USC Cinema / Sunset Editorial film library, one archive.org item per "folder". The
# collection is https://archive.org/details/usc-sound-effect-archive.
USC = ("USC Cinema and Sunset Editorial film sound effects ({item})",
       "USC School of Cinematic Arts and Sunset Editorial, digitised by Craig Smith",
       "https://archive.org/details/{item}")

used = {}


def _fetch(url, to):
    to.parent.mkdir(parents=True, exist_ok=True)
    part = to.with_suffix(to.suffix + ".part")
    subprocess.run(["curl", "-sSfL", "--retry", "4", "-A", "Mozilla/5.0", "-o", part, url], check=True)
    part.rename(to)


def _locked(name, path):
    lock = json.loads(LOCK.read_text()) if LOCK.exists() else {}
    got = hashlib.sha256(path.read_bytes()).hexdigest()
    if lock.setdefault(name, got) != got:
        raise SystemExit(f"{path} is not the {name} this build was made with")
    LOCK.write_text(json.dumps(lock, indent=1, sort_keys=True) + "\n")


def _usc(member):
    item, file = member.split("/", 1)
    path = CACHE / "usc" / item / file.rsplit("/", 1)[-1]
    if not path.exists():
        with urllib.request.urlopen(f"https://archive.org/metadata/{item}/metadata/licenseurl", timeout=60) as r:
            if "publicdomain/zero" not in r.read().decode():
                raise SystemExit(f"{item} is no longer marked CC0")
        _fetch(f"https://archive.org/download/{item}/{urllib.parse.quote(file)}", path)
    return path


def _pack(pack, member):
    slug, archives = PACKS[pack][2], PACKS[pack][3]
    for name in archives:
        plain = urllib.parse.unquote(name)
        file = CACHE / slug[:44] / plain
        if not file.exists():
            _fetch(OGA + "sites/default/files/" + name, file)
        if plain == member:
            return file, f"{pack}:{plain}"
        if not plain.endswith((".zip", ".7z")):
            continue
        out = file.with_name(plain + ".d")
        if not out.exists():
            subprocess.run(["7z", "x", "-y", "-bd", "-bso0", f"-o{out}", file], check=True)
        found = sorted(out.rglob(member))
        if found:
            return file, f"{pack}:{plain}", found[0]
    raise SystemExit(f"no {member} in {pack}")


@lru_cache(None)
def _load(ref):
    pack, member = ref.split(":", 1)
    if pack == "usc":
        path = _usc(member)
        _locked(ref, path)
    else:
        archive, name, *rest = _pack(pack, member)
        _locked(name, archive)
        path = rest[0] if rest else archive
    return decode(path), path


def note(ref, cue):
    pack, member = ref.split(":", 1)
    key = ("usc", member.split("/", 1)[0]) if pack == "usc" else (pack, None)
    used.setdefault(key, {}).setdefault(member.rsplit("/", 1)[-1], set()).add(cue)


cue = ""


def wav(ref, start=0.0, length=None):
    """Mono samples of a recording from `start` seconds on, for `length` seconds."""
    note(ref, cue)
    x, _ = _load(ref)
    return x[n(start): None if length is None else n(start + length)].copy()


def stereo(ref, start=0.0, length=None):
    note(ref, cue)
    _, path = _load(ref)
    return decode(path, 2, start, length)


def credits():
    lines = []
    for (pack, item), members in sorted(used.items(), key=lambda kv: str(kv[0])):
        if pack == "usc":
            title, author, page = (s.format(item=item) for s in USC)
        else:
            title, author, page = PACKS[pack][0], PACKS[pack][1], OGA + "content/" + PACKS[pack][2]
        lines += [f"### {title}", "", f"- Author: {author}", f"- Page: <{page}>",
                  "- Licence: CC0 1.0", "- Used:"]
        lines += [f"  - `{m}` in {', '.join(sorted(c))}" for m, c in sorted(members.items())]
        lines.append("")
    return "\n".join(lines)
