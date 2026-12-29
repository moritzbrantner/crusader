// Stages a Field for inspection: any map, light and camera, with or without soldiers.
import * as T from "three";
import init, { Game, options } from "./wasm/crusader_web.js";
import { arsenal } from "../../../web/fighters.js";
import { Field, ready } from "../../../web/world.js";

const canvas = document.querySelector("canvas");
const renderer = new T.WebGLRenderer({
  canvas,
  antialias: true,
  powerPreference: "high-performance",
});
renderer.debug.onShaderError = (gl, program, vs, fs) => {
  const log = [vs, fs].map((s) => gl.getShaderInfoLog(s)).join("\n");
  const src = gl.getShaderSource(gl.getShaderInfoLog(vs) ? vs : fs).split("\n");
  const lines = [...log.matchAll(/ERROR: \d+:(\d+)/g)]
    .slice(0, 5)
    .map((m) => src.slice(m[1] - 3, +m[1] + 1).join("\n"));
  console.error(
    "SHADER " +
      log +
      gl.getProgramInfoLog(program) +
      "\n" +
      lines.join("\n---\n"),
  );
};
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = T.PCFShadowMap;
renderer.toneMapping = T.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.12;
const camera = new T.PerspectiveCamera(54, 1, 0.05, 900);
let game, field, state, assets, key;

window.setup = async () => {
  await Promise.all([init(), ready]);
  assets = await arsenal(renderer);
};
/** eye and look are [x, height above ground, z] or absolute with `abs`. */
window.shot = (o) => {
  const want = [o.map, !!o.arena, o.enemies ?? 1].join();
  if (key !== want) {
    field?.dispose();
    game?.free();
    const fighters = JSON.parse(options()).fighters;
    const foe = fighters.findIndex((f) => f.team === 1);
    game = new Game(
      o.map,
      0,
      foe,
      o.allies ?? 0,
      o.enemies ?? 1,
      4,
      false,
      0.5,
      !!o.arena,
      21,
    );
    state = JSON.parse(game.frame(0));
    field = window.field = new Field(game, state, assets);
    key = want;
  }
  renderer.setPixelRatio(1);
  renderer.setSize(innerWidth, innerHeight, false);
  camera.aspect = innerWidth / innerHeight;
  camera.fov = o.fov ?? 54;
  camera.updateProjectionMatrix();
  const at = ([x, y, z]) =>
    new T.Vector3(x, o.abs ? y : field.relief.height(x, z) + y, z);
  camera.position.copy(at(o.eye));
  camera.lookAt(at(o.look));
  if (o.play)
    for (let i = 0; i < o.play * 60; i++) game.tick(0, 0, 0, 0, 64, 0);
  state = JSON.parse(game.frame(0));
  if (o.time !== undefined) state.time = o.time;
  if (o.empty) state.actors = state.actors.map(() => null);
  for (const [kind, p, d, s] of o.emit ?? []) {
    const q = p.slice();
    q[1] += field.relief.height(p[0], p[2]);
    field.effects.emit(kind, q, d, s);
  }
  const steps = o.steps ?? 3;
  for (let i = 0; i < steps; i++) {
    field.update(state, o.dt ?? 0.016, camera, o.light ?? 1);
    state.events = [];
    if (i === 0 || i === steps - 1) renderer.render(field.scene, camera);
  }
  const calls = renderer.info.render.calls,
    triangles = renderer.info.render.triangles;
  return {
    calls,
    triangles,
    programs: renderer.info.programs.length,
    memory: { ...renderer.info.memory },
    points: state.points.map((p) => [p[0], p[1]]),
  };
};
/** Milliseconds per frame with the GPU's work forced to finish. */
window.bench = (o, frames = 60) => {
  window.shot(o);
  const gl = renderer.getContext(),
    px = new Uint8Array(4);
  const times = [];
  for (let i = 0; i < frames; i++) {
    const t = performance.now();
    camera.rotateY(0.02);
    state.time += 0.016;
    if (o.empty) state.actors = state.actors.map(() => null);
    field.update(state, 0.016, camera, o.light ?? 1);
    const cpu = performance.now() - t;
    renderer.render(field.scene, camera);
    const js = performance.now() - t;
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
    times.push([performance.now() - t, cpu, js]);
  }
  const mid = (k) =>
    times
      .map((t) => t[k])
      .sort((a, b) => a - b)
      [frames >> 1].toFixed(2);
  return {
    frame: mid(0),
    update: mid(1),
    submit: mid(2),
    calls: renderer.info.render.calls,
    triangles: renderer.info.render.triangles,
  };
};
window.booted = true;
