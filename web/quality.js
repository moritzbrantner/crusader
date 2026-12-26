// What this device can draw. No three.js here, so that the menu can ask before the download.
import { prefs } from "./prefs.js";

/** The graphics card's name, or null where WebGL 2 is missing. */
const card = (() => {
  try {
    const gl = document.createElement("canvas").getContext("webgl2");
    if (!gl) return null;
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    const name = gl.getParameter(
      info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER,
    );
    gl.getExtension("WEBGL_lose_context")?.loseContext();
    return String(name);
  } catch {
    return null;
  }
})();
export const webgl = card !== null;

/** What the card's name suggests: integrated and mobile GPUs start low. */
export const suggested =
  !webgl || /swiftshader|llvmpipe|mali|adreno|powervr|videocore/i.test(card)
    ? "low"
    : /intel|apple|radeon(\(tm\))? (vega|graphics)/i.test(card)
      ? "medium"
      : "high";

/** "high", "medium" or "low": the address's `?quality=`, then the settings, then the card. */
export const quality =
  [
    new URLSearchParams(globalThis.location?.search ?? "").get("quality"),
    prefs.quality,
  ].find((q) => ["high", "medium", "low"].includes(q)) ?? suggested;
