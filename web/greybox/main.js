import * as T from "three";
import init, { Greybox, choices } from "wasm";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import { audio } from "./noise.js";
import { Joints, Steed, dress, embody, shaftGeometry } from "../fighters.js";
import { Screen } from "../screen.js";
import { Study } from "./study.js";

const $ = (id) => document.getElementById(id);
const vec = (a) => new T.Vector3(...a);
const canvas = $("view"),
  dial = $("dial").getContext("2d");
const renderer = new T.WebGLRenderer({ canvas, antialias: false }),
  screen = new Screen(renderer);
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = T.PCFShadowMap;
/** The bare yard, and what is on screen: the yard or a battlefield from the game. */
const blank = new T.Scene();
let scene = blank;
blank.background = new T.Color(0xcfd3d4);
blank.fog = new T.Fog(0xcfd3d4, 12, 34);
/** The fighters and all that flies about them, wherever they fight. */
const stage = new T.Group();
blank.add(stage);
const camera = new T.PerspectiveCamera(62, 1, 0.05, 160);
const US = 0x2f6fb3,
  THEM = 0xc4552d;

// Page settings that are not part of the rules.
const page = {
  sensitivity: [1, 0.2, 3, "Mouse sensitivity"],
  view: [0.3, 0, 1, "Mouse turns you while fighting"],
  stop: [1, 0, 2.5, "Hit stop"],
  shake: [1, 0, 2, "Camera shake"],
  drama: [1, 0, 1, "Slow down on parries and kills"],
  coach: [1, 0, 1, "Hints while fighting"],
};
let game,
  state,
  options,
  running = false,
  watching = false,
  yaw = 0,
  pitch = 0,
  slow = 1,
  freeze = 0,
  shake = 0,
  view = 0,
  flags = 0,
  tap = 0,
  last = 0,
  focus = 4,
  gaze = 6,
  watcher = false,
  drama = 0,
  lens = 62,
  roll = 0,
  wardrobe,
  grounds,
  place = null,
  clad = false,
  heading = null,
  clock = 0,
  director = null,
  spin = 0.6;
const ahead = new T.Vector3(),
  watched = new T.Vector3();
const mouse = new T.Vector2(),
  keys = new Set(),
  changed = {};

// --- The ring --------------------------------------------------------------------------------
const fill = new T.HemisphereLight(0xffffff, 0x9a9f9f, 1.9);
blank.add(fill);
const sun = new T.DirectionalLight(0xffffff, 2.2);
sun.position.set(4, 9, 3);
sun.castShadow = true;
sun.shadow.mapSize.set(2048, 2048);
Object.assign(sun.shadow.camera, {
  left: -16,
  right: 16,
  top: 16,
  bottom: -16,
  far: 60,
});
blank.add(sun, sun.target);
const floor = new T.Mesh(
  new T.PlaneGeometry(200, 200).rotateX(-Math.PI / 2),
  new T.MeshStandardMaterial({ color: 0xb9bdbd, roughness: 1 }),
);
floor.receiveShadow = true;
blank.add(floor);
const lines = new T.GridHelper(18, 18, 0x7c8385, 0xa3a9aa);
lines.position.y = 0.004;
const yard = new T.Group();
yard.add(lines);
blank.add(yard);
for (const [x, z] of [
  [-9, -9],
  [9, -9],
  [-9, 9],
  [9, 9],
]) {
  const post = new T.Mesh(
    new T.BoxGeometry(0.3, 2, 0.3),
    new T.MeshStandardMaterial({ color: 0x8d9496 }),
  );
  post.position.set(x, 1, z);
  post.castShadow = true;
  yard.add(post);
}

// --- Stick figures ---------------------------------------------------------------------------
const stick = new T.CylinderGeometry(1, 1, 1, 10).translate(0, 0.5, 0),
  knob = new T.SphereGeometry(1, 18, 12);
// Joint order of `Joints::all`: pelvis chest neck head, arm R, arm L, leg R, leg L.
const BONES = [
  [0, 1, 0.1],
  [1, 2, 0.085],
  [2, 3, 0.045],
  [4, 7, 0.05],
  [10, 14, 0.07],
  [4, 5, 0.044],
  [5, 6, 0.038],
  [7, 8, 0.044],
  [8, 9, 0.038],
  [10, 11, 0.06],
  [11, 12, 0.048],
  [12, 13, 0.038],
  [14, 15, 0.06],
  [15, 16, 0.048],
  [16, 17, 0.038],
];
const Y = new T.Vector3(0, 1, 0);
function span(mesh, a, b, r, r2 = r) {
  const d = b.clone().sub(a),
    l = d.length();
  mesh.position.copy(a);
  mesh.scale.set(r, l, r2);
  mesh.quaternion.setFromUnitVectors(Y, d.divideScalar(l || 1));
}
/** A shape drawn as often as asked each frame: eighty men are a few draw calls. */
class Many {
  constructor(geometry, material, most, shadow = true) {
    this.mesh = new T.InstancedMesh(geometry, material, most);
    this.mesh.castShadow = shadow;
    this.mesh.frustumCulled = false;
    this.mesh.setColorAt(0, new T.Color());
    stage.add(this.mesh);
    this.count = 0;
    this.most = most;
  }
  put(object, colour) {
    if (this.count >= this.most) return;
    object.updateMatrix();
    this.mesh.setMatrixAt(this.count, object.matrix);
    this.mesh.setColorAt(this.count++, colour);
  }
  show() {
    this.mesh.count = this.count;
    this.mesh.instanceMatrix.needsUpdate = true;
    this.mesh.instanceColor.needsUpdate = true;
    this.count = 0;
  }
}
const plain = (roughness, more) =>
  new T.MeshStandardMaterial({ roughness, ...more });
const sticks = new Many(stick, plain(0.7), 6000),
  knobs = new Many(knob, plain(0.75), 600),
  boards = new Many(
    new T.CylinderGeometry(1, 1, 0.035, 28),
    plain(0.8, { transparent: true, opacity: 0.8 }),
    130,
  );
const STEEL = new T.Color(0x30363a),
  WOOD = new T.Color(0x8a6b4a),
  GOLD = new T.Color(0xf0ac00),
  READY = new T.Color(0x7d868c),
  BOARD = new T.Color(0x5c6469),
  HIDE = new T.Color(0x6d5847),
  LINEN = new T.Color(0xf2efe6),
  WHITE = new T.Color(0xffffff);
const at_ = new T.Object3D();
function bone(a, b, r, colour, r2 = r) {
  span(at_, a, b, r, r2);
  sticks.put(at_, colour);
}

