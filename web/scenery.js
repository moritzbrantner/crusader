// What stands on the battlefield. Masonry is raised around the simulation's own boxes, so
// walls look exactly where they block; everything else is kit pieces in instanced batches
// whose level of detail is picked, and whose far instances are dropped, as the camera moves.
import * as T from "three";
import { DYE, library, settings, wind } from "./surfaces.js";

const UP = new T.Vector3(0, 1, 0);
export const DYES = [0x9c2f22, 0x1f5f4c, 0xb08a4e];
const CLOTHS = [0x8f3226, 0x2f5a66, 0xa8772f, 0x5d6b3a, 0x7a3b4c, 0xb59a6a];

export function random(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// ---- instanced kit pieces ------------------------------------------------------------------
class Batches {
  constructor(scene) {
    this.scene = scene;
    this.lists = new Map();
    this.meshes = [];
    this.o = new T.Object3D();
    this.eye = new T.Vector3(1e9, 0, 0);
    this.look = new T.Vector3();
    this.frustum = new T.Frustum();
    this.m = new T.Matrix4();
    this.sphere = new T.Sphere();
  }
  /** Adds a piece; `size` is a number or [x, y, z], `dye` a hex colour, `tilt` a quaternion. */
  add(name, x, y, z, yaw = 0, size = 1, dye = 0xffffff, tilt = null) {
    const o = this.o;
    o.position.set(x, y, z);
    o.rotation.set(0, yaw, 0);
    if (tilt) o.quaternion.premultiply(tilt);
    if (size.length) o.scale.set(...size);
    else o.scale.setScalar(size);
    o.updateMatrix();
    this.push(name, o.matrix, dye);
  }
  push(name, matrix, dye = 0xffffff) {
    if (!this.lists.has(name)) this.lists.set(name, { m: [], c: [] });
    const list = this.lists.get(name),
      c = new T.Color(dye);
    list.m.push(...matrix.elements);
    list.c.push(c.r, c.g, c.b);
  }
  finish() {
    for (const [name, list] of this.lists) {
      const levels = library.kit.get(name);
      if (!levels) {
        console.warn("No scenery piece " + name);
        continue;
      }
      const count = list.m.length / 16,
        g = levels[0].solid ?? levels[0].leaf;
      const sphere = g.boundingSphere;
      const reach = sphere.radius;
      const spheres = new Float32Array(count * 4);
      let big = 0;
      for (let i = 0; i < count; i++) {
        this.m.fromArray(list.m, i * 16);
        this.sphere.copy(sphere).applyMatrix4(this.m);
        this.sphere.center.toArray(spheres, i * 4);
        spheres[i * 4 + 3] = this.sphere.radius;
        big = Math.max(big, this.sphere.radius);
      }
      const item = {
        name,
        m: new Float32Array(list.m),
        c: new Float32Array(list.c),
        spheres,
        count,
        reach,
        levels: [],
      };
      levels.forEach((parts, l) => {
        const matrices = new T.InstancedBufferAttribute(
          new Float32Array(count * 16),
          16,
        ).setUsage(T.DynamicDrawUsage);
        const colors = new T.InstancedBufferAttribute(
          new Float32Array(count * 3),
          3,
        ).setUsage(T.DynamicDrawUsage);
        const meshes = Object.entries(parts).map(([kind, geometry]) => {
          const mesh = new T.InstancedMesh(geometry, library[kind], 0);
          mesh.instanceMatrix = matrices;
          mesh.instanceColor = colors;
          mesh.frustumCulled = false;
          mesh.receiveShadow = true;
          mesh.castShadow =
            l === 0 ||
            (l === 1 && big > 0.5) ||
            (big > 2.4 && !name.startsWith("boulder"));
          if (kind === "leaf") {
            mesh.customDepthMaterial = library.leafDepth;
            // A tussock's own shadow costs more than it shows.
            mesh.castShadow = big > 0.75 && l < 3;
          }
          mesh.name = name + "." + l;
          this.scene.add(mesh);
          this.meshes.push(mesh);
          return mesh;
        });
        item.levels.push({ matrices, colors, meshes, n: 0 });
      });
      this.lists.set(name, item);
    }
  }
  update(camera, force = false) {
    camera.getWorldDirection(this.o.position);
    if (
      !force &&
      this.eye.distanceToSquared(camera.position) < 0.7 &&
      this.look.dot(this.o.position) > 0.9992
    )
      return;
    this.eye.copy(camera.position);
    this.look.copy(this.o.position);
    camera.updateMatrixWorld();
    this.m.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse);
    this.frustum.setFromProjectionMatrix(this.m);
    const planes = this.frustum.planes,
      { x, y, z } = camera.position,
      k = settings.lod;
    for (const item of this.lists.values()) {
      if (!item.levels) continue;
      for (const l of item.levels) l.n = 0;
      const last = item.levels.length - 1;
      const s = item.spheres;
      for (let i = 0; i < item.count; i++) {
        const cx = s[i * 4],
          cy = s[i * 4 + 1],
          cz = s[i * 4 + 2],
          r = s[i * 4 + 3];
        const d = Math.sqrt((cx - x) ** 2 + (cy - y) ** 2 + (cz - z) ** 2);
        // Too small to see.
        if (d > (90 + r * 210) * (0.5 + 0.5 * k)) continue;
        // Keep what is near or beside the view: its shadow may fall into it.
        const spare = r + 9;
        if (d > 34 + r) {
          let out = false;
          for (let p = 0; p < 4; p++) {
            const { normal: n, constant } = planes[p];
            if (n.x * cx + n.y * cy + n.z * cz + constant < -spare) {
              out = true;
              break;
            }
          }
          if (out) continue;
        }
        const near = (9 + r * 7) * k;
        const l = Math.min(last, d < near ? 0 : d < near * 3.6 ? 1 : 2);
        const to = item.levels[l];
        for (let q = 0; q < 16; q++)
          to.matrices.array[to.n * 16 + q] = item.m[i * 16 + q];
        for (let q = 0; q < 3; q++)
          to.colors.array[to.n * 3 + q] = item.c[i * 3 + q];
        to.n++;
      }
      for (const l of item.levels) {
        for (const mesh of l.meshes) {
          mesh.count = l.n;
          mesh.visible = l.n > 0;
        }
        if (!l.n) continue;
        for (const [a, n] of [
          [l.matrices, 16],
          [l.colors, 3],
        ]) {
          a.clearUpdateRanges();
          a.addUpdateRange(0, l.n * n);
          a.needsUpdate = true;
        }
      }
    }
  }
  dispose() {
    for (const m of this.meshes) m.dispose();
  }
}

