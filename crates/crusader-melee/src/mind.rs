//! Opponents. They hold the same mouse and buttons a player does: a dial that takes time to
//! move, a wind-up that shows, a guard that has to be brought to the right side.

use crate::arms::Grip;
use crate::horse::{COUCH, steer};
use crate::{Act, Controls, Fighter, GRAVITY, Ring, Threat, wrap};
use glam::{Vec2, Vec3};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Someone else gives the controls.
    Player,
    Still,
    /// Holds a guard, moving it round slowly.
    Guards,
    /// Strikes on a beat from a changing side and never defends.
    Drills,
    Spars,
}

#[derive(Clone, Debug)]
pub struct Mind {
    pub mode: Mode,
    /// 0 a levy to 1 a master.
    pub skill: f32,
    seed: u32,
    clock: f32,
    /// The side the next blow or the guard is wanted on.
    want: Vec2,
    thrust: bool,
    /// How long to hold the wind-up once the weapon is back.
    hold: f32,
    /// A second side to change to while winding up.
    feint: Option<Vec2>,
    cool: f32,
    /// How long the present threat has been seen, and how it is answered.
    seen: f32,
    loose: f32,
    answer: bool,
    parry: bool,
    /// Error in reading the threat's side, radians.
    misread: f32,
    guard_for: f32,
    circle: f32,
    circle_for: f32,
    beat: usize,
    /// How long friends have stood in the way of a shot.
    blocked: f32,
    /// A rider's: seconds left of riding on past the foe before he wheels.
    pass: f32,
    /// How a man afoot meets the charge he sees coming: drawn once a charge.
    meets: Option<Meets>,
}

/// What a man does as a horse comes at him.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meets {
    Braces,
    Dodges,
    Stands,
}

/// The drill master's blows, as angles of the side they come from.
const DRILL: [f32; 7] = [0.0, 0.25, 0.5, 0.75, 1.0, -0.15, 1.15];

impl Mind {
    pub fn new(mode: Mode, skill: f32, seed: u32) -> Self {
        Self {
            mode,
            skill,
            seed: seed.wrapping_mul(0x9E37_79B9) | 1,
            clock: 0.0,
            want: Vec2::new(0.7, 0.7),
            thrust: false,
            hold: 0.0,
            feint: None,
            cool: 1.2,
            seen: 0.0,
            loose: 0.0,
            answer: false,
            parry: false,
            misread: 0.0,
            guard_for: 0.0,
            circle: 1.0,
            circle_for: 0.0,
            beat: 0,
            blocked: 0.0,
            pass: -9.0,
            meets: None,
        }
    }