class Figure {
  constructor(f) {
    this.group = new T.Group();
    stage.add(this.group);
    this.colour = colourOf(f.team);
    this.skin = this.colour.clone();
    // The blade's recent path.
    this.path = [];
    this.ribbon = new T.Mesh(
      new T.BufferGeometry(),
      new T.MeshBasicMaterial({
        vertexColors: true,
        transparent: true,
        side: T.DoubleSide,
        depthWrite: false,
      }),
    );
    this.ribbon.frustumCulled = false;
    this.spots = new Float32Array(3 * 2 * 40);
    this.tints = new Float32Array(4 * 2 * 40);
    const geo = this.ribbon.geometry,
      index = [];
    for (let i = 0; i < 39; i++) {
      const a = i * 2;
      index.push(a, a + 1, a + 2, a + 1, a + 3, a + 2);
    }
    geo.setAttribute("position", new T.BufferAttribute(this.spots, 3));
    geo.setAttribute("color", new T.BufferAttribute(this.tints, 4));
    geo.setIndex(index);
    this.group.add(this.ribbon);
    this.flash = 0;
    this.trail = this.colour.clone().lerp(WHITE, 0.25);
    // Health over the head, in the side's colour.
    const bar = (color) => {
      const s = new T.Sprite(
        new T.SpriteMaterial({ color, depthTest: false, transparent: true }),
      );
      s.center.set(0, 0.5);
      s.renderOrder = 3;
      s.visible = false;
      this.group.add(s);
      return s;
    };
    this.life = [bar(0x2a3034), bar(this.colour)];
    this.life[1].renderOrder = 4;
  }
  showLife(f, on) {
    on &&= f.act !== "dead";
    this.life.forEach((s) => (s.visible = on));
    if (!on) return;
    const right = new T.Vector3().setFromMatrixColumn(camera.matrixWorld, 0);
    const at = vec(f.head);
    at.y += 0.42;
    // Much the same size on screen, near or far.
    const size = T.MathUtils.clamp(
      camera.position.distanceTo(at) / 5,
      0.25,
      1.3,
    );
    at.addScaledVector(right, -0.26 * size);
    this.life.forEach((s, k) => {
      s.position.copy(at);
      s.scale.set(
        size * (k ? Math.max(0.001, (0.52 * f.health) / 100) : 0.52),
        size * 0.04,
        1,
      );
    });
  }
  /** The body and what it holds, as sticks. */
  draw(f, hidden) {
    const j = f.joints.map(vec);
    if (f.horse) this.drawHorse(f.horse);
    this.skin.copy(this.colour).lerp(WHITE, this.flash * 0.8);
    BONES.forEach(([a, b, r], i) => {
      if (i !== 2 || !hidden) bone(j[a], j[b], r, this.skin);
    });
    at_.rotation.set(0, 0, 0);
    for (const k of [6, 9]) {
      at_.position.copy(j[k]);
      at_.scale.setScalar(0.05);
      knobs.put(at_, this.skin);
    }
    if (!hidden) {
      at_.position.copy(j[3]);
      at_.scale.set(0.105, 0.125, 0.115);
      knobs.put(at_, this.skin);
    }
    if (f.bow) return this.drawBow(f.bow);
    const steel = f.parry ? GOLD : f.act === "wind" && f.ready ? READY : STEEL;
    const [hilt, tip, boss] = f.arms.map(vec),
      along = tip.clone().sub(hilt),
      hafted = f.edge > 0.4;
    const from = hilt.clone().addScaledVector(along, hafted ? f.edge : 0);
    const butt = hilt
      .clone()
      .addScaledVector(
        along,
        -Math.max(f.butt / along.length(), hafted ? 0.2 : 0.17),
      );
    bone(butt, from, 0.016, hafted ? WOOD : steel);
    const broad = /axe/i.test(f.kit)
      ? 0.08
      : /Mace/.test(f.kit)
        ? 0.05
        : f.kit === "Quarterstaff"
          ? 0.017
          : 0.026;
    bone(
      from,
      tip,
      broad,
      f.kit === "Quarterstaff" ? WOOD : steel,
      Math.min(broad, /Mace/.test(f.kit) ? 0.05 : 0.012),
    );
    if (!hafted) {
      const side = along
        .clone()
        .cross(vec(f.facing))
        .normalize()
        .multiplyScalar(0.09);
      const at = hilt.clone().addScaledVector(along, 0.06);
      bone(at.clone().sub(side), at.add(side), 0.013, steel);
    }
    if (f.shield) {
      at_.position.copy(boss);
      at_.quaternion.setFromUnitVectors(Y, vec(f.facing));
      at_.scale.set(f.shield, 1, f.shield);
      boards.put(at_, f.parry ? GOLD : BOARD);
    }
  }
  /** Hoofbeats and their dust. */
  hooves(f, dt) {
    const h = f.horse;
    if (!h || h.down !== null || h.speed < 0.6) return;
    this.stride =
      (this.stride ?? 0) + (dt * h.speed) / (h.speed > 6 ? 0.95 : 0.62);
    if (this.stride < 1) return;
    this.stride %= 1;
    audio.play("hoof", { at: h.pos, gain: 0.8 });
    if (h.speed > 3) place?.effects.emit("dust", h.pos, null, 0.5);
  }
  /** A horse of sticks, its legs going with its gait. */
  drawHorse(h) {
    const turn = new T.Quaternion().setFromAxisAngle(Y, h.heading);
    if (h.down !== null)
      turn.multiply(
        new T.Quaternion().setFromAxisAngle(
          new T.Vector3(0, 0, -1),
          h.side * 1.5 * Math.min(1, h.down / 0.6),
        ),
      );
    const lie = h.down === null ? 0 : 0.35 * Math.min(1, h.down / 0.6);
    const p = (x, y, z) =>
      new T.Vector3(x, y, z)
        .applyQuaternion(turn)
        .add(vec(h.pos))
        .setComponent(1, new T.Vector3(x, y, z).applyQuaternion(turn).y + lie);
    const c = HIDE;
    bone(p(0, 1.15, 0.75), p(0, 1.2, -0.62), 0.27, c, 0.31);
    bone(p(0, 1.32, -0.6), p(0, 1.85, -1.1), 0.12, c);
    bone(p(0, 1.9, -1.02), p(0, 1.66, -1.5), 0.085, c);
    bone(p(0, 1.25, 0.95), p(0, 0.75, 1.12), 0.035, c);
    const run = Math.min(1, Math.abs(h.speed) / 7);
    [
      [0.17, -0.55, 0],
      [-0.17, -0.55, 0.12 + 0.38 * (1 - run)],
      [0.17, 0.68, 0.5 + 0.1 * run],
      [-0.17, 0.68, 0.62 + 0.38 * (1 - run)],
    ].forEach(([x, z, o]) => {
      const a = (h.gait / (1.4 + run * 1.9) + o) * Math.PI * 2,
        far = Math.min(0.5, Math.abs(h.speed) * 0.12),
        up = Math.max(0, Math.cos(a)) * far * 0.6;
      const foot = p(x, 0.04 + up, z - Math.sin(a) * far),
        knee = p(x, 0.56 + up * 0.4, z - Math.sin(a) * far * 0.45 - 0.06);
      bone(p(x, 1.05, z), knee, 0.07, c);
      bone(knee, foot, 0.045, c);
    });
  }
  drawBow(b) {
    const at = vec(b.at),
      aim = vec(b.aim),
      nock = vec(b.nock),
      wide = b.crossbow
        ? aim.clone().cross(Y).normalize()
        : vec(b.up).normalize();
    const mid = b.crossbow ? at.clone().addScaledVector(aim, 0.44) : at;
    const back = Math.max(0, aim.dot(mid.clone().sub(nock)));
    for (const s of [1, -1]) {
      const tip = mid
        .clone()
        .addScaledVector(wide, s * (b.crossbow ? 0.36 : 0.62 - 0.12 * back))
        .addScaledVector(
          aim,
          b.crossbow ? -0.1 : -0.1 - 0.25 * Math.max(0, back - 0.1),
        );
      bone(mid, tip, 0.014, WOOD);
      bone(tip, nock, 0.003, LINEN);
    }
    if (b.crossbow)
      bone(at.clone().addScaledVector(aim, -0.28), mid, 0.02, WOOD);
    if (b.arrow)
      bone(
        nock,
        nock.clone().addScaledVector(aim, b.crossbow ? 0.36 : 0.76),
        0.006,
        LINEN,
      );
  }
  update(f, dt, hidden) {
    this.flash = Math.max(0, this.flash - dt * 5);
    this.draw(f, hidden, dt);
    this.hooves(f, dt);
    const cutting = f.act === "cut" || f.act === "thrust" ? 1 : 0;
    if (dt > 0) {
      const [hilt, tip] = f.arms.map(vec);
      const from = hilt.lerp(tip, f.edge > 0.4 ? f.edge : 0.05);
      this.path.unshift([from, tip, cutting]);
      this.path.length = Math.min(this.path.length, 40);
    }
    this.ribbon.visible = this.path.slice(0, 22).some((s) => s[2]);
    if (!this.ribbon.visible) return;
    const colour = this.trail;
    for (let i = 0; i < 40; i++) {
      const s = this.path[Math.min(i, this.path.length - 1)];
      this.spots.set([...s[0].toArray(), ...s[1].toArray()], i * 6);
      const a =
        s[2] *
        Math.max(0, 1 - i / 22) *
        (place || (view === 1 && !watching) ? 0.16 : f.team ? 0.4 : 0.55);
      const c = [colour.r, colour.g, colour.b];
      this.tints.set([...c, a * 0.15, ...c, a], i * 8);
    }
    this.ribbon.geometry.attributes.position.needsUpdate = true;
    this.ribbon.geometry.attributes.color.needsUpdate = true;
  }
  dispose() {
    this.group.removeFromParent();
    this.ribbon.geometry.dispose();
  }
}

