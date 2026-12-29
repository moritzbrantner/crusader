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
    baseline = OUT / f"{case}.baseline"
    raw, knees = read_trace(baseline if baseline.exists() else OUT / f"{motion}.base")
    common, _ = read_trace(OUT / f"{motion}.base")
    live, _ = read_trace(OUT / f"{case}.live")
    joints = np.char.startswith(garment["names"], "skirt")
    body = ~(joints | np.char.startswith(garment["names"], "cape"))
    if not np.array_equal(raw[:, body], live[:, body]) or not np.array_equal(raw[:, body], common[:, body]):
        raise ValueError(f"{case} changed the prescribed body")
    if joints.sum() != 24 or not np.isfinite(garment["weights"]).all():
        raise ValueError(f"{case} needs eight complete chains")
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
    alternate = OUT / f"{case}.substeps"
    if alternate.exists():
        short, _ = read_trace(alternate)
        if not np.array_equal(raw[:,body], short[:,body]):
            raise ValueError(f"{case} changed the body for shorter steps")
        poses["substeps"] = skin(points,weights,short)[FIRST:]
    hem = data["rest"][:, 1] < 0.415
    edges = np.vstack([data["triangles"][:, pair] for pair in ([0, 1], [1, 2], [2, 0])])
    a, b = np.unique(np.sort(edges, axis=1), axis=0).T
    length = lambda x: np.linalg.norm(x[:, a] - x[:, b], axis=-1)
    original = length(data["rest"][None])
    pelvis = raw[FIRST:, 0] @ np.append(garment["joints"][0], 1)
    def swing_of(p):
        relative = p[:, hem].mean(axis=1)-pelvis
        return np.linalg.norm((relative-relative[0])[:,[0,2]],axis=-1)

    def extent(points):
        # Orthographic hem extents in the rear and side views.
        flat = points[:,hem][:,:,[0,2]]
        return np.stack((flat.min(axis=1),flat.max(axis=1)),axis=1)
    ref_peak = int(swing_of(ref).argmax())
    limits = extent(ref)
    stats = {}
    for method, p in poses.items():
        delta = np.linalg.norm(p[:, hem] - ref[:, hem], axis=-1)
        relative = p[:, hem].mean(axis=1) - pelvis
        swing = swing_of(p)
        miss = 1000*np.abs(extent(p)-limits)
        # Require the remaining sampled interval to stay within two
        # millimetres per frame of rest for at least 0.2 seconds.
        moving = np.linalg.norm(np.diff(p[:,hem]-pelvis[:,None],axis=0),axis=-1)
        active = np.flatnonzero(np.percentile(moving,95,axis=1)>.002)
        quiet = int(active[-1])+1 if len(active) else 0
        settled = quiet if quiet<=len(p)-12 else None
        # Proxy check on all skinned vertices. This is not a mesh intersection test.
        clearance = np.minimum.reduce([np.linalg.norm(p - knee[:, None], axis=-1)
                                       for knee in knees[FIRST:].transpose(1, 0, 2)])
        depth = np.maximum(0.074 - clearance.min(axis=1), 0)
        stats[method] = dict(hem_mm=distribution(1000 * delta), peak_mm=round(1000 * swing.max(), 1),
                             peak_frame=int(swing.argmax()), peak_lag_frames=int(swing.argmax())-ref_peak,
                             settled_frame=settled, side_mm=distribution(miss[:,:,1]),rear_mm=distribution(miss[:,:,0]),
                             travel_x_mm=round(float(1000*(relative[30,0]-relative[0,0])),2),
                             knee_mm=distribution(depth * 1000),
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
