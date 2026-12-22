// Decodes and packs the scenery's texture layers off the page's thread (texture-layers.js).
import { decodeLayer } from "./texture-layers.js";

self.onmessage = async ({ data: { id, url, size } }) => {
  try {
    if (typeof OffscreenCanvas === "undefined") throw new Error("no canvas");
    const layer = await decodeLayer(url, size);
    self.postMessage({ id, layer }, [layer.color.buffer, layer.detail.buffer]);
  } catch (error) {
    // The page decodes it, and reports a file that is really missing.
    console.warn(`texture worker: ${url}: ${error}`);
    self.postMessage({ id, layer: null });
  }
};
