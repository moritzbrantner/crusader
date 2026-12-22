// The texture arrays' layers: each its two images decoded and packed, in workers
// (texture-worker.js) so the page keeps drawing. Nothing here knows three.js or the page.

/** An image's RGBA texels at `w` × `h`, a word each, rows running down. */
async function pixels(url, w, h) {
  const blob = await (await fetch(url)).blob();
  const bitmap = await createImageBitmap(blob);
  const canvas =
    typeof OffscreenCanvas === "undefined"
      ? Object.assign(document.createElement("canvas"), { width: w, height: h })
      : new OffscreenCanvas(w, h);
  const g = canvas.getContext("2d", { willReadFrequently: true });
  g.imageSmoothingQuality = "high";
  g.drawImage(bitmap, 0, 0, w, h);
  bitmap.close();
  return new Uint32Array(g.getImageData(0, 0, w, h).data.buffer);
}

/**
 * Albedo with height in alpha, and normal x, y with height, `size`² texels each with rows
 * running up, from the colour image and the detail strip (normal x, normal y and height side by
 * side, `3 size` wide).
 */
export function pack(c, d, size) {
  const color = new Uint32Array(size * size),
    detail = new Uint32Array(size * size);
  for (let y = 0; y < size; y++) {
    const from = (size - 1 - y) * size,
      strip = from * 3;
    let to = y * size;
    for (let x = 0; x < size; x++, to++) {
      const h = d[strip + 2 * size + x] & 255;
      color[to] = (c[from + x] & 0xffffff) | (h << 24);
      detail[to] =
        (d[strip + x] & 255) |
        ((d[strip + size + x] & 255) << 8) |
        (h << 16) |
        0xff000000;
    }
  }
  return { color, detail };
}

/** Layer `url` (without its endings) at `size`, on whichever thread this runs. */
export async function decodeLayer(url, size) {
  const [c, d] = await Promise.all([
    pixels(url + ".webp", size, size),
    pixels(url + "_d.webp", size * 3, size),
  ]);
  return pack(c, d, size);
}

/** Workers for a machine of `cores`: the rest of the start wants some too. */
export const workerCount = (cores = 2) =>
  Math.max(1, Math.min(4, Math.floor(cores / 2)));

/**
 * Decodes layers in workers. A layer whose worker fails is decoded on the page instead, as all
 * are where workers cannot start or have no canvas.
 */
export class LayerPool {
  #entries = [];
  #id = 0;
  #here;

  constructor(count, start, here = decodeLayer) {
    this.#here = here;
    for (let i = 0; i < count; i++) {
      let worker;
      try {
        worker = start();
      } catch {
        break;
      }
      const entry = { worker, held: new Map() };
      worker.onmessage = ({ data: { id, layer } }) => {
        const settle = entry.held.get(id);
        entry.held.delete(id);
        settle?.(layer);
      };
      worker.onerror = () => this.#drop(entry);
      this.#entries.push(entry);
    }
  }

  #drop(entry) {
    this.#entries = this.#entries.filter((e) => e !== entry);
    entry.worker.terminate();
    for (const settle of entry.held.values()) settle(null);
    entry.held.clear();
  }

  async layer(url, size) {
    const entry = this.#entries.reduce(
      (a, b) => (a && a.held.size <= b.held.size ? a : b),
      null,
    );
    const layer =
      entry &&
      (await new Promise((settle) => {
        const id = this.#id++;
        entry.held.set(id, settle);
        entry.worker.postMessage({ id, url, size });
      }));
    return layer ?? this.#here(url, size);
  }

  /** Ends the workers; what they still held is decoded on the page. */
  dispose() {
    for (const entry of [...this.#entries]) this.#drop(entry);
  }
}
