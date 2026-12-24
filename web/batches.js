// Kit pieces in instanced batches: their level of detail is picked, and those far off or out of
// view are dropped, as the camera moves.
import * as T from "three";
import { library, settings } from "./surfaces.js";

export class Batches {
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
