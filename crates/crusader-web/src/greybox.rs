//! The combat greybox: a small battle in the lists, told to a page that can draw it as sticks,
//! slow it down and change its rules. It decides nothing of its own; every blow is the battle's.

use crusader_cues::figures::{Figures, stand};
use crusader_melee::strokes::STROKES;
use crusader_sim::army::Soldier;
use crusader_sim::{
    Battle, BattleConfig, Team,
    battle::{Event, TICK},
    maps::MapId,
    rules::Rules,
    sandbox::{HALF, Round},
    soldier::*,
};
use glam::{Quat, Vec2, Vec3};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::{kinds, place, roster};

/// What the others do.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Fights,
    Drills,
    Guards,
    Still,
}
const MODES: [(&str, Mode); 4] = [
    ("Fight back", Mode::Fights),
    ("Attack on a beat", Mode::Drills),
    ("Only guard", Mode::Guards),
    ("Stand still", Mode::Still),
];
/// The lists of a fight with horses or whole armies, half their width.
const WIDE: f32 = 34.0;
/// Seconds from one blow of a man who attacks on a beat to the next, and how long he holds it.
const BEAT: f32 = 2.4;
const HELD: f32 = 0.9;

/// One of the fighters: his place in the battle, and the horse he lost.
struct Man {
    id: usize,
    /// Where the horse is that fell under him, its heading and when.
    lost: Option<(Vec3, f32, f32)>,
    /// His horse a tick ago, and when he died.
    rode: Option<(Vec3, f32)>,
    died: Option<f32>,
    joints: Vec<f32>,
}

#[wasm_bindgen]
pub struct Greybox {
    battle: Battle,
    /// The player first, then his side, then the other.
    men: Vec<Man>,
    figures: Figures,
    mode: Mode,
    dial: Dial,
    /// The height of the lists, which the page has at nought.
    level: Vec3,
    behind: f32,
    events: Vec<Value>,
}

/// What there is to choose from.
#[wasm_bindgen]
pub fn choices() -> String {
    let kits = roster().map(|c| {
        let i = class_info(c);
        json!([
            i.name,
            melee_stats(i.melee).name,
            crusader_sim::battle::team_index(i.team)
        ])
    });
    json!({
        "kits": kits.collect::<Vec<_>>(),
        "modes": MODES.map(|m| m.0),
        "tuning": Rules::default().list(),
        "covers": Rules::default().covers,
        // The kinds of slash and their parts of the circle, degrees clockwise from above.
        "strokes": STROKES.iter().map(|s| json!([s.name, s.from, s.to])).collect::<Vec<_>>(),
    })
    .to_string()
}

/// `n` men of `team` as it goes to war, so many in every hundred of them shooting and riding.
fn host(team: Team, n: usize, archers: f32, riders: f32) -> Vec<Class> {
    let of = |shoots: bool, rides: bool| -> Vec<Class> {
        let fits = |c: &Class| c.mounted() == rides && class_info(*c).ranged.is_some() == shoots;
        classes(team).iter().copied().filter(fits).collect()
    };
    let (foot, bows) = (of(false, false), of(true, false));
    let horse: Vec<Class> = [of(false, true), of(true, true)].concat();
    let part = |k: usize, share: f32| {
        let upto = |k: usize| (k as f32 * share).round() as usize;
        (upto(k + 1) > upto(k)).then(|| upto(k))
    };
    let mut men: Vec<Class> = (0..n)
        .map(|k| {
            let pick = |of: &[Class], k: usize| of.get(k % of.len().max(1)).copied();
            let kind = part(k, riders)
                .and_then(|k| pick(&horse, k))
                .or_else(|| part(k, archers).and_then(|k| pick(&bows, k)))
                .or_else(|| pick(&foot, k));
            kind.unwrap_or(classes(team)[0])
        })
        .collect();
    // Shields before, bows behind.
    men.sort_by_key(|c| class_info(*c).ranged.is_some());
    men
}

