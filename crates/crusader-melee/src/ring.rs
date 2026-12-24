//! The fight between fighters: whom each one faces, whose blade meets what, and what it does.

use crate::archery::Arrow;
use crate::arms::Grip;
use crate::fighter::LIES;
use crate::{
    Act, Controls, Cut, Event, Fighter, Horse, Mode, STAMINA, TICK, Tuning, Zone, mind, nearest,
    wrap,
};
use glam::{Quat, Vec2, Vec3};

const SUBSTEPS: usize = 4;

enum Contact {
    Shield {
        who: usize,
        at: Vec3,
        s: f32,
    },
    Blade {
        who: usize,
        at: Vec3,
        s: f32,
    },
    Flesh {
        who: usize,
        at: Vec3,
        s: f32,
        zone: Zone,
    },
}

/// A blow aimed at someone.
#[derive(Clone, Copy, Debug)]
pub struct Threat {
    pub who: usize,
    /// Where it comes from in the defender's view; the middle for a thrust.
    pub side: Vec2,
    /// Whether it is already on its way.
    pub loose: bool,
}

pub struct Ring {
    pub fighters: Vec<Fighter>,
    pub tuning: Tuning,
    pub events: Vec<Event>,
    pub time: f32,
    /// Seconds after which the fallen stand up again at their place; none leaves them.
    pub revive: Option<f32>,
    /// Half the ring's width, metres.
    pub half: f32,
    pub arrows: Vec<Arrow>,
    seed: u32,
    ticks: usize,
}

impl Ring {
    pub fn new(fighters: Vec<Fighter>, tuning: Tuning) -> Self {
        let mut r = Self {
            fighters,
            tuning,
            events: vec![],
            time: 0.0,
            revive: Some(2.2),
            half: 9.0,
            arrows: vec![],
            seed: 0x2545_F491,
            ticks: 0,
        };
        for f in &mut r.fighters {
            f.pose(TICK);
        }
        r
    }

    /// The foe `i` is fighting, or the nearest there is.
    pub fn foe(&self, i: usize) -> Option<usize> {
        let me = &self.fighters[i];
        let hostile = |j: usize| self.fighters[j].team != me.team && self.fighters[j].alive();
        me.target.filter(|&j| hostile(j)).or_else(|| {
            (0..self.fighters.len())
                .filter(|&j| hostile(j))
                .min_by(|&a, &b| {
                    let d = |k: usize| self.fighters[k].pos.distance_squared(me.pos);
                    d(a).total_cmp(&d(b))
                })
        })
    }

    /// Everyone chooses whom to fight: someone near, not already beset by others, and whoever
    /// is striking at him before anyone else. A player's foe is the one he looks at.
    fn pick_foes(&mut self) {
        let n = self.fighters.len();
        let mut beset = vec![0.0f32; n];
        for f in self.fighters.iter().filter(|f| f.alive() && !f.bow_out) {
            if let Some(j) = f.target {
                beset[j] += 1.0;
            }
        }
        for i in 0..n {
            let me = &self.fighters[i];
            let gone = me.target.is_none_or(|j| !self.fighters[j].alive());
            if !me.alive() || n > 12 && !(i + self.ticks).is_multiple_of(8) && !gone {
                continue;
            }
            let archer = me.bow_out;
            let ahead = me.steed().map(Horse::forward);
            let player = me.mind.mode == Mode::Player;
            let striking = self.threat(i).filter(|t| t.loose).map(|t| t.who);
            let score = |j: usize| {
                let to = self.fighters[j].pos - me.pos;
                let turn = wrap((-to.x).atan2(-to.z) - me.yaw).abs();
                if player {
                    return to.length() + 1.6 * turn - 0.3 * f32::from(me.target == Some(j));
                }
                let mine = f32::from(me.target == Some(j));
                let foe = &self.fighters[j];
                if let (Some(ahead), false) = (ahead, archer) {
                    // Someone in front, best an archer or one in the open, never onto spears.
                    let far = to.length();
                    let off = 1.0 - ahead.dot(to) / far.max(0.1);
                    let spear = foe.kit.grip == Grip::Pole
                        && !foe.rides()
                        && foe.forward().dot(to) < -0.3 * far;
                    return far + 9.0 * off + 5.0 * (beset[j] - mine) - 6.0 * mine
                        + 14.0 * f32::from(spear)
                        - 5.0 * f32::from(foe.bow_out && !foe.rides())
                        - 8.0 * f32::from(foe.rides());
                }
                // Afoot nobody chases a horse.
                let gallops = foe.rides() && ahead.is_none() && to.length() > 4.0;
                if archer {
                    // Someone not yet hand to hand with a friend, near, and in the open.
                    let busy = beset[j].min(2.0) * 9.0;
                    let big = 5.0 * f32::from(foe.rides());
                    return to.length() - 2.0 * mine + busy - big;
                }
                to.length() * if gallops { 1.8 } else { 1.0 } + 0.35 * turn + 1.3 * (beset[j] - mine)
                    - 1.1 * mine
                    - 2.5 * f32::from(striking == Some(j))
                    // Archers left to themselves are worth running down.
                    - 5.0 * f32::from(self.fighters[j].bow_out && beset[j] - mine < 1.0)
            };
            // In the middle of a blow there is no choosing.
            let bound = matches!(me.act, Act::Cut(_) | Act::Wind { .. } | Act::Couch { .. })
                && me.target.is_some_and(|j| self.fighters[j].alive());
            if bound {
                continue;
            }
            let best = (0..n)
                .filter(|&j| self.fighters[j].team != me.team && self.fighters[j].alive())
                .min_by(|&a, &b| score(a).total_cmp(&score(b)));
            let old = self.fighters[i].target;
            if best != old {
                if let Some(j) = old {
                    beset[j] -= 1.0;
                }
                if let Some(j) = best {
                    beset[j] += 1.0;
                }
                self.fighters[i].target = best;
            }
        }
    }