// --- Arrows ----------------------------------------------------------------------------------
const shafts = new Many(
  shaftGeometry(),
  new T.MeshStandardMaterial({ vertexColors: true, roughness: 0.8 }),
  700,
);
/** Those that have come down, until there are too many. */
const spent = [];
function drawArrows() {
  for (const [x, y, z, a, b, c] of state.arrows) {
    at_.position.set(x, y, z);
    at_.scale.setScalar(1.25);
    at_.lookAt(x + a, y + b, z + c);
    shafts.put(at_, WHITE);
  }
  for (const s of spent) {
    at_.position.copy(s.at);
    at_.scale.setScalar(1);
    at_.lookAt(s.to);
    shafts.put(at_, WHITE);
  }
}

/** Blue and red for two sides; a colour of his own for every man alone. */
function colourOf(team) {
  if (team < 2) return new T.Color(team ? THEM : US);
  return new T.Color().setHSL((team * 0.618) % 1, 0.55, 0.45);
}
let figures = [];
/** What the player has done often enough not to be told again. */
const learnt = new Map();
// The game's own soldiers, when the page is served beside its assets: who stands for each side,
// and what each weapon looks like.
const LOOKS = [
    ["Knight", "Sergeant", "Hospitaller"],
    ["Mamluk", "Spearman", "Ghulam"],
  ],
  ARMS = {
    Sword: "sword",
    "Sword and shield": "sword",
    "Great sword": "great-sword",
    "Long axe": "long-axe",
    Spear: "spear",
    Dagger: "dagger",
    Sabre: "sabre",
    Mace: "mace",
    "Mace and shield": "mace",
    "Axe and shield": "hand-axe",
    "Spear and shield": "short-spear",
    Glaive: "glaive",
    Quarterstaff: "staff",
    Bow: "dagger",
    Crossbow: "falchion",
    Lance: "lance",
  };
function lookOf(f, i) {
  if (f.horse && f.team % 2 === 0 && f.kit === "Lance") return "Templar";
  if (f.horse && f.team % 2 && !f.shield) return "Horse archer";
  if (f.horse && f.kit === "Bow" && f.team % 2) return "Horse archer";
  if (f.kit === "Bow") return "Archer";
  if (f.kit === "Crossbow") return "Crossbowman";
  const side = LOOKS[f.team % 2];
  // Only the first two of a side have a shield to show.
  return side[Math.floor(i / 2 + f.team) % (f.shield ? 2 : 3)];
}
class Soldier extends Figure {
  constructor(f, i) {
    super(f);
    this.index = i;
    this.joints = new Joints(84);
    // The body and its arms rise and fall with the saddle.
    this.body = new T.Group();
    this.group.add(this.body);
    this.kit = f.kit;
    this.worn = [
      wardrobe.outfits[lookOf(f, i)],
      wardrobe.weapons[ARMS[f.kit]],
    ].map((o) => this.wear(o));
    if (f.horse) {
      this.steed = new Steed(wardrobe, i, lookOf(f, i) === "Templar");
      this.group.add(this.steed.model);
    }
  }
  wear(o) {
    const w = embody(this.body, o, this.joints, wardrobe.shade, 60);
    w.shades[1].visible = true;
    return w;
  }
  draw(f, hidden, dt) {
    if (f.kit !== this.kit) {
      // The lance is gone, the sword is out.
      this.kit = f.kit;
      const old = this.worn.pop();
      [...old.levels.flat(), ...old.shades].forEach((m) =>
        m.removeFromParent(),
      );
      this.worn.push(this.wear(wardrobe.weapons[ARMS[f.kit]]));
      this.level = -1;
    }
    const h = f.horse;
    this.body.position.y = 0;
    if (h) {
      const at = vec(h.pos);
      if (h.down === null) {
        const rears = h.since < 0.05 && h.speed < 3.2 && dt > 0;
        const lift = this.steed.update(at, h.heading, h.speed, dt, rears);
        if (h.ridden) this.body.position.y = lift;
      } else this.steed.lie(at, h.heading, h.down, h.side, dt);
    }
    const far = camera.position.distanceTo(vec(f.pos)),
      level = far < (figures.length > 20 ? 5 : 7) ? 0 : far < 16 ? 1 : 2;
    if (level !== this.level) {
      this.level = level;
      for (const w of this.worn)
        w.levels.forEach((ms, k) =>
          ms.forEach((m) => (m.visible = k === level)),
        );
    }
    const pose = game.pose(this.index);
    this.joints.boneMatrices.set(pose);
    if (hidden)
      for (const k of [4, 5])
        this.joints.boneMatrices
          .fill(0, k * 16, k * 16 + 16)
          .set(
            [f.joints[2][0], f.joints[2][1] - 0.06, f.joints[2][2], 1],
            k * 16 + 12,
          );
    // A blade that would parry now shows it.
    if (f.parry) bone(vec(f.arms[0]), vec(f.arms[1]), 0.012, GOLD);
  }
  dispose() {
    super.dispose();
    this.steed?.dispose();
    this.joints.dispose();
  }
}

// --- Where the slash goes --------------------------------------------------------------------
const LINE = 21;
const line = new T.Mesh(
  new T.BufferGeometry(),
  new T.MeshBasicMaterial({
    vertexColors: true,
    transparent: true,
    side: T.DoubleSide,
    depthWrite: false,
    depthTest: false,
  }),
);
line.frustumCulled = false;
line.renderOrder = 5;
{
  const index = [];
  for (let i = 0; i < LINE - 1; i++)
    index.push(i * 2, i * 2 + 1, i * 2 + 2, i * 2 + 1, i * 2 + 3, i * 2 + 2);
  line.geometry.setAttribute(
    "position",
    new T.Float32BufferAttribute(new Float32Array(LINE * 6), 3),
  );
  line.geometry.setAttribute(
    "color",
    new T.Float32BufferAttribute(new Float32Array(LINE * 8), 4),
  );
  line.geometry.setIndex(index);
}
stage.add(line);
const study = new Study(canvas, stage);
study.shown = false;
const glint = new T.Sprite(
  new T.SpriteMaterial({
    map: star(),
    transparent: true,
    depthTest: false,
    blending: T.AdditiveBlending,
  }),
);
glint.renderOrder = 6;
glint.age = 1;
stage.add(glint);
function star() {
  const c = document.createElement("canvas");
  c.width = c.height = 128;
  const g = c.getContext("2d");
  const r = g.createRadialGradient(64, 64, 0, 64, 64, 64);
  r.addColorStop(0, "#fff");
  r.addColorStop(0.15, "rgba(255,225,150,.7)");
  r.addColorStop(1, "rgba(255,200,90,0)");
  g.fillStyle = r;
  g.fillRect(0, 60, 128, 8);
  g.fillRect(60, 0, 8, 128);
  g.beginPath();
  g.arc(64, 64, 26, 0, 7);
  g.fill();
  return new T.CanvasTexture(c);
}
function drawLine(dt) {
  const me = state.fighters[0],
    path = watching && !study.open ? [] : game.path();
  if (me.act === "draw") me.ready = true;
  line.visible =
    path.length > 0 &&
    (me.act === "cut" || me.ready || me.phase > 0 || !me.stab);
  if (line.visible) {
    const spots = line.geometry.attributes.position,
      tints = line.geometry.attributes.color;
    const full = me.phase >= 1 && me.act === "wind";
    const c = new T.Color(full ? 0xe8a800 : 0x1f6fc4);
    const eye = camera.position,
      a = new T.Vector3(),
      b = new T.Vector3(),
      s = new T.Vector3();
    for (let i = 0; i < LINE; i++) {
      a.fromArray(path, i * 3);
      b.fromArray(path, Math.min(i + 1, LINE - 1) * 3);
      if (i === LINE - 1)
        b.copy(a)
          .multiplyScalar(2)
          .sub(new T.Vector3().fromArray(path, (i - 1) * 3));
      s.copy(b).sub(a).cross(eye.clone().sub(a)).normalize();
      const u = i / (LINE - 1),
        wide =
          (0.011 + 0.012 * (me.act === "wind" ? me.phase : 1)) * (1 - 0.6 * u);
      spots.setXYZ(i * 2, a.x + s.x * wide, a.y + s.y * wide, a.z + s.z * wide);
      spots.setXYZ(
        i * 2 + 1,
        a.x - s.x * wide,
        a.y - s.y * wide,
        a.z - s.z * wide,
      );
      const near =
        Math.min(1, u * 5) *
        (1 - u) *
        (me.act === "cut" ? 0.55 : 0.85) *
        (me.ready ? 1 : 0.4);
      tints.setXYZW(i * 2, c.r, c.g, c.b, near);
      tints.setXYZW(i * 2 + 1, c.r, c.g, c.b, near);
    }
    spots.needsUpdate = tints.needsUpdate = true;
  }
  glint.age += dt * 3.2;
  glint.visible = glint.age < 1;
  if (glint.visible) {
    glint.position.fromArray(me.arms[1]);
    glint.scale.setScalar(0.5 * Math.sin(glint.age * Math.PI));
  }
}

