// Masonry: walls, parapets and roofs raised as one mesh a cell, shaded by their rows, and what
// each stone looks like.
import * as T from "three";
import { library } from "./surfaces.js";

const UP = new T.Vector3(0, 1, 0);

export class Masonry {
  constructor(scene, size) {
    this.scene = scene;
    this.size = size;
    this.cells = new Map();
    this.meshes = [];
  }
  cell(x, z) {
    const key = Math.floor(x / this.size) + "," + Math.floor(z / this.size);
    if (!this.cells.has(key))
      this.cells.set(key, { p: [], n: [], uv: [], c: [], i: [] });
    return (this.at = this.cells.get(key));
  }
  /** One corner: position, normal, uv in metres, tint, layer. */
  put(p, n, u, v, tint, layer) {
    const c = this.at;
    c.p.push(p.x, p.y, p.z);
    c.n.push(
      Math.round(n.x * 127),
      Math.round(n.y * 127),
      Math.round(n.z * 127),
      0,
    );
    // The same packing as the kit's: metres into 0..1.
    c.uv.push((((u % 24) + 24) % 24) / 64 + 0.5, v / 64 + 0.5);
    const q = (t) => Math.max(0, Math.min(255, Math.round((t * 255) / 1.25)));
    c.c.push(q(tint[0]), q(tint[1]), q(tint[2]), layer);
    return c.p.length / 3 - 1;
  }
  /**
   * An upright face from a to b (left to right as seen from outside) between heights,
   * its rows shaded: darker at the foot and under the coping.
   */
  face(a, b, rows, layer, tint, miter = 1) {
    const d = new T.Vector3().subVectors(b, a);
    const len = Math.hypot(d.x, d.z);
    if (len < 0.02) return;
    d.set(d.x / len, 0, d.z / len);
    const out = new T.Vector3(-d.z, 0, d.x);
    // Long faces are cut so that wear can vary along them.
    const cols = Math.max(1, Math.round(len / 5));
    const base = a.x * d.x + a.z * d.z;
    const ids = [];
    const p = new T.Vector3();
    for (const [y, ao, push] of rows)
      for (let k = 0; k <= cols; k++) {
        const t = k / cols;
        p.set(a.x + (b.x - a.x) * t, y, a.z + (b.z - a.z) * t)
          .addScaledVector(out, push)
          .addScaledVector(d, push * miter * (2 * t - 1));
        ids.push(
          this.put(
            p,
            out,
            base + len * t,
            y,
            tint.map((v) => v * ao),
            layer,
          ),
        );
      }
    const w = cols + 1;
    for (let r = 0; r < rows.length - 1; r++)
      for (let k = 0; k < cols; k++) {
        const q = r * w + k;
        this.at.i.push(
          ids[q],
          ids[q + 1],
          ids[q + w + 1],
          ids[q],
          ids[q + w + 1],
          ids[q + w],
        );
      }
  }
  /** A level surface over four corners (counter-clockwise from above). */
  flat(c, y, layer, tint, ao = 1) {
    const ids = c.map((p) =>
      this.put(
        new T.Vector3(p.x, y, p.z),
        UP,
        p.x,
        p.z,
        tint.map((v) => v * ao),
        layer,
      ),
    );
    this.at.i.push(ids[0], ids[1], ids[2], ids[0], ids[2], ids[3]);
  }
  /** A box by its frame: used for parapets, string courses, buttresses, copings. */
  box(
    frame,
    x0,
    x1,
    y0,
    y1,
    z0,
    z1,
    layer,
    tint,
    { top = true, foot = 1, bottom = false } = {},
  ) {
    const c = [
      [x0, z1],
      [x1, z1],
      [x1, z0],
      [x0, z0],
    ].map(([x, z]) => frame(x, z));
    const rows = [
      [y0, foot, 0],
      [y1, 1, 0],
    ];
    for (let k = 0; k < 4; k++)
      this.face(c[k], c[(k + 1) % 4], rows, layer, tint);
    if (top) this.flat(c, y1, layer, tint, 1.04);
    if (bottom) {
      const ids = [...c].reverse().map((p) =>
        this.put(
          new T.Vector3(p.x, y0, p.z),
          new T.Vector3(0, -1, 0),
          p.x,
          p.z,
          tint.map((v) => v * 0.6),
          layer,
        ),
      );
      this.at.i.push(ids[0], ids[1], ids[2], ids[0], ids[2], ids[3]);
    }
  }
  finish() {
    for (const c of this.cells.values()) {
      const g = new T.BufferGeometry();
      g.setAttribute("position", new T.Float32BufferAttribute(c.p, 3));
      g.setAttribute(
        "normal",
        new T.BufferAttribute(new Int8Array(c.n), 4, true),
      );
      g.setAttribute("uv", new T.Float32BufferAttribute(c.uv, 2));
      g.setAttribute(
        "color",
        new T.BufferAttribute(new Uint8Array(c.c), 4, true),
      );
      g.setIndex(c.i);
      const mesh = new T.Mesh(g, library.solid);
      mesh.castShadow = mesh.receiveShadow = true;
      mesh.matrixAutoUpdate = false;
      this.scene.add(mesh);
      this.meshes.push(mesh);
    }
    this.cells.clear();
  }
  dispose() {
    for (const m of this.meshes) m.geometry.dispose();
  }
}

/** A block's frame: local (x, z) to a world point, as the simulation turns it. */
export const framed = (x, z, yaw) => {
  const s = Math.sin(yaw),
    c = Math.cos(yaw);
  return (lx, lz) => new T.Vector3(x + lx * c + lz * s, 0, z - lx * s + lz * c);
};
export const LOOK = {
  Ashlar: ["ashlar", "smallstone", [1.04, 1, 0.95]],
  Basalt: ["basalt", "basalt", [1.36, 1.3, 1.2]],
  Plaster: ["plaster", "plaster", [1.02, 1, 0.96]],
  MudBrick: ["mudbrick", "mudbrick", [1.02, 0.98, 0.92]],
  Rubble: ["rubble", "rubble", [0.98, 0.95, 0.9]],
  Lead: ["plaster", "plaster", [0.36, 0.385, 0.4]],
  Wood: ["planks", "planks", [1, 0.95, 0.9]],
};