#[wasm_bindgen]
impl Greybox {
    /// `setup` is JSON: kit, friend_kit and foe_kit (as [`choices`] has them, or null for a host as
    /// it goes to war), mode, skill, allies, foes, army (a battle rather than a duel, `archers` and
    /// `riders` of every hundred men shooting and riding), watch (a mind in the player's place as
    /// well), again (the fallen stand up again), alone (nobody to fight), map, seed.
    #[wasm_bindgen(constructor)]
    pub fn new(setup: &str) -> Result<Greybox, String> {
        let s: Value = serde_json::from_str(setup).map_err(|e| e.to_string())?;
        let count = |k: &str| s[k].as_u64().unwrap_or(0) as usize;
        let yes = |k: &str| s[k].as_bool().unwrap_or(false);
        let kit = |k: &str| s[k].as_u64().and_then(|k| roster().nth(k as usize));
        let share = |k: &str| s[k].as_f64().unwrap_or(0.0) as f32 / 100.0;
        let side = |own: Option<Class>, team: Team, n: usize| match own {
            Some(c) => vec![c; n],
            None => host(team, n, share("archers"), share("riders")),
        };
        let mut ours = side(
            kit("friend_kit"),
            Team::Crusaders,
            count("allies").min(59) + 1,
        );
        ours[0] = kit("kit").unwrap_or(ours[0]);
        let theirs = side(kit("foe_kit"), Team::Saracens, count("foes").clamp(1, 60));
        let mounted = ours.iter().chain(&theirs).any(|c| c.mounted());
        let wide = yes("army") || mounted || ours.len() + theirs.len() > 8;
        let alone = yes("alone");
        let round = Round {
            distance: match (alone, mounted, wide) {
                (true, ..) => HALF,
                (_, true, _) => 30.0,
                (_, _, true) => 20.0,
                _ if theirs.len() > 1 => 6.0,
                _ => 3.0,
            },
            passive: alone,
            half: if wide { WIDE } else { HALF },
            again: yes("again"),
            ours,
            theirs,
        };
        let mut battle = round.start(BattleConfig {
            map: *MapId::ALL.get(count("map")).ok_or("Unknown map")?,
            player_team: Team::Crusaders,
            difficulty: s["skill"].as_f64().unwrap_or(0.5) as f32,
            seed: count("seed") as u64,
            ..BattleConfig::default()
        })?;
        battle.autopilot = yes("watch");
        let mut men: Vec<Man> = (0..battle.soldiers.len())
            .filter(|&i| battle.soldiers.at(i).vitals.alive)
            .filter(|&i| !alone || i == battle.player)
            .map(|id| Man {
                id,
                lost: None,
                rode: None,
                died: None,
                joints: vec![],
            })
            .collect();
        men.sort_by_key(|m| m.id != battle.player);
        let mut it = Self {
            level: Vec3::Y * battle.terrain.height(0.0, 0.0),
            battle,
            men,
            figures: Figures::default(),
            mode: MODES[count("mode").min(MODES.len() - 1)].1,
            dial: Dial::default(),
            behind: 0.0,
            events: vec![],
        };
        it.pose(TICK);
        Ok(it)
    }

    /// Whether there is a rule of that name to change.
    pub fn tune(&mut self, name: &str, value: f32) -> bool {
        self.battle.rules.set(name, value)
    }

    /// Whether a step of `dt` seconds is long enough for the battle to take in what it is given.
    pub fn ticks_for(&self, dt: f32) -> bool {
        self.behind + dt >= TICK
    }

    /// Whether the mouse leads the weapon rather than the view.
    pub fn steers(&self, flags: u32) -> bool {
        self.battle.player().fighter().steers(flags & 7 != 0)
    }