    /// How many others stand closer to `i`'s foe with the same mind.
    pub fn queue(&self, i: usize) -> usize {
        let me = &self.fighters[i];
        let Some(j) = me.target else { return 0 };
        let at = self.fighters[j].pos;
        let near = at.distance(me.pos);
        self.fighters
            .iter()
            .enumerate()
            .filter(|(k, f)| {
                *k != i
                    && f.alive()
                    && f.target == Some(j)
                    && f.mind.mode != Mode::Player
                    && !f.bow_out
                    && f.pos.distance(at) + 0.01 * *k as f32 <= near + 0.01 * i as f32
            })
            .count()
    }

    /// The only side left standing.
    pub fn winner(&self) -> Option<usize> {
        let mut alive = self.fighters.iter().filter(|f| f.alive());
        let team = alive.next()?.team;
        alive.all(|f| f.team == team).then_some(team)
    }

    /// How far a player's view should turn this tick to keep facing the foe while the mouse is
    /// on the weapon: (yaw, pitch).
    pub fn facing_help(&self, i: usize, dt: f32) -> (f32, f32) {
        let me = &self.fighters[i];
        let Some(foe) = self.foe(i).map(|j| &self.fighters[j]) else {
            return (0.0, 0.0);
        };
        let to = foe.body.joints.chest - (me.base() + Vec3::Y * 1.38);
        let flat = Vec2::new(to.x, to.z).length();
        if !me.busy() || flat > 5.0 {
            return (0.0, 0.0);
        }
        let yaw = wrap((-to.x).atan2(-to.z) - me.yaw);
        if yaw.abs() > 1.7 {
            return (0.0, 0.0);
        }
        let pitch = (to.y / flat.max(0.5)).atan() - me.pitch;
        let k = (1.0 - (-14.0 * self.tuning.face_assist * dt).exp()) * self.tuning.face_assist;
        (yaw * k, pitch * k * 0.5)
    }

