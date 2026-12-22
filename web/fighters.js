// The soldiers on screen. Their models and skeleton are made in art/figures; the wasm poses every
// joint around the blade the simulation strikes with, and this only feeds the matrices to the GPU.
import * as T from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { MeshoptDecoder } from "three/addons/libs/meshopt_decoder.module.js";
import { clone } from "three/addons/utils/SkeletonUtils.js";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";

const FIGURES = "figures/";
// Where a rider sits, in the frame of the horse's back (greyhaven-mounts, saddle.seat).
const SADDLE = { joint: "Torso2", at: [0, 0.000645, 0.010167] };
/** Bay, dark bay, grey and chestnut: tints over the model's own bay. */
const COATS = [0xffffff, 0x8f8784, 0xe8e6ea, 0xffc79c];
/** Numbers before each soldier's matrices in Game.pose(). */
export const HEAD = 8;
const LOD = [9, 26];
const TILED = [
  "mail",
  "cloth",
  "quilt",
  "leather",
  "steel",
  "lamellar",
  "wood",
  "hair",
];
// Cloth is seen from inside where a skirt opens.
const TWO_SIDED = ["mail", "cloth", "quilt", "lamellar", "livery"];

const textures = new T.TextureLoader();
function image(name, data = false, wrap = true) {
  const t = textures.load(FIGURES + name + ".webp");
  if (wrap) t.wrapS = t.wrapT = T.RepeatWrapping;
  if (!data) t.colorSpace = T.SRGBColorSpace;
  t.anisotropy = 8;
  t.flipY = false;
  return t;
}
/** Vertex colour tints; its alpha is baked occlusion, for the sky's light more than the sun's. */
function shaded(material) {
  material.vertexColors = true;
  material.onBeforeCompile = (s) => {
    s.fragmentShader = s.fragmentShader.replace(
      "#include <aomap_fragment>",
      `#include <aomap_fragment>
      reflectedLight.indirectDiffuse *= vColor.a;
      reflectedLight.indirectSpecular *= vColor.a * vColor.a;
      reflectedLight.directDiffuse *= mix(1.0, vColor.a, 0.45);
      reflectedLight.directSpecular *= vColor.a;`,
    );
  };
  return material;
}
function wardrobe() {
  const shared = {};
  for (const name of TILED) {
    const orm = image(name + "_r", true);
    shared[name] = shaded(
      new T.MeshStandardMaterial({
        map: image(name),
        normalMap: image(name + "_n", true),
        aoMap: orm,
        roughnessMap: orm,
        metalnessMap: orm,
        roughness: 1,
        metalness: 1,
      }),
    );
  }
  shared.skin = shaded(
    new T.MeshStandardMaterial({ map: image("skin"), roughness: 0.58 }),
  );
  shared.eye = shaded(
    new T.MeshStandardMaterial({
      map: image("eye", false, false),
      roughness: 0.12,
    }),
  );
  shared.void = new T.MeshBasicMaterial({ color: 0x020202 });
  const weave = image("cloth_n", true);
  weave.repeat.set(8, 15);
  shared.livery = (name) =>
    shaded(
      new T.MeshStandardMaterial({
        map: image("livery-" + name),
        normalMap: weave,
        roughness: 0.92,
      }),
    );
  for (const name of TWO_SIDED)
    if (name !== "livery") shared[name].side = T.DoubleSide;
  return shared;
}