    /// `dt` seconds on. The mouse is what it moved since the last tick, in pixels; `flags`:
    /// 1 strike, 2 guard, 4 stab, 8 kick, 16 jump, 32 sprint, 64 bow or blade.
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
        let mouse = Vec2::new(mouse_x, mouse_y) / ticks.max(1.0);
        for n in 0..ticks as usize {
            let busy = self.steers(flags);
            self.dial.lead(mouse, busy, TICK);
            let side = self.dial.side;
            // Presses count once, however many ticks a picture takes.
            let press = |flag: u32| n == 0 && flags & flag != 0;
            self.battle.player_controls = Controls {
                yaw,
                pitch,
                movement: Vec2::new(x, y).clamp_length_max(1.0),
                attack: flags & 5 != 0,
                attack_dir: Some(if flags & 4 != 0 {
                    AttackDir::stab(side)
                } else {
                    AttackDir::Slash(side)
                }),
                block: flags & 2 != 0,
                block_dir: Some(side),
                kick: press(8),
                jump: press(16),
                sprint: flags & 32 != 0,
                switch_weapon: press(64),
            };
            self.command();
            self.battle.tick();
            for e in std::mem::take(&mut self.battle.events) {
                self.figures.feel(&self.battle, &e);
                self.events.extend(self.tell(e));
            }
            self.horses();
        }
        self.pose(dt);
    }

    /// Fighter `i`'s skeleton in the lists, a 4x4 matrix a joint.
    pub fn joints_of(&self, i: usize) -> Vec<f32> {
        self.men[i].joints.clone()
    }

    /// Where the player's weapon goes, or would go if let go now, or his arrow: points in a row.
    pub fn path(&self) -> Vec<f32> {
        let s = self.battle.player();
        let f = s.fighter();
        let line: Vec<Vec3> = if let Action::Aim { t } = s.hands.action {
            let r = ranged_stats(s.info().ranged.unwrap_or(RangedWeapon::CompositeBow));
            let speed = r.speed * (0.45 + 0.55 * (t / r.draw).min(1.0));
            let vel = s.motion.look_dir() * speed + s.motion.vel * 0.5;
            let from = f.eye() + s.motion.right() * 0.08 - Vec3::Y * 0.06;
            (0..=20)
                .map(|k| k as f32 * 0.035)
                .map(|t| from + vel * t - Vec3::Y * 0.5 * 9.81 * t * t)
                .collect()
        } else {
            let (dir, from) = match s.hands.action {
                Action::Ready { dir, .. } => (dir, 0.0),
                Action::Swing { dir, t, .. } => (dir, t / s.melee().swing),
                _ => return vec![],
            };
            (0..=20)
                .map(|k| from + (1.0 - from) * k as f32 / 20.0)
                .map(|t| f.placed(&f.aimed(dir, BladePhase::Swing(t.min(1.0)))).1)
                .collect()
        };
        line.iter()
            .flat_map(|p| (*p - self.level).to_array())
            .collect()
    }

    /// Everything to draw. `joints` includes every body's; the player's always comes.
    pub fn frame(&mut self, joints: bool) -> String {
        let fighters: Vec<Value> = (0..self.men.len())
            .map(|k| self.fighter(k, joints || k == 0))
            .collect();
        let b = &self.battle;
        let events = std::mem::take(&mut self.events);
        let down = |p: Vec3| (p - self.level).to_array();
        // The blow coming at the player: where his guard has to be, how near, whether a stab.
        let threat = b
            .threat(b.player)
            .map(|(dir, near)| json!([dir.guard().vec().to_array(), near, dir.slash().is_none()]));
        json!({"fighters": fighters, "events": events, "time": b.time, "threat": threat,
            "covers": b.rules.reaches(b.player().fighter().has_shield()),
            "arrows": b.projectiles.iter().map(|a| json!([down(a.pos), a.vel.to_array()])).collect::<Vec<_>>(),
            "half": b.half(), "winner": b.winner.map(|t| u8::from(t != b.config.player_team))})
        .to_string()
    }

    // The ground they fight on, for the page to build the game's own scene from.

    pub fn joints(&self) -> usize {
        crusader_melee::rig::rig().names.len()
    }
    pub fn heights(&self) -> Vec<f32> {
        let t = &self.battle.terrain;
        t.heights.iter().map(|h| h - self.level.y).collect()
    }
    pub fn ground(&self) -> Vec<u8> {
        kinds(&self.battle.terrain)
    }
    pub fn field(&self) -> String {
        let b = &self.battle;
        let mut layout = b.layout.clone();
        layout
            .blocks
            .iter_mut()
            .for_each(|b| b.center -= self.level);
        layout.props.iter_mut().for_each(|p| p.pos -= self.level);
        let mut place = place(&b.spec, &b.terrain, &layout);
        place["lists"] = json!(b.half());
        place.to_string()
    }
}

