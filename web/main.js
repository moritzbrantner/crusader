import * as T from "three";
import init, { Game, options } from "./wasm/crusader_web.js";
import { Soundscape } from "./audio.js";
import { arsenal } from "./fighters.js";
import { chooseFighter } from "./picker.js";
import { Screen } from "./screen.js";
import { Field, ready as sceneryReady } from "./world.js";

const $ = (id) => document.getElementById(id);
const canvas = $("field"),
  camera = new T.PerspectiveCamera(54, 1, 0.05, 900);
const keys = new Set(),
  motion = new T.Vector2();
let game, world, assets, renderer, screen, state, choices, config;
let menu = true,
  paused = false,
  watch = false,
  arena = true,
  speed = 1,
  ended = 0,
  hidden = false;
let yaw = 0,
  pitch = 0,
  flags = 0,
  pulses = 0,
  acc = 0,
  elapsed = 0,
  last = 0,
  shake = 0,
  hitstop = 0,
  reach = 5;
let ready = false,
  drag,
  stick,
  cameraMode = 0,
  lastLife = true;
const audio = new Soundscape("sounds/");
const HEAVY = ["GreatSword", "BeardedAxe", "Lance"],
  MAILED = ["Knight", "Templar", "Hospitaller", "Sergeant", "Mamluk", "Ghulam"];
