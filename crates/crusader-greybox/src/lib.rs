//! Browser boundary of the combat greybox. The page draws stick figures from the joints the
//! rules strike at; everything that decides a fight is in `crusader-melee`.

use crusader_melee::army::{self, HOSTS, Man};
use crusader_melee::strokes::STROKES;
use crusader_melee::{
    Act, Controls, Event, Fighter, KITS, Mind, Mode, Ring, STAMINA, TICK, Tuning, horse,
};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

const MODES: [(&str, Mode); 4] = [
    ("Spars", Mode::Spars),
    ("Attacks on a beat", Mode::Drills),
    ("Only guards", Mode::Guards),
    ("Stands still", Mode::Still),
];

#[wasm_bindgen]
pub struct Greybox {
    ring: Ring,
    behind: f32,
    events: Vec<Value>,
    help: (f32, f32),
}

#[wasm_bindgen]
pub fn choices() -> String {
    json!({
        "kits": KITS.map(|k| k.name),
        "modes": MODES.map(|m| m.0),
        "tuning": Tuning::default().list(),
        // The kinds of slash and their parts of the circle, degrees clockwise from above.
        "strokes": STROKES.iter().map(|s| json!([s.name, s.from, s.to])).collect::<Vec<_>>(),
    })
    .to_string()
}

