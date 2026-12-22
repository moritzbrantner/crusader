// A battlefield on screen: ground, scenery, sky and effects around the simulation's state.
import * as T from "three";
import { Fighter, HEAD, shaftGeometry } from "./fighters.js";
import { Effects, Motes } from "./effects.js";
import { Ground, Relief } from "./ground.js";
import { build } from "./scenery.js";
import { Sky } from "./sky.js";
import { library, quality, ready, wind } from "./surfaces.js";

const vec = (...v) => new T.Vector3(...v);
/** Resolves when the scenery's textures and models are loaded; a Field made earlier waits. */
export { ready };

export class Field {
  /** "high", "medium" or "low", from the GPU's name; `?quality=` in the address overrides it. */
  static quality = quality;

  constructor(game, state, assets) {
    this.field = JSON.parse(game.field());
    this.assets = assets;
    this.game = game;
    this.joints = game.joints();
    this.scene = new T.Scene();
    this.relief = new Relief(this.field, game.heights());
    this.sky = new Sky(this.scene);
    this.sun = this.sky.sun;
    this.sky.haze =
      { Coastal: 1.25, Green: 0.95, Arid: 1.1, Desert: 1.35 }[
        this.field.biome
      ] ?? 1;
    this.sky.dust =
      { Coastal: 1, Green: 0.9, Arid: 1.5, Desert: 1.8 }[this.field.biome] ?? 1;
    this.sky.albedo.setRGB(
      ...(this.field.biome === "Green" ? [0.3, 0.28, 0.17] : [0.4, 0.31, 0.21]),
    );
    this.effects = new Effects(this.scene);
    this.effects.ground = (x, z) => this.relief.height(x, z);
    if (this.field.biome === "Green")
      this.effects.dustColor.setRGB(0.5, 0.42, 0.3);
    this.motes = new Motes(this.scene, quality === "low" ? 140 : 420);
    this.fires = [];
    this.fireLights = [];
    for (let i = quality === "low" ? 1 : 2; i > 0; i--) {
      const light = new T.PointLight(0xffa65e, 0, 12, 2);
      this.scene.add(light);
      this.fireLights.push(light);
    }
    this.gust = 0;
    this.initFighters();
    const raise = () => {
      if (this.gone) return;
      this.scenery = build(this.scene, this.field, this.relief, state);
      this.ground = new Ground(
        this.scene,
        game,
        this.field,
        this.relief,
        this.scenery.marks,
      );
      this.fires = this.scenery.fires;
    };
    if (library) raise();
    else {
      // The game may be freed before the assets land; take what the ground needs now.
      const kinds = game.ground();
      game = { ground: () => kinds };
      ready.then(raise);
    }
  }

  // ---- fighters and missiles ---------------------------------------------------------------------
  initFighters() {
    this.fighters = [];
    this.missile = shaftGeometry();
    this.missilePaint = new T.MeshStandardMaterial({
      vertexColors: true,
      roughness: 0.8,
    });
    this.arrow = new T.InstancedMesh(this.missile, this.missilePaint, 200);
    this.arrow.count = 0;
    this.arrow.frustumCulled = false;
    this.stoneShape = new T.IcosahedronGeometry(0.42, 2);
    this.stonePaint = new T.MeshStandardMaterial({
      color: 0x8f826c,
      roughness: 0.95,
    });
    this.stone = new T.Mesh(this.stoneShape, this.stonePaint);
    this.stone.castShadow = true;
    this.stone.visible = false;
    this.scene.add(this.arrow, this.stone);
  }
  updateFighters(state, dt, focus) {
    const far = quality === "low" ? 70 : 120;
    const poses = this.game.pose(dt, ...focus.toArray(), far);
    const block = HEAD + this.joints * 16;
    for (let i = 0; i < state.actors.length; i++) {
      const pose = poses.subarray(i * block, (i + 1) * block);
      const s = state.actors[i];
      let model = this.fighters[i];
      if (
        s &&
        (!model || model.type !== s.class || (s.mount !== null && !model.horse))
      ) {
        if (!pose[0]) continue;
        model?.dispose();
        model = this.fighters[i] = new Fighter(this.assets, s, this.joints, i);
        this.scene.add(model.group);
      }
      model?.update(
        pose,
        s,
        dt,
        focus,
        quality === "low" ? 18 : 45,
        i === this.eyes,
      );
    }
  }
  updateMissiles(state) {
    const a = new T.Object3D();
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
  }
  /** The simulation's events as particles. `state.events` rows are [kind, position, by, on, …]. */
  updateEvents(state, focus) {
    for (const [kind, p, by, on] of state.events) {
      if (!p || focus.distanceTo(vec(...p)) > (kind === "impact" ? 400 : 45))
        continue;
      const a = state.actors[by]?.p,
        b = state.actors[on]?.p;
      const blow = a && b ? [b[0] - a[0], 0.25, b[2] - a[2]] : null;
      if (kind === "hit") this.effects.emit("blood", p, blow);
      else if (kind === "parry")
        this.effects.emit("sparks", p, blow && [-blow[0], 0.8, -blow[2]]);
      else if (kind === "block")
        this.effects.emit("splinters", p, blow && [-blow[0], 0.6, -blow[2]]);
      else if (kind === "impact") this.effects.emit("impact", p);
      else if (kind === "death") this.effects.emit("dust", p, null, 2);
    }
  }
  disposeFighters() {
    this.fighters.forEach((m) => m?.dispose());
    this.arrow.dispose();
    this.missile.dispose();
    this.missilePaint.dispose();
    this.stoneShape.dispose();
    this.stonePaint.dispose();
    this.game = null;
  }