// --- Events ----------------------------------------------------------------------------------
const pops = [];
function pop(at, text, color) {
  const el = document.createElement("div");
  el.className = "pop";
  el.textContent = text;
  el.style.color = color;
  document.body.append(el);
  pops.push({ el, at: vec(at), age: 0 });
}
const sparks = [];
const sparkMesh = new T.InstancedMesh(
  new T.BoxGeometry(0.012, 0.012, 0.09),
  new T.MeshBasicMaterial({ color: 0xffffff }),
  400,
);
sparkMesh.frustumCulled = false;
stage.add(sparkMesh);
/** What flies off a blow: the game's own blood and splinters where there is a battlefield. */
const SPRAY = { 0xb02a1e: "blood", 0x8a6b4a: "splinters", 0x9a9f9f: "dust" };
function burst(at, color, count, way) {
  if (place)
    return place.effects.emit(
      SPRAY[color] ?? "sparks",
      at,
      way ?? null,
      Math.min(1.4, 0.4 + count / 20),
    );
  for (let i = 0; i < count; i++) {
    const v = new T.Vector3()
      .randomDirection()
      .multiplyScalar(1.2 + Math.random() * 2.4);
    if (way) v.addScaledVector(vec(way), 2.5);
    sparks.push({ p: vec(at), v, age: 0, color: new T.Color(color) });
  }
}
let sayUntil = 0;
function say(text, color = "#1f2428") {
  $("say").textContent = text;
  $("say").style.color = color;
  sayUntil = performance.now() + 900;
}
function happen(e) {
  const mine = !watching && (e.by === 0 || e.who === 0);
  const hold = (ms) =>
    mine && (freeze = Math.max(freeze, (ms / 1000) * page.stop[0]));
  const jolt = (x) => mine && (shake = Math.max(shake, x * page.shake[0]));
  switch (e.kind) {
    case "swing":
      {
        const at = state.fighters[e.who].arms[1];
        audio.play(e.heavy ? "swing-heavy" : "swing", { at });
        if (Math.random() < 0.4) audio.play("effort", { at, gain: 0.7 });
      }
      break;
    case "shot":
      audio.play(e.crossbow ? "crossbow-loose" : "bow-loose", {
        at: state.fighters[e.who].arms[1],
      });
      break;
    case "stuck":
      audio.play(e.who === null ? "arrow-ground" : "arrow-shield", {
        at: e.at,
      });
      if (e.who === null) {
        spent.push({
          at: vec(e.at).addScaledVector(vec(e.way), -0.3),
          to: vec(e.at).add(vec(e.way)),
        });
        if (spent.length > 400) spent.shift();
      } else burst(e.at, 0x8a6b4a, 5);
      if (e.who === 0 && !watching) jolt(0.02);
      break;
    case "charged":
      if (e.who === 0 && !watching) {
        glint.age = 0;
        audio.play("draw-weapon", {
          at: state.fighters[0].arms[1],
          gain: 0.35,
          rate: 1.5,
        });
      }
      break;
    case "hit": {
      const hard = Math.min(1.5, e.damage / 34);
      audio.play(
        e.shot ? "arrow-flesh" : e.zone === "Head" ? "hit-head" : "hit-mail",
        {
          at: e.at,
          gain: 0.6 + hard * 0.4,
        },
      );
      if (
        !e.shot &&
        [
          "Great sword",
          "Long axe",
          "Glaive",
          "Mace",
          "Mace and shield",
        ].includes(state.fighters[e.by].kit)
      )
        audio.play("hit-heavy", { at: e.at });
      if (e.damage > 9)
        audio.play("pain", { at: e.at, gain: 0.8, delay: 0.05 });
      burst(e.at, 0xb02a1e, 8 + hard * 14, e.way);
      pop(
        e.at,
        Math.round(e.damage) + (e.edge ? "" : " haft"),
        e.who === 0 ? "#b02a1e" : "#1f2428",
      );
      figures[e.who].flash = 0.5 + hard * 0.4;
      hold(35 + 45 * hard);
      jolt(0.03 + 0.05 * hard);
      if (
        e.by === 0 &&
        !watching &&
        state.fighters[e.who].team === state.fighters[0].team
      )
        say("That was a friend!", "#b02a1e");
      else if (e.by === 0 && !watching)
        say(
          e.zone +
            "  ·  " +
            e.speed.toFixed(0) +
            " m/s" +
            (e.edge ? "" : "  ·  too close, that was the haft"),
        );
      break;
    }
    case "block":
      audio.play(e.shield ? "block-shield" : "block-steel", { at: e.at });
      burst(e.at, e.shield ? 0x8a6b4a : 0xffd98a, 10);
      hold(35);
      jolt(0.03);
      if (e.who === 0 && !watching) say("Blocked", "#2f6fb3");
      break;
    case "parry":
      audio.play("parry", { at: e.at });
      burst(e.at, 0xffc21a, 26);
      hold(70);
      jolt(0.05);
      if (mine) drama = 0.22;
      if (watching) break;
      if (e.who === 0)
        say(e.swept ? "Beaten aside. Strike!" : "Parried. Strike!", "#a87500");
      else if (e.by === 0) say("Parried by the foe", "#b02a1e");
      break;
    case "clash":
      audio.play("block-steel", { at: e.at });
      burst(e.at, 0xffd98a, 16);
      hold(50);
      jolt(0.04);
      if (mine) say("Blades meet");
      break;
    case "broken":
      audio.play("shield-break", { at: state.fighters[e.who].pos, gain: 0.7 });
      if (watching) break;
      if (e.who === 0) say("Guard broken: out of breath", "#b02a1e");
      else if (state.fighters[0].target === e.who)
        say("Guard broken. Strike!", "#a87500");
      break;
    case "lance":
      audio.play("shield-break", { at: e.at, gain: 0.9 });
      audio.play("hit-heavy", { at: e.at });
      burst(e.at, 0x8a6b4a, 24);
      hold(90);
      jolt(0.09);
      if (mine) drama = 0.35;
      if (e.by === 0 && !watching)
        say("Lance home at " + e.speed.toFixed(0) + " m/s", "#a87500");
      break;
    case "braced":
      audio.play("horse", { at: e.at });
      audio.play("hit-heavy", { at: e.at });
      hold(60);
      jolt(0.08);
      if (e.who === 0 && !watching) say("Onto a spear!", "#b02a1e");
      else if (e.by === 0 && !watching) say("The spear holds", "#a87500");
      break;
    case "trampled":
      audio.play("kick", { at: e.at });
      burst(e.at, 0x9a9f9f, 14);
      jolt(0.06);
      if (e.who === 0 && !watching) say("Ridden down", "#b02a1e");
      break;
    case "horsedown":
      audio.play("horse", { at: state.fighters[e.who].pos });
      burst(state.fighters[e.who].horse.pos, 0x9a9f9f, 24);
      if (e.who === 0 && !watching) say("Your horse is down", "#b02a1e");
      break;
    case "kick":
      audio.play("kick", { at: e.at });
      burst(e.at, 0x9a9f9f, 8);
      hold(40);
      break;
    case "death":
      audio.play("death", { at: state.fighters[e.who].pos });
      place?.effects.emit("dust", state.fighters[e.who].pos, null, 1.6);
      if (e.who === 0 && !watching) say("You fall", "#b02a1e");
      if (mine) drama = 0.5;
  }
}

