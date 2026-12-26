import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import init, { Game, options } from "./dist/wasm/crusader_web.js";
import { FIGHTERS, MAPS } from "./guide.js";

await init({ module_or_path: readFileSync("dist/wasm/crusader_web_bg.wasm") });
const { maps, fighters } = JSON.parse(options());
// The menu stands before the game is downloaded, so it has names of its own.
assert.deepEqual(
  MAPS.map((m) => m.name),
  maps,
);
assert.deepEqual(
  FIGHTERS.map((f) => [f.name, f.team]),
  fighters.map((f) => [f.name, f.team]),
);
MAPS.forEach((map, i) => {
  const g = new Game(i, 0, 5, 0, 1, 5, false, 0.5, true, 21);
  assert.equal(map.date, JSON.parse(g.field()).date);
  g.free();
});
const knight = fighters.findIndex((f) => f.name === "Knight");
const mamluk = fighters.findIndex((f) => f.name === "Mamluk");
for (const arena of [true, false]) {
  const g = new Game(
    maps.findIndex((m) => m.includes(arena ? "Hattin" : "Acre")),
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