const sound = (cue, how) => {
  if (!menu) audio.play(cue, how);
};
/** What a simulation event sounds like: a few layers, louder when it is the player's own. */
function hear([kind, at, by, on, a, b, c]) {
  const mine = by === state.me || on === state.me,
    gain = mine ? 1 : 0.7;
  const say = (cue, more = 1, delay = 0) =>
    sound(cue, { at: at ?? undefined, gain: gain * more, delay });
  switch (kind) {
    case "swing":
      say(a ? "swing-heavy" : "swing");
      if (Math.random() < (mine ? 0.55 : 0.3)) say("effort", 0.8);
      break;
    case "hit": {
      if (c) say("arrow-flesh");
      else {
        const from = state.actors[by],
          mailed = MAILED.includes(classes[on]);
        if (from && HEAVY.includes(from.weapon)) say("hit-heavy");
        say(
          b === "Head"
            ? "hit-head"
            : b === "Horse" || !mailed
              ? "hit-flesh"
              : "hit-mail",
        );
      }
      if (b === "Horse") say("horse", 0.8);
      else if (a > 12) say("pain", 0.85, 0.05);
      break;
    }
    case "block":
      say(a ? "block-shield" : "block-steel");
      break;
    case "broken":
      say(a ? "block-shield" : "block-steel");
      say("shield-break", 0.7);
      break;
    case "stuck":
      say(a ? "arrow-shield" : "arrow-ground");
      break;
    case "shot":
      say(a ? "crossbow-loose" : "bow-loose");
      break;
    case "death":
      say("death");
      break;
    case "captured":
      if (by !== null) sound(by === state.team ? "captured" : "lost");
      break;
    case "wave":
      if (by === state.team) sound("horn", { gain: 0.5 });
      break;
    default: {
      const cue = {
        parry: "parry",
        kick: "kick",
        clang: "clang",
        shieldbreak: "shield-break",
        impact: "stone-impact",
        thrown: "horse",
      }[kind];
      if (cue) say(cue);
    }
  }
}
/** Boots and hooves near the listener. */
let hoofs = 0;
function footfalls(dt) {
  world.fighters.forEach((f, i) => {
    const s = state.actors[i];
    if (!f || !s || f.steps === undefined) return;
    if (s.mount === null && f.heard !== undefined && f.heard !== f.steps) {
      sound(MAILED.includes(s.class) ? "step-heavy" : "step", {
        at: s.p,
        gain: i === state.me ? 0.55 : 0.45,
      });
      if (s.speed > 3) world.effects.emit("dust", s.p, null, 0.25);
    }
    f.heard = f.steps;
    if (s.mount !== null && s.speed > 0.5) {
      f.stride = (f.stride ?? 0) + (dt * s.speed) / (s.speed > 6 ? 0.95 : 0.62);
      if (f.stride > 1) {
        f.stride %= 1;
        sound("hoof", { at: s.p, gain: 0.8 });
        if (s.speed > 3) world.effects.emit("dust", s.p, null, 0.5);
      }
    }
  });
}
let classes = [];
function resize() {
  camera.aspect = innerWidth / innerHeight;
  camera.updateProjectionMatrix();
  renderer.setPixelRatio(
    Math.min(
      1.45,
      devicePixelRatio,
      Math.sqrt(2350000 / (innerWidth * innerHeight)),
    ),
  );
  renderer.setSize(innerWidth, innerHeight, false);
}
function show(id, on) {
  $(id).hidden = !on;
}
function text(id, str) {
  if ($(id).textContent !== str) $(id).textContent = str;
}
const timers = {};
function message(str, id = "notice", duration = 1600) {
  text(id, str);
  clearTimeout(timers[id]);
  timers[id] = setTimeout(() => text(id, ""), duration);
}
function release() {
  keys.clear();
  flags = 0;
  pulses = 0;
  motion.set(0, 0);
  mouse.set(0, 0);
  drag = stick = null;
}
function pilot(yes) {
  watch = yes;
  cameraMode = 0;
  const me = state.actors[state.me];
  if (yes) document.exitPointerLock?.();
  if (me) {
    yaw = me.yaw;
    pitch = me.pitch;
  }
  release();
  text("view", yes ? "Take over" : "Watch AI");
  if (!menu)
    message(yes ? "Director camera  ·  V to take over" : "You have command");
}
function changePilot() {
  if (ended || state.winner !== null) return;
  if (!watch) {
    pilot(true);
    return;
  }
  paused = true;
  release();
  audio.pause(true);
  show("hud", false);
  chooseFighter(game, state, world.field.name, (taken) => {
    if (taken) {
      state = JSON.parse(game.frame(acc));
      lastLife = true;
      pilot(false);
    }
    show("hud", !hidden);
    resume();
  });
}
function setMode(isArena) {
  arena = isArena;
  $("arena").classList.toggle("selected", arena);
  $("battle").classList.toggle("selected", !arena);
  for (const id of ["presets", "rules", "rival", "behaviour"]) show(id, arena);
  for (const id of ["objective", "bannerInfo"]) show(id, !arena);
  text("play", arena ? "Enter the ring" : "To battle");
}
function updateLabels() {
  text("allyN", $("allies").value);
  text("enemyN", $("enemies").value);
  text("distN", $("distance").value + " m");
  text("role", choices.fighters[$("fighter").value].role);
}
function opponents() {
  const side = choices.fighters[$("fighter").value].team;
  $("enemy").replaceChildren();
  choices.fighters.forEach((f, i) => {
    if (f.team !== side) $("enemy").add(new Option(f.name, i));
  });
  updateLabels();
}
function preset(i) {
  const [fighter, enemy, allies, enemies, distance, stance] = [
    [0, 5, 0, 1, 5, 0],
    [1, 6, 5, 6, 14, 0],
    [4, 6, 2, 5, 28, 0],
    [0, 5, 0, 1, 2, 1],
  ][i];
  $("fighter").value = fighter;
  opponents();
  $("enemy").value = enemy;
  $("allies").value = allies;
  $("enemies").value = enemies;
  $("distance").value = distance;
  $("stance").selectedIndex = stance;
  document
    .querySelectorAll("[data-preset]")
    .forEach((b) => b.classList.toggle("selected", +b.dataset.preset === i));
  updateLabels();
}
// Shared links restore a setup. Validate it through the same controls as local edits.
const fields = [
  "map",
  "light",
  "fighter",
  "enemy",
  "allies",
  "enemies",
  "distance",
  "skill",
  "stance",
];
function restoreSetup() {
  const q = new URLSearchParams(location.search);
  const presetIndex = ["duel", "clash", "cavalry", "practice"].indexOf(
    q.get("preset"),
  );
  preset(Math.max(0, presetIndex));
  setMode(q.get("mode") !== "conquest");
  for (const key of fields) {
    if (!q.has(key)) continue;
    const field = $(key),
      value = q.get(key);
    if (field.options) {
      if (!Array.from(field.options).some((o) => o.value === value)) continue;
    } else if (
      !Number.isInteger(+value) ||
      +value < +field.min ||
      +value > +field.max
    )
      continue;
    field.value = value;
    if (key === "fighter") opponents();
    document
      .querySelectorAll("[data-preset]")
      .forEach((b) => b.classList.remove("selected"));
  }
  updateLabels();
}
async function shareSetup() {
  const link = new URL(location.href);
  link.search = "";
  link.searchParams.set("mode", arena ? "sandbox" : "conquest");
  for (const key of fields) link.searchParams.set(key, $(key).value);
  try {
    await navigator.clipboard.writeText(link.href);
    text("share", "Link copied");
    setTimeout(() => text("share", "Copy setup link"), 1800);
  } catch {
    window.prompt("Copy this setup link", link.href);
  }
}
function settings() {
  return [
    +$("map").value,
    +$("fighter").value,
    +$("enemy").value,
    +$("allies").value,
    +$("enemies").value,
    +$("distance").value,
    $("stance").selectedIndex === 1,
    +$("skill").value,
    arena,
    21,
  ];
}
function create(args) {
  release();
  world?.dispose();
  game?.free();
  game = new Game(...args);
  state = JSON.parse(game.frame(0));
  world = new Field(game, state, assets);
  yaw = state.actors[state.me].yaw;
  pitch = 0;
  acc = elapsed = ended = shake = hitstop = 0;
  last = performance.now();
  lastLife = true;
  text("place", world.field.name);
  text("date", world.field.date);
  text("notice", "");
  text("damage", "");
  $("flash").style.opacity = 0;
}
function enter(asAI, retry = false) {
  if (!ready) return;
  if (!retry) config = settings();
  menu = paused = hidden = false;
  audio.pause(false);
  for (const id of ["menu", "shade", "panel", "caption"]) show(id, false);
  show("hud", false);
  show("loading", true);
  const map = choices.maps[config[0]];
  $("loading").style.setProperty(
    "--vista",
    "url(./vistas/" + map.vista + ".jpg)",
  );
  text("loadTitle", map.name);
  text("loadMode", (arena ? "Combat sandbox" : "Conquest") + " · " + map.date);
  text(
    "brief",
    arena
      ? choices.fighters[config[1]].name +
          " × " +
          (config[3] + 1) +
          "　·　" +
          choices.fighters[config[2]].name +
          " × " +
          config[4]
      : map.banners.join("　·　"),
  );
  text("stage", "Mustering the troops…");
  if (!asAI && matchMedia("(pointer:fine)").matches) lock();
  ready = false;
  requestAnimationFrame(() =>
    requestAnimationFrame(() => {
      try {
        create(config);
        pilot(asAI);
        setSpeed(1);
        show("hud", true);
        hud();
        text("stage", "Preparing the first view…");
        audio.unlock();
        audio.scene({
          arena: arena ? 1 : 0,
          sea: world.field.sea ? 1 : 0,
          night: +($("light").selectedIndex === 2),
          battle: arena ? 0 : 1,
        });
        sound("horn", { gain: 0.5 });
        if (!arena) sound("warcry", { gain: 0.6, delay: 1.2 });
        ready = true;
      } catch (e) {
        failure(e);
      }
    }),
  );
}
function home() {
  document.exitPointerLock?.();
  release();
  menu = true;
  paused = false;
  show("panel", false);
  show("hud", false);
  for (const id of ["menu", "shade", "caption"]) show(id, true);
  $("flash").style.opacity = 0;
  preview();
}
function preview() {
  if (!ready || !menu) return;
  const args = settings();
  args[8] = true;
  if (!arena) args.splice(3, 4, 0, 1, 5, false);
  create(args);
  watch = true;
  speed = 0.52;
}
function dialog(end = false, tips = false) {
  paused = true;
  audio.pause(true);
  release();
  document.exitPointerLock?.();
  show("panel", true);
  show("resume", !end);
  show("restart", !tips);
  show("setup", !tips);
  text(
    "title",
    tips
      ? "Field manual"
      : end
        ? state.winner === state.team
          ? "Victory"
          : "Defeat"
        : "Paused",
  );
  text("resume", tips ? "Back" : "Resume");
  text(
    "copy",
    end
      ? world.field.name +
          "  ·  " +
          clock(state.time) +
          "  ·  " +
          state.kills +
          " kills\n" +
          (arena
            ? "Change the odds or fight the same round again."
            : "The battle is over.")
      : "WASD move  ·  Shift sprint  ·  Space jump\nMouse or arrow keys to look\nHold left mouse and pull it to any side to wind up a slash, release to strike: the longer held, the harder. Mouse on as it flies and it goes round a little.\nClick to stab, with the mouse going up to stab from above.\nRight mouse guards: pull it to the red mark. Time a guard to parry, then strike back at once.\nBlows and guards cost breath. Without any a guard breaks.\nF kick  ·  Q change weapon  ·  G fire siege engine\n1 follow  ·  2 hold  ·  3 charge\nV watch or take over  ·  C change camera\nT slow motion  ·  H clean view  ·  M mute\nR restart sandbox  ·  Esc pause\nTouch: drag to look and use the stick to move.",
  );
}
function resume() {
  if (menu) {
    show("panel", false);
    paused = false;
    return;
  }
  show("panel", false);
  paused = false;
  last = performance.now();
  audio.pause(false);
  if (!watch && matchMedia("(pointer:fine)").matches) lock();
}
function lock() {
  try {
    canvas.requestPointerLock?.()?.catch(() => {});
  } catch {}
}
function setSpeed(n) {
  speed = n;
  text("slow", n + "×");
}
function toggle() {
  setSpeed(speed === 1 ? 0.25 : 1);
}
function look(dx, dy) {
  if (watch) return;
  const share = game.view_share(flags);
  yaw -= dx * 0.0032 * share;
  pitch = T.MathUtils.clamp(pitch - dy * 0.0026 * share, -1.15, 1.05);
  mouse.x += dx;
  mouse.y += dy;
}
function bind() {
  $("arena").onclick = () => {
    setMode(true);
    preview();
  };
  $("battle").onclick = () => {
    setMode(false);
    preview();
  };
  $("fighter").onchange = opponents;
  for (const b of document.querySelectorAll("[data-preset]"))
    b.onclick = () => {
      preset(+b.dataset.preset);
      preview();
    };
  $("menu").oninput = () => {
    updateLabels();
    document
      .querySelectorAll("[data-preset]")
      .forEach((b) => b.classList.remove("selected"));
  };
  $("menu").onchange = (e) => {
    if (e.target.id !== "light") preview();
  };
  $("play").onclick = () => enter(false);
  $("watch").onclick = () => enter(true);
  $("share").onclick = shareSetup;
  $("controls").onclick = () => dialog(false, true);
  $("setup").onclick = home;
  $("resume").onclick = resume;
  $("restart").onclick = () => enter(watch, true);
  $("slow").onclick = toggle;
  $("view").onclick = changePilot;
  $("pause").onclick = () => dialog();
  window.addEventListener("keydown", (e) => {
    if ($("picker").open || !$("loading").hidden) return;
    if (e.code === "Escape" || e.code === "KeyP") {
      if (paused && !ended) resume();
      else if (!menu && !paused && ready) dialog();
      return;
    }
    if (menu || paused || !ready || e.repeat) return;
    keys.add(e.code);
    e.preventDefault();
    switch (e.code) {
      case "Space":
        pulses |= 32;
        break;
      case "KeyQ":
        pulses |= 8;
        break;
      case "KeyF":
        pulses |= 4;
        break;
      case "KeyG":
        game.command(4);
        break;
      case "KeyV":
        changePilot();
        break;
      case "KeyC":
        cameraMode = (cameraMode + 1) % 3;
        break;
      case "KeyR":
        if (arena) enter(watch, true);
        break;
      case "KeyT":
        toggle();
        break;
      case "KeyH":
        hidden = !hidden;
        show("hud", !hidden);
        break;
      case "KeyM":
        audio.muted = !audio.muted;
        message(audio.muted ? "Muted" : "Sound on");
        break;
      case "Digit1":
      case "Digit2":
      case "Digit3":
        game.command(+e.key);
        message(["", "Follow me", "Hold ground", "Charge"][+e.key]);
        break;
    }
  });
  window.addEventListener("keyup", (e) => keys.delete(e.code));
  window.addEventListener("blur", () => {
    release();
    if (!menu && !paused && ready && $("loading").hidden) dialog();
  });
  canvas.oncontextmenu = (e) => e.preventDefault();
  canvas.onpointerdown = (e) => {
    if (menu || paused || !ready) return;
    if (e.pointerType === "touch") {
      drag = e.pointerId;
      canvas.setPointerCapture(e.pointerId);
      return;
    }
    if (!document.pointerLockElement && !watch) lock();
    if (e.button === 0) {
      flags |= 1;
      pulses |= 1;
    }
    if (e.button === 2) flags |= 2;
  };
  window.addEventListener("pointerup", (e) => {
    if (e.pointerId === drag) drag = null;
    if (e.pointerType === "mouse") flags &= ~(e.button === 2 ? 2 : 1);
  });
  canvas.onpointermove = (e) => {
    if (!menu && !paused && (e.pointerType === "mouse" || e.pointerId === drag))
      look(e.movementX, e.movementY);
  };
  for (const [id, flag] of [
    ["strike", 1],
    ["guard", 2],
    ["kick", 4],
    ["swap", 8],
  ]) {
    const button = $(id);
    button.onpointerdown = (e) => {
      button.setPointerCapture(e.pointerId);
      if (flag < 4) flags |= flag;
      pulses |= flag;
    };
    button.onlostpointercapture = () => (flags &= ~flag);
  }
  $("stick").onpointerdown = (e) => {
    stick = e.pointerId;
    $("stick").setPointerCapture(stick);
  };
  $("stick").onpointermove = (e) => {
    if (stick === e.pointerId) {
      const r = $("stick").getBoundingClientRect();
      motion
        .set((e.clientX - r.left - 54) / 45, (54 - e.clientY + r.top) / 45)
        .clampLength(0, 1);
    }
  };
  $("stick").onlostpointercapture = () => {
    stick = null;
    motion.set(0, 0);
  };
}
const ahead = new T.Vector3(),
  mouse = new T.Vector2();
