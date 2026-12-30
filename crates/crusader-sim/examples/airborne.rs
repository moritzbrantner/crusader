//! Looks for soldiers who hang in the air: fights whole battles and reports everybody who is off
//! the ground for long without falling, and where:
//! `cargo run --release -p crusader-sim --example airborne -- [key=value ..]`.
//!
//! - `maps=all` or names with commas between them, `seeds=3` battles a map, `first=100` their
//!   first seed, `minutes=5` of battle each, `army=48` a side, `threads=2` battles at once.
//! - `people=5` soldiers a side are driven by a script instead of a brain (0: bots only, and then
//!   everybody may stride). `script=mix` has every other one roam (forward at a sprint, a turn now
//!   and then, a jump now and then) and the rest seek (make for a wall, a house, a prop, steep
//!   ground, another soldier or the edge of the field, and push and jump at it for a while);
//!   `roam` and `seek` make all of them do the one. `tough=1` keeps the people from dying;
//!   `letgo=3` has a person who is off the ground for more than 3 s let go of his keys until he
//!   lands, to see whether that frees him.
//! - `trace=ID,ID from=TICK to=TICK` prints these soldiers' feet tick by tick (one map, one seed).
//! - `rows=40` episodes are listed at most.
//!
//! An episode is reported when a soldier has been off the ground for more than 1.5 s and his feet
//! kept within 0.5 m of height during the last second (he hangs), or for more than 4 s whatever
//! he does. A jump lasts about 0.53 s and is none. Ground is what the physics calls ground: a man
//! whom something else holds, and who stands on it by the battle's rule (`Motion::held`), is off
//! the ground here, and his seconds are counted apart as "standing held".

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use crusader_sim::battle::{Event, TICK};
use crusader_sim::maps::MapId;
use crusader_sim::maths::Exact;
use crusader_sim::physics::{RIDER_RADIUS, SOLDIER_HEIGHT, SOLDIER_RADIUS};
use crusader_sim::soldier::{Class, Controls, class_info, classes};
use crusader_sim::{Battle, BattleConfig, Team};
use glam::{Vec2, Vec3};

/// Ticks off the ground after which a soldier who does not fall hangs.
const HANG: u32 = 90;
/// Ticks of height looked back over, and the most his feet may move in them, metres.
const WINDOW: usize = 60;
const STILL: f32 = 0.5;
/// Ticks off the ground that are reported whatever he does.
const LONG: u32 = 240;
/// Faster on the level than this nobody rides or runs, m/s (a gallop is 9).
const FLUNG: f32 = 25.0;
/// The longest an airborne spell lasts, by seconds: under a quarter, a half and so on.
const SPELLS: [f32; 7] = [0.25, 0.5, 0.75, 1.0, 1.5, 4.0, f32::MAX];

#[derive(Clone)]
struct Setup {
    minutes: f32,
    army: usize,
    people: usize,
    script: String,
    tough: bool,
    /// Ticks off the ground after which a person lets go of his keys (0: never).
    letgo: u32,
    trace: Option<(Vec<usize>, u64, u64)>,
}

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

/// A box soldiers collide with: a solid block of the layout or a prop's collider, as
/// `Physics::new` builds them.
struct Solid {
    centre: Vec3,
    half: Vec3,
    yaw: f32,
    name: String,
    prop: bool,
}

impl Solid {
    /// How far feet are from its footprint on the level, and how far a man standing there is
    /// above or below it.
    fn apart(&self, feet: Vec3) -> (f32, f32) {
        let d = feet - self.centre;
        let (s, c) = self.yaw.sine_cosine();
        let (lx, lz) = (d.x * c - d.z * s, d.x * s + d.z * c);
        let level = Vec2::new(
            (lx.abs() - self.half.x).max(0.0),
            (lz.abs() - self.half.z).max(0.0),
        )
        .length();
        let (bottom, top) = (self.centre.y - self.half.y, self.centre.y + self.half.y);
        let up = (bottom - (feet.y + SOLDIER_HEIGHT))
            .max(feet.y - top)
            .max(0.0);
        (level, up)
    }

    fn top(&self) -> f32 {
        self.centre.y + self.half.y
    }
}

fn solids(b: &Battle) -> Vec<Solid> {
    let mut out: Vec<Solid> = b
        .layout
        .blocks
        .iter()
        .filter(|k| k.solid)
        .map(|k| Solid {
            centre: k.center,
            half: k.half,
            yaw: k.yaw,
            name: format!("{:?}", k.kind),
            prop: false,
        })
        .collect();
    for p in &b.layout.props {
        if let Some(r) = p.collision_radius() {
            use crusader_sim::layout::PropKind::{Boulder, Rock};
            let tall = if matches!(p.kind, Boulder | Rock) {
                r * 0.8
            } else {
                2.0
            };
            out.push(Solid {
                centre: p.pos + Vec3::Y * (tall * 0.6),
                half: Vec3::new(r * 0.8, tall, r * 0.8),
                yaw: p.yaw,
                name: format!("{:?}", p.kind),
                prop: true,
            });
        }
    }
    out
}

