// The page before and around the battle: the menu, settings, the download and what goes wrong with
// it. Small, so that it stands before the game (main.js, about 24 MB with its files) is fetched.
import { CONTROLS, FIGHTERS, MAPS, MODES, SIDES } from "./guide.js";
import { keep, prefs } from "./prefs.js";
import { quality, suggested, webgl } from "./quality.js";

const $ = (id) => document.getElementById(id);
const form = $("battle"),
  fields = form.elements;
const touch = matchMedia("(pointer: coarse)").matches;
/** On a phone or a metered line nothing big is fetched before someone wants to play. */
const frugal = touch || !!navigator.connection?.saveData;
const make = (tag, props = {}, ...children) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
};

// ---- the menu --------------------------------------------------------------------------------------
/** A choice of one: name, a line about it and perhaps a picture. */
function choice(name, value, title, line, { note = "", picture } = {}) {
  const text = make("span", {}, make("b", {}, title));
  if (note) text.append(make("small", {}, note));
  text.append(make("span", { className: "line" }, line));
  const label = make(
    "label",
    { className: "choice" },
    make("input", { type: "radio", name, value }),
  );
  if (picture)
    label.append(make("img", { src: picture, alt: "", loading: "lazy" }));
  label.append(text);
  return label;
}
const vista = (key) => `./vistas/${key}.jpg`;
function fighters(name, teams) {
  return teams.flatMap((team) => [
    make("h3", {}, SIDES[team].sign + " " + SIDES[team].name),
    ...FIGHTERS.flatMap((f, i) =>
      f.team === team ? [choice(name, i, f.name, f.line)] : [],
    ),
  ]);
}
function furnish() {
  $("modeList").append(
    ...MODES.map((m) => choice("mode", m.key, m.name, m.line)),
  );
  $("fighterList").append(...fighters("fighter", [0, 1]));
  $("mapList").append(
    ...MAPS.map((m, i) =>
      choice("map", i, m.name, m.line, { note: m.date, picture: vista(m.key) }),
    ),
  );
  for (const list of document.querySelectorAll("[data-keys]"))
    keys(
      list,
      list.dataset.keys === "more"
        ? touch
          ? []
          : CONTROLS.more
        : CONTROLS[touch ? "touch" : "mouse"],
    );
}
export function keys(list, rows) {
  list.replaceChildren(
    ...rows.flatMap(([k, what]) => [make("dt", {}, k), make("dd", {}, what)]),
  );
}

const SETUP = ["fighter", "enemy", "allies", "enemies", "distance"];
let arena = true;
/** Opponents come from the other side only. */
function opponents(chosen) {
  const other = 1 - FIGHTERS[fields.fighter.value].team;
  const list = $("enemyList");
  if (list.dataset.team !== String(other)) {
    list.dataset.team = other;
    list.replaceChildren(
      list.querySelector("legend"),
      ...fighters("enemy", [other]),
    );
    fields.enemy.value = FIGHTERS.findIndex((f) => f.team === other);
  }
  if (FIGHTERS[chosen]?.team === other) fields.enemy.value = chosen;
}
function take(mode) {
  arena = mode.key !== "conquest";
  if (!arena) return;
  const [fighter, enemy, allies, enemies, distance, stance] = mode.setup;
  if (!mode.any || !fields.fighter.value) {
    fields.fighter.value = fighter;
    opponents(enemy);
  }
  fields.allies.value = allies;
  fields.enemies.value = enemies;
  fields.distance.value = distance;
  fields.stance.selectedIndex = stance;
}
/** The named battle this setup is, if it is one. */
function named() {
  if (!arena) return MODES.at(-1);
  return MODES.find(
    ({ setup, any }) =>
      setup &&
      SETUP.every((k, i) => (any && i < 2) || +fields[k].value === setup[i]) &&
      fields.stance.selectedIndex === setup[5],
  );
}
const lower = (s) => s[0].toLowerCase() + s.slice(1);
function describe() {
  const text = (id, s) => ($(id).textContent = s);
  const mode = named();
  for (const radio of fields.mode) radio.checked = radio.value === mode?.key;
  for (const id of ["rival", "rules"]) $(id).hidden = !arena;
  const me = FIGHTERS[fields.fighter.value],
    foe = FIGHTERS[fields.enemy.value],
    map = MAPS[fields.map.value],
    light = fields.light.selectedOptions[0].text,
    skill = fields.skill.selectedOptions[0].text,
    ours = +fields.allies.value + 1,
    theirs = +fields.enemies.value,
    still = fields.stance.selectedIndex === 1;
  text("fighterNow", me.name);
  text("enemyNow", foe.name);
  text("mapNow", map.name);
  text("moreNow", light + ", " + skill);
  text("numbersNow", `${ours} against ${theirs}`);
  text("alliesN", ours - 1);
  text("enemiesN", theirs);
  text("distanceN", fields.distance.value + " m");
  text(
    "summary",
    (mode?.name ?? "Your own battle") +
      ": " +
      (arena
        ? `${me.name} against ${foe.name}, ${ours} against ${theirs}`
        : `${me.name} with the ${SIDES[me.team].name}, 24 against 24`) +
      `. ${map.name}, ${lower(light)}. ` +
      (arena && still ? "The enemy stands still." : `Enemy skill: ${skill}.`),
  );
  const heavy = !arena && quality !== "high";
  text(
    "weight",
    heavy
      ? "Conquest is the heaviest battle: 48 soldiers and a whole landscape. On this device it may be slow" +
          (quality === "low"
            ? "; a duel runs best."
            : ". Low graphics in the settings help.")
      : "",
  );
  $("weight").hidden = !heavy;
  document.body.style.backgroundImage = `url("${vista(MAPS[fields.map.value].key)}")`;
}