/** One class: its geometry by level of detail and material, ready to share between soldiers. */
function outfit(gltf, name, shared) {
  const livery = {};
  const levels = [[], [], []];
  const pelvis = new T.Vector3(),
    whole = new T.Matrix4();
  gltf.scene.traverse((n) => {
    if (!n.isSkinnedMesh) return;
    // Equal levels are stored once and share their geometry; each is unpacked by itself.
    n.geometry = n.geometry.clone();
    let at = n;
    while (at && !/^lod\d/.test(at.name)) at = at.parent;
    const level = +at.name[3];
    const kind = n.material.name;
    let material = shared[kind];
    if (kind === "livery") {
      material = livery.it ??= shared.livery(name);
      material.side = T.DoubleSide;
    }
    // The files are quantized; the way back is folded into the skin's inverse bind matrices.
    const root = n.skeleton.bones[0];
    root.getWorldPosition(pelvis);
    whole.makeTranslation(pelvis).multiply(n.skeleton.boneInverses[0]);
    const packed = n.geometry.attributes.position,
      place = new Float32Array(packed.count * 3),
      p = new T.Vector3();
    for (let i = 0; i < packed.count; i++)
      p.fromBufferAttribute(packed, i)
        .applyMatrix4(whole)
        .toArray(place, i * 3);
    n.geometry.setAttribute("position", new T.BufferAttribute(place, 3));
    levels[level].push({ geometry: n.geometry, material });
  });
  // Shadows need no materials: one plain mesh each for near and far.
  const shade = [1, 2].map((k) =>
    mergeGeometries(
      levels[k].map(({ geometry }) => {
        const g = new T.BufferGeometry();
        for (const a of ["position", "skinIndex", "skinWeight"])
          g.setAttribute(a, geometry.attributes[a]);
        g.setIndex(geometry.index);
        return g;
      }),
    ),
  );
  return { levels, shade };
}

export async function arsenal(renderer) {
  const loader = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder);
  const shared = wardrobe();
  const list = await (await fetch(FIGURES + "figures.json")).json();
  const outfits = {};
  const [stock] = await Promise.all([
    stable(loader, shared),
    ...Object.entries(list).map(async ([name, { file }]) => {
      const slug = file.replace(".glb", "");
      outfits[name] = outfit(
        await loader.loadAsync(FIGURES + file),
        slug,
        shared,
      );
    }),
  ]);
  return { outfits, ...stock, shade: unseen() };
}

/** The horse, its gaits and its coats. */
async function stable(loader, shared) {
  const horse = await loader.loadAsync(FIGURES + "horse.glb");
  const coats = COATS.map((color) =>
    shaded(
      new T.MeshStandardMaterial({
        color,
        map: shared.hair.map,
        normalMap: shared.hair.normalMap,
        normalScale: new T.Vector2(0.35, 0.35),
        roughness: 0.62,
      }),
    ),
  );
  coats[2].color.setRGB(3.4, 4.6, 6.6); // a grey, out of a brown model
  const caparison = shared.livery("horse");
  caparison.side = T.DoubleSide;
  horse.scene.traverse((n) => {
    if (!n.isMesh) return;
    n.castShadow = n.receiveShadow = true;
    n.frustumCulled = false;
    if (n.material.name === "coat") n.material = coats[0];
    if (n.material.name === "caparison") n.material = caparison;
    if (n.material.metalness > 0.8) n.material.metalness = 0.56;
  });
  return {
    horse: horse.scene,
    gaits: Object.fromEntries(horse.animations.map((a) => [a.name, a])),
    coats,
    caparison,
  };
}