/// The ground's slope at (x, z) over `e` metres each way, degrees.
fn slope(b: &Battle, x: f32, z: f32, e: f32) -> f32 {
    let t = &b.terrain;
    let hx = (t.height(x + e, z) - t.height(x - e, z)) / (2.0 * e);
    let hz = (t.height(x, z + e) - t.height(x, z - e)) / (2.0 * e);
    (hx * hx + hz * hz).sqrt().arctangent().to_degrees()
}

/// The steepest ground under a man's width round (x, z), degrees.
fn steepest(b: &Battle, x: f32, z: f32) -> f32 {
    let mut most = slope(b, x, z, 0.05);
    for k in 0..8 {
        let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_4).sine_cosine();
        most = most.max(slope(b, x + c * 0.3, z + s * 0.3, 0.05));
    }
    most
}

/// What stands near a solid: its name, the level distance to its footprint and its top over the
/// feet.
type Near = Option<(String, f32, f32)>;

/// A soldier's surroundings at one tick.
#[derive(Clone)]
struct Shot {
    tick: u64,
    pos: Vec3,
    vel: Vec3,
    /// Feet over the terrain.
    over: f32,
    slope: f32,
    steepest: f32,
    /// Scenery straight below the feet: how far, and how steep, degrees.
    below: Option<(f32, f32)>,
    /// The upright faces of scenery round his foot, by rays from the middle of its round end:
    /// each face's normal and the gap it leaves to the capsule, metres.
    faces: Vec<(Vec3, f32)>,
    block: Near,
    prop: Near,
    /// Every solid he touches or nearly: its footprint within 0.6 m on the level and some of it
    /// at his height, the nearest first.
    around: Vec<(String, f32, f32)>,
    /// The nearest other living soldier: id, level distance, his feet over these, an enemy, a
    /// rider.
    other: Option<(u32, f32, f32, bool, bool)>,
    striding: bool,
    action: String,
    wish: Vec2,
    jump: bool,
}

fn shot(b: &Battle, all: &[Solid], i: usize, tick: u64) -> Shot {
    let s = b.soldiers.at(i);
    let (pos, vel) = (s.motion.pos, s.motion.vel);
    let nearest = |prop: bool| {
        all.iter()
            .filter(|k| k.prop == prop)
            .map(|k| (k, k.apart(pos)))
            .min_by(|a, b| {
                let d = |(level, up): (f32, f32)| level * level + up * up;
                d(a.1).total_cmp(&d(b.1))
            })
            .map(|(k, (level, _))| (k.name.clone(), level, k.top() - pos.y))
    };
    let other = b
        .soldiers
        .iter()
        .filter(|o| o.vitals.alive && o.role.id != s.role.id)
        .map(|o| {
            let d = o.motion.pos - pos;
            (
                o.role.id,
                Vec2::new(d.x, d.z).length(),
                d.y,
                o.role.team != s.role.team,
                o.saddle.mount.is_some(),
            )
        })
        .filter(|o| o.2.abs() < 2.5)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let below = b
        .physics
        .ray(pos + Vec3::Y * 0.9, Vec3::NEG_Y * 8.0)
        .map(|hit| {
            let lean = (1.0 - hit.normal.y * hit.normal.y).max(0.0).sqrt();
            (
                hit.fraction * 8.0 - 0.9,
                lean.angle(hit.normal.y).to_degrees(),
            )
        });
    let radius = if s.saddle.mount.is_some() {
        RIDER_RADIUS
    } else {
        SOLDIER_RADIUS
    };
    let middle = pos + Vec3::Y * radius;
    let mut faces: Vec<(Vec3, f32)> = Vec::new();
    for k in 0..48 {
        let (sine, cosine) = (k as f32 * std::f32::consts::TAU / 48.0).sine_cosine();
        let along = Vec3::new(cosine, 0.0, sine) * (radius + 0.5);
        if let Some(hit) = b.physics.ray(middle, along) {
            let gap = (middle - hit.point).dot(hit.normal) - radius;
            if gap < 0.1
                && hit.normal.y.abs() < 0.9
                && !faces.iter().any(|f| f.0.dot(hit.normal) > 0.999)
            {
                faces.push((hit.normal, gap));
            }
        }
    }
    let action = format!("{:?}", s.hands.action);
    let action = action
        .split([' ', '{', '('])
        .next()
        .unwrap_or_default()
        .to_string();
    Shot {
        tick,
        pos,
        vel,
        over: pos.y - b.terrain.height(pos.x, pos.z),
        slope: slope(b, pos.x, pos.z, 0.05),
        steepest: steepest(b, pos.x, pos.z),
        below,
        faces,
        block: nearest(false),
        prop: nearest(true),
        around: {
            let mut around: Vec<(String, f32, f32)> = all
                .iter()
                .map(|k| (k, k.apart(pos)))
                .filter(|(_, (level, up))| *level < 0.6 && *up < 0.3)
                .map(|(k, (level, _))| (k.name.clone(), level, k.top() - pos.y))
                .collect();
            around.sort_by(|a, b| a.1.total_cmp(&b.1));
            around
        },
        other,
        striding: b
            .physics
            .feet(s.role.id)
            .is_some_and(|feet| feet.distance(pos) > 1e-4),
        action,
        wish: s.controls.movement,
        jump: s.controls.jump,
    }
}

