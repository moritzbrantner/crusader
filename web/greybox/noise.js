// The game's own sounds, packed into the page so it opens from disk. SOUNDS is written by build.mjs:
// file name -> base64.
import { Soundscape } from "../audio.js";

const real = globalThis.fetch;
globalThis.fetch = async (url, ...rest) => {
  if (!String(url).startsWith("packed:")) return real(url, ...rest);
  const name = url.slice(7),
    file = SOUNDS[name];
  // Beside the game all its sounds are to be had, from disk only the packed ones.
  if (
    location.protocol.startsWith("http") &&
    (!file || name === "manifest.json")
  )
    try {
      const answer = await real("sounds/" + name);
      if (answer.ok || !file) return answer;
    } catch {}
  return new Response(Uint8Array.from(atob(file), (c) => c.charCodeAt(0)));
};
export const audio = new Soundscape("packed:");
audio.load();
for (const kind of ["pointerdown", "keydown"])
  addEventListener(kind, () => audio.unlock());
