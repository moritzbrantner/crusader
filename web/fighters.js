import * as T from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { KTX2Loader } from "three/addons/loaders/KTX2Loader.js";
import { MeshoptDecoder } from "three/addons/libs/meshopt_decoder.module.js";
import { clone } from "three/addons/utils/SkeletonUtils.js";

const weapons = {
  ArmingSword: "sword.arming",
  Sabre: "sword.sabre",
  GreatSword: "sword.great",
  BeardedAxe: "axe.bearded",
  Dagger: "dagger.plain",
  Spear: "spear.leaf",
  Lance: "spear.leaf",
  Falchion: "sword.falchion",
};
const kits = ["knight", "soldier"];
const json = async (url) => (await fetch(url)).json();
const teams = [0xad2720, 0x087062];
export async function arsenal(renderer) {
  const ktx = new KTX2Loader()
    .setTranscoderPath("./basis/")
    .detectSupport(renderer)
    .setWorkerLimit(2);
  const loader = new GLTFLoader()
    .setKTX2Loader(ktx)
    .setMeshoptDecoder(MeshoptDecoder);
  const store = {},
    clips = {},
    sockets = {};
  async function load(key, url) {
    const asset = await loader.loadAsync(url);
    store[key] = asset.scene;
    for (const a of asset.animations)
      clips[key === "horse" ? "horse/" + a.name : a.name] = a;
    asset.scene.traverse((n) => {
      if (n.isMesh) {
        n.castShadow = true;
        n.receiveShadow = true;
        n.frustumCulled = !n.isSkinnedMesh;
        if (n.material.metalness > 0.8) n.material.metalness = 0.56;
      }
    });
  }
  await Promise.all([
    ...kits.flatMap((k) => [
      load(k, "humanoid.ranger.male.outfit." + k + ".gltf"),
      load(k + "Armor", "armor." + k + ".default.gltf"),
    ]),
    ...[
      "base",
      "sword",
      "strike",
      "defend",
      "ready",
      "crossbow",
      "bow-upper",
      "ride",
      "hit",
    ].map((k) => load(k, k + ".glb")),
    ...[
      ...new Set([
        ...Object.values(weapons),
        "shield.round",
        "shield.kite",
        "crossbow",
        "bow.short",
      ]),
    ].map((k) =>
      load(k, "humanoid/equipment/equipment." + k + ".default.gltf"),
    ),
  ]);
  const path = "kits/greyhaven-mounts/";
  await Promise.all([
    load("horse", path + "scenes/greyhaven.mount.horse/default.gltf"),
    load(
      "oak",
      "kits/greyhaven-trees/scenes/greyhaven-trees.kit.oak-young/lod1.gltf",
    ),
  ]);
  for (const s of [
    ...(await json("sockets.json")).sockets,
    ...(await json(path + "descriptor.json")).assets[0].sockets,
  ])
    sockets[s.id] = s;
  // Mounted attacks share the hands and spine, leaving the hips in the saddle.
  for (const clip of Object.values(clips)) {
    if (clip.name.startsWith("Ride_")) continue;
    const upper = clip.tracks.filter(
      (t) => !/^(root|pelvis|thigh|calf|foot|ball|skirt|ik_)/i.test(t.name),
    );
    clips["upper/" + clip.name] = new T.AnimationClip(
      "upper/" + clip.name,
      clip.duration,
      upper,
    );
  }
  ktx.dispose();
  return { store, clips, sockets };
}