struct Episode {
    map: MapId,
    seed: u64,
    soldier: usize,
    person: bool,
    class: Class,
    mounted: bool,
    /// The first tick off the ground.
    left: u64,
    found: Shot,
    /// Ticks off the ground, and those of them hanging.
    ticks: u32,
    hung: u32,
    /// The feet's lowest and highest and their way on the level, since he left the ground.
    low: f32,
    high: f32,
    level: f32,
    /// The feet's moves in the ticks after he was found, millimetres.
    moves: Vec<Vec3>,
    /// Found on the edge of the field, where everybody is kept in.
    edge: bool,
    end: &'static str,
}

impl Episode {
    /// What stands where he hangs.
    fn stands(&self) -> String {
        let f = &self.found;
        let mut what = Vec::new();
        if self.edge {
            what.push("edge of the field".to_string());
        }
        let mut solids: Vec<String> = f
            .around
            .iter()
            .map(|(name, _, top)| {
                // Its top under his feet: he is on it, not at it.
                if *top < 0.3 {
                    format!("on {name}")
                } else {
                    name.clone()
                }
            })
            .collect();
        solids.sort();
        what.append(&mut solids);
        match f.other {
            Some((_, level, _, _, true)) if level < 1.05 => what.push("rider".into()),
            Some((_, level, _, _, false)) if level < 0.75 => what.push("soldier".into()),
            _ => {}
        }
        if what.is_empty() {
            // To ten degrees, so that the spots sum up.
            let tens = (f.steepest / 10.0).floor() * 10.0;
            what.push(format!("open ground of {tens:.0}° to {:.0}°", tens + 10.0));
        }
        what.join(" + ")
    }
}

#[derive(Default)]
struct Track {
    air: u32,
    hung: u32,
    heights: Vec<f32>,
    low: f32,
    high: f32,
    level: f32,
    last: Vec3,
    open: Option<usize>,
}

#[derive(Default)]
struct Sums {
    battles: u32,
    ticks: u64,
    /// Ticks of living soldiers: all, off the ground, hanging; bots then people.
    lived: [u64; 2],
    air: [u64; 2],
    hung: [u64; 2],
    /// Ticks of those off the ground who stand on what holds them, bots then people.
    held: [u64; 2],
    /// Airborne spells by how long they lasted, bots then people.
    spells: [[u32; 7]; 2],
    jumps: u32,
    /// Ticks with feet more than 0.3 m under the terrain, and of the living without a capsule.
    under: u64,
    bodiless: u64,
    /// Ticks of soldiers faster on the level than any horse, bots then people, those of them on
    /// the edge of the field, and the fastest of all, m/s.
    flung: [u64; 2],
    flung_edge: u64,
    fastest: f32,
    /// Spells of more than 5 s on end at such a speed: those that ended with him slowing down,
    /// with his death and with the battle; and the longest, ticks.
    stays: [u32; 3],
    longest_stay: u32,
    longest: u32,
    seconds: f64,
}

impl Sums {
    fn add(&mut self, o: &Sums) {
        self.battles += o.battles;
        self.ticks += o.ticks;
        for k in 0..2 {
            self.lived[k] += o.lived[k];
            self.air[k] += o.air[k];
            self.hung[k] += o.hung[k];
            self.held[k] += o.held[k];
            for (a, b) in self.spells[k].iter_mut().zip(o.spells[k]) {
                *a += b;
            }
        }
        self.jumps += o.jumps;
        self.under += o.under;
        self.bodiless += o.bodiless;
        self.flung[0] += o.flung[0];
        self.flung[1] += o.flung[1];
        self.flung_edge += o.flung_edge;
        self.fastest = self.fastest.max(o.fastest);
        for k in 0..3 {
            self.stays[k] += o.stays[k];
        }
        self.longest_stay = self.longest_stay.max(o.longest_stay);
        self.longest = self.longest.max(o.longest);
        self.seconds += o.seconds;
    }
}

struct Report {
    map: MapId,
    seed: u64,
    sums: Sums,
    episodes: Vec<Episode>,
}

enum Goal {
    Spot(Vec2, f32),
    Soldier(usize),
}

/// What a seeker makes for.
struct Sights {
    blocks: Vec<(Vec2, f32)>,
    props: Vec<(Vec2, f32)>,
    steep: Vec<Vec2>,
    half: f32,
}