// --- Play ------------------------------------------------------------------------------------
let round = 1,
  ended = 0,
  score = {};
function begin(watch) {
  round = 1;
  score = {};
  start(watch);
}
/** The next round of a battle once one side stands alone. */
function settle(dt) {
  if ($("format").value === "duel" || state.winner === null) return;
  if (!ended) {
    const w = state.winner;
    score[w] = (score[w] ?? 0) + 1;
    drama = 0.9;
    say(
      $("format").value === "all"
        ? w === 0 && !watching
          ? "Last man standing"
          : state.fighters.find((f) => f.act !== "dead").kit + " wins"
        : w === 0
          ? "Blue holds the field"
          : "Red holds the field",
    );
    sayUntil = performance.now() + 3000;
  }
  ended += dt;
  if (ended > 3.2) {
    round++;
    start(watching);
  }
}
function tally() {
  if ($("format").value === "duel" && state.fighters.length < 3) return "";
  const up = (t) =>
    state.fighters.filter((f) => f.team === t && f.act !== "dead").length;
  if ($("format").value === "all")
    return (
      state.fighters.filter((f) => f.act !== "dead").length +
      " still standing\nRound " +
      round
    );
  return (
    "Blue " +
    up(0) +
    "  ·  Red " +
    up(1) +
    ($("format").value === "duel"
      ? ""
      : "\nRounds " + (score[0] ?? 0) + " : " + (score[1] ?? 0))
  );
}
/** Puts the fight on the game's own ground, in lists wide enough for it, or back in the yard. */
function pitchCamp() {
  const wanted = grounds && $("look").value === "2";
  if (wanted) {
    const half = Math.max(19, Math.ceil(state.half + 0.4)),
      map = +(new URLSearchParams(location.search).get("map") ?? 3);
    if (place?.lists !== half) {
      place?.dispose();
      place = grounds.raise(map, half);
      place.lists = half;
    }
  } else {
    place?.dispose();
    place = null;
  }
  scene = place?.scene ?? blank;
  document.body.classList.toggle("field", !!place);
  scene.add(stage);
  renderer.toneMapping = place ? T.ACESFilmicToneMapping : T.NoToneMapping;
  renderer.toneMappingExposure = 1.12;
  if (place)
    audio.scene({ arena: 1, battle: Math.min(1, state.fighters.length / 40) });
}
function start(watch, alone = study.open) {
  study.shown = alone;
  watching = watch || alone;
  game?.free();
  const format = alone ? "duel" : $("format").value,
    kit = (id) => ($(id).value === "" ? null : +$(id).value);
  game = new Greybox(
    JSON.stringify({
      kit: alone ? +$("studyKit").value : kit("kit"),
      friend_kit: kit("friendKit"),
      foe_kit: kit("foeKit"),
      mode: +$("mode").value,
      skill: +$("skill").value,
      army: format === "army",
      archers: +$("archers").value,
      riders: +$("riders").value,
      alone,
      horse: !alone && $("horse").checked,
      foe_horse: !alone && $("foeHorse").checked,
      allies: format === "army" ? +$("allies").value : 0,
      foes: +$("foes").value,
      all: format === "all",
      rounds: format !== "duel",
      watch: watch && !alone,
      seed:
        round - 1 + +(new URLSearchParams(location.search).get("seed") ?? 1),
    }),
  );
  ended = 0;
  for (const [k, v] of Object.entries(changed))
    if (!(k in page)) game.tune(k, v);
  figures.forEach((f) => f.dispose());
  clad = !!wardrobe && $("look").value !== "0";
  state = JSON.parse(game.frame(!clad));
  yard.scale.set(state.half / 9, 1, state.half / 9);
  if (blank.fog) {
    blank.fog.near = 8 + state.half;
    blank.fog.far = 20 + state.half * 2.6;
  }
  pitchCamp();
  spent.length = 0;
  const Kind = clad ? Soldier : Figure;
  blank.environment = clad ? wardrobe.sky : null;
  fill.intensity = clad ? 0.7 : 1.9;
  sun.intensity = clad ? 1.8 : 2.2;
  learnt.clear();
  figures = state.fighters.map((f, i) => new Kind(f, i));
  yaw = pitch = freeze = shake = 0;
  heading = null;
  flags = tap = 0;
  running = true;
  $("panel").hidden = true;
  if (alone) study.begin();
  hint();
}
function hint() {
  $("hint").textContent = !$("panel").hidden
    ? ""
    : study.open
      ? "Drag a view to turn it · wheel nearer · Space pause · Esc menu"
      : watching
        ? "C camera · T slow motion · R again · Esc settings"
        : (slow < 1 ? "Slow motion " + slow + "× · " : "") +
          "Esc settings and help";
}
const lock = () =>
  canvas
    .requestPointerLock?.({ unadjustedMovement: true })
    ?.catch?.(() => canvas.requestPointerLock());
$("fight").onclick = () => {
  study.shown = false;
  begin(false);
  lock();
};
$("watch").onclick = () => {
  study.shown = false;
  begin(true);
};
$("open").onclick = () => start(true, true);
$("studyKit").onchange = () => start(true, true);
$("studyClose").onclick = () => {
  $("panel").hidden = !$("panel").hidden;
  hint();
};
document.addEventListener("pointerlockchange", () => {
  if (!document.pointerLockElement && !watching) {
    $("panel").hidden = false;
    flags = 0;
    hint();
  }
});
canvas.onpointerdown = (e) => {
  if (watching || !game) return;
  if (!document.pointerLockElement) {
    $("panel").hidden = true;
    lock();
    hint();
    return;
  }
  const f = e.button === 0 ? 1 : e.button === 2 ? 2 : 4;
  flags |= f;
  tap |= f;
};
addEventListener(
  "pointerup",
  (e) => (flags &= ~(e.button === 0 ? 1 : e.button === 2 ? 2 : 4)),
);
addEventListener("contextmenu", (e) => e.preventDefault());
addEventListener("pointermove", (e) => {
  if (document.pointerLockElement)
    mouse.add(new T.Vector2(e.movementX, e.movementY));
});
addEventListener("wheel", (e) => {
  if (document.pointerLockElement && e.deltaY < 0) tap |= 4;
});
addEventListener("keydown", (e) => {
  if (
    e.repeat ||
    !game ||
    (/INPUT|SELECT/.test(document.activeElement?.tagName) && !$("panel").hidden)
  )
    return;
  keys.add(e.code);
  const once = { KeyE: 4, KeyF: 8, Space: 16, KeyQ: 64 }[e.code];
  if (once) tap |= once;
  if (study.open && e.code === "Space") study.pause();
  if (study.open && e.code === "ArrowRight") study.turnTo(study.angle + 5);
  if (study.open && e.code === "ArrowLeft") study.turnTo(study.angle - 5);
  if (e.code === "KeyT") slow = slow === 1 ? 0.4 : slow === 0.4 ? 0.12 : 1;
  if (e.code === "KeyC") view = (view + 1) % 3;
  if (e.code === "KeyM") audio.muted = !audio.muted;
  if (e.code === "KeyR") start(watching);
  if (e.code === "Escape" && watching) $("panel").hidden = !$("panel").hidden;
  if (["Space", "Tab"].includes(e.code)) e.preventDefault();
  hint();
});
addEventListener("keyup", (e) => keys.delete(e.code));
addEventListener("blur", () => {
  keys.clear();
  flags = 0;
});