    /// Advances by [`TICK`]. Fighters with a mind of their own overwrite their controls.
    pub fn tick(&mut self) {
        let dt = TICK;
        self.time += dt;
        self.ticks += 1;
        self.pick_foes();
        for i in 0..self.fighters.len() {
            if let Some(c) = mind::think(self, i, dt) {
                self.fighters[i].controls = c;
            }
        }
        if self.tuning.guard_assist > 0.0 {
            for i in 0..self.fighters.len() {
                self.help_guard(i, dt);
            }
        }
        let tune = self.tuning.clone();
        let half = self.half;
        for i in 0..self.fighters.len() {
            self.fighters[i].levelled = self.fighters[i].braced() && self.charged(i).is_some();
            let foe = self.foe(i).map(|j| self.fighters[j].pos);
            let f = &mut self.fighters[i];
            if !f.alive() {
                f.controls = Controls {
                    yaw: f.yaw,
                    ..Controls::default()
                };
            }
            f.yaw = f.turn_in_saddle(f.controls.yaw);
            f.pitch = f.controls.pitch.clamp(-1.2, 1.2);
            let was_cut = matches!(f.act, Act::Cut(_));
            f.wield(i, &tune, dt, &mut self.events);
            if !was_cut
                && matches!(f.act, Act::Cut(_))
                && let Some(foe) = foe
                && !f.rides()
            {
                // Step into a foe just out of reach.
                let gap = (foe - f.pos).length() - (f.reach() - 0.25);
                if gap > -0.3 && gap < 1.3 && f.controls.movement.y > -0.1 {
                    f.vel += (foe - f.pos).normalize_or_zero()
                        * (1.2 + gap).clamp(0.0, 2.4)
                        * tune.lunge;
                }
            }
            if let Some((from, vel, bow, spread)) = f.loosed() {
                let team = f.team;
                self.loose(i, team, from, vel, bow, spread);
            }
            self.fighters[i].walk(&tune, half, dt);
        }
        self.part();
        for f in &mut self.fighters {
            f.pose(dt);
            f.place();
        }
        for i in 0..self.fighters.len() {
            self.kick(i);
            self.strike(i, dt);
            self.tilt_at(i, dt);
        }
        self.run_down();
        self.fly(dt);
        if let Some(wait) = self.revive {
            for f in &mut self.fighters {
                if matches!(f.act, Act::Dead { t, .. } if t > wait) {
                    let mind = f.mind.clone();
                    let (kit, rode) = (f.kit, f.horse.is_some());
                    *f = Fighter::new(kit, f.team, f.home, f.yaw, mind);
                    if rode {
                        *f = f.clone().mounted();
                    }
                    f.pose(dt);
                }
            }
        }
    }

    /// Kills the horse under a man, for trying how he falls.
    pub fn kill_horse(&mut self, i: usize, by: usize, at: Vec3, push: Vec3) {
        self.wound(by, i, at, push, 1e3, Zone::Horse, true, false);
    }

    /// Strikes a man dead, for trying how he falls.
    pub fn slay(&mut self, i: usize, at: Vec3, push: Vec3) {
        let f = &mut self.fighters[i];
        f.health = 0.0;
        f.body.struck(at, push);
        let fall = push.normalize_or(Vec3::X);
        f.act = Act::Dead { t: 0.0, fall };
        f.unhorse();
    }

    /// Bodies keep out of each other.
    fn part(&mut self) {
        for i in 0..self.fighters.len() {
            for j in 0..i {
                let lies =
                    |f: &Fighter| !f.alive() || matches!(f.act, Act::Thrown { t } if t < LIES);
                if lies(&self.fighters[i]) || lies(&self.fighters[j]) {
                    continue;
                }
                let d = self.fighters[i].pos - self.fighters[j].pos;
                if d.length_squared() < 9.0 {
                    self.shove(i, j);
                }
            }
        }
    }

    /// Turns a guard toward the blow coming at it, as much as the tuning helps.
    fn help_guard(&mut self, i: usize, dt: f32) {
        if !matches!(self.fighters[i].act, Act::Guard { .. }) {
            return;
        }
        if let Some(Threat { side, .. }) = self.threat(i) {
            let f = &mut self.fighters[i];
            let k = 1.0 - (-14.0 * self.tuning.guard_assist * dt).exp();
            f.dial = f.dial.lerp(side, k).clamp_length_max(1.0);
        }
    }

    /// The blow winding up or coming at `i` that is nearest to landing.
    pub fn threat(&self, i: usize) -> Option<Threat> {
        let me = &self.fighters[i];
        let mut best: Option<(f32, Threat)> = None;
        for (who, f) in self.fighters.iter().enumerate() {
            if let (Act::Couch { .. }, Some(h)) = (f.act, f.steed()) {
                // A lance coming: over the shield's middle, and sooner than it looks.
                let to = me.pos - f.pos;
                let d = to.length();
                let eta = (d - f.kit.blade) / h.speed.max(1.0);
                if f.team != me.team
                    && eta < 1.1
                    && f.arms[1].distance(f.arms[0]) > 0.0
                    && (f.arms[1] - f.arms[0]).normalize().dot(to) > 0.93 * d
                {
                    let loose = eta < 0.35;
                    let near = d - if loose { 4.0 } else { 0.0 };
                    if best.is_none_or(|b| near < b.0) {
                        let side = Vec2::ZERO;
                        best = Some((near, Threat { who, side, loose }));
                    }
                }
                continue;
            }
            let loose = match f.act {
                Act::Cut(c) if c.thrust || c.swept < c.front + 0.35 => true,
                Act::Wind { .. } => false,
                _ => continue,
            };
            let to = me.pos - f.pos;
            let d = to.length();
            if f.team == me.team || d > f.reach() + 1.4 || f.forward().dot(to) < 0.5 * d {
                continue;
            }
            let thrust = matches!(
                f.act,
                Act::Wind { thrust: true, .. } | Act::Cut(Cut { thrust: true, .. })
            );
            let side = if thrust {
                Vec2::ZERO
            } else {
                // Where the point is now, seen from the defender's chest.
                let at = f.arms[1].lerp(f.arms[0], 0.35) - (me.base() + Vec3::Y * 1.3);
                let local = me.turn().inverse() * at;
                let seen = Vec2::new(local.x, local.y).normalize_or_zero();
                let mirrored = Vec2::new(-f.side.x, f.side.y);
                if loose {
                    seen.lerp(mirrored, 0.35)
                } else {
                    mirrored
                }
            };
            // One on its way counts before one still held back.
            let near = d - if loose { 2.0 } else { 0.0 };
            if best.is_none_or(|b| near < b.0) {
                best = Some((near, Threat { who, side, loose }));
            }
        }
        best.map(|b| b.1)
    }