impl Sights {
    fn new(b: &Battle, all: &[Solid]) -> Self {
        let of = |prop: bool| {
            all.iter()
                .filter(|k| k.prop == prop)
                .map(|k| {
                    let centre = Vec2::new(k.centre.x, k.centre.z);
                    (centre, k.half.x.min(k.half.z))
                })
                .collect()
        };
        let half = b.spec.play_half;
        let mut steep = Vec::new();
        let n = (2.0 * half / 1.5) as usize;
        for j in 0..n {
            for i in 0..n {
                let p = Vec2::new(i as f32, j as f32) * 1.5 - half;
                if slope(b, p.x, p.y, 0.3) > 42.0 && !b.terrain.underwater(p.x, p.y) {
                    steep.push(p);
                }
            }
        }
        Self {
            blocks: of(false),
            props: of(true),
            steep,
            half,
        }
    }
}

/// A person's soldier and the script that drives it.
struct Walker {
    soldier: usize,
    class: Class,
    seek: bool,
    dice: Dice,
    yaw: f32,
    goal: Option<Goal>,
    /// The tick he gives the goal up at, and the one he stops working at it (0: on his way).
    until: u64,
    work: u64,
    turn: u64,
    jump: u64,
    anchor: (Vec3, u64),
    /// Ticks he has been off the ground.
    air: u32,
}

impl Walker {
    fn pick(&mut self, b: &Battle, sights: &Sights, pos: Vec2) -> Goal {
        let roll = self.dice.unit();
        // Mostly one of the nearest, so he is not for ever on his way across the field.
        let one_of = |dice: &mut Dice, all: &[(Vec2, f32)]| {
            if all.is_empty() {
                return None;
            }
            if dice.chance(0.2) {
                return Some(all[dice.below(all.len())]);
            }
            let mut by: Vec<(f32, usize)> = all
                .iter()
                .enumerate()
                .map(|(k, a)| (a.0.distance(pos), k))
                .filter(|a| a.0 > 4.0)
                .collect();
            by.sort_by(|a, b| a.0.total_cmp(&b.0));
            by.truncate(12);
            (!by.is_empty()).then(|| all[by[dice.below(by.len())].1])
        };
        let spot = if roll < 0.35 {
            one_of(&mut self.dice, &sights.blocks)
        } else if roll < 0.6 {
            one_of(&mut self.dice, &sights.props)
        } else if roll < 0.75 {
            let steep: Vec<(Vec2, f32)> = sights.steep.iter().map(|p| (*p, 0.0)).collect();
            one_of(&mut self.dice, &steep)
        } else if roll < 0.9 {
            let living: Vec<usize> = (0..b.soldiers.len())
                .filter(|j| *j != self.soldier && b.soldiers.at(*j).vitals.alive)
                .collect();
            if !living.is_empty() {
                return Goal::Soldier(living[self.dice.below(living.len())]);
            }
            None
        } else {
            None
        };
        match spot {
            Some((at, radius)) => Goal::Spot(at, radius),
            // Out over the nearest edge of the field.
            None => {
                let out = sights.half + 6.0;
                let at = if pos.x.abs() > pos.y.abs() {
                    Vec2::new(out.copysign(pos.x), pos.y)
                } else {
                    Vec2::new(pos.x, out.copysign(pos.y))
                };
                Goal::Spot(at, 0.0)
            }
        }
    }

    fn drive(&mut self, b: &Battle, sights: &Sights, tick: u64, letgo: u32) -> Controls {
        let s = b.soldiers.at(self.soldier);
        let pos = s.motion.pos;
        let flat = Vec2::new(pos.x, pos.z);
        // Whether he got anywhere in the last two seconds.
        let mut held = false;
        if tick >= self.anchor.1 + 120 {
            held = pos.distance(self.anchor.0) < 0.5;
            self.anchor = (pos, tick);
        }
        let mut jump = false;
        if tick >= self.jump {
            jump = true;
            if tick > self.jump {
                self.jump = tick + 40 + self.dice.below(260) as u64;
            }
        }
        if !self.seek {
            if tick >= self.turn {
                self.yaw += self.dice.range(-0.5, 0.5);
                if self.dice.chance(0.1) {
                    self.yaw += self.dice.range(-2.5, 2.5);
                }
                self.turn = tick + 30 + self.dice.below(210) as u64;
            }
            // Against a wall he pushes on for a while before he turns away.
            if held && self.dice.chance(0.5) {
                self.yaw +=
                    self.dice.range(1.0, 2.6) * if self.dice.chance(0.5) { -1.0 } else { 1.0 };
            }
        } else {
            if self.work != 0 && tick >= self.work || tick >= self.until {
                self.goal = None;
            }
            if self.goal.is_none() {
                self.goal = Some(self.pick(b, sights, flat));
                self.until = tick + 45 * 60;
                self.work = 0;
            }
            let (at, radius) = match self.goal {
                Some(Goal::Spot(at, radius)) => (at, radius),
                Some(Goal::Soldier(j)) => {
                    let o = b.soldiers.at(j);
                    if !o.vitals.alive {
                        self.until = tick;
                    }
                    (Vec2::new(o.motion.pos.x, o.motion.pos.z), 0.0)
                }
                None => (flat, 0.0),
            };
            let to = at - flat;
            self.yaw = (-to.x).angle(-to.y);
            if self.work == 0 {
                if to.length() < radius + 2.0 || held {
                    self.work = tick + 8 * 60;
                }
            } else {
                // At it: pushing from side to side, and jumping as often as he lands.
                let sway = ((tick % 120) as f32 / 60.0 - 1.0).abs() * 2.0 - 1.0;
                self.yaw += sway * 0.7;
                jump = tick % 36 < 2;
            }
        }
        self.air = if s.motion.grounded && s.motion.held == 0 {
            0
        } else {
            self.air + 1
        };
        if letgo > 0 && self.air > letgo {
            // Off the ground for too long: he lets go of everything until he lands.
            return Controls {
                yaw: self.yaw,
                ..Controls::default()
            };
        }
        // A horse is turned by its reins, not by where its rider looks.
        let rein = s.saddle.mount.map_or(0.0, |horse| {
            let off = self.yaw - horse.heading;
            let off = off - std::f32::consts::TAU * (off / std::f32::consts::TAU).round();
            (-off * 2.0).clamp(-1.0, 1.0)
        });
        Controls {
            movement: Vec2::new(rein, 1.0),
            sprint: true,
            jump,
            yaw: self.yaw,
            ..Controls::default()
        }
    }
}

