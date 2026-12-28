export const HEAVY = ["GreatSword", "BeardedAxe", "Lance"],
  MAILED = ["Knight", "Templar", "Hospitaller", "Sergeant", "Mamluk", "Ghulam"];
/** What a simulation event sounds like: a few layers, louder when it is the player's own. */
export function hear(
  [kind, at, by, on, a, b, c],
  state,
  classes,
  sound,
  partner = -1,
) {
  const mine =
      by === state.me || on === state.me || by === partner || on === partner,
    gain = mine ? 1 : 0.7;
  const say = (cue, more = 1, delay = 0) =>
    sound(cue, { at: at ?? undefined, gain: gain * more, delay });
  switch (kind) {
    case "swing":
      say(a ? "swing-heavy" : "swing");
      if (Math.random() < (mine ? 0.55 : 0.3)) say("effort", 0.8);
      break;
    case "hit": {
      if (c) say("arrow-flesh");
      else {
        const from = state.actors[by],
          mailed = MAILED.includes(classes[on]);
        if (from && HEAVY.includes(from.weapon)) say("hit-heavy");
        say(
          b === "Head"
            ? "hit-head"
            : b === "Horse" || !mailed
              ? "hit-flesh"
              : "hit-mail",
        );
      }
      if (b === "Horse") say("horse", 0.8);
      else if (a > 12) say("pain", 0.85, 0.05);
      break;
    }
    case "block":
      say(a ? "block-shield" : "block-steel");
      break;
    case "broken":
      say(a ? "block-shield" : "block-steel");
      say("shield-break", 0.7);
      break;
    case "stuck":
      say(a ? "arrow-shield" : "arrow-ground");
      break;
    case "shot":
      say(a ? "crossbow-loose" : "bow-loose");
      break;
    case "death":
      say("death");
      break;
    case "captured":
      if (by !== null) sound(by === state.team ? "captured" : "lost");
      break;
    case "wave":
      if (by === state.team) sound("horn", { gain: 0.5 });
      break;
    default: {
      const cue = {
        parry: "parry",
        kick: "kick",
        clang: "clang",
        shieldbreak: "shield-break",
        impact: "stone-impact",
        thrown: "horse",
      }[kind];
      if (cue) say(cue);
    }
  }
}