// ---- masonry -------------------------------------------------------------------------------
class Masonry {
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
const framed = (x, z, yaw) => {
  const s = Math.sin(yaw),
    c = Math.cos(yaw);
  return (lx, lz) => new T.Vector3(x + lx * c + lz * s, 0, z - lx * s + lz * c);
};
const LOOK = {
  Ashlar: ["ashlar", "smallstone", [1.04, 1, 0.95]],
  Basalt: ["basalt", "basalt", [1.36, 1.3, 1.2]],
  Plaster: ["plaster", "plaster", [1.02, 1, 0.96]],
  MudBrick: ["mudbrick", "mudbrick", [1.02, 0.98, 0.92]],
  Rubble: ["rubble", "rubble", [0.98, 0.95, 0.9]],
  Lead: ["plaster", "plaster", [0.36, 0.385, 0.4]],
  Wood: ["planks", "planks", [1, 0.95, 0.9]],
};

export function build(scene, field, relief, state) {
  const kit = new Batches(scene),
    stone = new Masonry(scene, 90),
    marks = [],
    flags = [],
    fires = [];
  const L = library.layer;
  const rnd = random(
    1187 + field.name.length * 31 + Math.round(relief.heights[99] * 100),
  );
  const between = (a, b) => a + (b - a) * rnd();
  const H = (x, z) => relief.height(x, z);
  const lean = (x, z, amount = 1) => {
    const [sx, sz] = relief.slope(x, z, 0.8);
    return new T.Quaternion().setFromUnitVectors(
      UP,
      new T.Vector3(-sx * amount, 1, -sz * amount).normalize(),
    );
  };
  const shade = (x, z, r, amount = 90, clear = 0, wear = 0) =>
    marks.push({ x, z, r, shade: amount, clear, wear });

  const blocks = field.blocks.map(([c, h, yaw, kind, stoneKind]) => ({
    x: c[0],
    y: c[1],
    z: c[2],
    hx: h[0],
    hy: h[1],
    hz: h[2],
    yaw,
    kind,
    stone: stoneKind,
    top: c[1] + h[1],
    foot: c[1] - h[1],
  }));
  const solid = blocks.filter((b) =>
    ["House", "Wall", "Tower", "Keep"].includes(b.kind),
  );
  /** Whether a point is inside some building at a height. */
  const inside = (p, y, self) =>
    solid.some((b) => {
      if (b === self || y > b.top || y < b.foot) return false;
      const s = Math.sin(b.yaw),
        c = Math.cos(b.yaw),
        dx = p.x - b.x,
        dz = p.z - b.z;
      return (
        Math.abs(dx * c - dz * s) < b.hx + 0.05 &&
        Math.abs(dx * s + dz * c) < b.hz + 0.05
      );
    });
  const heart = solid.length
    ? solid
        .reduce((a, b) => a.add(new T.Vector3(b.x, 0, b.z)), new T.Vector3())
        .multiplyScalar(1 / solid.length)
    : new T.Vector3();

  /** The four faces of a block as [from, to, length, outward yaw, local axis]. */
  const faces = (b, frame) => {
    const { hx, hz } = b;
    const c = [frame(-hx, hz), frame(hx, hz), frame(hx, -hz), frame(-hx, -hz)];
    return [0, 1, 2, 3].map((k) => ({
      a: c[k],
      b: c[(k + 1) % 4],
      len: k % 2 ? hz * 2 : hx * 2,
      yaw: b.yaw + (k * Math.PI) / 2,
      k,
    }));
  };
  /** A point on a face, `t` metres from its middle and `out` metres before it. */
  const on = (f, t, out) => {
    const m = new T.Vector3().lerpVectors(f.a, f.b, 0.5 + t / f.len);
    return m.add(
      new T.Vector3(Math.sin(f.yaw), 0, Math.cos(f.yaw)).multiplyScalar(out),
    );
  };

  function shell(b, layer, tint, { batter = 0, course = null } = {}) {
    const frame = framed(b.x, b.z, b.yaw);
    const low = Math.min(
      ...[
        [-1, -1],
        [1, -1],
        [1, 1],
        [-1, 1],
      ].map(([u, v]) => {
        const p = frame(u * b.hx, v * b.hz);
        return H(p.x, p.z);
      }),
    );
    const ground = Math.max(b.foot, low);
    const tall = b.top - ground;
    for (const f of faces(b, frame)) {
      // Bury faces wholly against a neighbour of the same height.
      const probe = [-0.45, 0, 0.45].every((t) =>
        inside(on(f, t * f.len, 0.12), b.top - 0.3, b),
      );
      if (probe) continue;
      const rows = [[b.foot - 0.4, 0.5, batter]];
      rows.push([ground + 0.05, 0.62, batter]);
      if (tall > 1.4)
        rows.push([ground + Math.min(1.1, tall * 0.4), 0.93, batter * 0.55]);
      if (batter) rows.push([ground + 2.4, 1, 0]);
      if (tall > 5) rows.push([b.top - 1.1, 1.02, 0]);
      rows.push([b.top - 0.25, 0.94, 0], [b.top, 1.04, 0]);
      stone.face(f.a, f.b, rows, layer, tint);
    }
    if (course)
      for (const [y, out, h] of course)
        stone.box(
          frame,
          -b.hx - out,
          b.hx + out,
          y - h,
          y,
          -b.hz - out,
          b.hz + out,
          L.smallstone === undefined
            ? layer
            : b.stone === "Basalt"
              ? L.basalt
              : L.smallstone,
          tint.map((v) => v * 1.05),
          { foot: 0.72, bottom: true },
        );
    return { frame, ground };
  }

  function wall(b) {
    const [layer] = LOOK[b.stone] ?? LOOK.Ashlar;
    const tint = LOOK[b.stone][2].map((v) => v * between(0.95, 1.04));
    stone.cell(b.x, b.z);
    const { frame, ground } = shell(b, L[layer], tint, { batter: 0.28 });
    const c = [
      [-1, 1],
      [1, 1],
      [1, -1],
      [-1, -1],
    ].map(([u, v]) => frame(u * b.hx, v * b.hz));
    stone.flat(c, b.top, L.roof, [0.98, 0.94, 0.88], 0.9);
    // Breast walls under the merlons, and the string course below them.
    for (const s of [-1, 1]) {
      const z = s * (b.hz - 0.3);
      stone.box(
        frame,
        -b.hx,
        b.hx,
        b.top - 0.02,
        b.top + 0.42,
        z - 0.3,
        z + 0.3,
        L[layer],
        tint,
      );
      const e = s * b.hz;
      stone.box(
        frame,
        -b.hx,
        b.hx,
        b.top - 0.22,
        b.top - 0.02,
        Math.min(e, e + s * 0.12),
        Math.max(e, e + s * 0.12),
        b.stone === "Basalt" ? L.basalt : L.smallstone,
        tint,
        { foot: 0.7, bottom: true },
      );
    }
    for (const f of faces(b, frame).filter((f) => f.k % 2 === 0))
      if (
        b.top - ground > 4 &&
        rnd() < 0.5 &&
        !inside(on(f, 0, 0.6), ground + 3.6, b)
      ) {
        const p = on(f, 0, 0.02);
        kit.add("slit", p.x, ground + 3.1, p.z, f.yaw);
      }
    marks.push({
      x: b.x,
      z: b.z,
      box: [b.hx, b.hz],
      yaw: b.yaw,
      shade: 150,
      wear: 60,
    });
  }

  function tower(b) {
    const [layer] = LOOK[b.stone] ?? LOOK.Ashlar;
    const tint = LOOK[b.stone][2].map((v) => v * between(0.96, 1.05));
    stone.cell(b.x, b.z);
    const small = b.stone === "Basalt" ? L.basalt : L.smallstone;
    const { frame, ground } = shell(b, L[layer], tint, {
      batter: 0.4,
      course: [[b.top - 0.02, 0.16, 0.26]],
    });
    const c = [
      [-1, 1],
      [1, 1],
      [1, -1],
      [-1, -1],
    ].map(([u, v]) => frame(u * b.hx, v * b.hz));
    stone.flat(c, b.top, L.roof, [0.98, 0.94, 0.88], 0.88);
    for (const f of faces(b, frame)) {
      // Breast wall between the merlons, on corbels.
      const m = framed(on(f, 0, 0).x, on(f, 0, 0).z, f.yaw);
      stone.box(
        m,
        -f.len / 2,
        f.len / 2,
        b.top - 0.02,
        b.top + 0.46,
        -0.62,
        0.06,
        L[layer],
        tint,
      );
      for (let t = -f.len / 2 + 0.45; t < f.len / 2; t += 0.95)
        stone.box(
          m,
          t - 0.13,
          t + 0.13,
          b.top - 0.62,
          b.top - 0.27,
          0,
          0.2,
          small,
          tint,
          { foot: 0.7, bottom: true, top: false },
        );
      const rows = b.top - ground > 11 ? [0.36, 0.68] : [0.5];
      rows.forEach((q, r) => {
        const y = ground + (b.top - ground) * q;
        const cols = f.len > 8 ? [-0.24, 0.24] : [0];
        for (const u of cols) {
          if (inside(on(f, u * f.len, 0.5), y + 0.6, b)) continue;
          const p = on(f, u * f.len, 0.02);
          kit.add(r ? "window_arch" : "slit", p.x, y, p.z, f.yaw);
        }
      });
    }
    // A door on the side that looks inward.
    const f = faces(b, frame)
      .filter((f) => !inside(on(f, 0, 0.8), ground + 1, b))
      .sort(
        (p, q) => on(p, 0, 0).distanceTo(heart) - on(q, 0, 0).distanceTo(heart),
      )[0];
    if (f && f.len > 6) {
      const p = on(f, 0, 0.42);
      const y = H(p.x, p.z);
      if (y < b.foot + 2) kit.add("door_arch", p.x, y + 0.08, p.z, f.yaw);
    }
    marks.push({
      x: b.x,
      z: b.z,
      box: [b.hx, b.hz],
      yaw: b.yaw,
      shade: 160,
      wear: 60,
    });
  }

  function house(b) {
    const own = rnd;
    const [, layer, tint0] = LOOK[b.stone] ?? LOOK.Ashlar;
    const k = 0.9 + own() * 0.18,
      warm = own() * 0.05;
    const tint = [
      tint0[0] * k * (1 + warm),
      tint0[1] * k,
      tint0[2] * k * (1 - warm),
    ];
    stone.cell(b.x, b.z);
    const { frame, ground } = shell(b, L[layer], tint);
    const raised = blocks.some(
      (o) =>
        o !== b &&
        o.kind === "House" &&
        Math.abs(o.top - b.foot) < 0.05 &&
        Math.hypot(o.x - b.x, o.z - b.z) < 6,
    );
    const hut = b.hx <= 1.01 && b.hz <= 1.01;
    const small = b.stone === "Basalt" ? L.basalt : L.smallstone;
    // The roof: beaten earth behind a parapet, broken where a storey rises through it.
    const c = [
      [-1, 1],
      [1, 1],
      [1, -1],
      [-1, -1],
    ].map(([u, v]) => frame(u * b.hx, v * b.hz));
    stone.flat(c, b.top + 0.02, L.roof, [1.02, 0.97, 0.9], 0.96);
    const rise = hut ? 0.18 : 0.52;
    const all = faces(b, frame);
    for (const f of all) {
      const n = Math.max(1, Math.round(f.len / 2)),
        w = f.len / n;
      const o = on(f, 0, 0),
        m = framed(o.x, o.z, f.yaw);
      for (let i = 0; i < n; i++) {
        const t = -f.len / 2 + (i + 0.5) * w;
        const p = on(f, t, -0.5);
        if (inside(p, b.top + 0.3, b)) continue;
        // A party wall carries one parapet, not two.
        const beside = inside(on(f, t, 0.3), b.top - 0.2, b);
        if (beside && f.k > 1) continue;
        stone.box(
          m,
          t - w / 2,
          t + w / 2,
          b.top - 0.02,
          b.top + rise,
          -0.26,
          0.015,
          L[layer],
          tint,
          { top: false },
        );
        stone.box(
          m,
          t - w / 2 - 0.01,
          t + w / 2 + 0.01,
          b.top + rise,
          b.top + rise + 0.07,
          -0.31,
          0.06,
          small,
          tint.map((v) => v * 1.06),
          { foot: 0.75, bottom: true },
        );
      }
    }
    const open = (f, t, y) =>
      !inside(on(f, t, 0.55), y, b) && !inside(on(f, t, 1.4), y, b);
    // Doors: the front if the street is there, else the first side that is open.
    const level = raised ? b.foot : ground + 0.05;
    let door = null;
    if (!raised && !hut) {
      const order = [all[0], all[2], all[1], all[3]];
      for (const f of order) {
        const t = f.len > 4.5 ? (own() < 0.5 ? -1 : 1) * f.len * 0.22 : 0;
        const p = on(f, t, 0.03);
        const y = H(p.x, p.z);
        if (!open(f, t, level + 1) || y > level + 1.2) continue;
        const grand =
          b.stone === "Ashlar" || b.stone === "Basalt" || own() < 0.3;
        kit.add(
          grand ? "door_arch" : "door_plain",
          p.x,
          Math.max(level, y),
          p.z,
          f.yaw,
        );
        door = { f, t, y: Math.max(level, y) };
        if (own() < 0.34) {
          const q = on(f, t, 0.04);
          kit.add(
            "awning",
            q.x,
            door.y + 0.35,
            q.z,
            f.yaw,
            1,
            CLOTHS[Math.floor(own() * CLOTHS.length)],
          );
        }
        break;
      }
    }
    const storey = b.top - level;
    for (const f of all) {
      const n = Math.max(1, Math.floor(f.len / 2.3));
      for (let i = 0; i < n; i++) {
        const t = (i - (n - 1) / 2) * (f.len / n);
        if (door?.f === f && Math.abs(door.t - t) < 1.5) continue;
        if (own() < (raised ? 0.25 : 0.45)) continue;
        const y = level + (raised ? 1.05 : 1.55);
        if (y + 1.4 > b.top || !open(f, t, y + 0.5)) continue;
        const p = on(f, t, 0.015);
        if (H(p.x, p.z) > y - 0.5) continue;
        const kind = hut
          ? "window_arch"
          : raised && own() < 0.4 && f.len / n > 2.1
            ? "window_pair"
            : own() < 0.5
              ? "window_arch"
              : "window_shutter";
        kit.add(kind, p.x, y, p.z, f.yaw);
      }
      // Beam ends under the roof of humbler houses.
      if (
        !hut &&
        b.stone !== "Ashlar" &&
        f.k % 2 === 0 &&
        open(f, 0, b.top - 0.4)
      )
        for (let t = -f.len / 2 + 0.5; t < f.len / 2 - 0.2; t += 0.9) {
          const p = on(f, t + (own() - 0.5) * 0.08, 0);
          if (open(f, t, b.top - 0.4))
            kit.add("viga", p.x, b.top - 0.34, p.z, f.yaw);
        }
    }
    const crowned = blocks.some(
      (o) => o.kind === "Dome" && Math.hypot(o.x - b.x, o.z - b.z) < 1,
    );
    if (!hut && !crowned && own() < 0.5) {
      const p = frame(
        between(-b.hx + 1, b.hx - 1.6),
        between(-b.hz + 0.9, b.hz - 1.4),
      );
      if (!inside(p, b.top + 0.4, b))
        kit.add("roof_goods", p.x, b.top + 0.03, p.z, own() * 6);
    }
    if (!raised)
      marks.push({
        x: b.x,
        z: b.z,
        box: [b.hx, b.hz],
        yaw: b.yaw,
        shade: 150,
        wear: 90,
      });
  }

  function keep(b) {
    tower(b);
    const frame = framed(b.x, b.z, b.yaw);
    const [layer] = LOOK[b.stone] ?? LOOK.Ashlar;
    const tint = LOOK[b.stone][2];
    // Clasping buttresses, and a crown of its own: the simulation gives a keep no merlons.
    for (const f of faces(b, frame)) {
      const o = on(f, 0, 0),
        m = framed(o.x, o.z, f.yaw);
      for (const s of [-1, 1])
        stone.box(
          m,
          s > 0 ? f.len / 2 - 1.1 : -f.len / 2 - 0.3,
          s > 0 ? f.len / 2 + 0.3 : 1.1 - f.len / 2,
          b.foot,
          b.top - 0.7,
          0,
          0.3,
          L[layer],
          tint,
          { foot: 0.6 },
        );
      const n = Math.floor(f.len / 2);
      for (let i = 0; i < n; i++) {
        const p = on(f, ((i + 0.5) / n - 0.5) * f.len, -0.28);
        kit.add("merlon", p.x, b.top + 0.44, p.z, f.yaw);
      }
    }
  }

  function dome(b) {
    stone.cell(b.x, b.z);
    const r = b.hx,
      drum = Math.max(0.3, b.hy * 2 - r),
      y0 = b.foot;
    const lead = b.stone === "Lead";
    const layer = L[LOOK[b.stone][1]];
    const tint = LOOK[b.stone][2];
    const n = 28,
      sides = 8;
    // An octagonal drum.
    const p = (k, q) => {
      const a = (k / sides + 1 / 16) * Math.PI * 2;
      return new T.Vector3(b.x + Math.sin(a) * q, 0, b.z + Math.cos(a) * q);
    };
    const R = r / Math.cos(Math.PI / 8);
    const base = lead ? L.smallstone : layer;
    for (let k = 0; k < sides; k++) {
      stone.face(
        p(k, R),
        p(k + 1, R),
        [
          [y0 - 0.3, 0.6, 0],
          [y0 + drum - 0.08, 1, 0],
          [y0 + drum - 0.06, 0.8, 0.08],
          [y0 + drum + 0.04, 1.05, 0.08],
          [y0 + drum + 0.05, 1.05, -r * 0.1],
        ],
        base,
        lead ? LOOK.Ashlar[2] : tint,
        0.41,
      );
      if (drum > 1.4) {
        const a = p(k, R),
          c = p(k + 1, R),
          yaw = Math.atan2((a.x + c.x) / 2 - b.x, (a.z + c.z) / 2 - b.z);
        kit.add(
          "window_arch",
          (a.x + c.x) / 2,
          y0 + drum * 0.3,
          (a.z + c.z) / 2,
          yaw,
        );
      }
    }
    // The cupola: a hemisphere drawn up a little to its crown.
    const rows = 10,
      ids = [];
    const q = new T.Vector3(),
      nn = new T.Vector3();
    for (let j = 0; j <= rows; j++) {
      const t = (j / rows) * Math.PI * 0.5,
        rr = Math.cos(t) * r * 0.97,
        y = Math.sin(t) * r * 1.06 + 0.06 * r * (j / rows) ** 6;
      for (let i = 0; i <= n; i++) {
        const a = (i / n) * Math.PI * 2;
        nn.set(
          Math.sin(a) * Math.cos(t),
          Math.sin(t),
          Math.cos(a) * Math.cos(t),
        ).normalize();
        q.set(b.x + Math.sin(a) * rr, y0 + drum + y, b.z + Math.cos(a) * rr);
        ids.push(
          stone.put(
            q,
            nn,
            (i / n) * Math.PI * 2 * r,
            t * r,
            tint.map(
              (v) =>
                v *
                (0.75 + 0.3 * Math.min(1, j / 2)) *
                (lead && i % 2 ? 0.94 : 1),
            ),
            layer,
          ),
        );
      }
    }
    for (let j = 0; j < rows; j++)
      for (let i = 0; i < n; i++) {
        const a = j * (n + 1) + i;
        stone.at.i.push(
          ids[a],
          ids[a + 1],
          ids[a + n + 2],
          ids[a],
          ids[a + n + 2],
          ids[a + n + 1],
        );
      }
    const top = y0 + drum + r * 1.12;
    kit.add(
      "finial",
      b.x,
      top - 0.05,
      b.z,
      0,
      lead ? 2.2 : Math.min(1, r * 0.5),
    );
  }

  /** Dry stone, its courses slumping and its top broken; ruins stand taller and more ragged. */
  function fieldWall(b) {
    stone.cell(b.x, b.z);
    const frame = framed(b.x, b.z, b.yaw);
    const ruin = b.hz > 0.38;
    const layer =
      b.stone === "Basalt" ? L.basalt : ruin ? L.smallstone : L.rubble;
    const tint = (LOOK[b.stone] ?? LOOK.Ashlar)[2].map(
      (v) => v * between(0.86, 1.02),
    );
    const n = Math.max(2, Math.round((b.hx * 2) / 0.55));
    const tops = Array.from(
      { length: n + 1 },
      () => b.top + (ruin ? between(-0.45, 0.16) : between(-0.12, 0.07)),
    );
    // Neighbouring lengths meet at one height, drawn from the seam's own place.
    for (const [i, u] of [
      [0, -1],
      [n, 1],
    ]) {
      const e = frame(u * b.hx, 0);
      tops[i] =
        b.top +
        (ruin ? -0.1 : 0) +
        Math.sin(Math.round(e.x * 2) * 12.9 + Math.round(e.z * 2) * 78.2) *
          0.07;
    }
    const lower = 0.06;
    const pts = [];
    for (let i = 0; i <= n; i++) {
      const x = -b.hx + (i / n) * b.hx * 2;
      const j = () => between(-0.05, 0.05);
      const wide = b.hz + lower;
      const top = tops[i];
      pts.push([
        [x, b.foot - 0.3, wide],
        [x, (b.foot + top) / 2 + 0.2, b.hz + j()],
        [x, top - 0.07, b.hz * 0.92 + j()],
        [x, top, b.hz * 0.66],
        [x, top, -b.hz * 0.66],
        [x, top - 0.07, -b.hz * 0.92 + j()],
        [x, (b.foot + top) / 2 + 0.2, -b.hz + j()],
        [x, b.foot - 0.3, -wide],
      ]);
    }
    const world = ([x, y, z]) => {
      const p = frame(x, z);
      p.y = y;
      return p;
    };
    const quad = (A, B, C, D, uv, ao) => {
      const e1 = new T.Vector3().subVectors(B, A),
        e2 = new T.Vector3().subVectors(D, A),
        nn = e1.cross(e2).normalize();
      const ids = [A, B, C, D].map((p, i) =>
        stone.put(
          p,
          nn,
          uv[i][0],
          uv[i][1],
          tint.map((v) => v * ao[i]),
          layer,
        ),
      );
      stone.at.i.push(ids[0], ids[1], ids[2], ids[0], ids[2], ids[3]);
    };
    const along = b.x * Math.cos(b.yaw) - b.z * Math.sin(b.yaw);
    for (let i = 0; i < n; i++) {
      const u0 = along + pts[i][0][0],
        u1 = along + pts[i + 1][0][0];
      for (let r = 0; r < 7; r++) {
        const [A, B, C, D] = [
          pts[i][r],
          pts[i + 1][r],
          pts[i + 1][r + 1],
          pts[i][r + 1],
        ];
        const flat = r === 3;
        const uv = [A, B, C, D].map((p, q) => [
          q === 0 || q === 3 ? u0 : u1,
          flat ? p[2] : p[1],
        ]);
        const dark = (p) =>
          p[1] < b.foot + 0.5 ? 0.55 : p[1] < b.foot + 0.9 ? 0.85 : 1;
        quad(
          world(A),
          world(B),
          world(C),
          world(D),
          uv,
          [A, B, C, D].map(dark),
        );
      }
    }
    for (const [i, flip] of [
      [0, false],
      [n, true],
    ]) {
      const ring = pts[i].map(world);
      for (let r = 0; r < 3; r++) {
        const q = [ring[r], ring[r + 1], ring[6 - r], ring[7 - r]];
        const uv = [pts[i][r], pts[i][r + 1], pts[i][6 - r], pts[i][7 - r]].map(
          (p) => [p[2], p[1]],
        );
        if (flip) {
          q.reverse();
          uv.reverse();
        }
        quad(...q, uv, [0.7, 0.95, 0.95, 0.7]);
      }
    }
    // Fallen stones at the foot.
    for (let k = rnd() < 0.7 ? 2 : 0; k > 0; k--) {
      const p = frame(
        between(-b.hx, b.hx),
        (rnd() < 0.5 ? -1 : 1) * (b.hz + between(0.1, 0.7)),
      );
      const s = between(0.09, 0.24);
      kit.add(
        "boulder" + Math.floor(rnd() * 5),
        p.x,
        H(p.x, p.z) - s * 0.2,
        p.z,
        rnd() * 6,
        s,
      );
    }
    marks.push({
      x: b.x,
      z: b.z,
      box: [b.hx, b.hz],
      yaw: b.yaw,
      shade: 120,
      wear: 0,
    });
  }

  function rubble(b) {
    // A slumped heap: one large block and what broke off it.
    const s = Math.max(b.hx, b.hz);
    const t = new T.Quaternion().setFromEuler(
      new T.Euler(between(-0.3, 0.3), 0, between(-0.3, 0.3)),
    );
    kit.add(
      "boulder" + Math.floor(rnd() * 5),
      b.x,
      b.foot - b.hy * 0.3,
      b.z,
      b.yaw,
      [b.hx * 1.15, (b.hy * 2.3) / 0.9, b.hz * 1.15],
      0xffffff,
      t,
    );
    for (let k = 0; k < 4; k++) {
      const a = rnd() * 6.28,
        q = s * between(0.7, 1.5),
        r = between(0.12, 0.34);
      const x = b.x + Math.sin(a) * q,
        z = b.z + Math.cos(a) * q;
      kit.add(
        "boulder" + Math.floor(rnd() * 5),
        x,
        H(x, z) - r * 0.3,
        z,
        rnd() * 6,
        [r, r * 0.8, r * 1.2],
      );
    }
    shade(b.x, b.z, s * 1.9, 110, 160, 60);
  }

  function palisade(b, height = null, spacing = 0.235) {
    const frame = framed(b.x, b.z, b.yaw);
    const n = Math.round((b.hx * 2) / spacing);
    for (let i = 0; i < n; i++) {
      const lx = -b.hx + (i + 0.5) * ((b.hx * 2) / n);
      const p = frame(lx + between(-0.02, 0.02), between(-0.035, 0.035));
      const g = H(p.x, p.z);
      // Each log stands in its own ground and is cut to the panel's height, more or less.
      const top = height
        ? g + height + between(-0.13, 0.12)
        : Math.max(g + 1.35, Math.min(g + 2.6, b.top + between(-0.16, 0.16)));
      const t = new T.Quaternion().setFromEuler(
        new T.Euler(between(-0.025, 0.025), 0, between(-0.02, 0.02)),
      );
      const w = between(0.9, 1.12);
      kit.add(
        "log" + Math.floor(rnd() * 2),
        p.x,
        g - 0.05,
        p.z,
        rnd() * 6.28,
        [w, top - g + 0.05, w],
        0xffffff,
        t,
      );
    }
    // Two rails lashed along the back, following the ground.
    const spans = Math.max(1, Math.round((b.hx * 2) / 3));
    const w = (b.hx * 2) / spans;
    const reach = height ?? 1.75;
    for (let s = 0; s < spans; s++) {
      const x0 = -b.hx + s * w,
        a = frame(x0, -0.17),
        c = frame(x0 + w, -0.17);
      const ya = H(a.x, a.z),
        yc = H(c.x, c.z);
      for (const q of [0.3, 0.74]) {
        const A = new T.Vector3(a.x, ya + reach * q, a.z),
          C = new T.Vector3(c.x, yc + reach * q, c.z);
        const d = new T.Vector3().subVectors(C, A);
        const o = new T.Object3D();
        o.position.addVectors(A, C).multiplyScalar(0.5);
        o.quaternion.setFromUnitVectors(
          new T.Vector3(1, 0, 0),
          d.clone().normalize(),
        );
        o.scale.set(d.length(), 1, 1);
        o.updateMatrix();
        kit.push("rail", o.matrix);
        for (const e of [0.08, 0.5, 0.92]) {
          const l = A.clone().lerp(C, e);
          kit.add(
            "lashing",
            l.x + Math.sin(b.yaw) * 0.09,
            l.y,
            l.z + Math.cos(b.yaw) * 0.09,
            b.yaw,
          );
        }
      }
      // A raking strut behind every other post.
      if (!height || s % 2 === 0) {
        const m = frame(x0 + w / 2, -0.2),
          f = frame(x0 + w / 2, -1.25);
        const A = new T.Vector3(f.x, H(f.x, f.z) - 0.1, f.z),
          C = new T.Vector3(m.x, H(m.x, m.z) + reach * 0.74, m.z);
        const d = new T.Vector3().subVectors(C, A);
        const o = new T.Object3D();
        o.position.addVectors(A, C).multiplyScalar(0.5);
        o.quaternion.setFromUnitVectors(
          new T.Vector3(1, 0, 0),
          d.clone().normalize(),
        );
        o.scale.set(d.length(), 1.1, 1.1);
        o.updateMatrix();
        kit.push("rail", o.matrix);
      }
    }
    marks.push({
      x: b.x,
      z: b.z,
      box: [b.hx, 0.14],
      yaw: b.yaw,
      shade: 130,
      wear: 40,
    });
  }

  function tent(b) {
    const team = b.stone.includes("Crusaders") ? 0 : 1;
    const big = b.hz > 3.5;
    // The door looks away from the hill behind it; the box is symmetrical, so either end will do.
    const s = [b.hx / (big ? 3.2 : 2), 1, b.hz / (big ? 4.5 : 2.6)];
    const y = H(b.x, b.z);
    kit.add(big ? "tent_big" : "tent_small", b.x, y, b.z, b.yaw, s, DYES[team]);
    if (big)
      for (const e of [-1.34, 1.34]) {
        const p = framed(b.x, b.z, b.yaw)(0, e * s[2]);
        flags.push({
          x: p.x,
          y: y + 4.72,
          z: p.z,
          yaw: b.yaw,
          kind: "pennon",
          team,
          size: 1,
        });
      }
    marks.push({
      x: b.x,
      z: b.z,
      box: [b.hx - 0.2, b.hz - 0.2],
      yaw: b.yaw,
      shade: 130,
      wear: 140,
    });
    shade(b.x, b.z, b.hz + 2.6, 26, 0, 120);
  }

  const arenaY = field.arena ? H(0, 0) : 0;
  for (const b of blocks) {
    if (b.kind === "Wall") wall(b);
    else if (b.kind === "Tower") tower(b);
    else if (b.kind === "Keep") keep(b);
    else if (b.kind === "House") house(b);
    else if (b.kind === "Dome") dome(b);
    else if (b.kind === "Merlon") {
      const basalt = b.stone === "Basalt";
      kit.add(
        basalt ? "merlon_basalt" : "merlon",
        b.x,
        b.foot + 0.38,
        b.z,
        b.yaw,
        [b.hx / 0.5, (b.hy * 2 - 0.38) / 1.1, b.hz / 0.3],
      );
    } else if (b.kind === "FieldWall") fieldWall(b);
    else if (b.kind === "Rubble") rubble(b);
    else if (b.kind === "Palisade") palisade(b, b.hx > 10 ? 1.5 : null);
    else if (b.kind === "Tent") tent(b);
    else {
      stone.cell(b.x, b.z);
      shell(b, L.ashlar, LOOK.Ashlar[2]);
      const f = framed(b.x, b.z, b.yaw);
      stone.flat(
        [f(-b.hx, b.hz), f(b.hx, b.hz), f(b.hx, -b.hz), f(-b.hx, -b.hz)],
        b.top,
        L.ashlar,
        LOOK.Ashlar[2],
      );
    }
  }

  // ---- props -------------------------------------------------------------------------------
  const pick = (...a) => a[Math.floor(rnd() * a.length)];
  for (const [[x, y, z], s, kind, yaw] of field.props) {
    switch (kind) {
      case "Olive":
        kit.add(
          pick("olive0", "olive1"),
          x,
          y,
          z,
          yaw,
          s * between(0.95, 1.12),
        );
        shade(x, z, 2.6 * s, 70, 60);
        break;
      case "Oak":
        kit.add(pick("oak0", "oak1"), x, y, z, yaw, s * between(0.8, 1.02));
        shade(x, z, 3.6 * s, 85, 70);
        break;
      case "Acacia":
        kit.add("acacia", x, y, z, yaw, s * between(0.95, 1.15));
        shade(x, z, 2.4 * s, 45, 30);
        break;
      case "Cypress":
        kit.add("cypress", x, y, z, yaw, [s, s * between(0.9, 1.15), s]);
        shade(x, z, 1.4 * s, 80, 90);
        break;
      case "Palm":
        kit.add(pick("palm0", "palm1"), x, y, z, yaw, s * between(1, 1.25));
        shade(x, z, 1.7 * s, 50, 60);
        break;
      case "Scrub":
        kit.add(
          field.biome === "Green" || field.biome === "Coastal"
            ? pick("scrub2", "scrub2", "scrub0")
            : pick("scrub0", "scrub0", "scrub1"),
          x,
          y,
          z,
          yaw,
          s * between(0.85, 1.3),
          0xffffff,
          lean(x, z, 0.7),
        );
        shade(x, z, 0.95 * s, 80, 200);
        break;
      case "Thistle":
        kit.add("thistle", x, y, z, yaw, s * between(0.8, 1.15));
        break;
      case "Rock":
      case "Boulder": {
        const r = (kind === "Rock" ? 0.68 : 1.5) * s;
        kit.add(
          "boulder" + Math.floor(rnd() * 5),
          x,
          y - r * 0.24,
          z,
          yaw,
          [r * between(0.9, 1.1), r * between(0.8, 1.15), r],
          0xffffff,
          lean(x, z),
        );
        shade(x, z, r * 1.5, 120, 200);
        // Smaller stones lie where the great one split.
        for (let k = kind === "Boulder" ? 3 : 1; k > 0; k--) {
          const a = rnd() * 6.28,
            q = r * between(1.0, 1.7),
            t = r * between(0.1, 0.3),
            px = x + Math.sin(a) * q,
            pz = z + Math.cos(a) * q;
          kit.add(
            "boulder" + Math.floor(rnd() * 5),
            px,
            H(px, pz) - t * 0.25,
            pz,
            rnd() * 6,
            t,
          );
        }
        break;
      }
      case "Haystack":
        kit.add("haystack", x, y, z, yaw, s, 0xffffff, lean(x, z, 0.5));
        shade(x, z, 1.7 * s, 120, 255);
        break;
      case "Crops": {
        // Drilled rows of ripe wheat, each stand on its own ground.
        const f = framed(x, z, yaw);
        for (let j = 0; j < 13; j++)
          for (let i = 0; i < 18; i++) {
            const p = f(
              -3.9 + i * 0.46 + between(-0.08, 0.08),
              -2.9 + j * 0.48 + between(-0.06, 0.06),
            );
            kit.add("wheat", p.x, H(p.x, p.z), p.z, yaw + between(-0.5, 0.5), [
              between(0.85, 1.1),
              between(0.8, 1.05),
              1,
            ]);
          }
        marks.push({ x, z, box: [3.7, 2.7], yaw, shade: 90, wear: 0 });
        break;
      }
      case "Brazier":
        kit.add("brazier", x, y, z, yaw, s);
        fires.push([x, y + 0.86 * s, z]);
        shade(x, z, 0.8, 140, 200);
        break;
      case "Trebuchet":
      case "Mangonel":
        kit.add(kind.toLowerCase(), x, y, z, yaw, s, 0xffffff, lean(x, z));
        shade(x, z, kind === "Trebuchet" ? 3.6 : 2.4, 90, 255, 200);
        break;
      case "WeaponRack":
        kit.add("rack", x, y, z, yaw, s, DYES[teamAt(x, z)]);
        shade(x, z, 1.3, 80, 200, 90);
        break;
      case "Stall":
        kit.add(
          "stall",
          x,
          y,
          z,
          yaw,
          s,
          CLOTHS[Math.floor(rnd() * CLOTHS.length)],
        );
        shade(x, z, 2.1, 90, 255, 90);
        break;
      default: {
        if (kind.startsWith("Banner")) {
          const team = kind.includes("Crusaders") ? 0 : 1;
          kit.add("pole", x, y, z, yaw, s * 0.95);
          flags.push({
            x,
            y: y + 5.1 * s * 0.95,
            z,
            yaw,
            kind: "banner",
            team,
            size: s * 0.95,
          });
          shade(x, z, 0.8, 90, 200);
          break;
        }
        const name = {
          Crate: "crate",
          Barrel: "barrel",
          Sacks: "sacks",
          Jars: "jars",
          Cart: "cart",
          Well: "well",
          Woodpile: "woodpile",
        }[kind];
        if (!name) break;
        kit.add(
          name,
          x,
          y,
          z,
          yaw,
          s,
          0xffffff,
          lean(x, z, name === "well" ? 0 : 0.8),
        );
        shade(
          x,
          z,
          { cart: 1.7, well: 1.8, sacks: 1.2, woodpile: 1.2 }[name] ?? 0.95,
          130,
          255,
          60,
        );
      }
    }
  }
  function teamAt(x, z) {
    let best = 0,
      d = 1e9;
    for (const b of blocks)
      if (b.kind === "Tent") {
        const q = (b.x - x) ** 2 + (b.z - z) ** 2;
        if (q < d) {
          d = q;
          best = b.stone.includes("Crusaders") ? 0 : 1;
        }
      }
    return best;
  }

  // The points a side can take: a standard in the ground and trodden earth round it.
  const owned = [];
  for (const [p, , owner] of field.arena ? [] : state.points) {
    kit.add("pole", p[0], p[1], p[2], 0.4, 1.06);
    owned.push(flags.length);
    flags.push({
      x: p[0],
      y: p[1] + 5.12 * 1.06,
      z: p[2],
      yaw: 0.4,
      kind: "banner",
      team: owner ?? 2,
      size: 1.06,
    });
    shade(p[0], p[2], 6.5, 30, 60, 150);
    shade(p[0], p[2], 0.9, 110, 200, 0);
  }

  // ---- the arena: lists pitched in a camp -----------------------------------------------------
  if (field.arena) {
    const mine = state.team,
      ring = field.lists ?? 19,
      // What lies further out in wider lists, and what is strung along their sides.
      more = ring - 19,
      wide = ring / 19;
    // Which side's camp lies at an angle: the player's behind them (+z).
    const side = (z) => (z > 0 ? mine : 1 - mine);
    shade(0, 0, ring - 2, 0, 255, 200);
    shade(0, 0, 9 * wide, 14, 255, 120);
    marks.push({
      x: 0,
      z: 0,
      box: [ring + 1.5, ring + 1.5],
      yaw: 0,
      shade: 0,
      wear: 60,
    });
    const place = (name, x, z, yaw, size = 1, dye, tilt = 0.8) => {
      kit.add(
        name,
        x,
        H(x, z),
        z,
        yaw,
        size,
        dye,
        tilt ? lean(x, z, tilt) : null,
      );
    };
    for (let i = 0; i < 4; i++) {
      const t = (i * Math.PI) / 2,
        s = Math.sin(t),
        c = Math.cos(t);
      const at = (along, out) => [s * out + c * along, c * out - s * along];
      // Standards at the rail, taller at the corners.
      const poles = 2 * Math.round(2 * wide);
      for (let k = 0; k < poles; k++) {
        const along = k ? ((k * 2) / poles - 1) * (ring - 0.2) : 0.4 - ring;
        const [x, z] = at(along, ring + 0.45);
        const team = Math.abs(z) < 3 ? (rnd() < 0.5 ? 0 : 1) : side(z);
        const size = k ? 0.92 : 1.12;
        kit.add("pole", x, H(x, z), z, t + Math.PI, size);
        flags.push({
          x,
          y: H(x, z) + 5.12 * size,
          z,
          yaw: t + Math.PI,
          kind: "banner",
          team,
          size,
        });
        shade(x, z, 0.7, 90, 200);
      }
      // Benches for those who watch, stakes and tethering between them.
      for (const along of [-14, -5, 5, 14]) {
        const [x, z] = at(along * wide + between(-0.6, 0.6), ring + 2.6);
        place("bench", x, z, t + Math.PI, 1);
        shade(x, z, 1.7, 80, 160, 160);
      }
      // Goods and arms against the outside.
      const goods = [
        "rack",
        "barrel",
        "sheaves",
        "crate",
        "sacks",
        "rack",
        "jars",
        "woodpile",
      ];
      for (let k = 0; k < 8; k++) {
        const [x, z] = at(
          (-17 + k * 4.7) * wide + between(-0.8, 0.8),
          ring + between(5.0, 6.4),
        );
        const name = goods[(k + i * 3) % goods.length];
        place(
          name,
          x,
          z,
          t + Math.PI + between(-0.5, 0.5),
          between(0.92, 1.05),
          DYES[side(z)],
        );
        shade(x, z, 1.2, 100, 220, 60);
      }
      // Tents facing the lists, a pavilion in the middle of each side.
      for (const [along, out, name] of [
        [0, 30.5, "tent_big"],
        [-11.5, 29.5, "tent_bell"],
        [11.5, 29.2, "tent_small"],
        [-21, 28.5, "tent_small"],
        [21.5, 30, "tent_bell"],
        [-7, 40, "tent_small"],
        [6, 41, "tent_bell"],
        [18, 40, "tent_small"],
      ]) {
        const [x, z] = at(
          along * wide + between(-0.7, 0.7),
          out + more + between(-0.5, 0.8),
        );
        if (
          blocks.some(
            (b) =>
              b.kind !== "Palisade" &&
              Math.hypot(b.x - x, b.z - z) < Math.max(b.hx, b.hz) + 5,
          )
        )
          continue;
        const team = Math.abs(z) < 12 ? (x > 0 ? mine : 1 - mine) : side(z);
        const yaw = t + Math.PI + between(-0.14, 0.14);
        kit.add(
          name,
          x,
          H(x, z) - 0.03,
          z,
          yaw,
          1,
          DYES[team],
          lean(x, z, 0.6),
        );
        shade(x, z, 5.2, 34, 0, 130);
        marks.push({ x, z, box: [2, 2.4], yaw, shade: 120, wear: 120 });
        if (name === "tent_big")
          for (const e of [-1.34, 1.34]) {
            const p = framed(x, z, yaw)(0, e);
            flags.push({
              x: p.x,
              y: H(x, z) + 4.7,
              z: p.z,
              yaw,
              kind: "pennon",
              team,
              size: 1.1,
            });
          }
        if (name === "tent_bell")
          flags.push({
            x,
            y: H(x, z) + 4.42,
            z,
            yaw,
            kind: "pennon",
            team,
            size: 0.95,
          });
      }
      for (const [along, out, name] of [
        [-16.5, 24.6, "campfire"],
        [6, 25.6, "brazier"],
        [16.5, 24.2, i % 2 ? "cart" : "haystack"],
        [-5.6, 25.4, i % 2 ? "haystack" : "cart"],
      ]) {
        const [x, z] = at(along * wide, out + more);
        place(name, x, z, t + between(0, 6), name === "haystack" ? 0.8 : 1);
        shade(x, z, 1.5, 120, 255, 120);
        if (name === "campfire" || name === "brazier")
          fires.push([x, H(x, z) + (name === "brazier" ? 0.86 : 0.24), z]);
      }
      // Hedges of stakes at the corners of the camp.
      for (const [along, out] of [
        [27, 27.5],
        [30.2, 25],
      ]) {
        const [x, z] = at(along + more, out + more);
        place("stakes", x, z, t + 0.75);
        shade(x, z, 1.5, 60, 200, 60);
      }
    }
  }

  kit.finish();
  stone.finish();
  const standards = new Flags(scene, flags);
  return {
    kit,
    stone,
    marks,
    fires,
    flags: standards,
    arenaY,
    setOwner(i, team) {
      standards.setTeam(owned[i], team);
    },
    update(camera) {
      kit.update(camera);
    },
    dispose() {
      kit.dispose();
      stone.dispose();
      standards.dispose();
    },
  };
}

// ---- cloth ---------------------------------------------------------------------------------
/** The arms: gules and argent crosses, a green field with a crescent, undyed linen. */
function heraldry() {
  const W = 256,
    HH = 512,
    c = document.createElement("canvas");
  c.width = W * 4;
  c.height = HH * 2;
  const g = c.getContext("2d");
  const cloth = (x, y, w, h, color) => {
    g.fillStyle = color;
    g.fillRect(x, y, w, h);
  };
  const cross = (x, y, s, w, color) => {
    g.fillStyle = color;
    // Potent arms: a bar across each end.
    g.fillRect(x - w / 2, y - s, w, s * 2);
    g.fillRect(x - s, y - w / 2, s * 2, w);
    for (const [a, b] of [
      [0, -1],
      [0, 1],
      [-1, 0],
      [1, 0],
    ])
      g.fillRect(
        x + a * s - (b ? w * 1.25 : w / 2),
        y + b * s - (a ? w * 1.25 : w / 2),
        b ? w * 2.5 : w,
        a ? w * 2.5 : w,
      );
  };
  const crescent = (x, y, r, color, field) => {
    g.fillStyle = color;
    g.beginPath();
    g.arc(x, y, r, 0, 7);
    g.fill();
    g.fillStyle = field;
    g.beginPath();
    g.arc(x + r * 0.3, y - r * 0.24, r * 0.82, 0, 7);
    g.fill();
  };
  // Crusaders: linen with a red cross potent between crosslets, red chief and hem.
  cloth(0, 0, W, HH, "#c9bb9d");
  cross(W / 2, 215, 78, 27, "#8e2417");
  for (const [a, b] of [
    [-1, -1],
    [1, -1],
    [-1, 1],
    [1, 1],
  ])
    cross(W / 2 + a * 62, 215 + b * 66, 15, 8, "#8e2417");
  cloth(0, 0, W, 44, "#8e2417");
  cloth(0, 380, W, 30, "#8e2417");
  // Saracens: green with a gold crescent, bands of script-like tracery.
  cloth(W, 0, W, HH, "#1d4b3c");
  cloth(W, 0, W, 40, "#b48c43");
  cloth(W, 372, W, 34, "#b48c43");
  crescent(W * 1.5 - 8, 200, 66, "#c9a35a", "#1d4b3c");
  g.strokeStyle = "#1d4b3c";
  g.lineWidth = 5;
  g.lineJoin = "round";
  for (const y of [20, 389]) {
    g.beginPath();
    for (let x = 6; x < W; x += 7)
      g.lineTo(W + x, y + Math.sin(x * 0.9) * 8 * Math.cos(x * 0.31));
    g.stroke();
  }
  // Nobody's: weathered linen with an ochre border.
  cloth(W * 2, 0, W, HH, "#b9a681");
  g.strokeStyle = "#8a6a38";
  g.lineWidth = 12;
  g.strokeRect(W * 2 + 16, 16, W - 32, 400);
  // Pennons, laid along x in the lower half.
  for (const [i, a, b] of [
    [0, "#8e2417", "#c9bb9d"],
    [1, "#1d4b3c", "#c9a35a"],
    [2, "#b9a681", "#8a6a38"],
  ]) {
    cloth(i * W, HH, W, HH, a);
    cloth(i * W, HH + HH * 0.42, W, HH * 0.16, b);
  }
  // Swallow tails and pennon points are cut, not painted.
  g.globalCompositeOperation = "destination-out";
  g.beginPath();
  for (let i = 0; i < 3; i++) {
    g.moveTo(i * W, HH);
    g.lineTo(i * W + W / 2, HH - 88);
    g.lineTo((i + 1) * W, HH);
    g.moveTo((i + 1) * W, HH);
    g.lineTo((i + 1) * W, HH * 2);
    g.lineTo(i * W, HH * 2);
    g.lineTo((i + 1) * W - 6, HH * 1.5);
    g.lineTo(i * W, HH);
  }
  g.fill();
  g.globalCompositeOperation = "source-atop";
  // Sun-faded, stained, seamed.
  for (let i = 0; i < 260; i++) {
    const x = (i * 197) % c.width,
      y = (i * 331) % c.height,
      r = 14 + ((i * 53) % 60);
    const s = g.createRadialGradient(x, y, 0, x, y, r);
    const dark = i % 3;
    s.addColorStop(0, dark ? "rgba(58,40,22,.09)" : "rgba(255,240,205,.08)");
    s.addColorStop(1, "rgba(60,40,20,0)");
    g.fillStyle = s;
    g.fillRect(x - r, y - r, r * 2, r * 2);
  }
  g.fillStyle = "rgba(40,28,16,.20)";
  for (let i = 0; i < 3; i++) g.fillRect(i * W + W * 0.5, 0, 2, HH);
  const t = new T.CanvasTexture(c);
  t.colorSpace = T.SRGBColorSpace;
  t.anisotropy = 4;
  t.flipY = false;
  return t;
}

/** Every banner and pennon in one draw: the wind and the owner's arms live in the shader. */
class Flags {
  constructor(scene, list) {
    this.map = heraldry();
    const g = new T.PlaneGeometry(1, 1, 10, 18);
    const n = Math.max(1, list.length);
    this.look = new T.InstancedBufferAttribute(new Float32Array(n * 3), 3);
    g.setAttribute("look", this.look);
    this.material = new T.MeshStandardMaterial({
      map: this.map,
      side: T.DoubleSide,
      shadowSide: T.DoubleSide,
      alphaTest: 0.5,
      alphaToCoverage: true,
      roughness: 0.92,
    });
    const move = `
 float free, u01 = uv.x, v01 = 1. - uv.y;
 vec3 seat = instanceMatrix[3].xyz;
 float gust = .55 + .45 * sin(windTime * .6 - dot(seat.xz, vec2(.05, .037)));
 float phase = windTime * 3.1 + dot(seat.xz, vec2(1.7, 2.3));
 if (look.y < .5) {
   // A banner hangs from its yard: still at the top, lifting and rippling toward the hem.
   free = v01 * v01;
   float wave = sin(v01 * 5.5 - phase + u01 * 1.8) * .55 + sin(v01 * 11. - phase * 1.7 - u01 * 2.6) * .22;
   transformed = vec3((u01 - .5) * 1.12 * (1. - .05 * v01), -v01 * 2.35 * (1. - .06 * gust * v01), free * (.10 + .34 * gust) + v01 * wave * (.08 + .11 * gust) + .045 * sin(u01 * 15.7 + v01 * 2.) * (.35 + .65 * v01));
 } else {
   // A pennon streams from its pole.
   free = u01;
   float wave = sin(u01 * 7. - phase * 1.9) * .5 + sin(u01 * 13. - phase * 2.7 + v01 * 2.) * .2;
   transformed = vec3(.03 + u01 * 1.05, (.5 - v01) * .42 - free * free * (.42 - .34 * gust), free * wave * .15);
 }`;
    const patch = (s) => {
      s.uniforms.windTime = wind;
      s.vertexShader = s.vertexShader
        .replace(
          "#include <common>",
          "#include <common>\nattribute vec3 look; uniform float windTime; varying vec3 vCloth;",
        )
        .replace(
          "#include <uv_vertex>",
          `#include <uv_vertex>
 vMapUv = vec2((look.x + clamp(uv.x, .01, .99)) * .25, (look.y + clamp(1. - uv.y, .005, .995)) * .5);`,
        )
        .replace("#include <begin_vertex>", "#include <begin_vertex>\n" + move)
        .replace(
          "#include <project_vertex>",
          "#include <project_vertex>\n vCloth = (modelViewMatrix * instanceMatrix * vec4(transformed, 1.)).xyz;",
        );
    };
    this.material.onBeforeCompile = (s) => {
      patch(s);
      s.fragmentShader = s.fragmentShader
        .replace("#include <common>", "#include <common>\nvarying vec3 vCloth;")
        .replace(
          "#include <normal_fragment_begin>",
          `float faceDirection = gl_FrontFacing ? 1. : -1.;
 // The cloth's own folds light it.
 vec3 normal = normalize(cross(dFdx(vCloth), dFdy(vCloth)));
 vec3 nonPerturbedNormal = normal;`,
        )
        .replace(
          "#include <lights_fragment_end>",
          `#include <lights_fragment_end>
#if NUM_SUN_LIGHTS > 0
 reflectedLight.directDiffuse += diffuseColor.rgb * sunLights[0].color * max(0., -dot(normal, sunLights[0].direction)) * .13;
#endif`,
        );
    };
    this.depth = new T.MeshDepthMaterial({
      map: this.map,
      alphaTest: 0.5,
      side: T.DoubleSide,
    });
    this.depth.onBeforeCompile = (s) => patch(s);
    this.mesh = new T.InstancedMesh(g, this.material, n);
    this.mesh.customDepthMaterial = this.depth;
    this.mesh.count = list.length;
    this.mesh.castShadow = this.mesh.receiveShadow = true;
    this.mesh.frustumCulled = false;
    const o = new T.Object3D();
    list.forEach((f, i) => {
      o.position.set(f.x, f.y, f.z);
      o.rotation.set(0, f.yaw, 0);
      if (f.kind === "pennon") {
        // Pennons fly down the wind whatever they are pitched on.
        o.rotation.y = 0.5 + Math.sin(f.x + f.z) * 0.25;
      } else
        o.position.add(
          new T.Vector3(Math.sin(f.yaw), 0, Math.cos(f.yaw)).multiplyScalar(
            0.07 * f.size,
          ),
        );
      o.scale.setScalar(f.size);
      o.updateMatrix();
      this.mesh.setMatrixAt(i, o.matrix);
      this.look.setXYZ(i, f.team, f.kind === "pennon" ? 1 : 0, 0);
    });
    scene.add(this.mesh);
  }
  setTeam(i, team) {
    if (this.look.getX(i) === team) return;
    this.look.setX(i, team);
    this.look.needsUpdate = true;
  }
  dispose() {
    this.mesh.geometry.dispose();
    this.mesh.dispose();
    this.material.dispose();
    this.depth.dispose();
    this.map.dispose();
  }
}