fn fight(map: MapId, seed: u64, setup: &Setup) -> Report {
    let begun = Instant::now();
    let mut b = Battle::new(BattleConfig {
        map,
        army_size: setup.army,
        seed,
        ..BattleConfig::default()
    });
    b.autopilot = true;
    // The first soldier fights as one of the bots, unless a person claims him below.
    b.soldiers.at_mut(b.player).role.is_player = false;
    let mut walkers = Vec::new();
    for k in 0..setup.people {
        for team in [Team::Crusaders, Team::Saracens] {
            let Some(soldier) = b.claim_human(team) else {
                continue;
            };
            let all = classes(team);
            let nth = walkers.len();
            walkers.push(Walker {
                soldier,
                class: all[k % all.len()],
                seek: match setup.script.as_str() {
                    "roam" => false,
                    "seek" => true,
                    _ => k % 2 == 1,
                },
                dice: Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (nth as u64 + 1) << 32 | 1),
                yaw: 0.0,
                goal: None,
                until: 0,
                work: 0,
                turn: 0,
                jump: 0,
                anchor: (Vec3::ZERO, 0),
                air: 0,
            });
        }
    }
    if !b.player().seat.human {
        let class = b.player_class;
        b.spawn_player(class, b.points.len());
    }
    let all = solids(&b);
    let sights = Sights::new(&b, &all);
    let n = b.soldiers.len();
    let mut tracks: Vec<Track> = (0..n).map(|_| Track::default()).collect();
    // How long each has been faster than anybody rides, without a break, ticks.
    let mut stays = vec![0u32; n];
    const STAY: u32 = 5 * 60;
    let mut episodes: Vec<Episode> = Vec::new();
    let mut sums = Sums {
        battles: 1,
        ..Sums::default()
    };
    let total = (setup.minutes * 60.0 / TICK) as u64;
    for tick in 1..=total {
        for w in &mut walkers {
            let s = b.soldiers.at(w.soldier);
            if !s.vitals.alive {
                if s.vitals.respawn_at <= b.time {
                    let options = b.spawn_options(s.role.team);
                    let choice = options[w.dice.below(options.len())].0;
                    if b.spawn_as(w.soldier, w.class, choice) {
                        w.yaw = b.soldiers.at(w.soldier).motion.yaw;
                        w.goal = None;
                        w.until = 0;
                    }
                }
                continue;
            }
            let controls = w.drive(&b, &sights, tick, setup.letgo);
            b.soldiers.at_mut(w.soldier).seat.controls = controls;
        }
        b.tick();
        sums.ticks += 1;
        for e in b.events.drain(..) {
            if matches!(e, Event::Jump { .. }) {
                sums.jumps += 1;
            }
        }
        if setup.tough {
            for w in &walkers {
                let mut s = b.soldiers.at_mut(w.soldier);
                if s.vitals.alive {
                    s.vitals.health = class_info(s.role.class).health;
                }
            }
        }
        for (i, t) in tracks.iter_mut().enumerate() {
            let s = b.soldiers.at(i);
            let (alive, pos) = (s.vitals.alive, s.motion.pos);
            // He stands on what holds him: that is no ground.
            let stands = s.motion.grounded && s.motion.held > 0;
            let (grounded, person) = (s.motion.grounded && !stands, s.seat.human);
            let who = usize::from(person);
            if let Some((ids, from, to)) = &setup.trace
                && ids.contains(&i)
                && (*from..=*to).contains(&tick)
            {
                let behind = b
                    .physics
                    .feet(s.role.id)
                    .map_or(0.0, |feet| feet.distance(pos));
                println!(
                    "{tick} #{i} {} {} pos {:.3} {:.3} {:.3} vel {:.2} {:.2} {:.2} over {:.3} yaw {:.2} wish {:.1} {:.1}{}{} {}{}",
                    if alive { "alive" } else { "dead" },
                    if grounded {
                        "ground"
                    } else if stands {
                        "held"
                    } else {
                        "air"
                    },
                    pos.x,
                    pos.y,
                    pos.z,
                    s.motion.vel.x,
                    s.motion.vel.y,
                    s.motion.vel.z,
                    pos.y - b.terrain.height(pos.x, pos.z),
                    s.motion.yaw,
                    s.controls.movement.x,
                    s.controls.movement.y,
                    if s.controls.jump { " jump" } else { "" },
                    if s.saddle.mount.is_some() {
                        " riding"
                    } else {
                        ""
                    },
                    format!("{:?}", s.hands.action)
                        .split([' ', '{', '('])
                        .next()
                        .unwrap_or_default(),
                    if behind > 1e-4 {
                        format!(" capsule {behind:.3} m off")
                    } else {
                        String::new()
                    },
                );
            }
            if alive && Vec2::new(s.motion.vel.x, s.motion.vel.z).length() > FLUNG {
                stays[i] += 1;
            } else {
                if stays[i] > STAY {
                    sums.stays[usize::from(!alive)] += 1;
                }
                sums.longest_stay = sums.longest_stay.max(stays[i]);
                stays[i] = 0;
            }
            if alive {
                sums.lived[who] += 1;
                let speed = Vec2::new(s.motion.vel.x, s.motion.vel.z).length();
                sums.fastest = sums.fastest.max(speed);
                if speed > FLUNG {
                    sums.flung[who] += 1;
                    if pos.x.abs().max(pos.z.abs()) > b.spec.play_half - 0.05 {
                        sums.flung_edge += 1;
                    }
                }
                if pos.y < b.terrain.height(pos.x, pos.z) - 0.3 {
                    sums.under += 1;
                }
                if !b.physics.has_soldier(s.role.id) {
                    sums.bodiless += 1;
                }
            }
            if !alive || grounded {
                if t.air > 0 {
                    let seconds = t.air as f32 * TICK;
                    let bin = SPELLS.iter().position(|most| seconds < *most).unwrap_or(6);
                    sums.spells[who][bin] += 1;
                    sums.longest = sums.longest.max(t.air);
                    if let Some(k) = t.open {
                        episodes[k].end = if alive { "landed" } else { "died" };
                    }
                }
                *t = Track::default();
                continue;
            }
            if t.air == 0 {
                (t.low, t.high, t.last) = (pos.y, pos.y, pos);
            }
            t.air += 1;
            sums.air[who] += 1;
            sums.held[who] += u64::from(stands);
            t.low = t.low.min(pos.y);
            t.high = t.high.max(pos.y);
            t.level += Vec2::new(pos.x - t.last.x, pos.z - t.last.z).length();
            let moved = pos - t.last;
            t.last = pos;
            t.heights.push(pos.y);
            let recent = &t.heights[t.heights.len().saturating_sub(WINDOW)..];
            let span = recent.iter().fold(f32::MIN, |a, y| a.max(*y))
                - recent.iter().fold(f32::MAX, |a, y| a.min(*y));
            let hangs = t.air > HANG && span < STILL;
            if hangs {
                t.hung += 1;
                sums.hung[who] += 1;
            }
            if t.open.is_none() && (hangs || t.air > LONG) {
                t.open = Some(episodes.len());
                episodes.push(Episode {
                    map,
                    seed,
                    soldier: i,
                    person,
                    class: s.role.class,
                    mounted: s.saddle.mount.is_some(),
                    left: tick + 1 - u64::from(t.air),
                    found: shot(&b, &all, i, tick),
                    ticks: 0,
                    hung: 0,
                    low: 0.0,
                    high: 0.0,
                    level: 0.0,
                    moves: Vec::new(),
                    edge: pos.x.abs().max(pos.z.abs()) > b.spec.play_half - 0.05,
                    end: "still in the air at the end",
                });
            } else if let Some(k) = t.open
                && episodes[k].moves.len() < 6
            {
                episodes[k].moves.push(moved * 1000.0);
            }
            if let Some(k) = t.open {
                let e = &mut episodes[k];
                (e.ticks, e.hung) = (t.air, t.hung);
                (e.low, e.high, e.level) = (t.low, t.high, t.level);
            }
        }
        if b.winner.is_some() {
            break;
        }
    }
    for t in &tracks {
        sums.longest = sums.longest.max(t.air);
    }
    for stay in &stays {
        if *stay > STAY {
            sums.stays[2] += 1;
        }
        sums.longest_stay = sums.longest_stay.max(*stay);
    }
    sums.seconds = begun.elapsed().as_secs_f64();
    Report {
        map,
        seed,
        sums,
        episodes,
    }
}