function attach(root, socket, model) {
  const joint = root.getObjectByName(socket.joint);
  const frame = new T.Group();
  frame.position.fromArray(socket.translation);
  frame.quaternion.fromArray(socket.rotation);
  joint.add(frame);
  frame.add(model);
  return frame;
}
function pose(s) {
  if (s.action === "hit") return ["Hit_Upper_Front", s.phase];
  if (s.action === "kick") return ["Kick_Front", s.phase];
  if (s.action === "guard")
    return [
      s.shield > 0
        ? [
            "Shield_Guard_Mid_Loop",
            "Shield_Guard_Mid_Loop",
            "Shield_Guard_High_Loop",
            "Shield_Guard_Low_Loop",
          ][s.dir]
        : "TwoHand_Guard_Loop",
    ];
  if (s.action === "aim")
    return [
      s.class === "Crossbowman" ? "Crossbow_Aim_Loop" : "Bow_Hold_Upper_Loop",
    ];
  if (s.action === "reload") return ["Crossbow_Reload", s.phase];
  if (["wind", "strike", "recover"].includes(s.action) && !s.tip) {
    let name = [
      "Sword_Slash_Mid_L",
      "Sword_Slash_Mid_R",
      "Sword_Slash_High_C",
      "Sword_Regular_B",
    ][s.dir];
    if (["Spear", "Lance"].includes(s.weapon)) name = "Spear_Thrust_A";
    if (["GreatSword", "BeardedAxe"].includes(s.weapon))
      name = [
        "TwoHand_Swing_B",
        "TwoHand_Swing_A",
        "TwoHand_Swing_C",
        "TwoHand_Swing_A",
      ][s.dir];
    return [
      name,
      s.action === "wind"
        ? 0.32 * s.phase
        : s.action === "strike"
          ? 0.32 + 0.4 * s.phase
          : 0.72 + 0.28 * s.phase,
    ];
  }
  return [];
}
function play(mixer, clips, name, previous, at) {
  const clip = clips[name];
  if (!clip) {
    if (previous) previous.fadeOut(0.1);
    return null;
  }
  const act = mixer.clipAction(clip);
  if (previous !== act) {
    previous?.fadeOut(0.09);
    act.reset().fadeIn(0.09).play();
  }
  act.paused = at !== undefined;
  if (act.paused) act.time = clip.duration * at;
  return act;
}
export class Fighter {
  constructor(a, s, detail) {
    const { store, sockets } = a;
    this.a = a;
    this.group = new T.Group();
    this.type = s.class;
    const kit = s.team ? "soldier" : "knight";
    const body = (this.body = clone(store[kit]));
    this.group.add(body);
    this.mixer = new T.AnimationMixer(body);
    this.tints = [];
    const tint = (root) =>
      root.traverse((n) => {
        if (
          !n.isMesh ||
          !["faction", "paint", "paint.red", "gambeson"].includes(
            n.material.name,
          )
        )
          return;
        n.material = n.material.clone();
        this.tints.push(n.material);
        n.material.color.setHex(
          n.material.name === "paint.red" ? 0xf4ddaf : teams[s.team],
        );
      });
    tint(body);
    const armor = store[kit + "Armor"];
    for (const node of armor.children) {
      const piece = node.name.replace(kit, "").replace(/^_/, "");
      const side = piece.slice(-1),
        part = piece.slice(0, -2);
      const bone = { pauldron: "upperarm", cuff: "lowerarm", greave: "calf" }[
        part
      ];
      const slot =
        bone && detail
          ? bone + "_" + side + ".armor"
          : /bascinet|kettle-hat/.test(piece)
            ? "head.armor"
            : null;
      if (slot) attach(body, sockets[slot], node.clone());
    }
    const weapon = store[weapons[s.weapon]].clone();
    const staff = ["Spear", "Lance"].includes(s.weapon);
    this.weapon = attach(
      body,
      sockets[staff ? "hand_r.staff" : "hand_r.weapon"],
      weapon,
    );
    if (s.weapon === "Lance") weapon.scale.y = 1.65;
    if (s.shield > 0) {
      const shield = store[s.team ? "shield.round" : "shield.kite"].clone();
      tint(shield);
      this.shield = attach(body, sockets["hand_l.shield"], shield);
    }
    if (s.ranged) {
      const cross = s.class === "Crossbowman";
      this.bow = attach(
        body,
        sockets[cross ? "hand_r.crossbow" : "hand_l.bow"],
        store[cross ? "crossbow" : "bow.short"].clone(),
      );
    }
    if (s.mount !== null) {
      this.horse = clone(store.horse);
      this.group.add(this.horse);
      this.horseMixer = new T.AnimationMixer(this.horse);
      this.seat = attach(this.horse, sockets["saddle.seat"], new T.Group());
    }
  }
  update(s, dt) {
    this.group.position.fromArray(s.p);
    this.body.rotation.set(0, s.yaw + Math.PI, 0);
    this.body.position.set(0, 0, 0);
    const moving = s.speed > 0.45,
      riding = s.mount !== null;
    if (this.horse) this.horse.visible = riding;
    if (riding) {
      this.horse.rotation.y = s.mount + Math.PI;
      const gait =
        s.speed > 6
          ? "Gallop"
          : s.speed > 3
            ? "Trot"
            : moving
              ? "Walk"
              : "Ride_Idle";
      this.gait = play(
        this.horseMixer,
        this.a.clips,
        "horse/" + gait + "_Loop",
        this.gait,
      );
      this.horseMixer.update(dt);
      this.seat.getWorldPosition(this.body.position).sub(this.group.position);
      this.seat.getWorldQuaternion(this.body.quaternion);
    }
    const [action, at] = pose(s);
    const idle = s.ranged
      ? s.class === "Crossbowman"
        ? "Crossbow_Idle_Loop"
        : "Bow_Idle_Loop"
      : s.shield > 0
        ? "Idle_Shield_Loop"
        : "TwoHand_Idle_Loop";
    const base = riding ? "Ride_Idle_Loop" : moving ? "Jog_Fwd_Loop" : idle;
    this.base = play(this.mixer, this.a.clips, base, this.base);
    this.action = play(
      this.mixer,
      this.a.clips,
      action && (riding || moving) ? "upper/" + action : action,
      this.action,
      at,
    );
    if (this.action) this.action.setEffectiveWeight(5);
    this.mixer.update(dt);
    this.weapon.visible = !s.ranged;
    if (this.shield) this.shield.visible = s.shield > 0;
    if (this.bow) this.bow.visible = s.ranged;
    if (s.weapon === "Lance") {
      if (s.tip) {
        const tip = this.weapon.parent
          .worldToLocal(new T.Vector3(...s.tip))
          .sub(this.weapon.position)
          .normalize();
        this.weapon.quaternion.setFromUnitVectors(new T.Vector3(0, 1, 0), tip);
      } else
        this.weapon.quaternion.fromArray(
          this.a.sockets["hand_r.staff"].rotation,
        );
    }
  }
  fall(dt) {
    if (!this.dead) {
      this.mixer.stopAllAction();
      this.dead = this.mixer.clipAction(this.a.clips.Death01);
      this.dead.clampWhenFinished = true;
      this.dead.setLoop(T.LoopOnce).play();
      if (this.horse) this.horse.visible = false;
      this.body.position.set(0, 0, 0);
    }
    this.mixer.update(dt);
  }
  dispose() {
    this.group.removeFromParent();
    this.tints.forEach((m) => m.dispose());
    this.mixer.stopAllAction();
    this.group.traverse((n) => n.skeleton?.dispose());
  }
}
