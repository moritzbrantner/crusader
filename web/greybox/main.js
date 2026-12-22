import * as T from "three";
import init, { Greybox, choices } from "wasm";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import { audio } from "./noise.js";
import { Joints, dress, embody } from "../fighters.js";

const $ = (id) => document.getElementById(id);
const vec = (a) => new T.Vector3(...a);
const canvas = $("view"),
  dial = $("dial").getContext("2d");
const renderer = new T.WebGLRenderer({ canvas, antialias: true });
renderer.shadowMap.enabled = true;
const scene = new T.Scene();
scene.background = new T.Color(0xcfd3d4);
scene.fog = new T.Fog(0xcfd3d4, 12, 34);
const camera = new T.PerspectiveCamera(62, 1, 0.05, 80);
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
  drama = 0,
  lens = 62,
  roll = 0,
  wardrobe,
  spin = 0.6;
const ahead = new T.Vector3(),
  watched = new T.Vector3();
const mouse = new T.Vector2(),
  keys = new Set(),
  changed = {};

// --- The ring --------------------------------------------------------------------------------
const fill = new T.HemisphereLight(0xffffff, 0x9a9f9f, 1.9);
scene.add(fill);
const sun = new T.DirectionalLight(0xffffff, 2.2);
sun.position.set(4, 9, 3);
sun.castShadow = true;
sun.shadow.mapSize.set(2048, 2048);
Object.assign(sun.shadow.camera, {
  left: -16,
  right: 16,
  top: 16,
  bottom: -16,
  far: 30,
});
scene.add(sun);
const floor = new T.Mesh(
  new T.PlaneGeometry(60, 60).rotateX(-Math.PI / 2),
  new T.MeshStandardMaterial({ color: 0xb9bdbd, roughness: 1 }),
);
floor.receiveShadow = true;
scene.add(floor);
const lines = new T.GridHelper(18, 18, 0x7c8385, 0xa3a9aa);
lines.position.y = 0.004;
const yard = new T.Group();
yard.add(lines);
scene.add(yard);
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
class Figure {
  constructor(f) {
    this.group = new T.Group();
    scene.add(this.group);
    this.colour = colourOf(f.team);
    this.skin = new T.MeshStandardMaterial({
      color: this.colour,
      roughness: 0.75,
    });
    this.steel = new T.MeshStandardMaterial({
      color: 0x30363a,
      roughness: 0.4,
    });
    const wood = new T.MeshStandardMaterial({
      color: 0x8a6b4a,
      roughness: 0.9,
    });
    const add = (g, m) => {
      const x = new T.Mesh(g, m);
      x.castShadow = true;
      this.group.add(x);
      return x;
    };
    this.bones = BONES.map(() => add(stick, this.skin));
    this.head = add(knob, this.skin);
    this.hands = [6, 9].map((j) => [j, add(knob, this.skin)]);
    this.haft = add(stick, f.edge > 0.5 ? wood : this.steel);
    this.blade = add(stick, this.steel);
    this.guard = add(stick, this.steel);
    if (f.shield) {
      this.shield = add(
        new T.CylinderGeometry(f.shield, f.shield, 0.035, 28),
        new T.MeshStandardMaterial({
          color: 0x5c6469,
          transparent: true,
          opacity: 0.75,
        }),
      );
    }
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
    this.trail = this.colour.clone().lerp(new T.Color(0xffffff), 0.25);
    // Health over the head, in the side's colour.
    const bar = (color) => {
      const s = new T.Sprite(
        new T.SpriteMaterial({ color, depthTest: false, transparent: true }),
      );
      s.center.set(0, 0.5);
      s.renderOrder = 3;
      this.group.add(s);
      return s;
    };
    this.life = [bar(0x2a3034), bar(this.colour)];
    this.life[1].renderOrder = 4;
  }
  showLife(f, on) {
    const right = new T.Vector3().setFromMatrixColumn(camera.matrixWorld, 0);
    const at = vec(f.joints[3]);
    at.y += 0.42;
    // Much the same size on screen, near or far.
    const size = T.MathUtils.clamp(
      camera.position.distanceTo(at) / 5,
      0.25,
      1.3,
    );
    at.addScaledVector(right, -0.26 * size);
    this.life.forEach((s, k) => {
      s.visible = on && f.act !== "dead";
      s.position.copy(at);
      s.scale.set(
        size * (k ? Math.max(0.001, (0.52 * f.health) / 100) : 0.52),
        size * 0.04,
        1,
      );
    });
  }
  update(f, dt, hidden) {
    const j = f.joints.map(vec);
    BONES.forEach(([a, b, r], i) => span(this.bones[i], j[a], j[b], r));
    this.head.position.copy(j[3]);
    this.head.scale.set(0.105, 0.125, 0.115);
    this.head.visible = !hidden;
    this.bones[2].visible = !hidden;
    for (const [k, m] of this.hands) {
      m.position.copy(j[k]);
      m.scale.setScalar(0.05);
    }
    const [hilt, tip, boss] = f.arms.map(vec),
      along = tip.clone().sub(hilt);
    const from = hilt.clone().addScaledVector(along, f.edge > 0.5 ? f.edge : 0);
    const butt = hilt
      .clone()
      .addScaledVector(
        along,
        -Math.max(f.butt / along.length(), f.edge > 0.4 ? 0.2 : 0.17),
      );
    span(this.haft, butt, from, 0.016);
    span(
      this.blade,
      from,
      tip,
      /axe/i.test(f.kit)
        ? 0.08
        : /Mace/.test(f.kit)
          ? 0.05
          : f.kit === "Quarterstaff"
            ? 0.017
            : 0.026,
      0.009,
    );
    const cross = f.edge > 0.5 ? 0 : 0.09,
      side = along
        .clone()
        .cross(new T.Vector3(...f.facing))
        .normalize();
    this.guard.visible = cross > 0;
    if (cross) {
      const at = hilt.clone().addScaledVector(along, 0.06);
      span(
        this.guard,
        at.clone().addScaledVector(side, -cross),
        at.addScaledVector(side, cross),
        0.013,
      );
    }
    if (this.shield) {
      this.shield.position.copy(boss);
      this.shield.quaternion.setFromUnitVectors(Y, vec(f.facing));
    }
    const glow = f.parry
      ? 0xe0a100
      : f.act === "wind" && f.ready
        ? 0x555555
        : 0;
    this.steel.emissive.setHex(glow);
    this.flash = Math.max(0, this.flash - dt * 5);
    this.skin.emissive.setRGB(this.flash, this.flash, this.flash);

    if (dt > 0) {
      this.path.unshift([
        from,
        tip,
        f.act === "cut" || f.act === "thrust" ? 1 : 0,
      ]);
      this.path.length = Math.min(this.path.length, 40);
    }
    const colour = this.trail;
    for (let i = 0; i < 40; i++) {
      const s = this.path[Math.min(i, this.path.length - 1)] ?? [tip, tip, 0];
      this.spots.set([...s[0].toArray(), ...s[1].toArray()], i * 6);
      const a =
        s[2] *
        Math.max(0, 1 - i / 22) *
        (view === 1 && !watching ? 0.16 : f.team ? 0.4 : 0.55);
      this.tints.set(
        [
          colour.r,
          colour.g,
          colour.b,
          a * 0.15,
          colour.r,
          colour.g,
          colour.b,
          a,
        ],
        i * 8,
      );
    }
    this.ribbon.geometry.attributes.position.needsUpdate = true;
    this.ribbon.geometry.attributes.color.needsUpdate = true;
  }
  dispose() {
    this.group.removeFromParent();
    this.ribbon.geometry.dispose();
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
  };
function lookOf(f, i) {
  const side = LOOKS[f.team % 2];
  // Only the first two of a side have a shield to show.
  return side[Math.floor(i / 2 + f.team) % (f.shield ? 2 : 3)];
}
class Soldier extends Figure {
  constructor(f, i) {
    super(f);
    this.index = i;
    for (const m of this.group.children)
      if (m !== this.ribbon) m.visible = false;
    this.joints = new Joints(84);
    this.worn = [
      wardrobe.outfits[lookOf(f, i)],
      wardrobe.weapons[ARMS[f.kit]],
    ].map((o) => embody(this.group, o, this.joints, wardrobe.shade, 60));
    this.worn.forEach((w) => (w.shades[1].visible = true));
    this.parryGlow = new T.PointLight(0xffc040, 0, 1.6);
    this.group.add(this.parryGlow);
  }
  update(f, dt, hidden) {
    super.update(f, dt, hidden);
    for (const m of [this.head, this.bones[2], this.guard]) m.visible = false;
    if (this.shield) this.shield.visible = false;
    const far = camera.position.distanceTo(vec(f.pos)),
      level = far < 7 ? 0 : far < 18 ? 1 : 2;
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
    this.parryGlow.position.copy(vec(f.arms[0]).lerp(vec(f.arms[1]), 0.5));
    this.parryGlow.intensity = f.parry ? 3 : 0;
  }
  dispose() {
    super.dispose();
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
scene.add(line);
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
scene.add(glint);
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
    path = watching ? [] : game.path();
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
scene.add(sparkMesh);
function burst(at, color, count, way) {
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
      audio.play(e.zone === "Head" ? "hit-head" : "hit-mail", {
        at: e.at,
        gain: 0.6 + hard * 0.4,
      });
      if (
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
      if (e.by === 0 && !watching)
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
    case "kick":
      audio.play("kick", { at: e.at });
      burst(e.at, 0x9a9f9f, 8);
      hold(40);
      break;
    case "death":
      audio.play("death", { at: state.fighters[e.who].pos });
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
function start(watch) {
  watching = watch;
  game?.free();
  const format = $("format").value,
    kit = (id) => ($(id).value === "" ? null : +$(id).value);
  game = new Greybox(
    JSON.stringify({
      kit: kit("kit"),
      friend_kit: kit("friendKit"),
      foe_kit: kit("foeKit"),
      mode: +$("mode").value,
      skill: +$("skill").value,
      allies: format === "teams" ? +$("allies").value : 0,
      foes: +$("foes").value,
      all: format === "all",
      rounds: format !== "duel",
      watch,
      seed: round,
    }),
  );
  ended = 0;
  for (const [k, v] of Object.entries(changed))
    if (!(k in page)) game.tune(k, v);
  figures.forEach((f) => f.dispose());
  state = JSON.parse(game.frame());
  yard.scale.set(state.half / 9, 1, state.half / 9);
  const real = wardrobe && $("look").value === "1";
  const Kind = real ? Soldier : Figure;
  scene.environment = real ? wardrobe.sky : null;
  fill.intensity = real ? 0.7 : 1.9;
  sun.intensity = real ? 1.8 : 2.2;
  learnt.clear();
  figures = state.fighters.map((f, i) => new Kind(f, i));
  yaw = pitch = freeze = shake = 0;
  flags = tap = 0;
  running = true;
  $("panel").hidden = true;
  hint();
}
function hint() {
  $("hint").textContent = !$("panel").hidden
    ? ""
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
  begin(false);
  lock();
};
$("watch").onclick = () => begin(true);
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
  const once = { KeyE: 4, KeyF: 8, Space: 16 }[e.code];
  if (once) tap |= once;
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
function advance(dt) {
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
      ["wind", "cut", "thrust", "guard"].includes(me.act) || flags & 7;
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
  state = JSON.parse(game.frame());
  yaw += state.help[0];
  pitch += state.help[1];
  if (watching || state.fighters[0].act === "dead") yaw = state.fighters[0].yaw;
  settle(dt);
  state.events.forEach((e) => {
    happen(e);
    if (!watching) learn(e);
  });
  return dt;
}

function look(dt) {
  const me = state.fighters[0],
    p = vec(me.pos),
    head = vec(me.joints[3]);
  const foe = nearest();
  const watcher =
    watching ||
    (me.act === "dead" && $("format").value !== "duel" && me.phase > 1.2);
  if (watcher) {
    // Turn about the press of the fight, near enough to see it.
    const up = state.fighters.filter((f) => f.act !== "dead");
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
      const far = foe
        ? T.MathUtils.clamp(p.distanceTo(vec(foe.pos)), 1.3, 7)
        : 5;
      focus += (far - focus) * (1 - Math.exp(-dt * 7));
      const aim = new T.Vector3(0, 0, -1).applyEuler(
        new T.Euler(pitch, yaw, 0, "YXZ"),
      );
      const at = p
        .clone()
        .setY(p.y + 1.38)
        .addScaledVector(aim, focus);
      const offset = new T.Vector3(
        view === 0 ? 0.95 : 0,
        view === 0 ? 0.42 : 1.1,
        view === 0 ? 1.9 : 3.3,
      );
      camera.position
        .copy(p)
        .setY(p.y + 1.45)
        .add(offset.applyQuaternion(q));
      camera.position.y = Math.max(0.3, camera.position.y);
      camera.lookAt(at);
    }
  }
  // The view tightens as a slash is wound up, and gives as it is let go.
  const wound = !watching && me.act === "wind" ? me.phase : 0,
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
};
function bars(id, f) {
  $(id).hidden = !f;
  if (!f) return;
  $(id + "Name").textContent = f.kit;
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
  if (busy) {
    arc(0, Math.PI, 52, 1.5, "rgba(31,36,40,.25)");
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
  if (e.who === 0 && (e.kind === "block" || e.kind === "parry"))
    did(Math.hypot(...state.fighters[0].dial) < 0.35 ? "centre" : "side");
}

function draw(dt) {
  figures.forEach((f, i) =>
    f.update(state.fighters[i], dt, i === 0 && view === 1 && !watching),
  );
  look(Math.max(dt, 0.001));
  drawLine(dt);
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
  renderer.render(scene, camera);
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
  bars("me", state.fighters[0]);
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

async function open() {
  const bytes = Uint8Array.from(atob(WASM), (c) => c.charCodeAt(0));
  await init({ module_or_path: bytes });
  options = JSON.parse(choices());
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
  for (const id of ["skill", "allies", "foes"]) {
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
    dress(LOOKS.flat(), [...new Set(Object.values(ARMS))]).then(
      (w) => {
        wardrobe = w;
        const light = () => {
          const old = wardrobe.sky;
          wardrobe.sky = new T.PMREMGenerator(renderer).fromScene(
            new RoomEnvironment(),
            0.03,
          ).texture;
          if (scene.environment === old && old)
            scene.environment = wardrobe.sky;
        };
        light();
        canvas.addEventListener("webglcontextrestored", () =>
          setTimeout(light),
        );
        scene.environmentIntensity = 0.45;
        $("lookRow").hidden = false;
        $("look").onchange = () => start(true) ?? ($("panel").hidden = false);
        if (new URLSearchParams(location.search).get("look") === "1")
          $("look").value = "1";
        if ($("look").value === "1") {
          start(watching);
          $("panel").hidden = new URLSearchParams(location.search).has("watch");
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
    "format",
  ];
  $("friendKit").value = "";
  try {
    const old = JSON.parse(localStorage.getItem(store + "-setup") ?? "{}");
    for (const id of form) if (id in old) $(id).value = old[id];
  } catch {}
  $("panel").addEventListener("change", () => {
    try {
      localStorage.setItem(
        store + "-setup",
        JSON.stringify(Object.fromEntries(form.map((id) => [id, $(id).value]))),
      );
    } catch {}
  });
  const q = new URLSearchParams(location.search);
  const fitForm = () => {
    const f = $("format").value;
    $("alliesRow").hidden = $("friendsRow").hidden = f !== "teams";
    $("mode").parentElement.hidden = f === "all";
  };
  $("format").onchange = fitForm;
  for (const id of [
    "kit",
    "foeKit",
    "mode",
    "skill",
    "foes",
    "allies",
    "format",
  ])
    if (q.has(id)) $(id).value = q.get(id);
  fitForm();
  for (const id of ["skill", "allies", "foes"]) $(id).oninput();
  start(true);
  $("panel").hidden = q.has("watch");
  hint();
  // For automated checks.
  window.greybox = {
    state: () => state,
    start,
    press: (f) => (flags = f),
    mouse,
    set: (k, v) => (k === "slow" ? (slow = v) : (view = v)),
  };
  requestAnimationFrame(loop);
}
open();
