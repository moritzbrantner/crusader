"""Lets staged cloth fall with NeDO, the Neural Deformable Optimizer (https://github.com/zhojyu/nedo, Apache-2.0).

  <nedo env>/bin/python nedo.py <nedo checkout> <directory> <results>

Every `<name>.npz` in the directory comes from drape.py: a sheet, the closed body under it and where its
seams are drawn. It becomes `<results>/<name>.npz`, the fallen sheet. Runs in NeDO's own environment
(PyTorch, Warp, an NVIDIA GPU), not in Blender. After asset-tooling's nedo_simulate.py.
"""

import json
import shutil
import sys
import tempfile
from dataclasses import replace
from pathlib import Path

import numpy as np

FPS = 30
MATERIAL = {
    "wool": {"density": 0.38, "tri_ke": 40.0, "tri_ka": 40.0, "edge_ke": 0.0015, "friction": 0.35},
    "linen": {"density": 0.25, "tri_ke": 40.0, "tri_ka": 40.0, "edge_ke": 0.0007, "friction": 0.3},
    # Padded and stitched: it buckles in few, round folds.
    "quilt": {"density": 0.7, "tri_ke": 60.0, "tri_ka": 60.0, "edge_ke": 0.03, "friction": 0.4},
    # Rings hang from one another without any stiffness of their own.
    "mail": {"density": 1.2, "tri_ke": 80.0, "tri_ka": 80.0, "edge_ke": 0.0006, "friction": 0.3},
}
PHYSICS = {"damping_rate": 5.0, "body_contact_radius": 0.004, "body_contact_stiffness": 2000.0}
SOLVER = {"iterations": 15, "query_radius": 0.01, "filter_rings": 1}


def simulate(checkout, stage, result):
    import infer
    import torch
    from nedo.config import load_config
    from nedo.scene import Scene

    data = np.load(stage)
    config = load_config(checkout / "config.yaml")
    stride = round(1 / FPS / config.physics.dt)

    def tensor(value, device, dtype=torch.float32):
        return torch.as_tensor(np.ascontiguousarray(value), dtype=dtype, device=device)

    def scene_of(path, device):
        frames, drawn = int(data["frames"]), int(data["drawn"])
        body = tensor(data["body"], device)
        rest, goal = tensor(data["rest"], device), tensor(data["goal"], device)
        pins = tensor(data["pins"], device, torch.bool)

        def held(t):
            return torch.lerp(rest[pins], goal[pins], min(float(t) * FPS / drawn, 1.0))

        scene = Scene.procedural(
            rest=rest,
            positions=rest.clone(),
            velocity=torch.zeros_like(rest),
            components=np.zeros(len(rest), dtype=np.int64),
            times=np.arange(frames) / FPS,
            device=device,
            faces=tensor(data["triangles"], device, torch.long),
            body_faces=tensor(data["body_triangles"], device, torch.long),
            body_at=lambda t: body,
            pin_mask=pins,
            pins_at=held,
            prescribe_before_step=True,
        )
        settings = replace(
            config,
            material=replace(config.material, **MATERIAL[str(data["cloth"])]),
            physics=replace(config.physics, **PHYSICS),
            solver=replace(config.solver, **SOLVER),
        )
        return {"save_stride": stride, "check_stride": stride * 10}, settings, scene

    infer.load_plan_and_scene = scene_of
    work = Path(tempfile.mkdtemp(dir=stage.parent))
    try:
        (work / "plan.yaml").write_text("{}\n")
        infer.run_rollout(work / "plan.yaml", checkout / "checkpoints" / "2026-12-08.pt", work / "out")
        fallen = np.load(work / "out" / "rollout.npz")["positions"]
        rows = [json.loads(line) for line in (work / "out" / "metrics.jsonl").read_text().splitlines()]
        moving = np.linalg.norm(fallen[-1] - fallen[-2], axis=1).max() * FPS
        deep = max(r.get("body_max_depth_mm", 0) for r in rows[-3:])
        # Tenths of a millimetre are enough, and small.
        np.savez_compressed(result, key=data["key"], fallen=np.round(fallen[-1] * 1e4).astype(np.int16))
        print(
            f"FALLEN {stage.stem}: {len(fallen[-1])} points, {deep:.1f} mm into the body, "
            f"stretch {rows[-1]['edge_p99']:.3f}, still moving {moving:.2f} m/s",
            flush=True,
        )
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main():
    checkout, directory, results = (Path(a).resolve() for a in sys.argv[1:4])
    sys.path.insert(0, str(checkout))
    for stage in sorted(directory.glob("*.npz")):
        simulate(checkout, stage, results / stage.name)
        stage.unlink()


main()