const down = (k) => (keys.has(k) ? 1 : 0);
/** The slash viewer's man goes on by himself. */
function practise(dt) {
  if (study.paused) return 0;
  dt *= study.speed;
  const [held, x, y] = study.hands(state.fighters[0], dt);
  game.step(dt, 0, 0, 0, 0, held, x, y);
  state = JSON.parse(game.frame(!clad));
  study.follow(state.fighters[0]);
  study.show();
  state.events.forEach(happen);
  return dt;
}
function advance(dt) {
  if (study.open) return practise(dt);
  let speed = slow;
  if (freeze > 0) {
    freeze -= dt;
    speed *= 0.04;
  } else if (drama > 0) {
    // A breath to see what just happened.
    drama -= dt;
    speed *= 1 - 0.7 * page.drama[0] * Math.min(1, drama * 8);
  }
  dt *= speed;
  const [px, py] = [
    mouse.x * page.sensitivity[0],
    mouse.y * page.sensitivity[0],
  ];
  if (game.ticks_for(dt)) {
    const me = state.fighters[0];
    const fighting =
      !me.shoots &&
      (["wind", "cut", "thrust", "guard"].includes(me.act) || flags & 7);
    const share = fighting ? page.view[0] : 1;
    yaw -= px * 0.0024 * share;
    pitch = T.MathUtils.clamp(pitch - py * 0.0021 * share, -1.1, 1.1);
    const held =
      flags | tap | (keys.has("KeyE") ? 4 : 0) | (down("ShiftLeft") ? 32 : 0);
    game.step(
      dt,
      yaw,
      pitch,
      down("KeyD") - down("KeyA"),
      down("KeyW") - down("KeyS"),
      held,
      px * 0.0085,
      -py * 0.0085,
    );
    mouse.set(0, 0);
    tap = 0;
  } else game.step(dt, yaw, pitch, 0, 0, flags, 0, 0);
  state = JSON.parse(game.frame(!clad));
  yaw += state.help[0];
  pitch += state.help[1];
  if (watching || state.fighters[0].act === "dead") yaw = state.fighters[0].yaw;
  // In the saddle the view goes round with the horse.
  const h = state.fighters[0].horse;
  if (h?.ridden && !watching) {
    if (heading !== null) {
      const d = h.heading - heading;
      yaw += Math.atan2(Math.sin(d), Math.cos(d));
    }
    heading = h.heading;
  } else heading = null;
  settle(dt);
  state.events.forEach((e) => {
    happen(e);
    if (!watching) learn(e);
  });
  return dt;
}

function look(dt) {
  if (director) {
    director(camera, state, dt);
    audio.listen(camera.position, camera.getWorldDirection(ahead));
    return;
  }
  const me = state.fighters[0],
    p = vec(me.pos),
    head = vec(me.joints[3]);
  const foe = nearest();
  watcher =
    watching ||
    (me.act === "dead" && $("format").value !== "duel" && me.phase > 1.2);
  if (watcher) {
    // Turn about the press of the fight, near enough to see it.
    const standing = state.fighters.filter((f) => f.act !== "dead");
    // In a big battle, where blades are crossing.
    const hot = standing.filter((f) =>
      ["wind", "cut", "thrust", "guard", "stagger"].includes(f.act),
    );
    const up = standing.length > 16 && hot.length > 3 ? hot : standing;
    const mid = new T.Vector3();
    if (state.fighters.length > 2) {
      up.forEach((f) => mid.addScaledVector(vec(f.pos), 1 / up.length));
      watched.lerp(mid, 1 - Math.exp(-dt * 2));
      mid.copy(watched);
    } else mid.copy(p).lerp(vec(foe?.pos ?? me.pos), 0.5);
    const spread = up.reduce(
      (d, f) => Math.max(d, vec(f.pos).distanceTo(mid)),
      0,
    );
    spin += dt * 0.12;
    const wide =
      3.1 +
      Math.min(state.fighters.length > 2 ? spread : p.distanceTo(mid), 9) *
        (state.fighters.length > 2 ? 1.2 : 0.9);
    gaze += (wide - gaze) * (1 - Math.exp(-dt * 1.5));
    const far = gaze;
    if (view === 0)
      camera.position.set(
        mid.x + Math.sin(spin) * far,
        1.2 + far * 0.18,
        mid.z + Math.cos(spin) * far,
      );
    if (view === 1) camera.position.set(mid.x, 3 + far * 1.1, mid.z + 0.01);
    if (view === 2) {
      const side = vec(foe?.pos ?? [0, 0, 1])
        .sub(p)
        .normalize()
        .cross(Y);
      camera.position.copy(mid).addScaledVector(side, far).setY(1.35);
    }
    camera.lookAt(mid.x, 1.05, mid.z);
  } else {
    camera.rotation.set(pitch - (view === 1 ? 0 : 0.1), yaw, 0, "YXZ");
    const q = camera.quaternion;
    if (view === 1)
      camera.position
        .copy(head)
        .add(new T.Vector3(0, 0.06, -0.09).applyQuaternion(q));
    else {
      // The crosshair sits where a blow lands: on the line of the strike, at the foe's distance.
      const riding = me.horse?.ridden;
      const far =
        me.shoots || me.act === "couch"
          ? 20
          : foe
            ? T.MathUtils.clamp(p.distanceTo(vec(foe.pos)), 1.3, 7)
            : 5;
      focus += (far - focus) * (1 - Math.exp(-dt * 7));
      const aim = new T.Vector3(0, 0, -1).applyEuler(
        new T.Euler(pitch, yaw, 0, "YXZ"),
      );
      const at = p
        .clone()
        .setY(me.base + 1.38)
        .addScaledVector(aim, focus);
      const offset = new T.Vector3(
        view === 0 ? 0.95 : 0,
        view === 0 ? 0.42 : 1.1,
        (view === 0 ? 1.9 : 3.3) + (riding ? 1.9 : 0),
      );
      camera.position
        .copy(p)
        .setY(me.base + 1.45)
        .add(offset.applyQuaternion(q));
      camera.position.y = Math.max(0.3, camera.position.y);
      camera.lookAt(at);
    }
  }
  // The view tightens as a slash is wound up, and gives as it is let go.
  const wound = watching
      ? 0
      : me.act === "draw"
        ? me.phase * 3.2
        : me.act === "wind"
          ? me.phase
          : 0,
    loose = !watching && (me.act === "cut" || me.act === "thrust") ? 1 : 0;
  lens +=
    (62 - 5 * wound + 3 * loose - lens) *
    (1 - Math.exp(-dt * (loose ? 22 : 8)));
  roll +=
    ((loose && me.act === "cut" ? me.side[0] * 0.022 : 0) - roll) *
    (1 - Math.exp(-dt * 12));
  if (Math.abs(camera.fov - lens) > 0.01) {
    camera.fov = lens;
    camera.updateProjectionMatrix();
  }
  if (!watching) camera.rotateZ(roll);
  audio.listen(camera.position, camera.getWorldDirection(ahead));
  audio.time(slow);
  shake *= Math.exp(-dt * 14);
  const t = performance.now() / 1000;
  camera.position.x += Math.sin(t * 91) * shake * 0.5;
  camera.position.y += Math.sin(t * 117) * shake;
}
/** Whom the player is fighting. */
function nearest() {
  const k = state.fighters[0].target;
  return k === null ? undefined : state.fighters[k];
}