const clock = (t) =>
  Math.floor(t / 60) + ":" + String(Math.floor(t % 60)).padStart(2, "0");
const key = (k) => Number(keys.has(k));
function step(dt) {
  if (hitstop > 0) {
    hitstop -= dt;
    state.events = [];
    return;
  }
  acc += dt * speed;
  if (!watch)
    look(
      (key("ArrowRight") - key("ArrowLeft")) * dt * 600,
      (key("ArrowDown") - key("ArrowUp")) * dt * 470,
    );
  while (acc >= 1 / 60) {
    game.tick(
      yaw,
      pitch,
      key("KeyD") - key("KeyA") + motion.x,
      key("KeyW") - key("KeyS") + motion.y,
      flags | pulses | (key("ShiftLeft") ? 16 : 0) | (watch ? 64 : 0),
      mouse.x,
      mouse.y,
    );
    mouse.set(0, 0);
    pulses = 0;
    acc -= 1 / 60;
  }
  state = JSON.parse(game.frame(acc));
  const me = state.actors[state.me];
  if (!lastLife && me) {
    yaw = me.yaw;
    pitch = 0;
  }
  lastLife = !!me;
  if (menu) return;
  state.actors.forEach((s, i) => s && (classes[i] = s.class));
  for (const event of state.events) {
    const [kind, , attacker, victim, damage, part] = event;
    const involved = attacker === state.me || victim === state.me;
    hear(event);
    if (involved && ["hit", "parry", "block", "broken"].includes(kind)) {
      const taken = victim === state.me;
      message(
        kind === "hit"
          ? (taken ? "−" : "") + damage + " · " + part
          : kind === "parry"
            ? taken
              ? "PARRIED · STRIKE BACK"
              : "PARRIED"
            : kind === "broken"
              ? taken
                ? "GUARD BROKEN · OUT OF BREATH"
                : "GUARD BROKEN · STRIKE"
              : "BLOCK",
        "damage",
        540,
      );
      shake = kind === "hit" ? 0.065 : 0.03;
      hitstop = 0.042;
      if (taken && kind === "hit") $("flash").style.opacity = 0.94;
    }
  }
}
function compose(dt) {
  const s = state.actors[state.me];
  const living = state.actors.filter(Boolean);
  const focus = s ?? living[0];
  if (!focus) return;
  const p = new T.Vector3(...focus.p);
  const pivot = p
    .clone()
    .add(new T.Vector3(0, focus.mount === null ? 1.52 : 2.55, 0));
  if (menu || watch || !s) {
    const enemy = living
      .filter((o) => o.team !== focus.team)
      .sort(
        (a, b) =>
          p.distanceToSquared(new T.Vector3(...a.p)) -
          p.distanceToSquared(new T.Vector3(...b.p)),
      )[0];
    const target = p.clone();
    let gap = 0;
    if (enemy) {
      const q = new T.Vector3(...enemy.p);
      gap = p.distanceTo(q);
      if (gap < 36) target.lerp(q, 0.5);
    }
    target.y += 1.05;
    const angle = elapsed * 0.18 + 1.25,
      dist =
        2.6 +
        (Math.min(gap, 22) * 0.86) / Math.max(0.45, Math.min(1, camera.aspect));
    const offset = new T.Vector3(
      Math.sin(angle) * dist,
      0.38 + dist * 0.17,
      Math.cos(angle) * dist,
    );
    if (!menu && cameraMode === 1)
      offset.set(1, Math.max(13, Math.min(35, gap * 1.25)), 6);
    if (!menu && cameraMode === 2) {
      target.copy(pivot);
      offset.set(0, 1.6, 4).applyAxisAngle(new T.Vector3(0, 1, 0), focus.yaw);
    }
    const desired = target.clone().add(offset);
    if (elapsed < 0.1) camera.position.copy(desired);
    else camera.position.lerp(desired, 1 - Math.exp(-dt * 3.6));
    camera.lookAt(target);
    if (menu && innerWidth > 900) camera.rotateY(0.25);
  } else if (cameraMode === 1) {
    // Through his own eyes.
    const eye = p.add(new T.Vector3(0, focus.mount === null ? 1.66 : 2.32, 0));
    camera.rotation.set(pitch, yaw, 0, "YXZ");
    camera.position
      .set(0, 0.02, -0.1)
      .applyQuaternion(camera.quaternion)
      .add(eye);
  } else {
    camera.rotation.set(pitch - 0.1, yaw, 0, "YXZ");
    const offset = new T.Vector3(
      Math.min(0.82, camera.aspect * 0.8),
      0.5,
      cameraMode === 2 ? 5 : 2.5,
    ).applyQuaternion(camera.quaternion);
    camera.position
      .copy(pivot)
      .addScaledVector(
        offset,
        game.camera(...pivot.toArray(), ...offset.toArray()),
      );
    // The crosshair sits where a blow or an arrow goes: on the line of aim, at the foe's distance.
    const foe = living
      .filter((o) => o.team !== s.team)
      .reduce((d, o) => Math.min(d, Math.hypot(o.p[0] - p.x, o.p[2] - p.z)), 7);
    const far = s.ranged ? 28 : T.MathUtils.clamp(foe, 1.4, 7);
    reach += (far - reach) * (1 - Math.exp(-dt * 7));
    camera.lookAt(
      new T.Vector3(0, 0, -1)
        .applyEuler(new T.Euler(pitch, yaw, 0, "YXZ"))
        .multiplyScalar(reach)
        .add(pivot),
    );
  }
  camera.position.y += shake * Math.sin(elapsed * 196);
  shake *= Math.exp(-dt * 20);
}
const SIDES = [
  "high",
  "high right",
  "right",
  "low right",
  "low",
  "low left",
  "left",
  "high left",
];
/** The ring round the crosshair: his own blow or guard, and the blow coming at him. */
function aim(me) {
  const ring = (r, side, half) => {
    const at = (d) =>
      (r * Math.sin((d * Math.PI) / 180)).toFixed(1) +
      " " +
      (-r * Math.cos((d * Math.PI) / 180)).toFixed(1);
    // A full circle has no arc of its own.
    half = Math.min(half, 179.9);
    return `M${at(side - half)}A${r} ${r} 0 ${+(half > 90)} 1 ${at(side + half)}`;
  };
  const arc = (id, r, side, half) =>
    $(id).setAttribute("d", side === undefined ? "" : ring(r, side, half));
  const winding = me.action === "wind",
    blow = winding || me.action === "strike",
    guard = me.action === "guard",
    stab = blow && me.dir === null,
    [start, end] = state.parry;
  arc("aimRing", 38, blow && !stab ? 0 : undefined, 180);
  if (me.ranged) arc("aimOwn", 14, 0, 180);
  else if (stab)
    // And a mark where it comes from: over the shoulder or from the hip.
    $("aimOwn").setAttribute("d", ring(12, 0, 180) + ring(38, me.guard, 7));
  // Once it is ready the charge closes the ring.
  else if (blow)
    arc(
      "aimOwn",
      38,
      me.dir,
      winding ? 6 + 24 * me.phase + 150 * me.charge : 30,
    );
  else if (guard) arc("aimOwn", 42, me.dir, state.covers);
  else arc("aimOwn", 0);
  $("aimOwn").setAttribute(
    "class",
    guard
      ? me.phase >= start && me.phase <= end
        ? "ready"
        : "guard"
      : winding && me.charge >= 1
        ? "charged"
        : blow && me.phase >= 1
          ? "ready"
          : "",
  );
  const [side, near, thrust] = state.threat ?? [];
  arc("aimThreat", 56, side, 20);
  arc("aimStab", 17, thrust ? 0 : undefined, 180);
  for (const id of ["aimThreat", "aimStab"])
    $(id).style.opacity = 0.4 + 0.6 * (near ?? 0);
}
function hud() {
  const me = state.actors[state.me],
    counts = arena ? state.alive : state.tickets;
  const time = clock(arena ? state.time : Math.max(0, state.remaining));
  const foe =
    me &&
    state.actors
      .filter((o) => o && o.team !== me.team)
      .sort((a, b) => distance(a) - distance(b))[0];
  function distance(o) {
    return Math.hypot(o.p[0] - me.p[0], o.p[2] - me.p[2]);
  }
  show("foe", !!foe && distance(foe) < 16);
  if (foe) {
    const wind = foe.action === "wind" || foe.action === "strike";
    text(
      "opponent",
      foe.class +
        "  ·  " +
        distance(foe).toFixed(1) +
        " m" +
        (wind
          ? "  ·  " +
            (foe.dir === null ? "Stab: guard " : "Guard ") +
            SIDES[Math.round(foe.guard / 45) % 8]
          : ""),
    );
    $("foe").classList.toggle("danger", wind);
    $("enemyHealth").value = foe.hp / foe.max;
  }
  const markers = $("markers"),
    placed = [];
  while (markers.children.length > state.points.length)
    markers.lastChild.remove();
  state.points.forEach(([p, name, team, progress], i) => {
    let mark = markers.children[i];
    if (!mark) {
      mark = document.createElement("div");
      markers.append(mark);
    }
    const pos = new T.Vector3(...p);
    pos.y += 6;
    const meters = camera.position.distanceTo(pos);
    pos.project(camera);
    mark.hidden = pos.z > 1 || pos.z < -1 || Math.abs(pos.x) > 0.97;
    if (mark.hidden) return;
    const x = (0.5 + pos.x * 0.5) * innerWidth;
    let y = Math.max(
      innerHeight * 0.22,
      Math.min(innerHeight * 0.75, innerHeight * (0.5 - pos.y * 0.5)),
    );
    while (
      placed.some(([a, b]) => Math.abs(a - x) < 88 && Math.abs(b - y) < 28)
    )
      y += 29;
    placed.push([x, y]);
    mark.style.left = x + "px";
    mark.style.top = y + "px";
    mark.style.borderColor = ["#fc9481", "#68d4cb", "#ffe4ae"][team ?? 2];
    mark.textContent =
      String.fromCharCode(i + 65) +
      " · " +
      (meters < 18
        ? name + " " + Math.round(Math.abs(progress) * 100) + "%"
        : Math.round(meters) + " m");
  });
  const marks = state.points
    .map(
      ([, , team], i) =>
        '<b style="color:' +
        ["#ff997d", "#77dbc8", "#ffedcd"][team ?? 2] +
        '">' +
        String.fromCharCode(i + 65) +
        "</b>",
    )
    .join(" ");
  const html =
    "<i>✠ " +
    counts[0] +
    "</i><span>" +
    time +
    (marks ? "　" + marks : "") +
    "</span><em>" +
    counts[1] +
    " ☾</em>";
  if (html !== $("strip").dataset.value) {
    $("strip").innerHTML = html;
    $("strip").dataset.value = html;
  }
  text(
    "help",
    watch
      ? "V Take over　 C Camera　 T Slow motion　 H Hide HUD"
      : "WASD Move　 LMB Strike　 RMB Guard　 F Kick　 Esc Help",
  );
  show("cross", !watch && !!me);
  if (!me) {
    text("name", arena ? "Fallen" : "Reinforcing…");
    $("health").value = $("breath").value = 0;
    text("hp", "");
    text("weapon", "");
    text("rank", "");
    return;
  }
  text("name", me.class);
  text("hp", Math.ceil(me.hp) + " / " + me.max);
  $("health").value = me.hp / me.max;
  $("breath").value = me.breath;
  $("breath").classList.toggle("low", me.breath < 0.2);
  aim(me);
  text(
    "weapon",
    me.ranged
      ? (me.class === "Crossbowman" ? "Crossbow" : "Bow") +
          "  ·  " +
          me.ammo +
          " left　Q Swap"
      : me.weapon.replace(/([a-z])([A-Z])/g, "$1 $2") +
          (me.shield > 0 ? "  ·  Shield " + Math.ceil(me.shield) : ""),
  );
  text(
    "rank",
    watch
      ? "Director  ·  " + speed + "×"
      : me.action === "wind"
        ? me.charge >= 1
          ? "Fully charged"
          : "Release to strike"
        : state.rank +
          "  ·  " +
          state.command +
          " following  ·  " +
          state.kills +
          " kills",
  );
  $("flash").style.opacity = Math.max(0, +$("flash").style.opacity - 0.045);
}
function loop(t) {
  try {
    renderFrame(t);
  } catch (e) {
    failure(e);
    return;
  }
  requestAnimationFrame(loop);
}
function renderFrame(t) {
  const dt = Math.max(0, Math.min(0.1, (t - last) / 1000));
  last = t;
  if (!paused && ready) {
    elapsed += dt;
    step(dt);
    compose(dt);
    world.eyes = !menu && !watch && cameraMode === 1 ? state.me : -1;
    world.update(state, dt * speed, camera, $("light").selectedIndex);
    if (!menu) {
      footfalls(dt * speed);
      audio.listen(camera.position, camera.getWorldDirection(ahead));
      audio.time(speed);
    }
    screen.render(world.scene, camera);
    if (!$("loading").hidden) {
      show("loading", false);
      $("menu").inert = false;
    }
    if (!menu && !hidden) hud();
    if (state.winner !== null) {
      ended += dt;
      if (ended > 1.55) {
        if (menu) preview();
        else {
          sound(state.winner === state.team ? "victory" : "defeat");
          dialog(true);
        }
      }
    }
  }
}
function failure(e) {
  console.error(e);
  ready = false;
  document.exitPointerLock?.();
  show("loading", true);
  $("loading").querySelector("progress").hidden = true;
  show("retry", true);
  $("retry").onclick = () => location.reload();
  text(
    "stage",
    "Could not load Crusader. Check WebGL 2 and reload. " + (e.message || e),
  );
}
async function start() {
  await init();
  choices = JSON.parse(options());
  choices.maps.forEach(({ name }, i) => $("map").add(new Option(name, i)));
  choices.fighters.forEach((f, i) => $("fighter").add(new Option(f.name, i)));
  restoreSetup();
  renderer = new T.WebGLRenderer({
    canvas,
    antialias: false,
    powerPreference: "high-performance",
  });
  screen = new Screen(renderer);
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = T.PCFShadowMap;
  renderer.toneMapping = T.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.12;
  resize();
  window.addEventListener("resize", resize);
  audio.load();
  addEventListener("pointerdown", () => audio.unlock());
  addEventListener("keydown", () => audio.unlock());
  text("stage", "Loading fighters and scenery…");
  [assets] = await Promise.all([arsenal(), sceneryReady]);
  bind();
  ready = true;
  preview();
  text("stage", "Preparing the first view…");
  $("play").disabled = $("watch").disabled = false;
  requestAnimationFrame(loop);
}
start().catch(failure);
