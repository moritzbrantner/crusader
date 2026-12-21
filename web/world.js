import * as T from "three";
import { Fighter } from "./fighters.js";
const vec = (...v) => new T.Vector3(...v);
const loader = new T.TextureLoader();
function texture(name, n = 1, normal = false) {
  const t = loader.load("textures/" + name + ".jpg");
  t.wrapS = t.wrapT = T.RepeatWrapping;
  t.repeat.set(n, n);
  t.anisotropy = 4;
  if (!normal) t.colorSpace = T.SRGBColorSpace;
  return t;
}
const sand = texture("sand"),
  sandNormal = texture("sand_n", 1, true),
  stone = texture("ashlar"),
  wood = texture("planks");
const paint = (color, map = null) =>
  new T.MeshStandardMaterial({ color, map, roughness: 0.92 });
const box = new T.BoxGeometry(),
  ball = new T.IcosahedronGeometry(1, 1),
  spike = new T.ConeGeometry(1, 1, 7),
  post = new T.CylinderGeometry(1, 1, 1, 8);
const mats = {
  stone: paint(0xe4cca5, stone),
  wood: paint(0x926447, wood),
  leaf: paint(0x536238),
  bush: paint(0x8a8342),
  rock: paint(0x948267),
  canvas: paint(0xdac6a0),
  dark: paint(0x433425),
  brass: paint(0xc79748),
};
const sea = paint(0x358495);
const sides = [0xa62c1e, 0x066e66, 0xe6c990];
function banner(team) {
  const c = document.createElement("canvas");
  c.width = 128;
  c.height = 256;
  const g = c.getContext("2d");
  g.fillStyle = ["#a12419", "#00615a", "#b69c67"][team];
  g.fillRect(0, 0, 128, 256);
  g.fillStyle = "#ffe1a0";
  g.strokeStyle = g.fillStyle;
  g.lineWidth = 5;
  g.strokeRect(8, 8, 112, 240);
  if (team === 0) {
    g.fillRect(54, 41, 20, 124);
    g.fillRect(22, 79, 84, 21);
  }
  if (team === 1) {
    g.beginPath();
    g.arc(61, 97, 42, 0, 7);
    g.fill();
    g.fillStyle = "#00615a";
    g.beginPath();
    g.arc(76, 88, 36, 0, 7);
    g.fill();
  }
  const map = new T.CanvasTexture(c);
  map.colorSpace = T.SRGBColorSpace;
  return new T.MeshStandardMaterial({ map, side: T.DoubleSide });
}
const banners = sides.map((_, i) => banner(i));
const flagShape = new T.PlaneGeometry(1.05, 2.4, 8, 16);
const skyGeo = new T.SphereGeometry(600, 40, 20);
function sky() {
  return new T.Mesh(
    skyGeo,
    new T.ShaderMaterial({
      side: T.BackSide,
      depthWrite: false,
      uniforms: {
        sun: { value: vec(1, 0, 0) },
        high: { value: new T.Color() },
        low: { value: new T.Color() },
        glow: { value: 1 },
      },
      vertexShader:
        "varying vec3 v;void main(){v=position;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}",
      fragmentShader: `varying vec3 v;uniform vec3 high,low,sun;uniform float glow;
 void main(){vec3 d=normalize(v);float c=max(0.,dot(d,sun));vec3 col=mix(low,high,pow(clamp(d.y*1.65,0.,1.),.58));
 col+=vec3(1.,.61,.26)*glow*(.36*pow(c,12.)+1.6*pow(c,340.)+6.*smoothstep(.99965,.99979,c));gl_FragColor=vec4(col,1.);
 #include <tonemapping_fragment>
 #include <colorspace_fragment>
 }`,
    }),
  );
}
export class Field {
  constructor(game, state, assets) {
    const f = (this.field = JSON.parse(game.field()));
    this.assets = assets;
    this.scene = new T.Scene();
    this.scene.fog = new T.FogExp2(0xf4cf97, 0.009);
    this.sky = sky();
    this.scene.add(this.sky);
    this.hemi = new T.HemisphereLight(0xffefd7, 0xcc9468, 1.5);
    this.sun = new T.DirectionalLight(0xffdfae, 3);
    this.sun.castShadow = true;
    this.sun.shadow.mapSize.set(1536, 1536);
    Object.assign(this.sun.shadow.camera, {
      left: -21,
      right: 21,
      bottom: -21,
      top: 21,
      near: 1,
      far: 115,
    });
    this.sun.shadow.camera.updateProjectionMatrix();
    this.sun.shadow.bias = -0.0003;
    this.sun.shadow.normalBias = 0.025;
    this.scene.add(this.hemi, this.sun, this.sun.target);
    const h = game.heights(),
      w = (f.n - 1) * f.cell;
    const geo = new T.PlaneGeometry(w, w, f.n - 1, f.n - 1).rotateX(
      -Math.PI / 2,
    );
    const a = geo.attributes.position,
      uv = geo.attributes.uv,
      colors = [];
    for (let i = 0; i < a.count; i++) {
      a.setY(i, h[i]);
      const x = a.getX(i),
        z = a.getZ(i);
      uv.setXY(i, x / 5, z / 5);
      const m =
        Math.sin(0.16 * x + 0.09 * z) * 0.1 +
        Math.sin(0.21 * z) * 0.09 +
        Math.sin(x * 3 + z) * 0.05;
      colors.push(0.86 + m, 0.76 + m, 0.6 + m);
    }
    geo.setAttribute("color", new T.Float32BufferAttribute(colors, 3));
    geo.computeVertexNormals();
    this.ground = new T.Mesh(
      geo,
      new T.MeshStandardMaterial({
        map: sand,
        normalMap: sandNormal,
        normalScale: new T.Vector2(0.65, 0.65),
        vertexColors: true,
      }),
    );
    this.ground.position.set(f.origin[0] + w / 2, 0, f.origin[1] + w / 2);
    this.ground.receiveShadow = true;
    this.scene.add(this.ground);
    const batches = new Map(),
      tmp = new T.Object3D();
    const add = (shape, mat, x, y, z, sx, sy, sz, yaw = 0) => {
      const key = shape.id + " " + mat.id;
      if (!batches.has(key)) batches.set(key, { shape, mat, items: [] });
      tmp.position.set(x, y, z);
      tmp.scale.set(sx, sy, sz);
      tmp.rotation.set(0, yaw, 0);
      tmp.updateMatrix();
      batches.get(key).items.push(tmp.matrix.clone());
    };
    if (f.sea) add(box, sea, 0, -0.55, 0, w, 1, w);
    for (const [[x, y, z], [dx, dy, dz], yaw, type, material] of f.blocks) {
      const mat =
        material === "Wood"
          ? mats.wood
          : type === "Tent"
            ? mats.canvas
            : mats.stone;
      add(
        type === "Dome" ? ball : box,
        mat,
        x,
        y,
        z,
        dx * 2,
        dy * 2,
        dz * 2,
        yaw,
      );
      if (type === "Tent")
        add(
          spike,
          mats.canvas,
          x,
          y + dy + 0.45,
          z,
          dx * 1.45,
          1.2,
          dz * 1.45,
          yaw,
        );
      if (type === "House")
        add(
          box,
          mats.wood,
          x,
          y + dy,
          z,
          dx * 2 + 0.2,
          0.22,
          dz * 2 + 0.2,
          yaw,
        );
    }
    for (const [[x, y, z], r, type, yaw] of f.props) {
      if (["Olive", "Acacia", "Cypress", "Oak"].includes(type)) {
        const size = type === "Oak" ? 1 : 0.74;
        assets.store.oak.traverse((n) => {
          if (n.isMesh)
            add(
              n.geometry,
              n.material,
              x,
              y - 0.12,
              z,
              r * size,
              r * (type === "Cypress" ? 1.2 : size),
              r * size,
              yaw,
            );
        });
      } else if (type === "Palm") {
        const height = 5;
        add(
          post,
          mats.wood,
          x,
          y + (r * height) / 2,
          z,
          0.2 * r,
          height * r,
          0.2 * r,
        );
        for (let i = 0; i < 7; i++) {
          const t = yaw + i * 0.9;
          add(
            ball,
            mats.leaf,
            x + r * Math.sin(t),
            y + r * (height + 0.16 * Math.cos(i)),
            z + r * Math.cos(t),
            0.45 * r,
            0.17 * r,
            1.9 * r,
            t,
          );
        }
      } else if (type === "Scrub")
        add(ball, mats.bush, x, y, z, r, 0.57 * r, r, yaw);
      else if (type === "Rock" || type === "Boulder") {
        const s = type === "Rock" ? 0.65 * r : 1.55 * r;
        add(ball, mats.rock, x, y, z, s, s * 0.86, s, yaw);
      } else add(box, mats.wood, x, y + 0.55 * r, z, r, 1.1 * r, r, yaw);
    }
    this.flags = [];
    const pole = (x, y, z, side, angle = 0) => {
      add(post, mats.wood, x, y + 2.7, z, 0.066, 5.4, 0.066);
      add(spike, mats.brass, x, y + 5.55, z, 0.13, 0.48, 0.13);
      add(box, mats.brass, x, y + 5.05, z, 1.36, 0.06, 0.06, angle);
      const cloth = new T.Mesh(flagShape, banners[side]);
      cloth.position.set(x, y + 3.83, z);
      cloth.rotation.y = angle;
      cloth.castShadow = true;
      this.scene.add(cloth);
      this.flags.push(cloth);
    };
    if (f.arena) {
      const y = state.actors[state.me].p[1] - 0.04;
      for (let i = 0; i < 4; i++) {
        const t = (i * Math.PI) / 2;
        for (let j = -18; j <= 18; j += 3) {
          const x = Math.sin(t) * 18.8 + Math.cos(t) * j,
            z = Math.cos(t) * 18.8 - Math.sin(t) * j;
          add(post, mats.dark, x, y + 0.97, z, 0.16, 2.15, 0.16);
          add(spike, mats.brass, x, y + 2.21, z, 0.17, 0.36, 0.17);
          if (j % 9 === 0)
            pole(x, y, z, z > 0 ? state.team : 1 - state.team, t);
        }
      }
      for (let i = 0; i < 88; i++) {
        const t = (i * Math.PI) / 44;
        add(
          box,
          mats.canvas,
          Math.sin(t) * 9,
          y + 0.018,
          Math.cos(t) * 9,
          0.49,
          0.022,
          0.1,
          t,
        );
      }
    } else for (const [p, , owner] of state.points) pole(...p, owner ?? 2);
    this.batches = [];
    for (const { shape, mat, items } of batches.values()) {
      const mesh = new T.InstancedMesh(shape, mat, items.length);
      items.forEach((m, i) => mesh.setMatrixAt(i, m));
      mesh.castShadow = mesh.receiveShadow = true;
      this.scene.add(mesh);
      this.batches.push(mesh);
    }
    this.fighters = [];
    this.effects = [];
    this.arrow = new T.InstancedMesh(box, mats.dark, 200);
    this.arrow.count = 0;
    this.arrow.frustumCulled = false;
    this.scene.add(this.arrow);
    this.stone = new T.Mesh(ball, mats.rock);
    this.stone.scale.setScalar(0.6);
    this.scene.add(this.stone);
  }
  light(time, mode, focus) {
    const minute = (time / 60) % 22;
    const elevation =
      mode === 0
        ? 0.23
        : mode === 1
          ? 0.93
          : mode === 2
            ? -0.4
            : minute < 14
              ? 0.14 + 0.82 * Math.sin((Math.PI * minute) / 14)
              : minute < 16
                ? 0.14 - 0.27 * (minute - 14)
                : minute < 20
                  ? -0.4
                  : -0.4 + 0.27 * (minute - 20);
    const day = T.MathUtils.clamp((elevation + 0.3) * 2.5, 0, 1),
      noon = T.MathUtils.clamp((elevation - 0.2) / 0.7, 0, 1);
    const dir = vec(
      mode === 3 ? Math.cos((minute * Math.PI) / 14) : -0.68,
      Math.max(0.18, elevation),
      -0.6,
    ).normalize();
    this.sun.position.copy(focus).addScaledVector(dir, 54);
    this.sun.target.position.copy(focus);
    this.sun.intensity = 0.9 + day * 2.35;
    this.sun.color
      .set(0x95bfff)
      .lerp(new T.Color(0xffc079), day)
      .lerp(new T.Color(0xfff3de), noon);
    this.hemi.intensity = 0.55 + day * 1.17;
    this.hemi.color.set(0x8cb5ff).lerp(new T.Color(0xfff2db), day);
    this.hemi.groundColor.set(0x514774).lerp(new T.Color(0xbe9071), day);
    const u = this.sky.material.uniforms;
    u.sun.value.copy(dir);
    u.glow.value = day;
    u.low.value
      .set(0x425579)
      .lerp(new T.Color(0xffd69a), day)
      .lerp(new T.Color(0xc9e3ed), noon);
    u.high.value
      .set(0x091431)
      .lerp(new T.Color(0x6991ac), day)
      .lerp(new T.Color(0x2773b6), noon);
    this.scene.fog.color.copy(u.low.value);
  }
  update(state, dt, camera, mode) {
    const focus = camera.position;
    this.sky.position.copy(focus);
    this.light(state.time, mode, focus);
    const attr = flagShape.attributes.position;
    for (let i = 0; i < attr.count; i++)
      attr.setZ(
        i,
        (1.2 - attr.getY(i)) *
          0.13 *
          Math.sin(attr.getY(i) * 3 + state.time * 3 + attr.getX(i) * 2),
      );
    attr.needsUpdate = true;
    if (!this.field.arena)
      state.points.forEach(
        ([, , team], i) => (this.flags[i].material = banners[team ?? 2]),
      );
    state.actors.forEach((s, i) => {
      let model = this.fighters[i];
      if (!s) {
        if (model) model.fall(dt);
        return;
      }
      const near = focus.distanceToSquared(vec(...s.p)) < 100 ** 2;
      if (!near) {
        if (model) model.group.visible = false;
        return;
      }
      if (!model || model.dead || model.type !== s.class) {
        model?.dispose();
        model = this.fighters[i] = new Fighter(
          this.assets,
          s,
          this.field.arena || i === state.me,
        );
        this.scene.add(model.group);
      }
      model.group.visible = true;
      model.update(s, dt);
    });
    const a = new T.Object3D();
    a.scale.set(0.026, 0.026, 0.87);
    this.arrow.count = Math.min(200, state.arrows.length);
    for (let i = 0; i < this.arrow.count; i++) {
      const [p, v] = state.arrows[i];
      a.position.fromArray(p);
      a.lookAt(vec(...p).add(vec(...v)));
      a.updateMatrix();
      this.arrow.setMatrixAt(i, a.matrix);
    }
    this.arrow.instanceMatrix.needsUpdate = true;
    this.stone.visible = !!state.stone;
    if (state.stone) this.stone.position.fromArray(state.stone);
    for (const [kind, p] of state.events) {
      if (
        !["parry", "block", "hit", "impact"].includes(kind) ||
        focus.distanceTo(vec(...p)) > 32
      )
        continue;
      const mat = new T.MeshBasicMaterial({
        color: kind === "hit" ? 0xe77033 : 0xffe6a1,
      });
      const burst = new T.InstancedMesh(box, mat, 16);
      this.scene.add(burst);
      this.effects.push({ burst, p: vec(...p), age: 0 });
    }
    this.effects = this.effects.filter((e) => {
      e.age += dt;
      const t = e.age;
      if (t > 0.36) {
        e.burst.removeFromParent();
        e.burst.material.dispose();
        e.burst.dispose();
        return false;
      }
      for (let i = 0; i < 16; i++) {
        a.position
          .copy(e.p)
          .addScaledVector(
            vec(Math.sin(i * 3), Math.cos(i * 13) + 0.6, Math.cos(i * 7)),
            t * 1.7,
          );
        a.position.y -= 4 * t * t;
        a.scale.set(0.013, 0.014, 0.12 * (1 - t / 0.36));
        a.lookAt(e.p);
        a.updateMatrix();
        e.burst.setMatrixAt(i, a.matrix);
      }
      e.burst.instanceMatrix.needsUpdate = true;
      return true;
    });
  }
  dispose() {
    this.fighters.forEach((m) => m.dispose());
    this.batches.forEach((b) => b.dispose());
    this.arrow.dispose();
    this.sun.shadow.dispose();
    this.sky.material.dispose();
    this.ground.geometry.dispose();
    this.ground.material.dispose();
    this.effects.forEach((e) => {
      e.burst.material.dispose();
      e.burst.dispose();
    });
    this.scene.clear();
  }
}
