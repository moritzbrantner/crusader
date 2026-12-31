import { Soundscape } from "./audio.js";
import { hear } from "./combat-sounds.js";
import * as T from "three";
import init, { Game, options } from "./wasm/crusader_web.js";
import { arsenal } from "./fighters.js";
import { Screen } from "./screen.js";
import { Field, ready as sceneryReady } from "./world.js";

// Only the shared display loads the simulation, scenery and renderer.
export async function battle(canvas, params, seats) {
  await init();
  const [assets] = await Promise.all([arsenal(), sceneryReady]);
  const { maps, fighters } = JSON.parse(options());
  const together = params.get("mode") === "coop";
  const index = (key, choices, fallback = 0) => {
    const value = Number(params.get(key));
    return Number.isInteger(value) && choices[value] ? value : fallback;
  };
  const map = index("map", maps),
    fighter = index("fighter", fighters);
  const rivals = fighters.map((f) => f.team !== fighters[fighter].team);
  const enemy = index("enemy", rivals, rivals.indexOf(true));
  const number = (key, min, max, fallback) => {
    const v = Number(params.get(key));
    return params.has(key) && v >= min && v <= max ? v : fallback;
  };
  const light = Math.floor(number("light", 0, 3, 0));
  const distance = number("distance", 2, 28, 5),
    skill = number("skill", 0, 1, 0.55);
  const audio = new Soundscape();
  audio.load();
  const sound = (cue, options) => audio.play(cue, options);
  let classes;
  function resume() {
    audio.unlock();
    audio.scene({
      arena: 1,
      sea: Number(!!world.field.sea),
      night: Number(light === 2),
    });
    audio.pause(false);
  }
  const renderer = new T.WebGLRenderer({
    canvas,
    antialias: false,
    powerPreference: "high-performance",
  });
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = T.PCFShadowMap;
  renderer.toneMapping = T.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.12;
  const screen = new Screen(renderer);
  const camera = new T.PerspectiveCamera(54, 1, 0.05, 900);
  let game, world, state, players, acc, dirty, views;
  const stacked = matchMedia("(max-aspect-ratio: 6/5)");
  function resize() {
    const w = canvas.clientWidth,
      h = canvas.clientHeight;
    views = stacked.matches
      ? [
          [0, 0, 1, 0.5],
          [0, 0.5, 1, 0.5],
        ]
      : [
          [0, 0, 0.5, 1],
          [0.5, 0, 0.5, 1],
        ];
    camera.aspect = (w * views[0][2]) / (h * views[0][3]);
    camera.updateProjectionMatrix();
    renderer.setPixelRatio(
      Math.min(devicePixelRatio, 1.5, Math.sqrt(2200000 / (w * h))),
    );
    renderer.setSize(w, h, false);
    dirty = true;
  }
  new ResizeObserver(resize).observe(canvas);
  stacked.addEventListener("change", resize);
  resize();
  function reset() {
    world?.dispose();
    game?.free();
    game = new Game(
      map,
      fighter,
      enemy,
      together ? 1 : 0,
      together ? 2 : 1,
      distance,
      false,
      skill,
      true,
      21,
    );
    const second = game.second_player(together);
    if (second === undefined) throw new Error("Missing second fighter");
    acc = 0;
    state = JSON.parse(game.frame(acc));
    classes = state.actors.map((actor) => actor?.class);
    world = new Field(game, state, assets);
    players = [state.me, second].map((id) => ({
      id,
      yaw: state.actors[id].yaw,
      pitch: 0,
    }));
    dirty = true;
    return (
      maps[map].name +
      " · " +
      (together ? "Co-op · 2 vs 2 bots" : "Duel · 1 vs 1")
    );
  }
  function controls(i) {
    const { x, y, dx, dy, flags } = seats[i].sample();
    const share =
      i === 0 ? game.view_share(flags) : game.second_view_share(flags);
    const p = players[i];
    p.yaw -= dx * 0.0032 * share;
    if (share === 1)
      p.pitch = T.MathUtils.clamp(p.pitch - dy * 0.0026, -1.15, 1.05);
    return [p.yaw, p.pitch, x, -y, flags, dx, dy];
  }
  function aim(i) {
    const p = players[i];
    const actor = state.actors[p.id];
    const focus =
      actor ?? state.actors[players[1 - i].id] ?? state.actors.find(Boolean);
    if (!focus) return;
    const yaw = actor ? p.yaw : focus.yaw,
      pitch = actor ? p.pitch : focus.pitch;
    const pivot = new T.Vector3(...focus.p);
    pivot.y += focus.mount === null ? 1.52 : 2.55;
    camera.rotation.set(pitch - 0.1, yaw, 0, "YXZ");
    const offset = new T.Vector3(
      Math.min(0.75, camera.aspect * 0.75),
      0.5,
      2.7,
    ).applyQuaternion(camera.quaternion);
    camera.position
      .copy(pivot)
      .addScaledVector(
        offset,
        game.camera(...pivot.toArray(), ...offset.toArray()),
      );
    const pos = camera.position;
    pos.y = Math.max(pos.y, world.relief.height(pos.x, pos.z) + 0.3);
    const nearest = state.actors.reduce(
      (d, s) =>
        s && s.team !== focus.team
          ? Math.min(d, Math.hypot(s.p[0] - focus.p[0], s.p[2] - focus.p[2]))
          : d,
      7,
    );
    const reach = focus.ranged ? 28 : Math.max(nearest, 1.4);
    camera.lookAt(
      new T.Vector3(0, 0, -reach)
        .applyEuler(new T.Euler(pitch, yaw, 0, "YXZ"))
        .add(pivot),
    );
  }
  function draw(dt) {
    if (!dt && !dirty) return;
    dirty = false;
    acc += dt;
    while (acc >= 1 / 60) {
      game.second_input(...controls(1));
      game.tick(...controls(0));
      acc -= 1 / 60;
    }
    state = JSON.parse(game.frame(acc));
    seats.forEach((seat, i) => seat.show(state.actors[players[i].id]));
    aim(0);
    for (const event of state.events)
      hear(event, state, classes, sound, players[1].id);
    world.update(state, dt, camera, light);
    screen.render(world.scene, camera, views, aim);
    if (state.winner !== null) {
      const won = state.winner === state.team;
      return together
        ? won
          ? "Victory together"
          : "Defeat"
        : won
          ? "Player 1 wins"
          : "Player 2 wins";
    }
  }
  return { reset, draw, resume, pause: () => audio.pause(true) };
}