#[wasm_bindgen]
impl Greybox {
    /// `setup` is JSON: kit, friend_kit and foe_kit (indices, or null for mixed arms), mode, skill, allies,
    /// foes, horse (the player rides), foe_horse (so do his foes), all (everyone for himself), watch (a mind in the player's place as well), rounds
    /// (the fallen stay down until one side stands), alone (nobody to fight), seed. With `army` the sides are drawn up in
    /// ranks, `archers` of every hundred men shoot and `riders` ride, and mixed arms are each host's own.
    #[wasm_bindgen(constructor)]
    pub fn new(setup: &str) -> Self {
        let s: Value = serde_json::from_str(setup).unwrap_or_default();
        let count = |k: &str| s[k].as_u64().unwrap_or(0) as usize;
        let yes = |k: &str| s[k].as_bool().unwrap_or(false);
        let skill = s["skill"].as_f64().unwrap_or(0.5) as f32;
        let seed = count("seed") as u32;
        let (all, watch, rounds) = (yes("all"), yes("watch"), yes("rounds"));
        let mode = MODES[count("mode").min(MODES.len() - 1)].1;
        if yes("army") {
            let own = |k: &str| s[k].as_u64().map(|k| k as usize % KITS.len());
            let share = |k: &str, or: f64| s[k].as_f64().unwrap_or(or) as f32 / 100.0;
            let (archers, riders) = (share("archers", 25.0), share("riders", 0.0));
            // Men of one kind, the same share of them on horses.
            let alike = |kit: usize, n: usize| -> Vec<Man> {
                let ride = (n as f32 * riders).round() as usize;
                (0..n)
                    .map(|k| Man {
                        kit,
                        rides: k < ride || KITS[kit].lance,
                    })
                    .collect()
            };
            let size = |k: &str, least: usize| count(k).clamp(least, 60);
            let mut ours = match own("friend_kit") {
                Some(k) => alike(k, size("allies", 0) + 1),
                None => HOSTS[0].arms(size("allies", 0) + 1, archers, riders),
            };
            // The player takes the place of a man who would have fought like him.
            if let Some(kit) = own("kit") {
                let rides = yes("horse") || KITS[kit].lance;
                ours[0] = Man { kit, rides };
            } else if yes("horse")
                && let Some(k) = ours.iter().position(|m| m.rides)
            {
                ours.swap(0, k);
            }
            let theirs = match own("foe_kit") {
                Some(k) => alike(k, size("foes", 1)),
                None => HOSTS[1].arms(size("foes", 1), archers, riders),
            };
            let mut ring = army::battle([&ours, &theirs], [skill; 2], seed);
            if !watch {
                ring.fighters[0].mind.mode = Mode::Player;
            }
            return Self {
                ring,
                behind: 0.0,
                events: vec![],
                help: (0.0, 0.0),
            };
        }
        // Mixed arms: a different one for each man, another order every round.
        let pick = |key: &str, k: usize| {
            let own = s[key].as_u64().map(|k| k as usize);
            KITS[own.unwrap_or((k * 5 + seed as usize * 3) % KITS.len()) % KITS.len()]
        };
        let ours = 1 + count("allies").min(9);
        let theirs = if yes("alone") {
            0
        } else {
            count("foes").clamp(1, 10)
        };
        let n = ours + theirs;
        let mounted = yes("horse")
            || yes("foe_horse")
            || ["kit", "friend_kit", "foe_kit"].iter().any(|k| {
                s[*k]
                    .as_u64()
                    .is_some_and(|k| KITS[k as usize % KITS.len()].lance)
            });
        let fighters = (0..n)
            .map(|i| {
                let friend = i < ours && !all || i == 0;
                let (k, of) = if i < ours {
                    (i, ours)
                } else {
                    (i - ours, theirs)
                };
                let mind = Mind::new(
                    if i == 0 && !watch {
                        Mode::Player
                    } else if i == 0 || friend || all {
                        Mode::Spars
                    } else {
                        mode
                    },
                    skill,
                    seed * 131 + 5 + i as u32,
                );
                let kit = pick(
                    if i == 0 {
                        "kit"
                    } else if friend {
                        "friend_kit"
                    } else {
                        "foe_kit"
                    },
                    i,
                );
                let rides = kit.lance || yes(if i == 0 { "horse" } else { "foe_horse" });
                let seat = |f: Fighter| if rides { f.mounted() } else { f };
                if all {
                    let a = i as f32 / n as f32 * std::f32::consts::TAU;
                    let at = Vec3::new(a.sin(), 0.0, a.cos()) * (1.2 + 0.55 * n as f32);
                    return seat(Fighter::new(kit, i, at, a, mind));
                }
                // The player in the middle of his line.
                let place = if k % 2 == 1 {
                    k.div_ceil(2) as f32
                } else {
                    -(k as f32) / 2.0
                };
                let x = (place - if of % 2 == 0 { 0.5 } else { 0.0 }) * 1.7;
                let back = if mounted {
                    16.0
                } else if n > 2 {
                    2.6
                } else {
                    0.0
                } + x.abs() * 0.12;
                if i < ours {
                    seat(Fighter::new(
                        kit,
                        0,
                        Vec3::new(x, 0.0, 1.3 + back),
                        0.0,
                        mind,
                    ))
                } else {
                    let at = Vec3::new(x, 0.0, -0.9 - back);
                    seat(Fighter::new(kit, 1, at, std::f32::consts::PI, mind))
                }
            })
            .collect();
        let mut ring = Ring::new(fighters, Tuning::default());
        if mounted {
            ring.half = 34.0;
        } else if n > 4 {
            ring.half = 14.0;
        }
        if rounds {
            ring.revive = None;
        }
        Self {
            ring,
            behind: 0.0,
            events: vec![],
            help: (0.0, 0.0),
        }
    }

    pub fn tune(&mut self, name: &str, value: f32) {
        self.ring.tuning.set(name, value);
    }