    fn roll(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    fn side(&mut self) -> Vec2 {
        // Mostly from above and the sides; now and then from below.
        Vec2::from_angle(-0.4 + self.roll() * (PI + 0.8))
    }

    /// Moves the mouse so the weapon goes to `want`, at a hand's speed.
    fn drive(&self, me: &Fighter, reach: f32, dt: f32) -> Vec2 {
        let speed = 5.0 + 6.0 * self.skill;
        (self.want * reach - me.dial).clamp_length_max(speed * dt)
    }
}

/// The controls of fighter `i`, unless a player holds them.
pub(crate) fn think(ring: &mut Ring, i: usize, dt: f32) -> Option<Controls> {
    let me = &ring.fighters[i];
    if me.mind.mode == Mode::Player || !me.alive() {
        return None;
    }
    let mut mind = me.mind.clone();
    let controls = decide(ring, i, &mut mind, dt);
    ring.fighters[i].mind = mind;
    Some(controls)
}

fn decide(ring: &Ring, i: usize, m: &mut Mind, dt: f32) -> Controls {
    let me = &ring.fighters[i];
    let mut c = Controls {
        yaw: me.yaw,
        pitch: me.pitch,
        ..Controls::default()
    };
    let Some(foe) = ring.foe(i).map(|j| &ring.fighters[j]) else {
        return c;
    };
    m.clock += dt;
    m.cool -= dt;
    // Of a rider, the part of him or his horse that is nearest.
    let near = foe.nearest_to(me.pos);
    let mine = me.nearest_to(foe.pos);
    let to = (if foe.rides() { near } else { foe.pos }) - me.pos;
    let dist = (near - mine).length();
    let turn = wrap((-to.x).atan2(-to.z) - me.yaw);
    // Nobody spins on the spot in the middle of a blow.
    let quick = if matches!(me.act, Act::Cut(_)) {
        1.5
    } else {
        4.0 + 5.0 * m.skill
    };
    c.yaw += turn.clamp(-quick * dt, quick * dt);
    let high = if foe.rides() && foe.pos.distance(near) > 0.35 && !me.rides() {
        1.25
    } else if me.rides() && !foe.rides() {
        1.45
    } else {
        foe.body.joints.chest.y
    };
    let aim = high - (me.base().y + 1.38);
    let flat = to.length().max(0.5);
    c.pitch += ((aim / flat).atan() - me.pitch) * if me.rides() { 9.0 } else { 5.0 } * dt;
    match m.mode {
        Mode::Player | Mode::Still => {}
        Mode::Guards => {
            c.guard = true;
            m.want = Vec2::from_angle(PI * (0.5 + 0.62 * (m.clock * 0.7).sin()));
            c.mouse = m.drive(me, 1.0, dt);
        }
        Mode::Drills => drill(me, m, dist, dt, &mut c),
        Mode::Spars => {
            // Bow at a distance, blade when it comes to that.
            let far = match (me.rides(), me.bow_out) {
                // From the saddle he can always make room again, but from another rider.
                (true, true) if foe.rides() => 5.0,
                (true, false) if foe.rides() => 11.0,
                (true, _) => 0.0,
                (_, true) => 3.6,
                _ => 7.5,
            };
            let has = me.ammo > 0 || me.loaded;
            if me.kit.shoots.is_some()
                && matches!(me.act, Act::Ready | Act::Draw { .. } | Act::Load { .. })
            {
                c.swap = me.bow_out != (dist > far && has);
            }
            if me.rides() {
                ride(ring, i, foe, m, dt, &mut c);
            } else if me.bow_out {
                if !meet_charge(ring, i, m, dt, &mut c) {
                    shoot(ring, i, foe, m, dist, dt, &mut c);
                }
            } else {
                spar(ring, i, foe, m, dist, dt, &mut c);
            }
        }
    }
    c
}

/// An archer: finds his range, leads his man, and gives ground to whoever comes at him.
fn shoot(ring: &Ring, i: usize, foe: &Fighter, m: &mut Mind, dist: f32, dt: f32, c: &mut Controls) {
    let me = &ring.fighters[i];
    let Some(bow) = me.kit.shoots else { return };
    // Where he will be, and how high to hold over him.
    let chest = foe.body.joints.chest - Vec3::Y * 0.12;
    let eye = me.base() + Vec3::Y * 1.5;
    // At a rider, as good as his horse: it is the bigger mark.
    let chest = if foe.rides() {
        chest - Vec3::Y * 0.4
    } else {
        chest
    };
    let flight = dist / (bow.speed * 0.97);
    let own = if me.rides() { me.vel * 0.6 } else { Vec3::ZERO };
    let at = chest + (foe.vel - own) * flight * (0.35 + 0.6 * m.skill);
    let to = at - eye;
    let flat = Vec2::new(to.x, to.z).length().max(0.5);
    let drop = 0.5 * GRAVITY * (flat / bow.speed).powi(2) * 1.04;
    let zeroed = 0.5 * GRAVITY * 20.0 / (bow.speed * bow.speed);
    // A hand that never holds quite still.
    let shake = (1.1 - m.skill) * 0.036;
    let sway = Vec2::new(
        (m.clock * 1.7 + m.misread * 9.0).sin(),
        (m.clock * 2.3 + m.misread * 5.0).cos(),
    );
    let yaw = (-to.x).atan2(-to.z) + sway.x * shake;
    let pitch = ((to.y + drop) / flat).atan() - zeroed + sway.y * shake * 0.6;
    let turn = wrap(yaw - me.yaw);
    let quick = (3.0 + 4.0 * m.skill) * dt;
    c.yaw = me.yaw + turn.clamp(-quick, quick);
    c.pitch = me.pitch + (pitch - me.pitch).clamp(-quick, quick);
    let steady = if me.rides() { 1.6 } else { 1.0 };
    let on = turn.abs() < 0.05 * steady && (pitch - me.pitch).abs() < 0.04 * steady;
    let range = if bow.crossbow { 38.0 } else { 34.0 };
    match me.act {
        Act::Ready => {
            let clear = me.target.is_some_and(|j| ring.clear_shot(i, j));
            c.strike = me.loaded && m.cool <= 0.0 && dist < range && turn.abs() < 0.3 && clear;
            if me.loaded && !clear {
                // Step out from behind them.
                m.circle = if m.circle == 0.0 {
                    1.0
                } else {
                    m.circle.signum()
                };
                m.blocked += dt;
            } else {
                m.blocked = 0.0;
            }
            if c.strike {
                m.hold = bow.draw + (0.1 + 0.5 * m.roll()) * (1.3 - m.skill);
                m.misread = (m.roll() - 0.5) * 2.0;
            }
        }
        Act::Draw { t } => {
            let clear = me.target.is_some_and(|j| ring.clear_shot(i, j));
            c.strike = t < m.hold || (!on || !clear) && t < m.hold + 1.6;
            // Better lowered than into a friend's back.
            if !clear && t > m.hold + 1.4 {
                c.guard = true;
            }
            if !c.strike {
                m.cool = 0.1 + 0.4 * m.roll();
            }
        }
        _ => {}
    }
    m.circle_for -= dt;
    if m.circle_for <= 0.0 {
        m.circle_for = 1.0 + m.roll() * 2.5;
        m.circle = [-1.0, 0.0, 0.0, 1.0][(m.roll() * 3.99) as usize];
    }
    let along = if dist > range * 0.72 {
        0.9
    } else if dist < 8.0 && !foe.bow_out {
        -1.0
    } else {
        0.0
    };
    let aside = if m.blocked > 0.0 { 0.9 } else { 0.3 };
    if m.blocked > 2.5 {
        m.circle = -m.circle;
        m.blocked = 0.01;
    }
    c.movement = Vec2::new(m.circle * aside, along);
    let apart = apart(ring, i, 1.6);
    c.movement = (c.movement + apart).clamp_length_max(1.0);
    keep_in(ring, me, c);
}

/// Which way to move to give friends room, in the fighter's own frame.
fn apart(ring: &Ring, i: usize, room: f32) -> Vec2 {
    let me = &ring.fighters[i];
    let mut push = Vec3::ZERO;
    for (k, f) in ring.fighters.iter().enumerate() {
        if k == i || f.team != me.team || !f.alive() {
            continue;
        }
        let d = (me.pos - f.pos).with_y(0.0);
        let near = room - d.length();
        if near > 0.0 {
            push += d.normalize_or(Vec3::X) * near;
        }
    }
    let push = me.turn().inverse() * push;
    Vec2::new(push.x, -push.z * 0.6) * 1.3
}

/// The ring's edge is no place to back into.
fn keep_in(ring: &Ring, me: &Fighter, c: &mut Controls) {
    let ahead = me.turn() * Vec3::new(c.movement.x, 0.0, -c.movement.y);
    let next = me.pos + ahead * 0.8;
    if next.x.abs().max(next.z.abs()) > ring.half - 0.3 {
        c.movement = Vec2::new(-c.movement.x, c.movement.y.max(0.0));
    }
}

/// Seconds since the wind-up began.
fn winding_for(me: &Fighter) -> f32 {
    match me.act {
        Act::Wind { t, .. } => t,
        _ => 0.0,
    }
}

/// How far apart to stand to strike with the far part of the blade.
fn measure(me: &Fighter) -> f32 {
    // An arm at full stretch, the middle of the edge, and the foe's own girth.
    let edge = (me.kit.edge_from.max(0.42) + 1.0) * 0.5;
    (0.57 + me.kit.blade * edge * 0.96 + 0.13).min(me.reach() * 0.92)
}

fn drill(me: &Fighter, m: &mut Mind, dist: f32, dt: f32, c: &mut Controls) {
    let off = dist - measure(me);
    if off.abs() > 0.12 {
        c.movement.y = (off * 2.5).clamp(-0.8, 0.8);
    }
    match me.act {
        Act::Ready if m.cool <= 0.0 && off < 0.3 => {
            m.want = Vec2::from_angle(PI * DRILL[m.beat % DRILL.len()]);
            m.beat += 1;
            m.hold = 0.35;
            m.cool = 1.5;
            c.mouse = m.want * 0.4;
            c.strike = true;
        }
        Act::Wind { held, .. } => {
            c.mouse = m.drive(me, 1.0, dt);
            c.strike = held < m.hold || winding_for(me) < 0.2;
        }
        _ => {}
    }
}

/// Sees the blow coming and brings the guard to it. Whether he is guarding.
fn defend(ring: &Ring, i: usize, m: &mut Mind, dt: f32, c: &mut Controls) -> bool {
    let me = &ring.fighters[i];
    let threat = ring.threat(i);
    match threat {
        None => {
            m.seen = 0.0;
            m.loose = 0.0;
        }
        Some(Threat { loose, .. }) => {
            if m.seen == 0.0 {
                m.answer = m.roll() < 0.5 + 0.46 * m.skill;
                m.parry = m.roll() < 0.1 + 0.6 * m.skill;
                m.misread = (m.roll() - 0.5) * 1.9 * (1.1 - m.skill);
            }
            m.seen += dt;
            if loose {
                m.loose += dt;
            }
        }
    }

    // Defence: a guard brought to the side the blow comes from, early or in the last moment.
    let react = 0.3 - 0.18 * m.skill;
    let free = matches!(me.act, Act::Stagger { t, dur } if t > dur * 0.5)
        || matches!(
            me.act,
            Act::Ready | Act::Guard { .. } | Act::Recover { chain: true, .. }
        )
        || matches!(me.act, Act::Wind { held, .. } if held < 0.05);
    if let Some(Threat { side, loose, .. }) = threat
        && m.answer
        && free
        && m.seen > react
        && (!m.parry || loose && m.loose > 0.1 - 0.08 * m.skill)
        && me.stamina > 8.0
    {
        m.want = Vec2::from_angle(m.misread).rotate(side);
        m.guard_for = 0.2;
    }
    m.guard_for -= dt;
    let guarding = m.guard_for > 0.0;
    if guarding {
        c.guard = true;
        c.mouse = m.drive(me, 1.0, dt);
    }
    guarding
}

/// A horse coming at a man afoot: a spear is held against it, others leap aside in time or
/// take it on the shield. Whether that is all he does now.
fn meet_charge(ring: &Ring, i: usize, m: &mut Mind, dt: f32, c: &mut Controls) -> bool {
    let me = &ring.fighters[i];
    let Some((eta, who)) = ring.charged(i) else {
        m.meets = None;
        return false;
    };
    let nerve = m.roll();
    let meets = *m.meets.get_or_insert(if me.kit.grip == Grip::Pole {
        if nerve < 0.5 + 0.45 * m.skill {
            Meets::Braces
        } else {
            Meets::Stands
        }
    } else if nerve < 0.2 + 0.4 * m.skill {
        Meets::Dodges
    } else {
        Meets::Stands
    });
    let horse = &ring.fighters[who];
    let to = horse.pos - me.pos;
    let turn = wrap((-to.x).atan2(-to.z) - me.yaw);
    let quick = 7.0 * dt;
    match meets {
        Meets::Braces => {
            if !matches!(me.act, Act::Ready | Act::Guard { .. } | Act::Recover { .. }) {
                return false;
            }
            c.yaw = me.yaw + turn.clamp(-quick, quick);
            c.pitch = me.pitch * (1.0 - 6.0 * dt);
            c.guard = true;
            m.want = Vec2::ZERO;
            c.mouse = m.drive(me, 1.0, dt);
            true
        }
        Meets::Dodges if eta < 0.34 => {
            // To the side he is already on.
            let across = horse
                .steed()
                .map_or(Vec3::X, |h| h.forward().cross(Vec3::Y));
            let way = across * if to.dot(across) < 0.0 { 1.0 } else { -1.0 };
            let local = me.turn().inverse() * way;
            c.movement = Vec2::new(local.x, -local.z);
            c.dodge = true;
            true
        }
        _ if me.kit.shield.is_some()
            && !me.bow_out
            && eta < 0.7
            && !matches!(me.act, Act::Cut(_)) =>
        {
            c.yaw = me.yaw + turn.clamp(-quick, quick);
            c.guard = true;
            m.want = Vec2::ZERO;
            c.mouse = m.drive(me, 1.0, dt);
            true
        }
        _ => false,
    }
}

/// A rider: lancers and swordsmen go through their man and wheel about, archers circle at a
/// bowshot, and whoever is brought to a stand fights where he is.
fn ride(ring: &Ring, i: usize, foe: &Fighter, m: &mut Mind, dt: f32, c: &mut Controls) {
    let me = &ring.fighters[i];
    let Some(h) = me.steed() else { return };
    let flat = |v: Vec3| Vec2::new(v.x, v.z);
    let ahead = flat(h.forward());
    let to = flat(foe.pos - me.pos);
    let dist = to.length();
    let dir = to.normalize_or(ahead);
    m.pass -= dt;
    let mut want;
    if me.bow_out {
        shoot(ring, i, foe, m, dist, dt, c);
        c.movement = Vec2::ZERO;
        // Round them with the bow arm inward, off when they come near.
        let around = Vec2::new(dir.y, -dir.x);
        // From another horse he rides away shooting over its tail.
        let press = if foe.rides() { 20.0 } else { 13.0 };
        want = if dist < press {
            around - dir * 1.2
        } else if dist > 27.0 {
            around + dir
        } else {
            around + dir * (dist - 20.0) * 0.08
        };
        c.sprint = dist < press * 0.8;
        c.movement.y = 0.8;
    } else {
        let closing = h.speed.max(3.0);
        let lead = flat(foe.vel) * (dist / closing).min(1.0) * 0.8;
        // Lancers ride a little left of their man, swordsmen well left: the arm is on the right.
        let aside = if me.kit.lance { 0.15 } else { 0.95 };
        let line = to + lead;
        let left = Vec2::new(line.y, -line.x).normalize_or_zero();
        let line = line + left * aside * (1.0 - (dist / 40.0).min(1.0) * 0.5);
        let past = dist < 2.6 || dist < 7.0 && ahead.dot(dir) < 0.1;
        // Another rider on his heels is not shaken off that way: turn and face him.
        let chased = foe.rides() && m.pass > -5.0;
        if m.pass <= 0.0 && past && h.speed > 3.0 && !chased {
            m.pass = 1.5 + m.roll() * 1.2;
        }
        let stuck = h.speed < 2.5 && dist < 3.2;
        if m.pass > 0.0 && !stuck {
            // On through, away from the thick of them.
            want = ahead;
            c.sprint = true;
        } else {
            want = line.normalize_or(ahead);
            c.sprint = dist > 5.0 && ahead.dot(want) > 0.75;
        }
        c.movement.y = if ahead.dot(want) < 0.3 && h.speed > 3.5 {
            if foe.rides() { 0.0 } else { 0.45 }
        } else {
            1.0
        };
        let guarding = me.kit.shield.is_some() && defend(ring, i, m, dt, c);
        if me.kit.lance {
            let on = ahead.dot(dir) > 0.9;
            if h.speed > COUCH {
                c.strike = m.pass <= 0.0 && dist < 24.0 && on;
                c.guard &= !c.strike;
            } else if dist < 2.4 && matches!(me.act, Act::Ready) && {
                m.blocked += dt;
                m.blocked > 0.8
            } {
                // Too close for a lance.
                c.swap = true;
            } else if !guarding {
                let near = dist < me.kit.blade + 0.9;
                c.strike = match me.act {
                    Act::Wind { held, .. } => held < 0.05 + m.hold || !near && held < 1.5,
                    Act::Ready | Act::Recover { chain: true, .. } => m.cool <= 0.0 && near,
                    _ => false,
                };
                if c.strike && matches!(me.act, Act::Ready) {
                    m.cool = 0.9 + m.roll() * 1.2;
                    m.hold = m.roll() * 0.25;
                }
            }
        } else if !guarding {
            slash_in_passing(ring, i, m, dt, c);
        }
    }
    // Not over friends, and not into the rail.
    for (k, f) in ring.fighters.iter().enumerate() {
        if k == i || f.team != me.team || !f.alive() {
            continue;
        }
        let d = flat(f.pos - me.pos);
        let (along, off) = (d.dot(ahead), d.perp_dot(ahead));
        if (0.5..6.0).contains(&along) && off.abs() < 1.3 {
            let side = if off > 0.0 { 1.0 } else { -1.0 };
            want += Vec2::new(-ahead.y, ahead.x) * side * 0.5 * (1.0 - along / 6.0);
        }
    }
    let next = flat(me.pos) + want.normalize_or(ahead) * 7.0;
    let over = next.x.abs().max(next.y.abs()) - (ring.half - 2.0);
    if over > 0.0 {
        want = want.normalize_or(ahead) - flat(me.pos).normalize_or_zero() * (over * 0.35).min(2.0);
    }
    c.movement.x = steer(h, want.normalize_or(ahead));
}

/// Strikes at whoever comes by soonest, so that the blade is there when he is: a rider at the
/// men he passes, and a man afoot at a horse going by.
fn slash_in_passing(ring: &Ring, i: usize, m: &mut Mind, dt: f32, c: &mut Controls) {
    let me = &ring.fighters[i];
    // How far off he will be, the nearest part of him or his horse.
    let soon = |f: &Fighter, t: f32| {
        let at = me.nearest_to(f.pos) + (me.vel - f.vel).with_y(0.0) * t;
        (f.nearest_to(at) - at).with_y(0.0).length()
    };
    let Some(foe) = ring
        .fighters
        .iter()
        .filter(|f| f.team != me.team && f.alive())
        .min_by(|a, b| soon(a, 0.25).total_cmp(&soon(b, 0.25)))
    else {
        return;
    };
    // Look where he will be when the blade gets there.
    let speed = (foe.vel - me.vel).with_y(0.0).length();
    let at = foe.nearest_to(me.pos) + (foe.vel - me.vel).with_y(0.0) * 0.12 - me.pos;
    let turn = wrap((-at.x).atan2(-at.z) - me.yaw);
    let quick = 9.0 * dt;
    c.yaw = me.yaw + turn.clamp(-quick, quick);
    let reach = measure(me) + 0.12;
    match me.act {
        Act::Ready | Act::Recover { chain: true, .. }
            if m.cool <= 0.0 && soon(foe, 0.6).min(soon(foe, 0.0)) < reach + 1.0 + speed * 0.12 =>
        {
            // From the side the horse carries the blade along, or down on his head.
            let a = if m.roll() < 0.6 { 0.15 } else { 1.0 };
            m.want = Vec2::from_angle(a + m.roll() * 0.5);
            m.thrust = false;
            m.hold = 0.0;
            m.cool = (0.5 + m.roll() * 0.9) * (1.35 - 0.6 * m.skill);
            c.mouse = m.want * 0.4;
            c.strike = true;
        }
        Act::Wind { held, .. } => {
            c.mouse = m.drive(me, 1.0, dt);
            let there = soon(foe, 0.16) < reach && turn.abs() < 0.5;
            c.strike = !(there && winding_for(me) > ring.tuning.tap_time + 0.02) && held < 2.2;
        }
        _ => {}
    }
}

fn spar(ring: &Ring, i: usize, foe: &Fighter, m: &mut Mind, dist: f32, dt: f32, c: &mut Controls) {
    let me = &ring.fighters[i];
    if meet_charge(ring, i, m, dt, c) {
        return;
    }
    let threat = ring.threat(i);
    let guarding = defend(ring, i, m, dt, c);
    // A horse at a trot or better: no fencing with that, only the one blow as it goes by.
    if foe.steed().is_some_and(|h| h.speed > 2.0) {
        if !guarding {
            slash_in_passing(ring, i, m, dt, c);
        }
        let near = me.reach() * 0.7;
        c.movement = Vec2::new(0.0, ((dist - near) * 1.5).clamp(-0.6, 1.0));
        c.movement = (c.movement + apart(ring, i, 1.6)).clamp_length_max(1.0);
        c.sprint = (4.0..14.0).contains(&dist);
        keep_in(ring, me, c);
        return;
    }

    // Only so many go at one man; the rest stand round him and wait.
    let crowd = ring.tuning.crowd.round() as usize;
    let striking = ring
        .fighters
        .iter()
        .enumerate()
        .filter(|(k, f)| {
            *k != i && f.target == me.target && matches!(f.act, Act::Wind { .. } | Act::Cut(_))
        })
        .count();
    let waits = ring.queue(i) >= crowd || striking >= crowd;

    // Offence.
    let measure = measure(me);
    if me.riposte > 0.0 && !guarding {
        m.cool = m.cool.min(0.0);
    }
    let weary = me.stamina < 25.0;
    match me.act {
        Act::Ready | Act::Recover { chain: true, .. } if !guarding => {
            let open = threat.is_none_or(|t| !t.loose) && !waits;
            if m.cool <= 0.0 && dist < measure + 0.45 && open && !weary {
                m.want = m.side();
                if let Act::Guard { .. } = foe.act
                    && m.roll() < 0.3 + 0.7 * m.skill
                {
                    // Around the guard: away from the side it covers.
                    let covered = Vec2::new(-foe.side.x, foe.side.y);
                    let off = (m.roll() - 0.5) * 1.4;
                    m.want = Vec2::from_angle(off).rotate(-covered);
                    if m.want.y < -0.5 {
                        m.want = Vec2::new(m.want.x.signum() * 0.95, 0.3);
                    }
                }
                // The point where the edge would be stopped, and from far; pole arms mostly.
                let point = if me.kit.thrust > me.kit.cut {
                    0.8
                } else if me.kit.thrust < 0.5 * me.kit.cut {
                    0.08
                } else {
                    0.32
                };
                m.thrust = m.roll() < point;
                m.hold = if me.riposte > 0.0 {
                    0.0
                } else if matches!(foe.act, Act::Guard { .. }) && m.roll() < 0.5 {
                    // Behind a guard: wind up hard enough to go through it.
                    ring.tuning.charge_time * (0.7 + 0.4 * m.roll())
                } else {
                    ring.tuning.charge_time
                        * if m.roll() < 0.15 {
                            1.05
                        } else {
                            m.roll().powi(2) * 0.7
                        }
                };
                m.feint = (m.roll() < 0.35 * m.skill).then(|| m.side());
                // Combinations come easier to the skilled.
                m.cool = if m.roll() < 0.1 + 0.3 * m.skill {
                    0.1
                } else {
                    (1.1 + m.roll() * 1.8) * (1.35 - 0.6 * m.skill)
                };
                c.mouse = m.want * 0.4;
                c.strike = !m.thrust;
                c.thrust = m.thrust;
            } else if dist < 1.3
                && matches!(foe.act, Act::Guard { t, .. } if t > 0.45)
                && m.roll() < 1.6 * dt * (0.6 + m.skill)
            {
                c.kick = true;
            }
        }
        Act::Wind { held, .. } if !guarding => {
            if held > 0.04
                && let Some(other) = m.feint.take()
            {
                m.want = other;
                m.hold = m.hold.max(held + 0.16);
            }
            c.mouse = m.drive(me, 1.0, dt);
            let near = dist < measure + 0.4 || held > 0.9;
            let hold = held < m.hold || !near;
            c.strike = !m.thrust && (hold || winding_for(me) < ring.tuning.tap_time + 0.02);
            c.thrust = m.thrust && hold;
        }
        _ => {}
    }

    // Feet: in to strike, out to breathe, circling.
    m.circle_for -= dt;
    if m.circle_for <= 0.0 {
        m.circle_for = 0.7 + m.roll() * 1.6;
        m.circle = [-1.0, 0.0, 1.0][(m.roll() * 2.99) as usize];
    }
    let wind = matches!(me.act, Act::Wind { .. } | Act::Cut(_));
    let keep = if wind || m.cool < 0.25 && !weary && !waits {
        measure - 0.05
    } else if weary {
        measure + 1.3
    } else if waits {
        (measure + 0.9).max(foe.reach() * 0.86 + 0.9)
    } else {
        // Outside what the foe can reach, not only outside one's own.
        (measure + 0.55).max(foe.reach() * 0.86 + 0.45)
    };
    // Going in under a longer weapon: guard up until it is one's own turn.
    if foe.reach() > me.reach() + 0.25
        && !wind
        && m.cool < 0.25
        && dist > measure + 0.4
        && dist < foe.reach() + 0.5
        && matches!(me.act, Act::Ready | Act::Guard { .. })
        && !matches!(foe.act, Act::Recover { .. } | Act::Stagger { .. })
    {
        c.guard = true;
        if !guarding {
            m.want = Vec2::ZERO;
            c.mouse = m.drive(me, 1.0, dt);
        }
    }
    let off = dist - keep;
    let along = if off.abs() < 0.1 {
        0.0
    } else {
        (off * 2.2).clamp(-0.85, 1.0)
    };
    c.movement = Vec2::new(if dist < 4.0 { m.circle * 0.4 } else { 0.0 }, along);
    // An army comes on together and runs the last stretch, or at archers.
    let army = ring.fighters.len() > 8;
    c.sprint = if army {
        dist < 9.0 && dist > 5.0 || foe.bow_out && dist > 4.0 && dist < 22.0
    } else {
        dist > 6.0
    };
    if army && dist > 9.0 && !c.sprint {
        c.movement.y = c.movement.y.min(0.75);
    }
    // Shields up against arrows.
    if me.kit.shield.is_some() && dist > 3.0 && !wind && ring.under_fire(i) {
        c.guard = true;
        c.sprint = false;
        m.want = Vec2::ZERO;
        c.mouse = m.drive(me, 1.0, dt);
        m.guard_for = m.guard_for.max(0.25);
    }
    // Room for friends, and round a man others are already facing.
    c.movement += apart(ring, i, 1.5);
    if waits {
        c.movement.x += m.circle.signum() * 0.35;
    }
    c.movement = c.movement.clamp_length_max(1.0);
    keep_in(ring, me, c);
}
