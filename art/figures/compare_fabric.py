"""Measure deformed cloth, including the vertices between simulation chains."""
import json
import sys
import numpy as np
from fabric import OUT, FIRST, read_trace, skin


def distribution(values):
    return [round(float(x), 2) for x in np.percentile(values, [50, 95, 100])]


def compare(name, motion):
    case = f"{name}-{motion}"
    data = np.load(OUT / f"{name}.npz")
    garment = np.load(OUT / f"{name}.skin.npz")
    result = np.load(OUT / f"{case}.cloth.npz")
    ref = result["positions"][..., [0, 2, 1]] * [1, 1, -1]
    raw, knees = read_trace(OUT / f"{motion}.base")
    live, _ = read_trace(OUT / f"{case}.live")
    joints = np.char.startswith(garment["names"], "skirt")
    body = ~(joints | np.char.startswith(garment["names"], "cape"))
    assert np.array_equal(raw[:, body], live[:, body])
    assert len(ref) == len(raw) - FIRST and np.isfinite(ref).all()
    points, weights = garment["cloth"], garment["weights"]
    rigid = raw.copy()
    rigid[:, joints] = raw[:, :1]
    plain = skin(points, weights, rigid)[FIRST:]
    # Least squares translations on the 24 weighted joints. Offline only.
    basis = weights[:, joints]
    offsets = np.linalg.pinv(basis) @ (ref - plain)
    fitted = plain + basis @ offsets
    poses = {"skin": plain, "baked": fitted, "base": skin(points, weights, raw)[FIRST:],
             "live": skin(points, weights, live)[FIRST:], "reference": ref}
    hem = data["rest"][:, 1] < 0.415
    edges = np.vstack([data["triangles"][:, pair] for pair in ([0, 1], [1, 2], [2, 0])])
    a, b = np.unique(np.sort(edges, axis=1), axis=0).T
    length = lambda x: np.linalg.norm(x[:, a] - x[:, b], axis=-1)
    original = length(data["rest"][None])
    pelvis = raw[FIRST:, 0] @ np.append(garment["joints"][0], 1)
    stats = {}
    for method, p in poses.items():
        delta = np.linalg.norm(p[:, hem] - ref[:, hem], axis=-1)
        relative = p[:, hem].mean(axis=1) - pelvis
        swing = np.linalg.norm((relative - relative[0])[:, [0, 2]], axis=-1)
        # Proxy check on all skinned vertices. This is not a mesh intersection test.
        clearance = np.minimum.reduce([np.linalg.norm(p - knee[:, None], axis=-1)
                                       for knee in knees[FIRST:].transpose(1, 0, 2)])
        depth = np.maximum(0.074 - clearance.min(axis=1), 0)
        stats[method] = dict(hem_mm=distribution(1000 * delta), peak_mm=round(1000 * swing.max(), 1),
                             peak_frame=int(swing.argmax()), knee_mm=distribution(depth * 1000),
                             knee_frames=int((depth > 0).sum()), stretch=distribution(length(p) / original),
                             final_step_mm=distribution(np.linalg.norm(p[-1, hem] - p[-2, hem], axis=1) * 1000))
    np.savez(OUT / f"{case}.comparison.npz", **poses, triangles=data["triangles"], pelvis=pelvis)
    (OUT / f"{case}.json").write_text(json.dumps(stats, indent=2) + "\n")
    for key in ("base", "live"):
        print(case, key, stats[key]["hem_mm"], stats[key]["knee_mm"], stats[key]["knee_frames"])


if __name__ == "__main__":
    for motion in sys.argv[1:]:
        for name in ("closed", "riding"):
            compare(name, motion)
