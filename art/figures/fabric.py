"""Stage animated cloth and the moving closed collision surface for the NeDO adapter."""
import json
from pathlib import Path
import sys

import numpy as np

OUT = Path("target/fabric")
FIRST = 30


def read_trace(path):
    frames = [json.loads(row) for row in path.read_text().splitlines()]
    assert [f["frame"] for f in frames] == list(range(len(frames)))
    matrices = np.array([f["skin"] for f in frames]).reshape(len(frames), -1, 4, 4)
    return matrices.transpose(0, 1, 3, 2)[:, :, :3], np.array([f["knee"] for f in frames])


def skin(points, weights, matrices):
    assert weights.shape == (len(points), matrices.shape[1])
    assert np.allclose(weights.sum(axis=1), 1, atol=1e-5)
    hom = np.column_stack((points, np.ones(len(points))))
    used = weights.any(axis=0)
    basis = (weights[:, used, None] * hom[:, None]).reshape(len(points), -1)
    transforms = matrices[:, used].transpose(0, 2, 1, 3).reshape(len(matrices), 3, -1)
    return (transforms @ basis.T).transpose(0, 2, 1)


def blender(points):
    return (points[..., [0, 2, 1]] * [1, -1, 1]).astype(np.float32)


def stage(name, motion):
    data = np.load(OUT / f"{name}.npz")
    garment = np.load(OUT / f"{name}.skin.npz")
    matrices, _ = read_trace(OUT / f"{motion}.base")
    body = skin(data["body"], garment["body"], matrices)
    waist = skin(data["rest"], garment["weights"], matrices)
    # Start on the unposed suit. Ease into the first actual pose during pre-roll.
    for trajectory, rest in ((body, data["body"]), (waist, data["rest"])):
        alpha = np.linspace(0, 1, FIRST // 2)[:, None, None]
        trajectory[:len(alpha)] = rest + alpha * (trajectory[:len(alpha)] - rest)
        assert np.isfinite(trajectory).all()
    np.savez(OUT / f"{name}-{motion}.input.npz", rest=blender(data["rest"]),
             triangles=data["triangles"], body=blender(body), body_triangles=data["body_triangles"],
             pins=data["pins"], pin_positions=blender(waist[:, data["pins"]]), fps=60, first=FIRST, count=len(body)-FIRST)


if __name__ == "__main__":
    for motion in sys.argv[1:]:
        for pattern in ("closed", "riding"):
            stage(pattern, motion)