impl Greybox {
    /// What those do who do not simply fight.
    fn command(&mut self) {
        if self.mode == Mode::Fights {
            return;
        }
        let b = &mut self.battle;
        let you = *b.player().motion;
        for i in 0..b.soldiers.len() {
            let s = b.soldiers.at(i);
            if s.role.team == b.config.player_team || !s.vitals.alive {
                continue;
            }
            let to = you.pos - s.motion.pos;
            let flat = to.with_y(0.0).length();
            let mut c = Controls {
                yaw: (-to.x).atan2(-to.z),
                ..Controls::default()
            };
            let beat = b.time + i as f32 * 0.7;
            match self.mode {
                Mode::Guards => {
                    c.block = true;
                    let near = b.threat(i).map(|(dir, _)| dir.guard());
                    c.block_dir = near.or(Some(Side::ABOVE));
                }
                Mode::Drills => {
                    c.movement.y = if flat > s.melee().reach() * 0.8 {
                        1.0
                    } else {
                        0.0
                    };
                    c.attack = beat % BEAT < HELD;
                    // Another side every time, every fourth a stab.
                    let n = (beat / BEAT) as u32;
                    let side = Side::from_degrees((n * 137 % 360) as f32);
                    c.attack_dir = Some(if n % 4 == 3 {
                        AttackDir::stab(side)
                    } else {
                        AttackDir::Slash(side)
                    });
                }
                Mode::Still | Mode::Fights => {}
            }
            let mut s = b.soldiers.at_mut(i);
            s.seat.human = true;
            s.seat.controls = c;
        }
    }

    /// Whose horse fell, and who fell.
    fn horses(&mut self) {
        let time = self.battle.time;
        for m in &mut self.men {
            let s = self.battle.soldiers.at(m.id);
            let now = s.saddle.mount.map(|h| (s.motion.pos, h.heading));
            match (m.rode, now) {
                (Some((at, heading)), None) => m.lost = Some((at, heading, time)),
                (_, Some(_)) => m.lost = None,
                _ => {}
            }
            m.rode = now;
            m.died = (!s.vitals.alive).then(|| m.died.unwrap_or(time));
        }
    }

    /// How far the picture is behind the battle's last tick.
    fn late(&self) -> f32 {
        (TICK - self.behind).clamp(0.0, TICK)
    }

    fn pose(&mut self, dt: f32) {
        let (late, level) = (self.late(), self.level);
        let men = &mut self.men;
        let all = (self.battle.player().motion.pos, f32::MAX);
        self.figures
            .pose(&self.battle, dt, late, all, |i, at, _, joints| {
                let Some(m) = men.iter_mut().find(|m| m.id == i) else {
                    return;
                };
                m.joints.clear();
                for j in joints {
                    let mut j = *j;
                    j.w_axis += (at.pos - level).extend(0.0);
                    m.joints.extend(j.to_cols_array());
                }
            });
    }

    /// Where fighter `i` of the battle is in the page's list.
    fn seen(&self, i: usize) -> Option<usize> {
        self.men.iter().position(|m| m.id == i)
    }

