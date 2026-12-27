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
