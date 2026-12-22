import assert from "node:assert/strict";
import { test } from "node:test";
import { LayerPool, pack, workerCount } from "./texture-layers.js";

test("a layer packs its images as the shaders read them, rows running up", () => {
  const size = 2;
  const rgb = (r, g, b) => (r | (g << 8) | (b << 16) | (255 << 24)) >>> 0;
  // Two rows down: colours 1 2 / 3 4.
  const color = Uint32Array.of(
    rgb(1, 10, 100),
    rgb(2, 20, 200),
    rgb(3, 30, 150),
    rgb(4, 40, 250),
  );
  // Per row: normal x, normal y, height; grey images.
  const grey = (...v) => v.map((x) => rgb(x, x, x));
  const detail = Uint32Array.from([
    ...grey(11, 12, 21, 22, 31, 32),
    ...grey(13, 14, 23, 24, 33, 34),
  ]);
  const layer = pack(color, detail, size);
  assert.deepEqual(
    [...new Uint8Array(layer.color.buffer)],
    [3, 30, 150, 33, 4, 40, 250, 34, 1, 10, 100, 31, 2, 20, 200, 32],
  );
  assert.deepEqual(
    [...new Uint8Array(layer.detail.buffer)],
    [13, 23, 33, 255, 14, 24, 34, 255, 11, 21, 31, 255, 12, 22, 32, 255],
  );
});

/** Workers that answer when told to, and what the page decoded itself. */
function pool(count, start) {
  const workers = [],
    here = [];
  const layers = new LayerPool(
    count,
    start ??
      (() => {
        const worker = {
          sent: [],
          ended: false,
          postMessage: (m) => worker.sent.push(m),
          terminate: () => (worker.ended = true),
          answer(i, layer = `worker ${worker.sent[i].url}`) {
            worker.onmessage({ data: { id: worker.sent[i].id, layer } });
          },
        };
        workers.push(worker);
        return worker;
      }),
    async (url) => (here.push(url), `page ${url}`),
  );
  return { layers, workers, here };
}

test("workers share the layers and the page decodes none", async () => {
  const { layers, workers, here } = pool(2);
  const all = Promise.all(["a", "b", "c"].map((n) => layers.layer(n, 4)));
  assert.equal(workers[0].sent.length + workers[1].sent.length, 3);
  assert.ok(workers.every((w) => w.sent.length > 0));
  workers.forEach((w) => w.sent.forEach((_, i) => w.answer(i)));
  assert.deepEqual(await all, ["worker a", "worker b", "worker c"]);
  assert.deepEqual(here, []);
  layers.dispose();
  assert.ok(workers.every((w) => w.ended));
});

test("what workers cannot decode, the page does", async () => {
  const { layers, workers, here } = pool(1);
  const refused = layers.layer("refused", 4);
  const held = layers.layer("held", 4);
  workers[0].answer(0, null);
  assert.equal(await refused, "page refused");
  workers[0].onerror();
  assert.equal(await held, "page held");
  // With no worker left, and where none starts.
  assert.equal(await layers.layer("late", 4), "page late");
  assert.deepEqual(here, ["refused", "held", "late"]);
  const none = pool(2, () => {
    throw new Error("blocked");
  });
  assert.equal(await none.layers.layer("x", 4), "page x");
});

test("a small machine keeps a core for the page", () => {
  assert.deepEqual(
    [1, 2, 4, 8, 32, undefined].map(workerCount),
    [1, 1, 2, 4, 4, 1],
  );
});