    pub(crate) fn kick(&mut self, i: usize) {
        let Act::Kick { t, done: false } = self.fighters[i].act else {
            return;
        };
        if t < 0.2 {
            return;
        }
        self.fighters[i].act = Act::Kick { t, done: true };
        let (pos, fwd, team) = {
            let f = &self.fighters[i];
            (f.pos, f.forward(), f.team)
        };
        let hit = (0..self.fighters.len()).find(|&j| {
            let v = &self.fighters[j];
            let d = v.pos - pos;
            v.team != team && v.alive() && d.length() < 1.35 && fwd.dot(d.normalize_or_zero()) > 0.7
        });
        if let Some(j) = hit {
            let v = &mut self.fighters[j];
            let guarding = matches!(v.act, Act::Guard { .. });
            v.vel += fwd * 3.2;
            v.body.jolt(fwd * 1.6);
            v.spend(if guarding { 28.0 } else { 12.0 });
            if !matches!(v.act, Act::Thrown { .. }) {
                v.act = Act::Stagger {
                    t: 0.0,
                    dur: if guarding { 0.85 } else { 0.45 },
                };
            }
            let at = v.pos + Vec3::Y * 0.95;
            self.events.push(Event::Kick { by: i, who: j, at });
        }
    }

    /// Sweeps `i`'s weapon through this tick and settles the first thing it meets.
    fn strike(&mut self, i: usize, dt: f32) {
        let me = &self.fighters[i];
        let Act::Cut(cut) = me.act else { return };
        if !cut.thrust && cut.swept < 0.35 {
            return;
        }
        if cut.thrust && cut.swept < 0.15 {
            return;
        }
        let [h0, p0, _] = me.arms_before;
        let [h1, p1, _] = me.arms;
        let mut found = None;
        for k in 1..=SUBSTEPS {
            let u = k as f32 / SUBSTEPS as f32;
            let (h, p) = (h0.lerp(h1, u), p0.lerp(p1, u));
            found = self.meet(i, &cut, h, p);
            if found.is_some() {
                break;
            }
        }
        let Some(contact) = found else { return };
        // An arm that is out drives the point no further, but wood and steel still stop it.
        if cut.thrust && cut.swept >= 1.0 && matches!(contact, Contact::Flesh { .. }) {
            return;
        }
        let speed_at = |s: f32| (h1.lerp(p1, s) - h0.lerp(p0, s)) / dt;
        let kit = me.kit;
        // Full force is a sword's edge at speed: about 12 m/s near the point.
        let force = |v: f32| {
            if cut.thrust {
                (v / 5.0).clamp(0.0, 1.5)
            } else {
                (v / 12.0).clamp(0.0, 1.6)
            }
        };
        match contact {
            Contact::Shield { who, at, s } | Contact::Blade { who, at, s } => {
                let shield = matches!(contact, Contact::Shield { .. });
                let v = speed_at(s);
                let power = force(v.length()) * kit.weight * (1.0 + 0.6 * cut.charge);
                self.stopped(i, who, at, shield, v, power);
            }
            Contact::Flesh { who, at, s, zone } => {
                let v = speed_at(s) - self.fighters[who].vel;
                let edge = s >= kit.edge_from;
                let base = if cut.thrust { kit.thrust } else { kit.cut };
                let zone_factor = match zone {
                    Zone::Head => 1.7,
                    Zone::Trunk => 1.0,
                    Zone::Leg => 0.75,
                    Zone::Arm => 0.65,
                    Zone::Horse => 0.7,
                };
                // A horse running into the blade does not cut itself in two.
                let most = if zone == Zone::Horse { 1.0 } else { 9.0 };
                let damage = base
                    * force(v.length()).min(most).powf(1.4)
                    * (0.9 + self.tuning.charge * cut.charge)
                    * if edge { 1.0 } else { 0.3 }
                    * zone_factor
                    * self.tuning.damage;
                if let Act::Cut(c) = &mut self.fighters[i].act {
                    c.struck |= 1 << who;
                    c.bite *= if cut.thrust { 0.8 } else { 0.55 };
                }
                self.wound(i, who, at, v, damage, zone, edge, false);
            }
        }
    }

