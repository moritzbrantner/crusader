import * as T from "three";
import init, { Game } from "./wasm/crusader_web.js";
import { Soundscape } from "./audio.js";
import { arsenal } from "./fighters.js";
import { CONTROLS, goal, SIDES } from "./guide.js";
import { Screen } from "./screen.js";
import { Field, ready as sceneryReady } from "./world.js";

const $ = (id) => document.getElementById(id);
const canvas = $("field"),
  camera = new T.PerspectiveCamera(54, 1, 0.05, 900);
const keys = new Set(),
  motion = new T.Vector2();
let game, world, assets, renderer, screen, state, config;
let menu = true,
  paused = false,
  watch = false,
  arena = true,
  named = "",
  briefing = false,
  resized = false,
  speed = 1,
  ended = 0,
  hidden = false,
  started = [1, 1],
  order = 0,
  asked = 0;
/** The page around the battle: start.js. */
let shell;
const still = matchMedia("(prefers-reduced-motion: reduce)");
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
  // A new size empties the picture, also under a window over a paused battle.
  resized = true;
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
  text("view", yes ? "Take over" : "Watch");
  document.body.classList.toggle("watching", yes);
  if (!menu)
    message(
      yes
        ? shell.touch
          ? "The computer fights. Take over to play"
          : "The computer fights. V to take over"
        : "You are in command",
    );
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
  acc = elapsed = ended = shake = hitstop = order = asked = 0;
  // The reserves are counted against these.
  started = args[8] ? state.alive : state.tickets;
  last = performance.now();
  lastLife = true;
  text("place", world.field.name);
  text("date", world.field.date);
  text("notice", "");
  text("damage", "");
  $("flash").style.opacity = 0;
}
/** `waited`: the press was long ago, so the player is asked before the fight starts. */
function enter(asAI, { retry = false, waited = false } = {}) {
  if (!ready) return;
  if (!retry) {
    config = shell.setup();
    arena = config[8];
    named = shell.battleName();
  }
  const brief = !asAI && !retry && (waited || !shell.prefs.briefed);
  menu = paused = hidden = false;
  audio.pause(false);
  $("panel").close();
  for (const id of ["menu", "shade", "caption", "hud"]) show(id, false);
  show("muster", true);
  if (!asAI && !brief) lock();
  ready = false;
  requestAnimationFrame(() =>
    requestAnimationFrame(() => {
      try {
        create(config);
        pilot(asAI);
        setSpeed(1);
        helped = asAI || retry ? 0 : HELP;
        show("hud", true);
        hud();
        show("muster", false);
        audio.unlock();
        audio.scene({
          arena: arena ? 1 : 0,
          sea: world.field.sea ? 1 : 0,
          night: +(shell.light() === 2),
          battle: arena ? 0 : 1,
        });
        sound("horn", { gain: 0.5 });
        if (!arena) sound("warcry", { gain: 0.6, delay: 1.2 });
        ready = true;
        if (brief) briefing = true;
        else if (!arena && !asAI)
          message("Take the banners and hold them", "notice", 5000);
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
  $("panel").close();
  show("hud", false);
  for (const id of ["menu", "shade"]) show(id, true);
  $("flash").style.opacity = 0;
  preview();
  $("play").focus();
}
function preview() {
  if (!ready || !menu) return;
  try {
    const args = shell.setup();
    if (!args[8]) args.splice(3, 4, 0, 1, 5, false);
    args[8] = true;
    create(args);
  } catch (e) {
    failure(e);
    return;
  }
  show("caption", true);
  watch = true;
  speed = 0.52;
}
const SIDE = SIDES.map((s) => s.name);
/** How the battle ended, for whoever watched or fought it. */
function outcome() {
  const won = state.winner,
    lost = 1 - won;
  return (
    `The ${SIDE[won]} win. ` +
    (arena
      ? `${state.alive[won]} of ${started[won]} still stand.`
      : state.tickets[lost] <= 0
        ? `The ${SIDE[lost]} have no reserves left.`
        : `When the time was up they had ${share(won)}% of their reserves left, the ${SIDE[lost]} ${share(lost)}%.`)
  );
}
/** The window over a battle that stands still: its "start", a "pause" or its "end". */
function dialog(kind = "pause") {
  paused = true;
  audio.pause(true);
  release();
  document.exitPointerLock?.();
  const end = kind === "end",
    start = kind === "start",
    passive = config[6];
  text(
    "title",
    start
      ? named
      : !end
        ? "Paused"
        : watch
          ? "The battle is over"
          : state.winner === state.team
            ? "Victory"
            : "Defeat",
  );
  text("outcome", end ? outcome() : "");
  text(
    "copy",
    end
      ? `${world.field.name}  ·  ${clock(state.time)}` +
          (watch ? "" : `  ·  You struck down ${state.kills}`)
      : goal(arena, passive),
  );
  show("outcome", end);
  show("resume", !end);
  show("restart", !start);
  text("resume", start ? "Begin" : "Resume");
  text("setup", end ? "New battle" : "Back to the menu");
  shell.keys(
    $("brief"),
    end
      ? []
      : CONTROLS[shell.touch ? "touch" : "mouse"].slice(
          0,
          start ? 5 : undefined,
        ),
  );
  $("panel").classList.toggle("ending", end);
  if (!$("panel").open) $("panel").showModal();
  $("panel").scrollTop = 0;
  $(end ? "restart" : "resume").focus();
}
function resume() {
  if (ended) return;
  $("panel").close();
  if (!shell.prefs.briefed) shell.keep({ briefed: true });
  paused = false;
  last = performance.now();
  audio.pause(false);
  if (!watch) lock();
}
function lock() {
  if (!matchMedia("(pointer:fine)").matches) return;
  const refused = () => {
    if (!menu && !paused && !watch)
      message("Click the battlefield to turn with the mouse", "notice", 4000);
  };
  try {
    canvas.requestPointerLock?.()?.catch(refused);
  } catch {
    refused();
  }
}
function setSpeed(n) {
  speed = n;
  text("slow", n === 1 ? "Slow" : "Slow: on");
}
function toggle() {
  setSpeed(speed === 1 ? 0.25 : 1);
}
/** A pointer's movement, as far as the player wants it to turn the view. */
function look(dx, dy, sensitivity = shell.prefs.sensitivity) {
  if (watch) return;
  const share = game.view_share(flags) * sensitivity;
  yaw -= dx * 0.0032 * share;
  pitch = T.MathUtils.clamp(pitch - dy * 0.0026 * share, -1.15, 1.05);
  mouse.x += dx;
  mouse.y += dy;
}
function command(n) {
  if (watch || !state.actors[state.me]) return;
  game.command(n);
  asked = n;
}
/** Takes the sound settings over. */
function settle() {
  audio.volume = shell.prefs.volume;
  audio.muted = shell.prefs.muted;
}
function bind() {
  $("setup").onclick = home;
  $("resume").onclick = resume;
  $("restart").onclick = () => enter(watch, { retry: true });
  $("slow").onclick = toggle;
  $("view").onclick = () => pilot(!watch);
  $("pause").onclick = () => dialog();
  $("panel").oncancel = (e) => {
    e.preventDefault();
    resume();
  };
  for (const button of document.querySelectorAll("[data-order]"))
    button.onclick = () => command(+button.dataset.order);
  $("run").onclick = () =>
    $("run").setAttribute(
      "aria-pressed",
      $("run").getAttribute("aria-pressed") !== "true",
    );
  // Escape gives the mouse back without a key press for the page.
  document.addEventListener("pointerlockchange", () => {
    if (!document.pointerLockElement && !menu && !paused && !watch && ready)
      dialog();
  });
  canvas.addEventListener("webglcontextlost", (e) => {
    e.preventDefault();
    ready = false;
    audio.pause(true);
    shell.fail("lost", "webglcontextlost");
  });
  window.addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || /^F\d/.test(e.code)) return;
    if (document.querySelector("dialog[open]")) {
      // Escape is the dialog's own.
      if (e.code === "KeyP" && !$("manual").open && !$("settings").open)
        resume();
      return;
    }
    if (menu || paused || !ready || e.repeat) return;
    e.preventDefault();
    if (e.code === "Escape" || e.code === "KeyP") return dialog();
    keys.add(e.code);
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
      case "KeyK":
        helped = helped > 0 ? 0 : Infinity;
        break;
      case "KeyV":
        pilot(!watch);
        break;
      case "KeyC":
        cameraMode = (cameraMode + 1) % 3;
        break;
      case "KeyR":
        if (arena) enter(watch, { retry: true });
        break;
      case "KeyT":
        toggle();
        break;
      case "KeyH":
        hidden = !hidden;
        show("hud", !hidden);
        break;
      case "KeyM":
        shell.keep({ muted: !audio.muted });
        settle();
        message(audio.muted ? "Sound off" : "Sound on");
        break;
      case "Digit1":
      case "Digit2":
      case "Digit3":
        command(+e.key);
        break;
    }
  });
  window.addEventListener("keyup", (e) => keys.delete(e.code));
  window.addEventListener("blur", () => {
    release();
    if (!menu && !paused && ready) dialog();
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
const running = () => $("run").getAttribute("aria-pressed") === "true";
const ORDERS = ["", "follow you", "hold this ground", "charge"];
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
      1,
    );
  while (acc >= 1 / 60) {
    game.tick(
      yaw,
      pitch,
      key("KeyD") - key("KeyA") + motion.x,
      key("KeyW") - key("KeyS") + motion.y,
      flags |
        pulses |
        (key("ShiftLeft") || running() ? 16 : 0) |
        (watch ? 64 : 0),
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
  if (asked) {
    if (state.command) order = asked;
    message(
      state.command
        ? `${state.command} ${state.command === 1 ? "man" : "men"} will ${ORDERS[asked]}`
        : "None of your men is near enough to hear you",
      "notice",
      2200,
    );
    asked = 0;
  }
  state.actors.forEach((s, i) => s && (classes[i] = s.class));
  for (const event of state.events) {
    const [kind, , attacker, victim, damage, part] = event;
    const involved = attacker === state.me || victim === state.me;
    hear(event);
    if (kind === "captured")
      message(
        attacker === null
          ? "A banner has lost its owner"
          : `The ${SIDE[attacker]} took a banner`,
        "notice",
        2600,
      );
    if (involved && ["hit", "parry", "block", "broken"].includes(kind)) {
      const taken = victim === state.me;
      message(
        kind === "hit"
          ? (taken ? "You lose " : "You hit for ") + damage + " · " + part
          : kind === "parry"
            ? taken
              ? "You parried · strike back"
              : "They parried"
            : kind === "broken"
              ? taken
                ? "Your guard broke · out of breath"
                : "Their guard broke · strike"
              : taken
                ? "You blocked"
                : "They blocked",
        "damage",
        900,
      );
      $("damage").classList.toggle("taken", taken && kind === "hit");
      if (!still.matches) shake = kind === "hit" ? 0.065 : 0.03;
      hitstop = 0.042;
      if (taken && kind === "hit")
        $("flash").style.opacity = still.matches ? 0.5 : 0.94;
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
    const angle = (still.matches ? 0 : elapsed * 0.18) + 1.25,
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
const BEARINGS = [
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
const OWNERS = ["#fc9481", "#68d4cb", "#ffe4ae"],
  SIGNS = [...SIDES.map((s) => s.sign), "–"];
/** What is left of a side's reserves, in percent of what it began with. */
const share = (team) =>
  Math.max(0, Math.round((100 * state.tickets[team]) / started[team]));
/** Who is ahead: numbers, a bar and words, so that nobody has to read colours. */
function score() {
  const counts = arena ? state.alive : [share(0), share(1)],
    [ours, theirs] = [counts[state.team], counts[1 - state.team]];
  for (const el of document.querySelectorAll("#score [data-side]")) {
    const n = counts[el.dataset.side] + (arena ? "" : "%"),
      b = el.querySelector("b");
    if (b.textContent !== n) b.textContent = n;
    el.classList.toggle("own", +el.dataset.side === state.team);
  }
  text("clock", clock(arena ? state.time : Math.max(0, state.remaining)));
  const total = counts[0] + counts[1];
  $("balance").firstChild.style.width =
    (total ? (100 * counts[0]) / total : 50) + "%";
  const side = watch ? "the " + SIDE[state.team] : "your side";
  text(
    "lead-line",
    (arena ? "Still standing" : "Reserves left") +
      ": " +
      (ours === theirs
        ? "even"
        : side +
          (watch ? " are " : " is ") +
          (ours > theirs ? "ahead" : "behind")),
  );
  const banners = $("banners");
  while (banners.children.length > state.points.length)
    banners.lastChild.remove();
  state.points.forEach(([, name, team], i) => {
    const b =
      banners.children[i] ??
      banners.appendChild(document.createElement("span"));
    const label = letter(i) + " " + SIGNS[team ?? 2];
    if (b.textContent === label) return;
    b.textContent = label;
    b.title = name + ": " + (SIDE[team] ?? "nobody's");
    b.style.color = b.style.borderColor = OWNERS[team ?? 2];
  });
}
const letter = (i) => String.fromCharCode(i + 65);
/** The controls in the corner: open for the first seconds and on K. */
const HELP = 30;
let helped = 0,
  helpShown;
function help() {
  const open = helped > 0,
    now = shell.touch ? "" : (watch ? "watch" : "fight") + open;
  if (now === helpShown) return;
  helpShown = now;
  const line = (s) => {
    const div = document.createElement("div");
    // Keys stand before the first two spaces.
    const [k, what] = s.split("  ");
    const kbd = document.createElement("kbd");
    kbd.textContent = k;
    div.append(kbd, " " + what);
    return div;
  };
  $("help").replaceChildren(
    ...(now === ""
      ? []
      : watch
        ? ["V  Take over", "C  Camera", "T  Slow motion", "Esc  Pause"]
        : open
          ? [
              "W A S D  Move, Shift runs",
              "Hold left  Slash, pull to a side",
              "Click left  Stab",
              "Right  Guard",
              "F  Kick",
              "Q  Change weapon",
              "C  Camera",
              "K  Hide this",
              "Esc  Pause, all controls",
            ]
          : ["K  Controls", "Esc  Pause"]
    ).map(line),
  );
  show("help", now !== "");
}
function hud() {
  const me = state.actors[state.me];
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
      SIGNS[foe.team] +
        " " +
        foe.class +
        "  ·  " +
        distance(foe).toFixed(1) +
        " m" +
        (wind
          ? "  ·  " +
            (foe.dir === null ? "Stab: guard " : "Guard ") +
            BEARINGS[Math.round(foe.guard / 45) % 8]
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
      placed.some(([a, b]) => Math.abs(a - x) < 100 && Math.abs(b - y) < 30)
    )
      y += 31;
    placed.push([x, y]);
    mark.style.left = x + "px";
    mark.style.top = y + "px";
    mark.style.borderColor = OWNERS[team ?? 2];
    mark.textContent =
      letter(i) +
      " " +
      SIGNS[team ?? 2] +
      " · " +
      (meters < 18
        ? name + " " + Math.round(Math.abs(progress) * 100) + "%"
        : Math.round(meters) + " m");
  });
  score();
  help();
  show("cross", !watch && !!me);
  const leads = !watch && !!me && (state.command > 0 || !arena || config[3]);
  show("orders", leads);
  if (!me) {
    text("name", arena ? "You have fallen" : "You fell: back at the camp soon");
    $("health").value = $("breath").value = 0;
    text("hp", "");
    text("winded", "");
    text("weapon", "");
    text(
      "rank",
      arena ? "Your side fights on" : `You struck down ${state.kills}`,
    );
    return;
  }
  text(
    "name",
    SIGNS[me.team] + " " + me.class + (arena ? "" : ", " + state.rank),
  );
  text("hp", Math.ceil(me.hp) + " / " + me.max);
  $("health").value = me.hp / me.max;
  $("breath").value = me.breath;
  $("breath").classList.toggle("low", me.breath < 0.2);
  text("winded", me.breath < 0.2 ? "Low" : "");
  aim(me);
  text(
    "weapon",
    me.ranged
      ? (me.class === "Crossbowman" ? "Crossbow" : "Bow") +
          "  ·  " +
          me.ammo +
          " left"
      : me.weapon.replace(/([a-z])([A-Z])/g, "$1 $2") +
          (me.shield > 0 ? "  ·  Shield " + Math.ceil(me.shield) : ""),
  );
  text(
    "rank",
    watch
      ? "The computer fights" + (speed < 1 ? ", slowly" : "")
      : me.action === "wind"
        ? me.charge >= 1
          ? "Fully charged"
          : "Release to strike"
        : `You struck down ${state.kills}` +
          (state.command ? `  ·  ${state.command} under orders` : ""),
  );
  // Orders end when the last man under them falls or the player does.
  if (!state.command) order = 0;
  for (const button of document.querySelectorAll("[data-order]"))
    button.classList.toggle("selected", +button.dataset.order === order);
}
function loop(t) {
  const dt = Math.max(0, Math.min(0.1, (t - last) / 1000));
  last = t;
  if (!paused && ready) {
    try {
      elapsed += dt;
      if (!menu) helped -= dt;
      step(dt);
      compose(dt);
      world.eyes = !menu && !watch && cameraMode === 1 ? state.me : -1;
      world.update(state, dt * speed, camera, shell.light());
      if (!menu) {
        footfalls(dt * speed);
        audio.listen(camera.position, camera.getWorldDirection(ahead));
        audio.time(speed);
      }
      screen.render(world.scene, camera);
      $("flash").style.opacity = Math.max(0, $("flash").style.opacity - 0.045);
      if (!menu && !hidden) hud();
      if (state.winner !== null) {
        ended += dt;
        if (ended > 1.55) {
          if (menu) preview();
          else {
            sound(state.winner === state.team ? "victory" : "defeat");
            dialog("end");
          }
        }
      } else if (briefing) dialog("start");
      briefing = false;
    } catch (e) {
      failure(e);
    }
  } else if (resized && ready) screen.render(world.scene, camera);
  resized = false;
  requestAnimationFrame(loop);
}
function failure(e) {
  ready = false;
  shell.fail("crash", e);
}
/** Counts the files as they land. SIZES, address and bytes, comes from build.mjs. */
function follow() {
  if (typeof SIZES === "undefined") return () => {};
  const sizes = new Map(
    Object.entries(SIZES).map(([name, n]) => [
      new URL(name, document.baseURI).href,
      n,
    ]),
  );
  const total = [...sizes.values()].reduce((sum, n) => sum + n, 0);
  let done = 0;
  const count = (name) => {
    const url = new URL(name, document.baseURI).href;
    done += sizes.get(url) ?? 0;
    sizes.delete(url);
    shell.progress(done, total);
  };
  T.DefaultLoadingManager.onProgress = count;
  shell.progress(0, total);
  return count;
}
/** Loads everything a battle needs. `page` is start.js's side of it. */
export async function launch(page) {
  shell = page;
  const landed = follow();
  // Listened to at once: the scenery is loading since the import.
  const models = Promise.all([arsenal(), sceneryReady]);
  models.catch(() => {});
  await init();
  landed("wasm/crusader_web_bg.wasm");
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
  settle();
  audio.load();
  addEventListener("pointerdown", () => audio.unlock());
  addEventListener("keydown", () => audio.unlock());
  [assets] = await models;
  T.DefaultLoadingManager.onProgress = undefined;
  bind();
  shell.onchange(preview);
  ready = true;
  requestAnimationFrame(loop);
  return { enter, preview, settle };
}
