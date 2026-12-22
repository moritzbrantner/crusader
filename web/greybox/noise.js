// The game's own sounds, packed into the page so it opens from disk. SOUNDS is written by build.mjs:
// file name -> base64.
import { Soundscape } from "../audio.js";

const real = globalThis.fetch;
globalThis.fetch = (url, ...rest) => {
  const file = String(url).startsWith("packed:") && SOUNDS[url.slice(7)];
  if (!file) return real(url, ...rest);
  return Promise.resolve(
    new Response(Uint8Array.from(atob(file), (c) => c.charCodeAt(0))),
  );
};
export const audio = new Soundscape("packed:");
audio.load();
for (const kind of ["pointerdown", "keydown"])
  addEventListener(kind, () => audio.unlock());