    fn meet(&self, i: usize, cut: &Cut, h: Vec3, p: Vec3) -> Option<Contact> {
        let me = &self.fighters[i];
        let size = self.tuning.guard_size;
        let foes = || {
            self.fighters.iter().enumerate().filter(move |(j, v)| {
                v.team != me.team
                    && v.alive()
                    && cut.struck & (1 << j) == 0
                    && v.pos.distance(me.pos) < me.reach() + if v.rides() { 2.6 } else { 1.5 }
            })
        };
        for (who, v) in foes() {
            let facing = v.turn() * v.shield_facing();
            // From the front; coming round behind it a blade meets no wood.
            let front = (me.pos - v.arms[2]).dot(facing) > 0.0;
            if let Some(r) = v.shield_cover().filter(|_| front) {
                for k in 0..=12 {
                    let s = 0.16 + 0.84 * k as f32 / 12.0;
                    let at = h.lerp(p, s);
                    let off = at - v.arms[2];
                    let depth = off.dot(facing);
                    if (-0.1..0.05 + size).contains(&depth) && (off - facing * depth).length() < r {
                        return Some(Contact::Shield { who, at, s });
                    }
                }
            }
            let crossing = match v.act {
                Act::Guard { .. } => v.kit.shield.is_none(),
                Act::Cut(c) => c.swept > 0.35,
                _ => false,
            };
            if crossing {
                let (d, s, t) = nearest(h, p, v.butt_end(), v.arms[1]);
                let wide = if cut.thrust { 1.35 } else { 1.0 };
                if d < 0.02 + size * wide && s > 0.08 {
                    return Some(Contact::Blade {
                        who,
                        at: v.butt_end().lerp(v.arms[1], t),
                        s,
                    });
                }
            }
        }
        for (who, v) in foes() {
            let from = if cut.thrust {
                h.lerp(p, 0.7)
            } else {
                h.lerp(p, 0.06)
            };
            let mut best: Option<(f32, f32, Zone)> = None;
            for (zone, a, b, r) in v.targets() {
                let (d, s, _) = nearest(from, p, a, b);
                if d < r && best.is_none_or(|x| d - r < x.0) {
                    best = Some((d - r, s, zone));
                }
            }
            if let Some((_, s, zone)) = best {
                let at = from.lerp(p, s);
                let s = (at - h).length() / me.kit.blade;
                return Some(Contact::Flesh { who, at, s, zone });
            }
        }
        None
    }

