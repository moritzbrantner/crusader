//! Opponents. They hold the same mouse and buttons a player does: a dial that takes time to
//! move, a wind-up that shows, a guard that has to be brought to the right side.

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
    let to = foe.pos - me.pos;
    let dist = to.length();
    let turn = wrap((-to.x).atan2(-to.z) - me.yaw);
    // Nobody spins on the spot in the middle of a blow.
    let quick = if matches!(me.act, Act::Cut(_)) {
        1.5
    } else {
        4.0 + 5.0 * m.skill
    };
    c.yaw += turn.clamp(-quick * dt, quick * dt);
    let aim = foe.body.joints.chest.y - (me.pos.y + 1.38);
    c.pitch += ((aim / dist.max(0.5)).atan() - me.pitch) * 5.0 * dt;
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
            let far = if me.bow_out { 3.6 } else { 7.5 };
            let has = me.ammo > 0 || me.loaded;
            if me.kit.shoots.is_some()
                && matches!(me.act, Act::Ready | Act::Draw { .. } | Act::Load { .. })
            {
                c.swap = me.bow_out != (dist > far && has);
            }
            if me.bow_out {
                shoot(ring, i, foe, m, dist, dt, &mut c);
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
    let eye = me.pos + Vec3::Y * 1.5;
    let flight = dist / (bow.speed * 0.97);
    let at = chest + foe.vel * flight * (0.35 + 0.6 * m.skill);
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
    let on = turn.abs() < 0.05 && (pitch - me.pitch).abs() < 0.04;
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

fn spar(ring: &Ring, i: usize, foe: &Fighter, m: &mut Mind, dist: f32, dt: f32, c: &mut Controls) {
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