    /// Advances by `dt` seconds. The mouse is this frame's movement in dial units; `flags`:
    /// 1 strike, 2 guard, 4 thrust, 8 kick, 16 dodge, 32 sprint, 64 bow or blade.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt: f32,
        yaw: f32,
        pitch: f32,
        x: f32,
        y: f32,
        flags: u32,
        mouse_x: f32,
        mouse_y: f32,
    ) {
        self.behind = (self.behind + dt).min(0.1);
        let ticks = (self.behind / TICK).floor();
        self.behind -= ticks * TICK;
        let (mut yaw, mut pitch) = (yaw, pitch);
        for _ in 0..ticks as usize {
            let (dy, dp) = self.ring.facing_help(0, TICK);
            yaw += dy;
            pitch += dp;
            self.help.0 += dy;
            self.help.1 += dp;
            self.ring.fighters[0].controls = Controls {
                movement: Vec2::new(x, y).clamp_length_max(1.0),
                yaw,
                pitch,
                strike: flags & 1 != 0,
                guard: flags & 2 != 0,
                thrust: flags & 4 != 0,
                kick: flags & 8 != 0,
                dodge: flags & 16 != 0,
                sprint: flags & 32 != 0,
                swap: flags & 64 != 0,
                mouse: Vec2::new(mouse_x, mouse_y) / ticks,
            };
            self.ring.tick();
            for e in self.ring.events.drain(..) {
                self.events.push(tell(e));
            }
        }
        if ticks > 0.0 {
            for f in &mut self.ring.fighters {
                f.dress(ticks * TICK);
            }
        }
    }

    /// Fighter `i`'s skeleton in the world, a 4x4 matrix a joint.
    pub fn pose(&self, i: usize) -> Vec<f32> {
        self.ring.fighters[i]
            .palette()
            .iter()
            .flat_map(|m| m.to_cols_array())
            .collect()
    }

    /// Where the player's slash goes, or would go if let go now: points in a row.
    pub fn path(&self) -> Vec<f32> {
        let path = self.ring.fighters[0].path();
        path.iter().flat_map(|p| p.to_array()).collect()
    }

    /// Whether the last `step` was long enough to tick, i.e. whether its input was used.
    pub fn ticks_for(&self, dt: f32) -> bool {
        self.behind + dt >= TICK
    }

    /// Everything to draw. `joints` includes every body's; the player's always comes.
    pub fn frame(&mut self, joints: bool) -> String {
        let fighters: Vec<Value> = self
            .ring
            .fighters
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let (act, phase) = match f.act {
                    Act::Ready => ("ready", 0.0),
                    Act::Wind { held, .. } => ("wind", (held / self.ring.tuning.charge_time).min(1.0)),
                    Act::Cut(c) => (if c.thrust { "thrust" } else { "cut" }, c.swept),
                    Act::Recover { t, dur, .. } => ("recover", t / dur),
                    Act::Guard { t, .. } => ("guard", t),
                    Act::Stagger { t, dur } => ("stagger", t / dur),
                    Act::Kick { t, .. } => ("kick", t),
                    Act::Dodge { t, .. } => ("dodge", t),
                    Act::Dead { t, .. } => ("dead", t),
                    Act::Draw { .. } => ("draw", f.drawn()),
                    Act::Load { t, dur } => ("load", t / dur),
                    Act::Swap { t } => ("swap", t),
                    Act::Couch { t } => ("couch", t),
                    Act::Thrown { t } => ("thrown", t),
                };
                let ready = matches!(f.act, Act::Wind { held, .. } if held > 0.0);
                let parry = matches!(f.act, Act::Guard { t, fresh: true }
                    if t <= self.ring.tuning.parry_window);
                json!({
                    "team": f.team,
                    "kit": f.kit.name,
                    "pos": f.pos.to_array(),
                    "yaw": f.yaw,
                    "base": f.base().y,
                    "braced": f.braced(),
                    // Where the horse is, how it goes, its health, ridden, and how it lies.
                    "horse": f.horse.map(|h| json!({"pos": h.pos.to_array(), "heading": h.heading, "speed": h.speed, "gait": h.gait, "since": h.since,
                        "health": h.health / horse::HEALTH, "ridden": h.ridden, "down": h.down, "side": h.side})),
                    "health": f.health,
                    "stamina": f.stamina / STAMINA,
                    "act": act,
                    "phase": phase,
                    "ready": ready,
                    "stab": matches!(f.act, Act::Wind { thrust: true, .. }),
                    "parry": parry,
                    "riposte": f.riposte > 0.0,
                    "dial": f.dial.to_array(),
                    "side": f.side.to_array(),
                    "joints": (joints || i == 0).then(|| f.body.joints.all().map(|p| p.to_array())),
                    "head": f.body.joints.head.to_array(),
                    "shoots": f.bow_out,
                    "ammo": f.kit.shoots.map(|_| f.ammo + u32::from(f.loaded)),
                    "bow": f.bow().map(|b| json!({"at": b.at.to_array(), "aim": b.aim.to_array(), "up": b.up.to_array(),
                        "nock": b.nock.to_array(), "arrow": b.arrow, "crossbow": b.crossbow})),
                    "arms": f.arms.map(|p| p.to_array()),
                    "shield": f.kit.shield,
                    "facing": (f.turn() * f.shield_facing()).to_array(),
                    "butt": f.kit.butt,
                    "target": self.ring.foe(i),
                    "edge": f.kit.edge_from,
                    "threat": if i == 0 { self.ring.threat(0).map(|t| json!([t.side.x, t.side.y, t.loose, t.who])) } else { None },
                })
            })
            .collect();
        let help = std::mem::take(&mut self.help);
        let events = std::mem::take(&mut self.events);
        json!({"fighters": fighters, "help": [help.0, help.1], "events": events, "time": self.ring.time,
            "arrows": self.ring.arrows.iter().map(|a| json!([a.pos.x, a.pos.y, a.pos.z, a.vel.x, a.vel.y, a.vel.z])).collect::<Vec<_>>(),
            "half": self.ring.half, "winner": self.ring.winner()})
            .to_string()
    }
}