    /// Steel or shield in the way.
    fn stopped(&mut self, i: usize, j: usize, at: Vec3, shield: bool, v: Vec3, power: f32) {
        let push = (self.fighters[j].pos - self.fighters[i].pos)
            .with_y(0.0)
            .normalize_or_zero();
        let guard = &self.fighters[j];
        let Act::Guard { t, fresh } = guard.act else {
            if shield {
                // A shield merely carried still stops what runs into it.
                self.fighters[j].spend(power * 14.0 * self.tuning.block_cost);
                self.rebound(i, 0.45, false);
                self.events.push(Event::Block {
                    by: i,
                    who: j,
                    at,
                    shield,
                    cost: power * 14.0,
                });
            } else {
                // Two blows meeting: the harder one carries on in the other's opening.
                self.rebound(i, 0.3, true);
                self.rebound(j, 0.3, true);
                self.fighters[i].body.jolt(-push * 0.6);
                self.fighters[j].body.jolt(push * 0.6);
                self.events.push(Event::Clash { by: i, who: j, at });
            }
            return;
        };
        let k = if shield { 2 } else { 1 };
        let moved = (guard.arms[k] - guard.arms_before[k]) / TICK - guard.vel;
        let swept = moved.length() > self.tuning.sweep_parry
            && t > self.tuning.parry_window
            && moved.dot(v) < 0.4 * moved.length() * v.length();
        // A shield is slower to turn a blow than a blade.
        let window = self.tuning.parry_window * if shield { 0.55 } else { 1.0 };
        if (fresh && t <= window) || swept {
            let open = self.tuning.parry_opening;
            self.rebound(i, open, false);
            self.fighters[i].act = Act::Stagger { t: 0.0, dur: open };
            self.fighters[i].spend(12.0);
            self.fighters[i].body.jolt(-push * 1.3);
            let d = &mut self.fighters[j];
            d.riposte = open;
            d.stamina = (d.stamina + 10.0).min(STAMINA);
            self.events.push(Event::Parry {
                by: i,
                who: j,
                at,
                swept,
            });
            return;
        }
        let cost = power
            * if shield {
                20.0 * self.fighters[i].kit.splits
            } else {
                18.0
            }
            * self.tuning.block_cost;
        self.rebound(i, 0.42, false);
        let d = &mut self.fighters[j];
        d.vel += push * 1.1 * power;
        d.body.jolt(push * 0.9 * power);
        // The blow drives the guard aside.
        let local = d.turn().inverse() * v.normalize_or_zero();
        if shield {
            d.shield += local * 0.07 * power;
        } else {
            d.hand += local * 0.09 * power;
        }
        if d.stamina <= cost {
            d.spend(cost);
            d.act = Act::Stagger { t: 0.0, dur: 0.9 };
            self.events.push(Event::GuardBroken { who: j });
        } else {
            d.spend(cost);
        }
        self.events.push(Event::Block {
            by: i,
            who: j,
            at,
            shield,
            cost,
        });
    }

    /// The striker's weapon thrown back the way it came.
    fn rebound(&mut self, i: usize, dur: f32, chain: bool) {
        let f = &mut self.fighters[i];
        if let Act::Cut(c) = f.act {
            if c.thrust {
                f.hand += Vec3::new(0.05, 0.0, 0.16);
            } else {
                f.blade = Quat::from_axis_angle(c.axis, -0.3) * f.blade;
            }
        }
        f.act = Act::Recover { t: 0.0, dur, chain };
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn wound(
        &mut self,
        i: usize,
        j: usize,
        at: Vec3,
        v: Vec3,
        damage: f32,
        zone: Zone,
        edge: bool,
        shot: bool,
    ) {
        if zone == Zone::Horse {
            return self.wound_horse(i, j, at, v, damage);
        }
        let way = v.normalize_or(Vec3::X);
        let stuns = if shot {
            0.7
        } else {
            self.fighters[i].kit.stuns
        };
        let d = &mut self.fighters[j];
        d.health -= damage;
        let shove = damage / 34.0;
        if !d.rides() {
            d.vel += way.with_y(0.0) * 1.5 * shove.min(1.6);
        }
        d.body.struck(at, way * 1.7 * shove.min(1.8));
        // A blow already well on its way is not taken back: both land.
        let committed =
            matches!(d.act, Act::Cut(c) if c.swept > c.front * 0.55 || c.thrust && c.swept > 0.5);
        // Nor does one stand a man up who is down or getting to his feet.
        let down = matches!(d.act, Act::Thrown { .. });
        if damage > 7.0 && !committed && !down {
            let steady = if d.steady > 0.0 { 0.45 } else { 1.0 };
            let dur = (0.17 + damage / 170.0) * self.tuning.stagger * steady * stuns;
            if dur > 0.02 {
                d.steady = dur + 0.7;
                d.act = Act::Stagger { t: 0.0, dur };
            }
        }
        let dead = d.health <= 0.0;
        if dead {
            d.health = 0.0;
            let fall = (way.with_y(0.0) + d.vel.with_y(0.0) * 0.2).normalize_or(Vec3::X);
            d.act = Act::Dead { t: 0.0, fall };
            d.unhorse();
        }
        self.events.push(Event::Hit {
            by: i,
            who: j,
            at,
            way,
            damage,
            zone,
            speed: v.length(),
            edge,
            shot,
        });
        if dead {
            self.events.push(Event::Death { who: j, by: i });
        }
    }

    /// Chance, spread about nought.
    pub(crate) fn normal(&mut self) -> f32 {
        let mut roll = || {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            (self.seed >> 8) as f32 / (1u32 << 24) as f32
        };
        (0..6).map(|_| roll()).sum::<f32>() * 1.414 - 4.243
    }
}
