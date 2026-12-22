//! Browser boundary of the combat greybox. The page draws stick figures from the joints the
//! rules strike at; everything that decides a fight is in `crusader-melee`.

use crusader_melee::{
    Act, Controls, Event, Fighter, KITS, Mind, Mode, Ring, STAMINA, TICK, Tuning,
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
    })
    .to_string()
}

#[wasm_bindgen]
impl Greybox {
    /// `watch` puts a mind in the player's place as well.
    #[wasm_bindgen(constructor)]
    pub fn new(
        kit: usize,
        foe_kit: usize,
        mode: usize,
        skill: f32,
        foes: usize,
        watch: bool,
    ) -> Self {
        let pick = |k: usize| KITS[k.min(KITS.len() - 1)];
        let mode = MODES[mode.min(MODES.len() - 1)].1;
        let mind = Mind::new(if watch { Mode::Spars } else { Mode::Player }, skill, 77);
        let mut fighters = vec![Fighter::new(
            pick(kit),
            0,
            Vec3::new(0.0, 0.0, 1.3),
            0.0,
            mind,
        )];
        let foes = foes.clamp(1, 4);
        for k in 0..foes {
            let x = (k as f32 - (foes - 1) as f32 * 0.5) * 1.9;
            fighters.push(Fighter::new(
                pick(foe_kit),
                1,
                Vec3::new(x, 0.0, -0.9 - x.abs() * 0.2),
                std::f32::consts::PI,
                Mind::new(mode, skill, 5 + k as u32),
            ));
        }
        Self {
            ring: Ring::new(fighters, Tuning::default()),
            behind: 0.0,
            events: vec![],
            help: (0.0, 0.0),
        }
    }

    pub fn tune(&mut self, name: &str, value: f32) {
        self.ring.tuning.set(name, value);
    }

    /// Advances by `dt` seconds. The mouse is this frame's movement in dial units; `flags`:
    /// 1 strike, 2 guard, 4 thrust, 8 kick, 16 dodge, 32 sprint.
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
                mouse: Vec2::new(mouse_x, mouse_y) / ticks,
            };
            self.ring.tick();
            for e in self.ring.events.drain(..) {
                self.events.push(tell(e));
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

    pub fn frame(&mut self) -> String {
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
                };
                let ready = matches!(f.act, Act::Wind { held, .. } if held > 0.0);
                let parry = matches!(f.act, Act::Guard { t, fresh: true }
                    if t <= self.ring.tuning.parry_window);
                json!({
                    "team": f.team,
                    "kit": f.kit.name,
                    "pos": f.pos.to_array(),
                    "yaw": f.yaw,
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
                    "joints": f.body.joints.all().map(|p| p.to_array()),
                    "arms": f.arms.map(|p| p.to_array()),
                    "shield": f.kit.shield,
                    "facing": (f.turn() * f.shield_facing()).to_array(),
                    "edge": f.kit.edge_from,
                    "threat": if i == 0 { self.ring.threat(0).map(|(s, l)| json!([s.x, s.y, l])) } else { None },
                })
            })
            .collect();
        let help = std::mem::take(&mut self.help);
        let events = std::mem::take(&mut self.events);
        json!({"fighters": fighters, "help": [help.0, help.1], "events": events, "time": self.ring.time})
            .to_string()
    }
}

fn tell(e: Event) -> Value {
    let p = |v: Vec3| v.to_array();
    match e {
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
        } => json!({"kind": "hit", "by": by, "who": who, "at": p(at), "way": p(way),
            "damage": damage, "zone": format!("{zone:?}"), "speed": speed, "edge": edge}),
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
        Event::Death { who, by } => json!({"kind": "death", "who": who, "by": by}),
    }
}