// Shared links restore a setup. Validate it through the same controls as local edits.
const SHARED = [
  "map",
  "light",
  "fighter",
  "enemy",
  "allies",
  "enemies",
  "distance",
  "skill",
  "stance",
];
function restore() {
  const q = new URLSearchParams(location.search);
  fields.map.value = 0;
  take(MODES[0]);
  take(MODES.find((m) => m.key === q.get("preset")) ?? MODES[0]);
  for (const key of SHARED) {
    if (!q.has(key)) continue;
    const field = fields[key],
      value = q.get(key);
    const options =
      field instanceof RadioNodeList ? [...field] : [...(field.options ?? [])];
    if (options.length) {
      if (!options.some((o) => o.value === value)) continue;
    } else if (
      !Number.isInteger(+value) ||
      +value < +field.min ||
      +value > +field.max
    )
      continue;
    field.value = value;
    if (key === "fighter") opponents();
  }
  if (q.get("mode") === "conquest") arena = false;
  describe();
}
function link() {
  const url = new URL(location.href);
  url.search = "";
  url.searchParams.set("mode", arena ? "sandbox" : "conquest");
  for (const key of SHARED) url.searchParams.set(key, fields[key].value);
  const asked = new URLSearchParams(location.search).get("quality");
  if (asked) url.searchParams.set("quality", asked);
  return url.href;
}
async function share() {
  const button = $("share"),
    usual = "Copy link to this battle";
  try {
    await navigator.clipboard.writeText(link());
    button.textContent = "Link copied";
    setTimeout(() => (button.textContent = usual), 1800);
  } catch {
    window.prompt("Copy this link", link());
  }
}

// ---- what the battle asks of the page ----------------------------------------------------------------
let changed = () => {};
/** Handed to main.js, which is a bundle of its own. */
const shell = {
  touch,
  prefs,
  keep,
  keys,
  link,
  /** The arguments of the simulation's `Game`. */
  setup: () => [
    +fields.map.value,
    +fields.fighter.value,
    +fields.enemy.value,
    +fields.allies.value,
    +fields.enemies.value,
    +fields.distance.value,
    fields.stance.selectedIndex === 1,
    +fields.skill.value,
    arena,
    21,
  ],
  light: () => fields.light.selectedIndex,
  battleName: () => named()?.name ?? "Your own battle",
  /** `f` runs when the preview has to be drawn up anew. */
  onchange: (f) => (changed = f),
  progress,
  fail,
};

// ---- the download ----------------------------------------------------------------------------------
let loading = null,
  battle = null,
  wanted = null,
  stalled;
const mb = (n) => (n / 1e6).toFixed(n < 1e7 ? 1 : 0);
/** `done` of `total` bytes are here. */
function progress(done, total) {
  $("bar").value = done / total;
  $("loadingText").textContent =
    `Loading the battlefield: ${mb(done)} of ${mb(total)} MB`;
  $("again").hidden = true;
  clearTimeout(stalled);
  stalled = setTimeout(() => {
    $("loadingText").textContent =
      "Nothing has arrived for 20 seconds. Check your connection. The download goes on by itself, or you can try again.";
    $("again").hidden = false;
  }, 20000);
}
function load() {
  loading ??= (async () => {
    $("loading").hidden = $("bar").hidden = false;
    $("loadingText").textContent = "Loading the game…";
    $("again").hidden = true;
    try {
      // Built from main.js.
      const game = await import("./game.js");
      battle = await game.launch(shell);
      if (wanted === null) battle.preview();
    } catch (error) {
      fail("download", error);
      return;
    } finally {
      clearTimeout(stalled);
    }
    $("loading").hidden = true;
    describe();
  })();
  return loading;
}
async function play(asAI) {
  if (!webgl) return;
  const waited = !battle;
  wanted = asAI;
  if (waited) {
    $("play").textContent = asAI ? "Play now" : "Loading…";
    $("watch").textContent = asAI ? "Loading…" : "Watch a battle";
    await load();
    $("play").textContent = "Play now";
    $("watch").textContent = "Watch a battle";
    // The last button pressed counts, once.
    if (!battle || wanted === null) return;
  }
  asAI = wanted;
  wanted = null;
  battle.enter(asAI, { waited });
}

