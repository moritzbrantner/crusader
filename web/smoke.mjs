import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import init, { Game, options } from "./dist/wasm/crusader_web.js";

await init({ module_or_path: readFileSync("dist/wasm/crusader_web_bg.wasm") });
const { maps, fighters } = JSON.parse(options());
for (const map of maps) {
  assert.ok(readFileSync("dist/vistas/" + map.vista + ".jpg").length);
  assert.ok(map.banners.length);
}
const knight = fighters.findIndex((f) => f.name === "Knight");
const mamluk = fighters.findIndex((f) => f.name === "Mamluk");
for (const arena of [true, false]) {
  const g = new Game(
    maps.findIndex((m) => m.name.includes(arena ? "Hattin" : "Acre")),
    knight,
    mamluk,
    0,
    1,
    2,
    true,
    0.55,
    arena,
    21,
  );
  const field = JSON.parse(g.field());
  assert.equal(g.heights().length, field.n ** 2);
  const start = JSON.parse(g.frame(0));
  assert.deepEqual(start.alive, arena ? [1, 1] : [24, 24]);
  assert.equal(start.points.length === 0, arena);
  g.command(1);
  for (let i = 0; i < 150; i++) {
    // A flick to the right, then a held button.
    g.tick(0, 0, 0, i < 20 ? 1 : 0, i > 1 && i < 40 ? 1 : 0, i < 2 ? 30 : 0, 0);
  }
  const result = JSON.parse(g.frame(0));
  assert.ok(result.time > 2);
  if (arena)
    assert.ok(
      result.events.some((e) => e[0] === "hit" && e[2] === start.me),
      "right slash lands on the practice opponent",
    );
  else assert.ok(result.actors[start.me].p[2] !== start.actors[start.me].p[2]);
  g.free();
}
console.log(
  "Practice hit and conquest movement verified in the shipping WASM.",
);

for (const arena of [true, false]) {
  const g = new Game(0, knight, mamluk, 1, 2, 14, false, 0.55, arena, 21);
  const before = JSON.parse(g.frame(0));
  const roster = JSON.parse(g.candidates());
  const places = new Set(roster.map((row) => row.place));
  assert.ok(places.size > 1);
  if (!arena) assert.ok(maps[0].banners.some((name) => places.has(name)));
  const target = roster.find(
    ({ id }) => before.actors[id].team !== before.team,
  );
  assert.ok(target);
  assert.equal(g.take_over(999), false);
  assert.equal(g.take_over(target.id), true);
  const after = JSON.parse(g.frame(0));
  assert.equal(after.me, target.id);
  assert.notEqual(after.team, before.team);
  assert.deepEqual(after.actors, before.actors);
  assert.deepEqual(after.tickets, before.tickets);
  g.tick(0.7, 0, 0, 0, 0, 0, 0);
  assert.ok(
    Math.abs(JSON.parse(g.frame(1)).actors[target.id].yaw - 0.7) < 0.001,
  );
  g.free();
}
const practice = new Game(0, knight, mamluk, 0, 1, 5, true, 0.55, true, 21);
assert.equal(JSON.parse(practice.candidates()).length, 1);
assert.equal(practice.take_over(1), false);
practice.free();

// A resume callback can run after the timestamp of that same animation frame.
// Posing twice without advancing time must leave the following frame usable.
const paused = new Game(2, knight, mamluk, 0, 1, 5, false, 0.55, false, 21);
for (let i = 0; i < 10; i++) {
  paused.tick(0, 0, 0, 0, 64, 0, 0);
  const state = JSON.parse(paused.frame(0));
  const eye = state.actors[state.me].p;
  if (i === 6) paused.pose(0, ...eye, 120);
  assert.ok(paused.pose(0.1, ...eye, 120).every(Number.isFinite));
}
paused.free();

for (const together of [false, true]) {
  const g = new Game(
    0,
    knight,
    mamluk,
    together ? 1 : 0,
    together ? 2 : 1,
    15,
    false,
    0.55,
    true,
    21,
  );
  const partner = g.second_player(together);
  assert.notEqual(partner, undefined);
  assert.equal(g.second_player(together), undefined);
  const start = JSON.parse(g.frame(0));
  const me = start.me;
  assert.notEqual(me, partner);
  assert.equal(start.actors[partner].team === start.actors[me].team, together);
  for (let i = 0; i < 24; i++) {
    g.second_input(start.actors[partner].yaw, 0, 1, 0, 2, 0, 0);
    g.tick(start.actors[me].yaw, 0, 0, 0, 0, 0, 0);
  }
  const end = JSON.parse(g.frame(0));
  assert.ok(Math.abs(end.time - 0.4) < 0.001);
  assert.equal(end.actors[partner].action, "guard");
  assert.equal(end.actors[me].action, "idle");
  assert.notDeepEqual(end.actors[partner].p, start.actors[partner].p);
  assert.equal(end.actors[me].speed, 0);
  g.free();
}
const conquest = new Game(0, knight, mamluk, 1, 2, 7, false, 0.55, false, 21);
assert.equal(conquest.second_player(true), undefined);
conquest.free();
console.log("Split-screen duel and co-op verified in the shipping WASM.");

// Either seat can finish the same duel with a series of held and released strikes.
for (const secondAttacks of [false, true]) {
  const g = new Game(0, knight, mamluk, 0, 1, 2, false, 0.55, true, 21);
  const partner = g.second_player(false);
  let frame = JSON.parse(g.frame(0));
  const firstYaw = frame.actors[frame.me].yaw;
  const secondYaw = frame.actors[partner].yaw;
  const winningTeam = frame.actors[secondAttacks ? partner : frame.me].team;
  for (let tick = 0; tick < 720 && frame.winner === null; tick++) {
    const strike = tick % 65 < 24 ? 1 : 0;
    g.second_input(
      secondYaw,
      0,
      0,
      secondAttacks ? 1 : 0,
      secondAttacks ? strike : 0,
      0,
      0,
    );
    g.tick(
      firstYaw,
      0,
      0,
      secondAttacks ? 0 : 1,
      secondAttacks ? 0 : strike,
      0,
      0,
    );
    frame = JSON.parse(g.frame(0));
  }
  assert.equal(frame.winner, winningTeam);
  g.free();
}

// The marks and the advice come in a duel and in a conquest.
const field = maps.findIndex((m) => m.name.includes("Hattin"));
for (const arena of [true, false]) {
  const g = new Game(field, knight, mamluk, 0, 1, 5, false, 0.55, arena, 21);
  const seen = new Set();
  let advised = false;
  const blow = () => seen.has("strikes") || seen.has("stabs");
  for (let i = 0; i < 60 * 180 && !(blow() && advised); i++) {
    g.tick(0, 0, 0, 0, 64, 0, 0);
    if (i % 6) continue;
    const { marks, advice, actors, team } = JSON.parse(g.frame(0));
    for (const [id, what] of marks) {
      assert.notEqual(actors[id].team, team);
      seen.add(what);
    }
    advised ||= typeof advice?.[0] === "string";
  }
  assert.ok(blow() && advised, [...seen].join());
  g.free();
}