const ACTS = {
  ready: "",
  wind: "Winding up",
  cut: "Cut",
  thrust: "Thrust",
  recover: "Recovering",
  guard: "Guard",
  stagger: "Staggered",
  kick: "Kick",
  dodge: "Dodge",
  dead: "Down",
  draw: "Drawing",
  load: "Loading",
  swap: "Changing arms",
  couch: "Lance couched",
  thrown: "Thrown down",
};
function bars(id, f) {
  $(id).hidden = !f;
  if (!f) return;
  $(id + "Name").textContent =
    f.kit + (f.ammo === null || id === "foe" ? "" : "  ·  " + f.ammo + " left");
  $(id + "Act").textContent = f.riposte ? "Riposte!" : ACTS[f.act];
  $(id + "Health").style.width = f.health + "%";
  $(id + "Breath").style.width = f.stamina * 100 + "%";
}
function drawDial() {
  const g = dial,
    me = state.fighters[0];
  g.setTransform(2, 0, 0, 2, 170, 170);
  g.clearRect(-85, -85, 170, 170);
  if (watching || me.act === "dead") return;
  const angle = (s) => Math.atan2(-s[1], s[0]);
  const arc = (a, half, r, w, c) => {
    g.beginPath();
    g.arc(0, 0, r, a - half, a + half);
    g.lineWidth = w;
    g.strokeStyle = c;
    g.stroke();
  };
  g.lineCap = "round";
  // The crosshair.
  g.fillStyle = "rgba(31,36,40,.8)";
  g.beginPath();
  g.arc(0, 0, 2, 0, 7);
  g.fill();
  const busy = ["wind", "cut", "guard"].includes(me.act) && !me.stab;
  if (me.stab || me.act === "thrust") arc(0, Math.PI, 9, 3, "#2f6fb3");
  // A bow's ring closes as it is drawn.
  if (me.act === "draw")
    arc(
      0,
      Math.PI,
      44 - 34 * me.phase,
      3,
      me.phase >= 1 ? "#e0a100" : "#2f6fb3",
    );
  if (me.act === "load")
    arc(-Math.PI / 2, Math.PI * me.phase, 16, 4, "rgba(31,36,40,.5)");
  if (busy) {
    arc(0, Math.PI, 52, 1.5, "rgba(31,36,40,.25)");
    // Where one kind of slash ends and the next begins.
    if (me.act !== "guard")
      for (const [, from] of options.strokes)
        arc(((from - 90) * Math.PI) / 180, 0.015, 52, 7, "rgba(31,36,40,.4)");
    const a = angle(me.side);
    if (me.act === "guard") {
      const c = me.parry ? "#e0a100" : "#2f6fb3";
      // In the middle it is against stabs, at the rim against slashes.
      if (Math.hypot(...me.dial) < 0.35) arc(0, Math.PI, 16, 5, c);
      else arc(a, 0.62, 52, 6, c);
    } else {
      // The line the blow will take, from its side through the crosshair.
      const [x, y] = [Math.cos(a), Math.sin(a)];
      g.strokeStyle =
        me.ready || me.act === "cut" ? "#2f6fb3" : "rgba(47,111,179,.4)";
      g.lineWidth = 3;
      g.beginPath();
      g.moveTo(x * 60, y * 60);
      g.lineTo(-x * 34, -y * 34);
      g.moveTo(-x * 34 + (x * 8 - y * 6), -y * 34 + (y * 8 + x * 6));
      g.lineTo(-x * 34, -y * 34);
      g.lineTo(-x * 34 + (x * 8 + y * 6), -y * 34 + (y * 8 - x * 6));
      g.stroke();
      // The charge closes round the ring from the side the blow comes from.
      if (me.act === "wind")
        arc(
          a,
          0.12 + me.phase * (Math.PI - 0.12),
          52,
          me.phase >= 1 ? 6 : 4,
          me.phase >= 1 ? "#e0a100" : "#2f6fb3",
        );
    }
  }
  if (me.threat) {
    const [x, y, loose] = me.threat;
    const c = loose ? "#e0a100" : "#c4552d";
    if (Math.hypot(x, y) < 0.2) arc(0, Math.PI, 14, 4, c);
    else arc(angle([x, y]), 0.4, 70, 9, c);
  }
}

/** One short line of advice for the moment, until it has been followed a few times. */
function coach() {
  const me = state.fighters[0],
    foe = nearest();
  if (watching || !foe || me.act === "dead" || page.coach[0] < 0.5) return "";
  const fresh = (k) => (learnt.get(k) ?? 0) < 3;
  const gap = vec(me.pos).distanceTo(vec(foe.pos));
  if (me.riposte && fresh("riposte")) return "Now! Click to stab back";
  if (me.threat && me.act !== "guard" && !["cut", "thrust"].includes(me.act)) {
    const [x, y] = me.threat;
    if (Math.hypot(x, y) < 0.2)
      return fresh("centre") ? "Stab coming: hold right, mouse still" : "";
    const way =
      Math.abs(x) > Math.abs(y)
        ? x < 0
          ? "left"
          : "right"
        : y > 0
          ? "up"
          : "down";
    return fresh("side") ? "Slash coming: hold right, pull " + way : "";
  }
  if (me.act === "guard") {
    if (!me.threat || !fresh("side")) return "";
    const [x, y] = me.threat,
      off = Math.hypot(x - me.dial[0], y - me.dial[1]);
    return off > 0.7 ? "Pull the guard to the mark" : "";
  }
  if (me.shoots) {
    if (gap < 4 && fresh("swap")) return "Too close: Q draws a blade";
    if (me.act === "ready" && fresh("shoot"))
      return "Hold to draw, let go to shoot";
    return "";
  }
  if (me.stamina < 0.15) return "Out of breath: step back";
  if (foe.act === "guard" && foe.phase > 0.6 && fresh("kick"))
    return gap < 1.5 ? "F kicks a guard open" : "";
  if (me.act === "ready" && gap < 2.1) {
    if (fresh("stab")) return "Click to stab";
    if (fresh("slash"))
      return "Hold to charge a slash, pull it to a side, let go";
  }
  if (me.act === "wind" && me.phase >= 1 && fresh("slash")) return "Let go";
  return "";
}
function learn(e) {
  const did = (k) => learnt.set(k, (learnt.get(k) ?? 0) + 1);
  if (e.by === 0 && e.kind === "hit") {
    did(state.fighters[0].act === "thrust" ? "stab" : "slash");
    if (state.fighters[0].riposte) did("riposte");
  }
  if (e.by === 0 && e.kind === "kick") did("kick");
  if (e.who === 0 && e.kind === "shot") did("shoot");
  if (e.who === 0 && (e.kind === "block" || e.kind === "parry"))
    did(Math.hypot(...state.fighters[0].dial) < 0.35 ? "centre" : "side");
}

function draw(dt) {
  figures.forEach((f, i) =>
    f.update(state.fighters[i], dt, i === 0 && view === 1 && !watching),
  );
  drawArrows();
  const sights = study.open && !director ? study.sights() : null;
  const aim = (k) => {
    const [key, , , w, h] = sights[k];
    study.aim(
      camera,
      key,
      state.fighters[0],
      (w * innerWidth) / (h * innerHeight),
    );
    drawLine(k ? 0 : dt);
  };
  if (sights) aim(0);
  else {
    look(Math.max(dt, 0.001));
    drawLine(dt);
  }
  for (const m of [sticks, knobs, boards, shafts]) m.show();
  if (place) {
    clock += dt;
    const light = +(new URLSearchParams(location.search).get("light") ?? 0);
    place.update(
      { time: clock, actors: [], arrows: [], points: [], events: [] },
      dt,
      camera,
      light,
    );
  }
  // The sun's shadows go where the eye is.
  sun.target.position.copy(
    watcher && !study.open ? watched : vec(state.fighters[0].pos),
  );
  sun.position
    .copy(sun.target.position)
    .add(new T.Vector3(4, 9, 3).multiplyScalar(2));
  const o = new T.Object3D();
  let n = 0;
  for (let i = sparks.length; i--; ) {
    const s = sparks[i];
    s.age += dt;
    s.v.y -= 9 * dt;
    s.p.addScaledVector(s.v, dt);
    if (s.age > 0.45 || s.p.y < 0) {
      sparks.splice(i, 1);
      continue;
    }
    if (n >= 400) continue;
    o.position.copy(s.p);
    o.lookAt(s.p.clone().add(s.v));
    o.scale.setScalar(1 - s.age / 0.45);
    o.updateMatrix();
    sparkMesh.setMatrixAt(n, o.matrix);
    sparkMesh.setColorAt(n++, s.color);
  }
  sparkMesh.count = n;
  sparkMesh.instanceMatrix.needsUpdate = true;
  if (sparkMesh.instanceColor) sparkMesh.instanceColor.needsUpdate = true;
  if (sights)
    screen.render(
      scene,
      camera,
      sights.map((v) => v.slice(1)),
      aim,
    );
  else screen.render(scene, camera);
  for (let i = pops.length; i--; ) {
    const p = pops[i];
    p.age += Math.max(dt, 0.004);
    const at = p.at
      .clone()
      .setY(p.at.y + p.age * 0.5)
      .project(camera);
    p.el.style.left = (at.x * 0.5 + 0.5) * innerWidth + "px";
    p.el.style.top = (0.5 - at.y * 0.5) * innerHeight + "px";
    p.el.style.opacity = Math.min(1, 3 - p.age * 3);
    if (p.age > 1 || at.z > 1) {
      p.el.remove();
      pops.splice(i, 1);
    }
  }
  bars("me", study.open ? undefined : state.fighters[0]);
  bars("foe", nearest());
  drawDial();
  if (performance.now() > sayUntil) $("say").textContent = "";
  $("coach").textContent = coach();
  $("score").textContent = tally();
  const crowd = state.fighters.length > 2;
  figures.forEach((f, i) =>
    f.showLife(
      state.fighters[i],
      crowd &&
        !director &&
        (i > 0 || watching) &&
        camera.position.distanceTo(vec(state.fighters[i].pos)) < 16,
    ),
  );
}
function loop(t) {
  const real = Math.min(0.05, (t - last) / 1000);
  last = t;
  if (running) draw($("panel").hidden || watching ? advance(real) : 0);
  requestAnimationFrame(loop);
}
function resize() {
  study.name();
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.setSize(innerWidth, innerHeight, false);
  camera.aspect = innerWidth / innerHeight;
  camera.updateProjectionMatrix();
}
addEventListener("resize", resize);