// ---- failures --------------------------------------------------------------------------------------
const FAILURES = {
  download: [
    "The game could not be loaded",
    "A file did not arrive, or the browser could not use it. Check your connection and reload the page. If it happens again, try another browser.",
  ],
  lost: [
    "The 3D picture stopped",
    "The browser took the graphics card away from this page, for example after sleep or because of too many open tabs. Reload to go on; your choice of battle is kept.",
  ],
  crash: [
    "The game stopped",
    "Something went wrong in the game. Reload to go on; your choice of battle is kept.",
  ],
};
function fail(kind, error) {
  console.error(error);
  clearTimeout(stalled);
  const dialog = $("failure");
  if (dialog.open) return;
  const [title, text] = FAILURES[kind];
  $("failureTitle").textContent = title;
  $("failureText").textContent = text;
  $("failureDetails").textContent = String(error?.stack ?? error);
  $("loading").hidden = true;
  $("muster").hidden = true;
  document.exitPointerLock?.();
  dialog.showModal();
}

// ---- settings --------------------------------------------------------------------------------------
let showSettings;
function settings() {
  const show = (showSettings = () => {
    $("volume").value = Math.round(prefs.volume * 100);
    $("volumeN").textContent = $("volume").value + "%";
    $("muted").checked = prefs.muted;
    $("sensitivity").value = Math.round(prefs.sensitivity * 100);
    $("sensitivityN").textContent = $("sensitivity").value + "%";
    $("quality").value = prefs.quality;
    $("quality").options[0].text = `Automatic (${suggested} on this device)`;
    // Read once, when the game is loaded.
    $("reloadNote").hidden =
      !loading ||
      (prefs.quality === "auto" ? suggested : prefs.quality) === quality;
  });
  const change = (part) => {
    keep(part);
    battle?.settle();
    show();
  };
  $("volume").oninput = (e) => change({ volume: e.target.value / 100 });
  $("muted").onchange = (e) => change({ muted: e.target.checked });
  $("sensitivity").oninput = (e) =>
    change({ sensitivity: e.target.value / 100 });
  $("quality").onchange = (e) => change({ quality: e.target.value });
  $("reload").onclick = reload;
  show();
}
function reload() {
  const url = new URL(link());
  // The setting counts from here on, not the address.
  if (prefs.quality !== "auto") url.searchParams.delete("quality");
  if (url.href === location.href) location.reload();
  else location.replace(url.href);
}

function bind() {
  form.onsubmit = (e) => {
    e.preventDefault();
    play(false);
  };
  $("watch").onclick = () => play(true);
  $("share").onclick = share;
  $("again").onclick = $("retry").onclick = reload;
  let soon;
  form.oninput = (e) => {
    const { name, value } = e.target;
    if (name === "mode") take(MODES.find((m) => m.key === value));
    if (name === "fighter") opponents();
    describe();
    if (name === "light") return;
    // Arrow keys run through a list; draw up only where they stop.
    clearTimeout(soon);
    soon = setTimeout(() => changed(), 250);
  };
  for (const button of document.querySelectorAll("[data-open]"))
    button.onclick = () => {
      const dialog = $(button.dataset.open);
      if (dialog.id === "settings") showSettings();
      dialog.showModal();
      dialog.scrollTop = 0;
    };
  // A click beside the open window closes it.
  for (const id of ["manual", "settings"])
    $(id).onclick = (e) => {
      const r = $(id).getBoundingClientRect();
      if (
        e.target === $(id) &&
        (e.clientX < r.left ||
          e.clientX > r.right ||
          e.clientY < r.top ||
          e.clientY > r.bottom)
      )
        $(id).close();
    };
  $("failure").oncancel = (e) => e.preventDefault();
}

furnish();
restore();
settings();
bind();
if (!webgl) {
  $("trouble").hidden = false;
  $("trouble").textContent =
    "This browser cannot draw the game: WebGL 2 is missing or switched off. Turn on hardware acceleration in the browser's settings, update the browser, or try another one. You can still read the menu.";
  $("play").disabled = $("watch").disabled = true;
} else if (frugal) {
  $("loading").hidden = false;
  $("bar").hidden = true;
  $("loadingText").textContent = touch
    ? "Playing downloads about 25 MB, best over Wi-Fi. Touch works, held sideways; a mouse and keyboard work better."
    : "Playing downloads about 25 MB.";
} else load();