/** One horse: it goes at the pace it is told, and lies down when it is killed. */
export class Steed {
  constructor(assets, id, dressed) {
    this.assets = assets;
    this.model = clone(assets.horse);
    const coat = assets.coats[(id * 7) % assets.coats.length];
    this.model.traverse((n) => {
      if (n.material === assets.coats[0]) n.material = coat;
      if (n.material === assets.caparison) n.visible = dressed;
    });
    this.mixer = new T.AnimationMixer(this.model);
    this.seat = new T.Object3D();
    this.seat.position.fromArray(SADDLE.at);
    this.model.getObjectByName(SADDLE.joint).add(this.seat);
    this.place = new T.Vector3();
  }
  play(name, fade = 0.25) {
    const act = this.mixer.clipAction(this.assets.gaits[name]);
    if (act !== this.gait) {
      act.reset().fadeIn(fade).play();
      this.gait?.fadeOut(fade);
      this.gait = act;
    }
    return act;
  }
  /** Returns how far the saddle now lies above its usual height. */
  update(at, heading, speed, dt, rears = false) {
    this.model.position.copy(at);
    this.model.rotation.set(0, heading + Math.PI, 0);
    const name =
      speed > 6.5
        ? "Gallop"
        : speed > 4.2
          ? "Canter"
          : speed > 2.2
            ? "Trot"
            : Math.abs(speed) > 0.35
              ? "Walk"
              : "Ride_Idle";
    if (rears) this.rearing = 1.15;
    this.rearing = (this.rearing ?? 0) - dt;
    if (this.rearing > 0) {
      const act = this.play("Rear", 0.12);
      act.timeScale = 1.7;
    } else {
      const act = this.play(name + "_Loop");
      // Hooves keep to the ground: the clip runs at the horse's own pace.
      const pace = { Gallop: 8, Canter: 5, Trot: 3.4, Walk: 1.5 }[name];
      act.timeScale = pace
        ? T.MathUtils.clamp(Math.abs(speed) / pace, 0.6, 1.5) *
          (speed < 0 ? -1 : 1)
        : 1;
    }
    this.mixer.update(dt);
    this.model.updateMatrixWorld(true);
    this.seat.getWorldPosition(this.place);
    this.model.parent?.worldToLocal(this.place);
    return this.place.y - at.y - 1.6;
  }
  /** Fallen `t` seconds ago onto its right (1) or left (-1). */
  lie(at, heading, t, side, dt) {
    const act = this.play("Gallop_Loop", 0.1);
    // The legs run on for a moment, then fold.
    act.timeScale = Math.max(0, 1 - t * 1.4);
    if (t > 0.72) act.time += (0.2 - act.time) * Math.min(1, dt * 5);
    this.mixer.update(dt);
    const u = Math.min(1, t / 0.75),
      over = u * u * (3 - 2 * u) * 1.5,
      // It comes down on the shoulder and rocks back once.
      rock =
        t > 0.75
          ? 0.12 * Math.exp(-(t - 0.75) * 5) * Math.sin((t - 0.75) * 11)
          : 0;
    const pitch = 0.32 * Math.sin(Math.min(1, t / 0.6) * Math.PI);
    this.model.rotation.set(0, 0, 0);
    this.model.quaternion
      .setFromAxisAngle(new T.Vector3(0, 1, 0), heading + Math.PI)
      .multiply(TURN.setFromAxisAngle(new T.Vector3(1, 0, 0), pitch))
      .multiply(
        TURN.setFromAxisAngle(new T.Vector3(0, 0, 1), side * (over - rock)),
      );
    this.model.position.copy(at);
    this.model.position.y +=
      0.33 * Math.sin(over) - 0.12 * Math.sin(u * Math.PI);
  }
  dispose() {
    this.model.removeFromParent();
    this.mixer.stopAllAction();
    this.model.traverse((n) => n.skeleton?.dispose());
  }
}
const TURN = new T.Quaternion();

/** A skeleton whose matrices are written from outside. */
export class Joints extends T.Skeleton {
  constructor(count) {
    super(Array.from({ length: count }, () => new T.Bone()));
    this.computeBoneTexture();
  }
  update() {
    this.boneTexture.needsUpdate = true;
  }
}

/** The meshes of an outfit on a skeleton: by level of detail, and the ones that cast shadows. */
export function embody(group, { levels, shade }, joints, unseen, size = 2.4) {
  // Matrices already hold the whole way from the model to the soldier's place.
  const sphere = new T.Sphere(new T.Vector3(0, 1, 0), size);
  const mesh = (geometry, material) => {
    const m = new T.SkinnedMesh(geometry, material);
    m.bindMode = T.DetachedBindMode;
    m.bind(joints, new T.Matrix4());
    m.boundingSphere = sphere;
    m.visible = false;
    group.add(m);
    return m;
  };
  return {
    levels: levels.map((parts) =>
      parts.map(({ geometry, material }) => {
        const m = mesh(geometry, material);
        m.receiveShadow = true;
        return m;
      }),
    ),
    shades: shade.map((g) => {
      const m = mesh(g, unseen);
      m.castShadow = true;
      return m;
    }),
  };
}