fn tell(e: Event) -> Value {
    let p = |v: Vec3| v.to_array();
    match e {
        Event::Shot { who, crossbow } => {
            json!({"kind": "shot", "who": who, "crossbow": crossbow})
        }
        Event::Stuck { at, way, on } => {
            json!({"kind": "stuck", "at": p(at), "way": p(way), "who": on})
        }
        Event::Charged { who } => json!({"kind": "charged", "who": who}),
        Event::Swing { who, heavy } => json!({"kind": "swing", "who": who, "heavy": heavy}),
        Event::Hit {
            by,
            who,
            at,
            way,
            damage,
            zone,
            speed,
            edge,
            shot,
        } => json!({"kind": "hit", "by": by, "who": who, "at": p(at), "way": p(way),
            "damage": damage, "zone": format!("{zone:?}"), "speed": speed, "edge": edge, "shot": shot}),
        Event::Block {
            by,
            who,
            at,
            shield,
            cost,
        } => {
            json!({"kind": "block", "by": by, "who": who, "at": p(at), "shield": shield, "cost": cost})
        }
        Event::Parry { by, who, at, swept } => {
            json!({"kind": "parry", "by": by, "who": who, "at": p(at), "swept": swept})
        }
        Event::Clash { by, who, at } => json!({"kind": "clash", "by": by, "who": who, "at": p(at)}),
        Event::GuardBroken { who } => json!({"kind": "broken", "who": who}),
        Event::Kick { by, who, at } => json!({"kind": "kick", "by": by, "who": who, "at": p(at)}),
        Event::Lance { by, who, at, speed } => {
            json!({"kind": "lance", "by": by, "who": who, "at": p(at), "speed": speed})
        }
        Event::Braced { by, who, at } => {
            json!({"kind": "braced", "by": by, "who": who, "at": p(at)})
        }
        Event::Trampled { by, who, at } => {
            json!({"kind": "trampled", "by": by, "who": who, "at": p(at)})
        }
        Event::HorseDown { who, by } => json!({"kind": "horsedown", "who": who, "by": by}),
        Event::Death { who, by } => json!({"kind": "death", "who": who, "by": by}),
    }
}
