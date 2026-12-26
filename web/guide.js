// What the menu says about battles, fields, fighters and controls. It stands in the page before
// the game is downloaded; smoke.mjs checks its names, dates and order against the simulation.

export const SIDES = [
  { name: "Crusaders", sign: "✠" },
  { name: "Saracens", sign: "☾" },
];

/** `setup`: fighter, opponent, allies, enemies, distance, stance. `any`: the fighters may differ. */
export const MODES = [
  {
    key: "duel",
    name: "Duel",
    line: "You against one opponent in a ring. The last one standing wins.",
    setup: [0, 5, 0, 1, 5, 0],
    any: true,
  },
  {
    key: "clash",
    name: "Shield clash",
    line: "Six spears a side, shield to shield. Stay in line with your men.",
    setup: [1, 6, 5, 6, 14, 0],
  },
  {
    key: "cavalry",
    name: "Cavalry",
    line: "Three lancers on horseback charge five spearmen.",
    setup: [4, 6, 2, 5, 28, 0],
  },
  {
    key: "practice",
    name: "Practice",
    line: "The opponent stands still. Try blows, guards and weapons.",
    setup: [0, 5, 0, 1, 2, 1],
    any: true,
  },
  {
    key: "conquest",
    name: "Conquest",
    line: "24 against 24 on the whole battlefield. Take and hold the banners. Up to 30 minutes.",
  },
];

export const MAPS = [
  {
    key: "hattin",
    name: "Horns of Hattin",
    date: "4 July 1187",
    line: "Dry, open slopes under twin peaks. Hold the springs and the horns.",
  },
  {
    key: "arsuf",
    name: "Arsuf",
    date: "7 September 1191",
    line: "A coast road between the sea and a forest that hides an army.",
  },
  {
    key: "acre",
    name: "Siege of Acre",
    date: "July 1191",
    line: "A walled city with a breach. Siege engines, then street fighting.",
  },
  {
    key: "montgisard",
    name: "Montgisard",
    date: "25 November 1177",
    line: "Green hills with a ford, an olive grove and a chapel.",
  },
  {
    key: "kerak",
    name: "Wadi of Kerak",
    date: "1183",
    line: "Sand and scree between steep valley walls, below a castle.",
  },
  {
    key: "jerusalem",
    name: "Siege of Jerusalem",
    date: "September 1187",
    line: "The city wall is down at the Damascus Gate. Hold the breach or storm it.",
  },
  {
    key: "jaffa",
    name: "Battle of Jaffa",
    date: "August 1192",
    line: "From the landing beach through a ruined town to the road inland.",
  },
  {
    key: "beirut",
    name: "Beirut",
    date: "October 1197",
    line: "A harbour fortress. Go over the ridge or through the breach.",
  },
];

export const FIGHTERS = [
  {
    name: "Knight",
    team: 0,
    line: "Sword and kite shield, heavy armour. Forgiving, so a good first choice.",
  },
  {
    name: "Sergeant",
    team: 0,
    line: "Spear and shield. Strikes from far, but can only stab.",
  },
  {
    name: "Crossbowman",
    team: 0,
    line: "Crossbow and a short falchion. Hard shots, slow to reload, weak up close.",
  },
  {
    name: "Hospitaller",
    team: 0,
    line: "Great sword and heavy armour. Big blows, no shield to hide behind.",
  },
  {
    name: "Templar",
    team: 0,
    line: "Warhorse, lance and shield. Strongest at full gallop.",
  },
  {
    name: "Mamluk",
    team: 1,
    line: "Sabre and round shield. Takes a lot and is quicker than the Knight.",
  },
  {
    name: "Spearman",
    team: 1,
    line: "Spear and round shield. Strikes from far, but can only stab.",
  },
  {
    name: "Archer",
    team: 1,
    line: "Bow and dagger. Quickest on foot, thinnest armour.",
  },
  {
    name: "Ghulam",
    team: 1,
    line: "Bearded axe and heavy armour. Hews shields apart, carries none.",
  },
  {
    name: "Horse archer",
    team: 1,
    line: "Shoots from the saddle, with a sabre at need. Fast, lightly armoured.",
  },
];

/** What a battle is about, for the start of it. */
export const goal = (arena, passive) =>
  !arena
    ? "Stand at a banner to take it. Every fallen soldier costs his side reserves, and the side that holds most banners drains the other's. No reserves left means defeat. After 30 minutes the larger share wins."
    : passive
      ? "The opponent does not strike back. Try a slash from every side, a stab and a kick."
      : "The side with the last man standing wins. There is no time limit.";

export const CONTROLS = {
  mouse: [
    ["W A S D", "Move. Hold Shift to run, Space jumps"],
    ["Mouse", "Look. The arrow keys work too"],
    [
      "Hold left button",
      "Slash: pull the mouse to the side the blow should come from, then let go. Held longer, it hits harder",
    ],
    [
      "Click left",
      "Stab. With a bow or crossbow: hold to aim, let go to shoot",
    ],
    [
      "Right button",
      "Guard. A shield stops any blow from the front; without one, pull the mouse to the red mark. Raised just before the blow lands, a guard parries",
    ],
    ["F", "Kick, to open up a shield"],
    ["Q", "Change weapon"],
    ["1  2  3", "Tell the men near you to follow, hold or charge"],
    ["G", "Fire the siege engine you stand at"],
    [
      "On a horse",
      "W and S set the pace, A and D steer. Hold the left button at a gallop to lower the lance",
    ],
  ],
  touch: [
    ["Left pad", "Move. Tap Run to run"],
    ["Drag the picture", "Look"],
    [
      "Hold Strike",
      "Slash: drag with another finger to the side the blow should come from, then let go",
    ],
    [
      "Tap Strike",
      "Stab. With a bow or crossbow: hold to aim, let go to shoot",
    ],
    [
      "Hold Guard",
      "Guard. A shield stops any blow from the front; without one, drag to the red mark",
    ],
    ["Kick, Swap", "Open up a shield, change weapon"],
    ["Follow, Hold, Charge", "Orders for the men near you, where you have any"],
  ],
  /** Keys that do not fight. */
  more: [
    ["Esc or P", "Pause"],
    ["K", "Show or hide the controls"],
    ["C", "Change the camera"],
    ["V", "Let the computer fight for you, and take over again"],
    ["T", "Slow motion"],
    ["H", "Hide everything but the battle"],
    ["M", "Sound on or off"],
    ["R", "Start the round again (not in Conquest)"],
  ],
};
