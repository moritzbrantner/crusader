"""Export the Knight's riding coat and the same pattern without slits for motion tests.
Run from the repository root in Blender. All outputs stay under target/fabric.
"""
import json
from pathlib import Path
import sys

import numpy as np

sys.path.insert(0, str(Path(__file__).parent))
import drape
from body import man
from dress import Tailor

out = Path("target/fabric")
out.mkdir(parents=True, exist_ok=True)
drape.STAGE = str(out)
body = man()
skeleton = json.loads(Path("crates/crusader-client/assets/figures/skeleton.json").read_text())
assert list(body.names) == [j["name"] for j in skeleton["joints"]]
for name, split in (("riding", (0, 180)), ("closed", ())):
    tailor = Tailor(body)
    piece = tailor.skirt(1.042, 0.4, 0.024, 0.2, 0.02, n=88, rows=22, seed=3,
                         split=split, fall=name, over=0.012)
    data = np.load(out / f"{name}.npz")
    if split:
        baked = np.load(Path(drape.HERE) / "knight.skirt.npz")
        assert data["key"] == baked["key"]
        piece.v = baked["fallen"].astype(float) / 1e4
        tailor.skirt_weights(piece, split=split)
    assert np.allclose(piece.w.sum(axis=1), 1)
    assert len(data["body"]) == len(tailor.suit.w)
    np.savez(out / f"{name}.skin.npz", cloth=piece.v, weights=piece.w, body=tailor.suit.w,
             names=body.names, joints=body.rest, split=split)

# Exercise the exporter on missing controls and bad bindings using the actual cut.
import warnings
from fabric import validate_cut

validate_cut(body.names, data["rest"], piece.w, data["pins"], split)
invalid = piece.w.copy()
hem = np.argmin(data["rest"][:, 1])
invalid[hem] = 0
invalid[hem, [body.index["skirt3.fl"], body.index["skirt3.fr"]]] = .5
try:
    validate_cut(body.names, data["rest"], invalid, data["pins"], (0,))
except ValueError as error:
    assert "slit" in str(error)
else:
    raise AssertionError("an open slit followed both panels")

del body.index["skirt3.fr"]
with warnings.catch_warnings(record=True) as messages:
    warnings.simplefilter("always")
    tailor.skirt_weights(piece)
    assert any("fitted skin" in str(message.message) for message in messages)
assert np.allclose(piece.w.sum(axis=1), 1)
assert not piece.w[:, np.char.startswith(body.names, "skirt")].any()