fn near(what: &Near) -> String {
    match what {
        Some((name, level, top)) => format!("{name} {level:.2} m, top {top:+.2}"),
        None => "none".into(),
    }
}

fn row(e: &Episode) {
    let f = &e.found;
    let s = TICK;
    println!(
        "{:<10} {:>4} {:>6} #{:<3} {:<6} {:<11} {:<4} {:>6.2}s hung {:>6.2}s  {}",
        format!("{:?}", e.map),
        e.seed,
        f.tick,
        e.soldier,
        if e.person { "person" } else { "bot" },
        format!("{:?}", e.class),
        if e.mounted { "ride" } else { "foot" },
        e.ticks as f32 * s,
        e.hung as f32 * s,
        e.end,
    );
    println!(
        "    at {:.2} {:.2} {:.2}  vel {:.2} {:.2} {:.2}  feet {:+.2} over terrain of {:.0}° ({:.0}° at most)  below {}",
        f.pos.x,
        f.pos.y,
        f.pos.z,
        f.vel.x,
        f.vel.y,
        f.vel.z,
        f.over,
        f.slope,
        f.steepest,
        f.below.map_or("nothing".into(), |(d, steep)| format!(
            "{d:+.2} m, {steep:.0}°"
        )),
    );
    if !f.faces.is_empty() {
        let faces: Vec<String> = f
            .faces
            .iter()
            .map(|(n, gap)| {
                format!(
                    "normal ({:.3} {:+.1e} {:.3}) {:+.1} mm",
                    n.x,
                    n.y,
                    n.z,
                    gap * 1000.0
                )
            })
            .collect();
        println!(
            "    upright faces at his foot and the gap to each: {}",
            faces.join("; ")
        );
    }
    println!(
        "    touching: {}  nearest block: {}  prop: {}  soldier: {}",
        if f.around.is_empty() {
            "nothing".to_string()
        } else {
            f.around
                .iter()
                .map(|(name, level, top)| format!("{name} {level:.2} m top {top:+.2}"))
                .collect::<Vec<_>>()
                .join(", ")
        },
        near(&f.block),
        near(&f.prop),
        f.other
            .map_or("none".into(), |(id, level, up, foe, rider)| format!(
                "#{id} {level:.2} m, feet {up:+.2}, {}{}",
                if foe { "foe" } else { "friend" },
                if rider { ", rider" } else { "" }
            )),
    );
    let moves: Vec<String> = e
        .moves
        .iter()
        .map(|m| format!("({:.0} {:.0} {:.0})", m.x, m.y, m.z))
        .collect();
    println!(
        "    off the ground since tick {}, feet between {:.2} and {:.2}, {:.2} m on the level; {}{}, wish {:.1} {:.1}{}; then mm a tick: {}",
        e.left,
        e.low,
        e.high,
        e.level,
        if f.striding { "striding, " } else { "" },
        f.action,
        f.wish.x,
        f.wish.y,
        if f.jump { " jump" } else { "" },
        moves.join(" "),
    );
}