    /// Whom soldier `s` has before him.
    fn foe(&self, s: Soldier<'_>) -> Option<usize> {
        let score = |m: &Man| {
            let o = self.battle.soldiers.at(m.id);
            let to = o.motion.pos - s.motion.pos;
            let ahead = s.motion.forward().angle_between(to.normalize_or(Vec3::X));
            (o.vitals.alive && o.role.team != s.role.team).then(|| to.length() + 1.6 * ahead)
        };
        let all = self.men.iter().enumerate();
        all.filter_map(|(k, m)| Some((k, score(m)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k)
    }

    fn fighter(&self, k: usize, joints: bool) -> Value {
        let (b, m) = (&self.battle, &self.men[k]);
        let s = b.soldiers.at(m.id);
        let (info, stats) = (s.info(), s.melee());
        let at = stand(s.motion, self.late());
        let down = |p: Vec3| (p - self.level).to_array();
        let of = |t: f32, whole: f32| (t / whole).min(1.0);
        let rules = &b.rules;
        let (act, phase) = match s.hands.action {
            _ if !s.vitals.alive => ("dead", m.died.map_or(0.0, |t| b.time - t)),
            _ if s.fighter().couched() => ("couch", 0.0),
            Action::Idle => ("ready", 0.0),
            Action::Ready { t, .. } => (
                "wind",
                ((t - stats.windup) / rules.charging).clamp(0.0, 1.0),
            ),
            Action::Swing { dir, t, .. } => (
                if dir.slash().is_some() {
                    "cut"
                } else {
                    "thrust"
                },
                of(t, stats.swing),
            ),
            Action::Recover { t, dur, .. } => ("recover", of(t, dur)),
            Action::Block { t, .. } => ("guard", t),
            Action::Stagger { t, dur } => ("stagger", of(t, dur)),
            Action::Kick { t, .. } => ("kick", t),
            Action::Down { t } => ("thrown", t),
            Action::Aim { t } => (
                "draw",
                info.ranged.map_or(1.0, |r| of(t, ranged_stats(r).draw)),
            ),
            Action::Reload { t, dur } => ("load", of(t, dur)),
            Action::Switch { t } => ("swap", t),
        };
        let side = match (s.hands.action, s.hands.action.attacking()) {
            (Action::Block { dir, .. }, _) => Some(dir),
            (_, Some(dir)) => dir.slash(),
            _ => None,
        };
        let Some(p) = self.figures.puppet(m.id) else {
            return Value::Null;
        };
        let (j, held) = (&p.body.joints, &p.body.held);
        let hilt = held.weapon.unwrap_or((j.hand[0], Vec3::Y, Vec3::NEG_Z));
        let board = held
            .shield
            .unwrap_or((j.hand[1], at_front(at.yaw), Vec3::Y));
        let steed = |at: Vec3, heading: f32, speed: f32, gait: f32, down: Option<f32>| {
            json!({"pos": at.to_array(), "heading": heading, "speed": speed, "gait": gait,
                "down": down, "side": 1.0})
        };
        let horse = match (s.saddle.mount, m.lost) {
            (Some(h), _) => Some(steed(at.pos - self.level, h.heading, h.speed, h.gait, None)),
            (_, Some((at, heading, t))) => {
                Some(steed(at - self.level, heading, 0.0, 0.0, Some(b.time - t)))
            }
            _ => None,
        };
        json!({
            "team": u8::from(s.role.team != b.config.player_team),
            "kit": info.name,
            "arm": format!("{:?}", info.melee),
            "pos": down(at.pos),
            "yaw": at.yaw,
            "base": at.pos.y - self.level.y + s.saddle.rise(),
            "horse": horse,
            "rides": s.saddle.mount.is_some(),
            "health": s.vitals.health / info.health,
            "breath": s.hands.breath,
            "act": act,
            "phase": phase,
            "ready": matches!(s.hands.action, Action::Ready { t, .. } if t >= stats.windup),
            "stab": s.hands.action.attacking().is_some_and(|d| d.slash().is_none()),
            "parry": matches!(s.hands.action, Action::Block { t, .. }
                if (GUARD_START..=rules.parry).contains(&t)),
            "riposte": s.hands.riposte > 0.0,
            "side": side.unwrap_or(self.dial.side).vec().to_array(),
            "joints": joints.then(|| j.all().map(down)),
            "head": down(j.head),
            "shoots": s.hands.wield == Wield::Ranged,
            "ammo": info.ranged.map(|_| s.quiver.ammo),
            "bow": held.bow.map(|b| json!({"at": down(b.at), "aim": b.aim.to_array(),
                "up": b.up.to_array(), "nock": down(b.nock), "arrow": b.arrow,
                "crossbow": b.crossbow})),
            "arms": [down(hilt.0), down(hilt.0 + hilt.1 * stats.length), down(board.0)],
            "shield": s.fighter().has_shield().then_some(0.33),
            "facing": board.1.to_array(),
            "butt": stats.butt,
            "target": self.foe(s),
        })
    }

    /// An event as the page hears of it, if both it touches are seen.
    fn tell(&self, e: Event) -> Option<Value> {
        let p = |v: Vec3| (v - self.level).to_array();
        let who = |i: usize| self.seen(i);
        Some(match e {
            Event::Shot { soldier, bolt, .. } => {
                json!({"kind": "shot", "who": who(soldier)?, "crossbow": bolt})
            }
            Event::MissileStuck { pos, soldier, .. } => {
                let stuck = self.battle.stuck.iter().rev().find(|m| m.pos == pos);
                let way = stuck.map_or(Vec3::NEG_Y, |m| m.dir).to_array();
                json!({"kind": "stuck", "at": p(pos), "way": way, "who": soldier.and_then(who)})
            }
            Event::Swing { soldier, heavy, .. } => {
                json!({"kind": "swing", "who": who(soldier)?, "heavy": heavy})
            }
            Event::Hit {
                attacker,
                victim,
                pos,
                damage,
                part,
                ranged,
                ..
            } => {
                let at = |i: usize| self.battle.soldiers.at(i).motion.pos;
                let way = (at(victim) - at(attacker)).normalize_or_zero();
                json!({"kind": "hit", "by": who(attacker)?, "who": who(victim)?, "at": p(pos),
                    "way": way.to_array(), "damage": damage, "zone": format!("{part:?}"),
                    "shot": ranged})
            }
            Event::Blocked {
                attacker,
                defender,
                pos,
                shield,
                parry,
                broken,
            } => {
                let kind = match (parry, broken) {
                    (true, _) => "parry",
                    (_, true) => "broken",
                    _ => "block",
                };
                json!({"kind": kind, "by": who(attacker)?, "who": who(defender)?, "at": p(pos),
                    "shield": shield})
            }
            Event::Clang { soldier, pos } => {
                json!({"kind": "clash", "by": who(soldier)?, "at": p(pos)})
            }
            Event::Kick {
                attacker,
                victim,
                pos,
            } => {
                json!({"kind": "kick", "by": who(attacker)?, "who": who(victim)?, "at": p(pos)})
            }
            Event::ShieldBroken { soldier, pos } => {
                json!({"kind": "shield", "who": who(soldier)?, "at": p(pos)})
            }
            Event::Dismounted { soldier, pos } => {
                json!({"kind": "horsedown", "who": who(soldier)?, "at": p(pos)})
            }
            Event::Death {
                victim,
                killer,
                pos,
            } => {
                json!({"kind": "death", "who": who(victim)?, "by": killer.and_then(who),
                    "at": p(pos)})
            }
            _ => return None,
        })
    }
}

fn at_front(yaw: f32) -> Vec3 {
    Quat::from_rotation_y(yaw) * Vec3::NEG_Z
}