  // ---- the place --------------------------------------------------------------------------------
  /** Burning things near the camera: flames, a thread of smoke, and light on what is close. */
  updateFires(dt, focus) {
    const near = this.fires
      .map((p) => [focus.distanceToSquared(vec(...p)), p])
      .filter(([d]) => d < 55 ** 2)
      .sort((a, b) => a[0] - b[0]);
    this.flare = (this.flare ?? 0) + dt;
    if (this.flare > 0.045) {
      this.flare = 0;
      near.slice(0, 6).forEach(([d, p]) => {
        this.effects.emit("flame", p, null, 1);
        if (d < 900) this.effects.emit("flame", p, null, 0.7);
        if (Math.random() < 0.13)
          this.effects.emit("smoke", [p[0], p[1] + 0.4, p[2]], null, 0.5);
      });
    }
    const t = this.sky.uniforms.time.value;
    const power = 1 + 5.5 * this.sky.night;
    this.fireLights.forEach((light, i) => {
      const p = near[i]?.[1];
      light.intensity = p
        ? power *
          (0.8 + 0.13 * Math.sin(t * 11 + i) + 0.1 * Math.sin(t * 17.3 + i * 2))
        : 0;
      if (p) light.position.set(p[0], p[1] + 0.35, p[2]);
    });
  }
  /** Now and then the wind lifts dust off bare ground. */
  updateDrift(dt, camera) {
    if (quality === "low") return;
    this.gust -= dt;
    if (this.gust > 0) return;
    this.gust = 0.28 + Math.random() * 0.5;
    const a = Math.random() * 6.28,
      r = 5 + Math.random() * 26;
    const x = camera.position.x + Math.cos(a) * r,
      z = camera.position.z + Math.sin(a) * r;
    const e = this.effects;
    e.floor = this.relief.height(x, z);
    if (this.field.sea && e.floor < 0.5) return;
    e.throw(
      vec(x, e.floor + 0.25, z),
      vec(0.9, 0.05, 0.5),
      5 + Math.random() * 4,
      0.8,
      4.2,
      1,
      e.dustColor,
      0.055,
      -0.01,
      0.1,
      0,
    );
  }
  update(state, dt, camera, mode) {
    const focus = camera.position;
    // Orbiting cameras dive into hillsides; keep the lens above the ground.
    focus.y = Math.max(focus.y, this.relief.height(focus.x, focus.z) + 0.3);
    wind.value = state.time;
    this.sky.update(state.time, mode);
    this.effects.light(
      this.sky.uniforms.sunColor.value,
      this.sky.uniforms.skyLight.value,
    );
    if (this.scenery) {
      if (!this.field.arena)
        state.points.forEach(([, , team], i) =>
          this.scenery.setOwner(i, team ?? 2),
        );
      this.scenery.update(camera);
    }
    this.updateFighters(state, dt, focus);
    this.updateMissiles(state);
    this.updateEvents(state, focus);
    this.updateFires(dt, focus);
    this.updateDrift(dt, camera);
    this.motes.update(
      dt,
      this.sky.uniforms.sunColor.value,
      globalThis.innerHeight ?? 900,
    );
    this.effects.update(dt, camera);
  }
  dispose() {
    this.gone = true;
    this.disposeFighters();
    this.scenery?.dispose();
    this.ground?.dispose();
    this.motes.dispose();
    this.effects.dispose();
    this.sky.dispose();
    this.scene.clear();
  }
}