function slider(name, value, min, max, label) {
  const l = document.createElement("label"),
    o = document.createElement("output"),
    r = document.createElement("input");
  Object.assign(r, { type: "range", min, max, step: (max - min) / 100 });
  r.value = value;
  const show = () => (o.textContent = (+r.value).toFixed(max > 20 ? 0 : 2));
  show();
  l.append(label, o, r);
  r.oninput = () => {
    show();
    changed[name] = +r.value;
    if (name in page) page[name][0] = +r.value;
    else game?.tune(name, +r.value);
    save();
  };
  r.reset = () => {
    r.value = value;
    show();
    if (name in page) page[name][0] = value;
    else game?.tune(name, value);
  };
  if (name in changed) {
    r.value = changed[name];
    show();
    if (name in page) page[name][0] = changed[name];
  }
  $("tuning").append(l);
  return r;
}
const store = "crusader-greybox";
function save() {
  try {
    localStorage.setItem(store, JSON.stringify(changed));
  } catch {}
}

/** Loads the game's battlefields. Stays with the yard if they cannot be had. */
async function survey() {
  if (grounds) return;
  $("say").textContent = "Pitching camp…";
  sayUntil = Infinity;
  try {
    const at = new URL("wasm/crusader_web.js", location.href).href;
    const [world, wasm] = await Promise.all([
      import("../world.js"),
      import(at),
    ]);
    await Promise.all([wasm.default(), world.ready]);
    // Its haze has taken the place of the yard's fog in every shader.
    blank.fog = null;
    grounds = {
      raise(map, half) {
        const lists = new wasm.Lists(map, half),
          field = new world.Field(lists, { team: 0, points: [] }, {});
        lists.free();
        field.game = { pose: () => new Float32Array() };
        return field;
      },
    };
  } catch (e) {
    console.warn("No battlefield:", e);
    $("look").value = "1";
  }
  sayUntil = 0;
}

async function open() {
  const bytes = Uint8Array.from(atob(WASM), (c) => c.charCodeAt(0));
  await init({ module_or_path: bytes });
  options = JSON.parse(choices());
  options.kits.forEach((k, i) => $("studyKit").add(new Option(k, i)));
  study.know(options.strokes);
  for (const id of ["kit", "friendKit", "foeKit"]) {
    options.kits.forEach((k, i) => $(id).add(new Option(k, i)));
    $(id).add(new Option("Mixed weapons", ""));
  }
  options.modes.forEach((k, i) => $("mode").add(new Option(k, i)));
  try {
    Object.assign(changed, JSON.parse(localStorage.getItem(store) ?? "{}"));
  } catch {}
  const rows = Object.entries(page).map(([k, [v, a, b, l]]) =>
    slider(k, v, a, b, l),
  );
  rows.push(
    ...options.tuning.map((t) =>
      slider(...t.map((x) => (typeof x === "number" ? +x.toFixed(3) : x))),
    ),
  );
  for (const id of ["skill", "archers", "riders", "allies", "foes"]) {
    const o = $(id).parentElement.querySelector("output");
    ($(id).oninput = () => (o.textContent = $(id).value))();
  }
  $("reset").onclick = () => {
    for (const k in changed) delete changed[k];
    rows.forEach((r) => r.reset());
    save();
  };
  $("copy").onclick = async () => {
    const text = JSON.stringify(changed, null, 1);
    try {
      await navigator.clipboard.writeText(text);
      $("copy").textContent = "Copied";
      setTimeout(() => ($("copy").textContent = "Copy settings"), 1500);
    } catch {
      prompt("Settings", text);
    }
  };
  resize();
  if (location.protocol.startsWith("http"))
    dress(
      [...LOOKS.flat(), "Archer", "Crossbowman", "Templar", "Horse archer"],
      [...new Set(Object.values(ARMS))],
    ).then(
      async (w) => {
        wardrobe = w;
        const light = () => {
          const old = wardrobe.sky;
          wardrobe.sky = new T.PMREMGenerator(renderer).fromScene(
            new RoomEnvironment(),
            0.03,
          ).texture;
          if (blank.environment === old && old)
            blank.environment = wardrobe.sky;
        };
        light();
        canvas.addEventListener("webglcontextrestored", () =>
          setTimeout(light),
        );
        blank.environmentIntensity = 0.45;
        $("lookRow").hidden = false;
        $("look").onchange = async () => {
          if ($("look").value === "2") await survey();
          start(true);
          $("panel").hidden = false;
        };
        const asked = new URLSearchParams(location.search).get("look");
        if (asked) $("look").value = asked;
        if ($("look").value !== "0") {
          if ($("look").value === "2") await survey();
          start(watching);
          $("panel").hidden =
            study.open || new URLSearchParams(location.search).has("watch");
        }
      },
      () => {},
    );
  // The last setup comes back; an address can ask for another.
  const form = [
    "look",
    "kit",
    "friendKit",
    "foeKit",
    "mode",
    "skill",
    "foes",
    "allies",
    "archers",
    "riders",
    "format",
    "horse",
    "foeHorse",
  ];
  const put = (id, v) => {
      if ($(id).type === "checkbox") $(id).checked = v === "1" || v === true;
      else $(id).value = v;
    },
    get = (id) => ($(id).type === "checkbox" ? $(id).checked : $(id).value);
  $("friendKit").value = "";
  // Beside the game's assets the soldiers stand in the lists unless asked otherwise.
  if (location.protocol.startsWith("http")) $("look").value = "2";
  try {
    const old = JSON.parse(localStorage.getItem(store + "-setup") ?? "{}");
    for (const id of form) if (id in old) put(id, old[id]);
  } catch {}
  $("panel").addEventListener("change", () => {
    try {
      localStorage.setItem(
        store + "-setup",
        JSON.stringify(Object.fromEntries(form.map((id) => [id, get(id)]))),
      );
    } catch {}
  });
  const q = new URLSearchParams(location.search);
  const fitForm = () => {
    const f = $("format").value;
    for (const id of ["alliesRow", "friendsRow", "archersRow", "ridersRow"])
      $(id).hidden = f !== "army";
    const most = f === "army" ? 60 : 10;
    if (+$("foes").value > most) $("foes").value = f === "duel" ? 1 : most;
    $("foes").max = most;
    $("mode").parentElement.hidden = f !== "duel";
    $("foeHorse").parentElement.hidden = f === "army";
    for (const id of ["skill", "archers", "riders", "allies", "foes"])
      $(id).oninput();
  };
  $("format").onchange = () => {
    const army = $("format").value === "army";
    $("foes").max = 60;
    $("foes").value = army ? 20 : $("format").value === "all" ? 7 : 1;
    $("foeKit").value = army || $("format").value === "all" ? "" : 0;
    fitForm();
  };
  for (const id of form) if (q.has(id)) put(id, q.get(id));
  fitForm();
  if (q.has("study")) {
    study.read(q);
    if (q.has("kit")) $("studyKit").value = q.get("kit");
  }
  start(true, q.has("study"));
  $("panel").hidden = q.has("watch") || study.open;
  hint();
  // For automated checks.
  window.greybox = {
    state: () => state,
    start,
    press: (f) => (flags = f),
    mouse,
    set: (k, v) => (k === "slow" ? (slow = v) : (view = v)),
    // For filming: one frame at a time, seen by a camera of its own.
    audio,
    direct: (f) => (director = f),
    study,
    frame: (dt) => draw(dt && advance(dt)),
    place: () => place,
  };
  if (!q.has("film")) requestAnimationFrame(loop);
}
open();
