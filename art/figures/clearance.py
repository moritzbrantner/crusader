"""Measure signed vertex clearance against the moving NeDO suit in Blender."""
import json
from pathlib import Path
import sys

import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

sys.path.insert(0, str(Path(__file__).parent))
from fabric import OUT, FIRST

def inside(tree, point):
    # The nearest triangle can face away at an edge of the moving concave suit.
    # Confirm candidates by crossing parity, voting across three oblique rays.
    votes = 0
    for direction in ((1, .2, .3), (.3, 1, .2), (.2, .3, 1)):
        origin, ray = Vector(point), Vector(direction).normalized()
        for hits in range(32):
            at, _, _, _ = tree.ray_cast(origin, ray)
            if at is None:
                votes += hits % 2
                break
            origin = at + 1e-5 * ray
        else:
            raise RuntimeError("unresolved suit intersections")
    return votes >= 2


for case in sys.argv[sys.argv.index("--") + 1:]:
    with np.load(OUT / f"{case}.comparison.npz") as data:
        methods = {name: data[name] for name in ("skin", "baked", "base", "live", "reference")}
        if "substeps" in data:
            methods["substeps"] = data["substeps"]
    body = np.load(OUT / f"{case}.actual.npy")[FIRST:]
    faces = np.load(OUT / f"{case}.input.npz")["body_triangles"].tolist()
    report = {key: [] for key in methods}
    for t, frame in enumerate(body):
        tree = BVHTree.FromPolygons(frame.tolist(), faces, all_triangles=True)
        for key, vertices in methods.items():
            deepest = 0
            count = 0
            for point in vertices[t].tolist():
                near, normal, _, distance = tree.find_nearest(point)
                if normal.dot(near) > normal.dot(point) and distance > 0.0001 and inside(tree, point):
                    count += 1
                    deepest = max(deepest, distance)
            report[key].append([count, round(deepest * 1000, 3)])
    (OUT / f"{case}.clearance.json").write_text(json.dumps(report))
    for key, frames in report.items():
        print(case, key, "depth mm", np.percentile(np.array(frames)[:, 1], [50, 95, 100]),
              "mean vertices inside", np.mean(np.array(frames)[:, 0]), flush=True)
