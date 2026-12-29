"""Preserve the complete NeDO recorder output before the stock adapter cleans its scratch directory."""
from pathlib import Path
import runpy
import shutil
import sys
import tempfile
import json
import numpy as np

adapter, checkout, *cases = sys.argv[1:]
sys.path.insert(0, checkout)
import infer

original = infer.run_rollout
root = Path("target/fabric")

def record(plan, checkpoint, out):
    original(plan, checkpoint, out)
    result = json.loads((out / "result.json").read_text())
    shutil.copyfile(out / "result.json", root / (case + ".result.json"))
    shutil.copyfile(out / "metrics.jsonl", root / (case + ".metrics.jsonl"))
    if result["status"] != "complete":
        raise RuntimeError(result)
    with np.load(out / "rollout.npz") as recording, np.load(source) as expected:
        body = recording["body_positions"]
        intended = expected["body"][..., [0, 2, 1]] * [1, 1, -1]
        assert body.shape == intended.shape
        delta = np.linalg.norm(body - intended, axis=-1).max()
        print(case, "body deviation mm", delta * 1000, flush=True)
        assert delta < 1e-5 and np.isfinite(recording["positions"]).all()
        np.save(root / (case + ".actual.npy"), body)

infer.run_rollout = record
for case in cases:
    source = root / (case + ".input.npz")
    with tempfile.TemporaryDirectory(dir=root) as work:
        shutil.copyfile(source, Path(work) / (case + ".npz"))
        sys.argv = [adapter, checkout, work]
        runpy.run_path(adapter, run_name="__main__")
        output = case + ".cloth.npz"
        shutil.move(Path(work) / output, root / output)
