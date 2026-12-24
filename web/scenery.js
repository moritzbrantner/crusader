// What stands on the battlefield. Masonry is raised around the simulation's own boxes, so
// walls look exactly where they block; everything else is kit pieces in instanced batches
// whose level of detail is picked, and whose far instances are dropped, as the camera moves.
import * as T from "three";
import { Batches } from "./batches.js";
import { Flags } from "./flags.js";
import { LOOK, Masonry, framed } from "./masonry.js";
import { library } from "./surfaces.js";

const UP = new T.Vector3(0, 1, 0);
const DYES = [0x9c2f22, 0x1f5f4c, 0xb08a4e];
const CLOTHS = [0x8f3226, 0x2f5a66, 0xa8772f, 0x5d6b3a, 0x7a3b4c, 0xb59a6a];

function random(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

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