fn totals(name: &str, s: &Sums, episodes: &[&Episode]) {
    let seconds = |ticks: u64| ticks as f64 * f64::from(TICK);
    let hanging = episodes.iter().filter(|e| e.hung > 0).count();
    println!(
        "{name:<10} {:>2} battles {:>5.1} min | soldier-s bots {:>8.0} people {:>7.0} | in the air {:>7.1} {:>7.1} | standing held {:>6.1} {:>6.1} | hanging {:>7.1} {:>7.1} | episodes {:>3} hanging, {:>3} only long | longest {:>6.2} s | jumps {:>5} | under terrain {:>5.1} s | no capsule {} | over {FLUNG} m/s {:>6.1} {:>6.1}, {:>6.1} of it on the edge, fastest {:>6.0} m/s | spells of over 5 s at that speed: {} slowed down, {} died, {} lasted to the end, longest {:.0} s | {:.0} s to run",
        s.battles,
        seconds(s.ticks) / 60.0,
        seconds(s.lived[0]),
        seconds(s.lived[1]),
        seconds(s.air[0]),
        seconds(s.air[1]),
        seconds(s.held[0]),
        seconds(s.held[1]),
        seconds(s.hung[0]),
        seconds(s.hung[1]),
        hanging,
        episodes.len() - hanging,
        s.longest as f32 * TICK,
        s.jumps,
        seconds(s.under),
        s.bodiless,
        seconds(s.flung[0]),
        seconds(s.flung[1]),
        seconds(s.flung_edge),
        s.fastest,
        s.stays[0],
        s.stays[1],
        s.stays[2],
        s.longest_stay as f32 * TICK,
        s.seconds,
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |key: &str| {
        args.iter()
            .find_map(|a| a.strip_prefix(key)?.strip_prefix('='))
    };
    let number = |key: &str, or: f32| value(key).and_then(|v| v.parse().ok()).unwrap_or(or);
    let maps: Vec<MapId> = match value("maps") {
        None | Some("all") => MapId::ALL.to_vec(),
        Some(names) => names.split(',').filter_map(MapId::named).collect(),
    };
    let (seeds, first) = (number("seeds", 3.0) as usize, number("first", 100.0) as u64);
    let threads = number("threads", 2.0) as usize;
    let rows = number("rows", 40.0) as usize;
    let setup = Setup {
        minutes: number("minutes", 5.0),
        army: number("army", 48.0) as usize,
        people: number("people", 5.0) as usize,
        script: value("script").unwrap_or("mix").to_string(),
        tough: number("tough", 0.0) > 0.0,
        letgo: (number("letgo", 0.0) / TICK) as u32,
        trace: value("trace").map(|ids| {
            (
                ids.split(',').filter_map(|id| id.parse().ok()).collect(),
                number("from", 0.0) as u64,
                number("to", f32::MAX) as u64,
            )
        }),
    };
    println!(
        "{} maps, {seeds} seeds from {first}, {} min, {} a side, {} people a side ({}{}{})",
        maps.len(),
        setup.minutes,
        setup.army,
        setup.people,
        setup.script,
        if setup.tough { ", tough" } else { "" },
        if setup.letgo > 0 { ", letting go" } else { "" },
    );
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            let (send, next, maps, setup) = (send.clone(), &next, &maps, &setup);
            scope.spawn(move || {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    if k >= seeds * maps.len() {
                        break;
                    }
                    let (map, seed) = (maps[k % maps.len()], first + (k / maps.len()) as u64);
                    let report = fight(map, seed, setup);
                    eprintln!(
                        "{map:?} {seed}: {} episodes, {:.0} s",
                        report.episodes.len(),
                        report.sums.seconds
                    );
                    send.send(report).unwrap();
                }
            });
        }
    });
    drop(send);
    let mut all: Vec<Report> = receive.iter().collect();
    all.sort_by_key(|r| (maps.iter().position(|m| *m == r.map), r.seed));
    let mut episodes: Vec<&Episode> = all.iter().flat_map(|r| &r.episodes).collect();
    episodes.sort_by_key(|e| (std::cmp::Reverse(e.hung), std::cmp::Reverse(e.ticks)));

    println!(
        "\nEpisodes, the longest hanging first ({} in all):",
        episodes.len()
    );
    println!("map        seed   tick  id  who    class       how   in air  hanging       ended");
    for e in episodes.iter().take(rows) {
        row(e);
    }

    println!("\nTotals (seconds; bots then people):");
    let mut whole = Sums::default();
    for map in &maps {
        let mut sums = Sums::default();
        for r in all.iter().filter(|r| r.map == *map) {
            sums.add(&r.sums);
        }
        let of: Vec<&Episode> = episodes.iter().copied().filter(|e| e.map == *map).collect();
        totals(&format!("{map:?}"), &sums, &of);
        whole.add(&sums);
    }
    totals("all", &whole, &episodes);
    println!("\nAirborne spells by length (under 0.25, 0.5, 0.75, 1, 1.5, 4 s, longer):");
    println!("  bots   {:?}", whole.spells[0]);
    println!("  people {:?}", whole.spells[1]);

    // The spots, to the metre.
    let mut spots: BTreeMap<(String, i32, i32), Vec<&Episode>> = BTreeMap::new();
    for e in &episodes {
        let p = e.found.pos;
        let key = (
            format!("{:?}", e.map),
            p.x.round() as i32,
            p.z.round() as i32,
        );
        spots.entry(key).or_default().push(e);
    }
    let mut spots: Vec<_> = spots.into_iter().collect();
    spots.sort_by_key(|(_, of)| std::cmp::Reverse(of.iter().map(|e| e.hung).sum::<u32>()));
    println!("\nSpots, to the metre ({}):", spots.len());
    for ((map, x, z), of) in spots.iter().take(rows) {
        let mut seeds: Vec<u64> = of.iter().map(|e| e.seed).collect();
        seeds.sort_unstable();
        seeds.dedup();
        let mut what: BTreeMap<String, u32> = BTreeMap::new();
        for e in of {
            *what.entry(e.stands()).or_default() += 1;
        }
        let what: Vec<String> = what.iter().map(|(w, n)| format!("{n}× {w}")).collect();
        println!(
            "{map:<10} x {x:>5} z {z:>5} | {:>2} episodes, {:>7.1} s hanging, {:>7.1} s in the air | seeds {seeds:?} | people {} bots {} | {}",
            of.len(),
            of.iter().map(|e| e.hung).sum::<u32>() as f32 * TICK,
            of.iter().map(|e| e.ticks).sum::<u32>() as f32 * TICK,
            of.iter().filter(|e| e.person).count(),
            of.iter().filter(|e| !e.person).count(),
            what.join(", "),
        );
    }
    // What stands at the spots, over all of them.
    let mut kinds: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for e in &episodes {
        let k = kinds.entry(e.stands()).or_default();
        k.0 += 1;
        k.1 += e.hung;
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by_key(|(_, k)| std::cmp::Reverse(k.1));
    println!("\nWhat stands there:");
    for (what, (n, hung)) in kinds.iter().take(rows) {
        println!(
            "  {n:>3} episodes, {:>7.1} s hanging: {what}",
            *hung as f32 * TICK
        );
    }
}