/** These classes bare of their own weapons, and these weapons apart, for the combat greybox. */
export async function dress(names, arms) {
  const list = await (await fetch(FIGURES + "figures.json")).json();
  const loader = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder);
  const shared = wardrobe();
  const outfits = {},
    weapons = {};
  const [stock] = await Promise.all([
    stable(loader, shared),
    ...names.map(async (name) => {
      const { file } = list[name];
      const gltf = await loader.loadAsync(FIGURES + file);
      disarm(gltf);
      outfits[name] = outfit(gltf, file.replace(".glb", ""), shared);
    }),
    ...arms.map(async (name) => {
      const gltf = await loader.loadAsync(FIGURES + "arms/" + name + ".glb");
      weapons[name] = outfit(gltf, name, shared);
    }),
  ]);
  return { outfits, weapons, ...stock, shade: unseen() };
}
/** Drops the triangles that hang on the weapon's joint. */
function disarm(gltf) {
  gltf.scene.traverse((n) => {
    if (!n.isSkinnedMesh) return;
    const own = n.skeleton.bones.findIndex((b) => b.name === "weapon"),
      joint = n.geometry.attributes.skinIndex,
      index = n.geometry.index,
      kept = [];
    for (let i = 0; i < index.count; i += 3)
      if (joint.getX(index.getX(i)) !== own)
        kept.push(index.getX(i), index.getX(i + 1), index.getX(i + 2));
    n.geometry.setIndex(kept);
  });
}
const unseen = () =>
  new T.MeshBasicMaterial({ colorWrite: false, depthWrite: false });

export class Fighter {
  constructor(assets, actor, joints, id = 0) {
    this.assets = assets;
    this.type = actor.class;
    this.group = new T.Group();
    this.figure = new T.Group();
    this.group.add(this.figure);
    this.joints = new Joints(joints);
    const { levels, shades } = embody(
      this.figure,
      assets.outfits[actor.class],
      this.joints,
      assets.shade,
      actor.weapon === "Lance" ? 3.6 : 2.4,
    );
    this.levels = levels;
    this.shades = shades;
    this.level = -1;
    if (actor.mount !== null) {
      this.steed = new Steed(assets, id, actor.class === "Templar");
      this.horse = this.steed.model;
      this.group.add(this.horse);
    }
  }
  /** `pose` is this soldier's block of Game.pose(); `s` his state, or null once he has fallen. */
  update(pose, s, dt, eye, casts = 40, own = false) {
    const on = pose[0] > 0;
    this.group.visible = on;
    if (!on) return;
    this.figure.position.set(pose[1], pose[2], pose[3]);
    this.joints.boneMatrices.set(pose.subarray(HEAD));
    if (own) {
      // Seen from inside: the head and neck draw in to the collar.
      for (const k of [4, 5])
        this.joints.boneMatrices
          .fill(0, k * 16, k * 16 + 16)
          .set([pose[5], pose[6] - 0.06, pose[7] + 0.04, 1], k * 16 + 12);
    }
    const far = eye.distanceTo(this.figure.position);
    const level = far < LOD[0] ? 0 : far < LOD[1] ? 1 : 2;
    if (level !== this.level) {
      this.level = level;
      this.levels.forEach((ms, k) =>
        ms.forEach((m) => (m.visible = k === level)),
      );
    }
    this.shades[0].visible = far < 14;
    this.shades[1].visible = far >= 14 && far < casts;
    this.steps = pose[4];
    if (!this.horse) return;
    const riding = s && s.mount !== null;
    this.horse.visible = !!riding;
    if (!riding) return;
    // The rider rises and falls with the saddle.
    this.figure.position.y += this.steed.update(
      this.figure.position.clone(),
      s.mount,
      s.speed,
      dt,
    );
  }
  dispose() {
    this.group.removeFromParent();
    this.joints.dispose();
    this.steed?.dispose();
  }
}

/** Arrows and bolts in flight. */
export function shaftGeometry() {
  const paint = (g, hex) => {
    const c = new T.Color(hex);
    const n = g.attributes.position.count;
    g.setAttribute(
      "color",
      new T.Float32BufferAttribute(
        Array.from({ length: n }, () => c.toArray()).flat(),
        3,
      ),
    );
    g.deleteAttribute("uv");
    return g.index ? g.toNonIndexed() : g;
  };
  const shaft = new T.CylinderGeometry(0.0055, 0.0055, 0.74, 6).rotateX(
    Math.PI / 2,
  );
  const head = new T.ConeGeometry(0.013, 0.07, 4)
    .rotateX(Math.PI / 2)
    .translate(0, 0, 0.4);
  const vanes = [0, 1, 2].map((k) =>
    new T.BoxGeometry(0.002, 0.032, 0.11)
      .translate(0, 0.016, -0.3)
      .rotateZ((k * Math.PI * 2) / 3),
  );
  return mergeGeometries([
    paint(shaft, 0xc9ab7c),
    paint(head, 0x8b8f92),
    ...vanes.map((v) => paint(v, 0xe8dfca)),
  ]);
}
