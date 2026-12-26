// The player's settings, kept in this browser. Where storage is blocked they last until the page
// is closed.
const KEY = "crusader.settings";
const DEFAULTS = {
  volume: 1,
  muted: false,
  /** How far the mouse or a finger turns the view, as a factor. */
  sensitivity: 1,
  /** "auto", "high", "medium" or "low"; read when the battle's files are loaded. */
  quality: "auto",
  /** Whether the first battle's explanation has been read. */
  briefed: false,
};

function stored() {
  try {
    const found = JSON.parse(localStorage.getItem(KEY)) ?? {};
    return Object.fromEntries(
      Object.entries(DEFAULTS).map(([k, usual]) => [
        k,
        typeof found[k] === typeof usual ? found[k] : usual,
      ]),
    );
  } catch {
    return { ...DEFAULTS };
  }
}
export const prefs = stored();

export function keep(change) {
  Object.assign(prefs, change);
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch {}
}
