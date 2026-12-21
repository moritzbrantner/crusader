//! The soldiers' minds. Each picks a banner to take or hold, walks there along the navigation
//! flow fields, and fights whatever enemy comes near: closing to its weapon's reach, circling,
//! winding up blows in a chosen direction, and reading the enemy's wind-up to block it, as a
//! player must. Archers and crossbowmen hold back, lead their targets with a ballistic arc and
//! draw steel when the enemy closes.
//!
//! A brain only produces [`Controls`]; the battle applies them by the same rules as the
//! player's.

use glam::{Vec2, Vec3};

use crate::Team;
use crate::battle::{Battle, POINT_RADIUS, team_index};
use crate::rng::Rng;
use crate::soldier::*;

#[derive(Clone, Debug)]
pub struct Brain {
    pub skill: f32,
    /// The banner it fights for (index into `points`), or the camp (`points.len()`).
    pub objective: usize,
    objective_t: f32,
    /// The order this soldier heard, if any, and who gave it (a soldier index).
    pub order: Option<Order>,
    pub leader: usize,
    /// A spot around the objective it makes for, so a crowd spreads over the banner's ground.
    slot: Vec2,
    pub target: Option<usize>,
    retarget_t: f32,
    attack_cool: f32,
    /// Holding a wind-up until this much time has passed.
    windup: Option<(AttackDir, f32)>,
    threat: Option<usize>,
    threat_t: f32,
    will_block: bool,
    block_dir: AttackDir,
    block_hold: f32,
    strafe: f32,
    strafe_t: f32,
    stuck_t: f32,
    unstick_t: f32,
    unstick: Vec2,
    last_pos: Vec3,
    kick_cool: f32,
    aim: Option<(f32, f32)>,
    aim_hold: f32,
    wander_t: f32,
    wander: Vec2,
    /// A rider riding on through after a charge, before wheeling about.
    pass_t: f32,
    /// The look it turns toward smoothly.
    yaw: f32,
    pitch: f32,
}

impl Brain {
    pub fn new(rng: &mut Rng, skill: f32, points: usize) -> Self {
        Self {
            skill,
            objective: rng.below(points.max(1)),
            leader: 0,
            objective_t: 0.0,
            slot: Vec2::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)) * POINT_RADIUS * 0.7,
            target: None,
            retarget_t: 0.0,
            attack_cool: rng.range(0.2, 1.0),
            windup: None,
            threat: None,
            threat_t: 0.0,
            will_block: false,
            block_dir: AttackDir::Overhead,
            block_hold: 0.0,
            strafe: if rng.chance(0.5) { 1.0 } else { -1.0 },
            strafe_t: rng.range(1.0, 3.0),
            stuck_t: 0.0,
            unstick_t: 0.0,
            unstick: Vec2::ZERO,
            last_pos: Vec3::ZERO,
            kick_cool: 2.0,
            aim: None,
            aim_hold: 0.0,
            wander_t: 0.0,
            wander: Vec2::ZERO,
            pass_t: 0.0,
            order: None,
            yaw: 0.0,
            pitch: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.target = None;
        self.windup = None;
        self.threat = None;
        self.objective_t = 0.0;
        self.retarget_t = 0.0;
        self.aim = None;
        self.yaw = f32::NAN;
        self.order = None;
    }
}

const DT: f32 = crate::battle::TICK;

fn angle_to(from: Vec3, to: Vec3) -> f32 {
    let d = to - from;
    (-d.x).atan2(-d.z)
}

fn wrap(a: f32) -> f32 {
    let mut a = a % std::f32::consts::TAU;
    if a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    if a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

fn turn_toward(current: f32, target: f32, max: f32) -> f32 {
    let d = wrap(target - current);
    current + d.clamp(-max, max)
}

/// Picks a new objective for soldier `i`.
fn choose_objective(b: &mut Battle, i: usize) -> usize {
    let s = &b.soldiers[i];
    let team = s.team;
    let ti = team_index(team);
    let pos = Vec2::new(s.pos.x, s.pos.z);
    // How many of the team already go to each banner.
    let mut assigned = vec![0usize; b.points.len() + 1];
    for (k, other) in b.soldiers.iter().enumerate() {
        if other.alive && other.team == team && k != i {
            assigned[b.brains[k].objective.min(b.points.len())] += 1;
        }
    }
    let army = b.config.army_size as f32;
    let fair = army / b.points.len() as f32;
    let mut best = (0, f32::MIN);
    for (k, p) in b.points.iter().enumerate() {
        let enemies_there = p.counts[1 - ti];
        let want = match p.owner {
            Some(o) if o == team => {
                if enemies_there > 0
                    || (p.progress * if team == Team::Crusaders { 1.0 } else { -1.0 }) < 0.95
                {
                    1.3
                } else {
                    0.28
                }
            }
            Some(_) => 1.0,
            None => 1.15,
        };
        let dist = b
            .nav
            .distance(p.field, pos)
            .unwrap_or_else(|| (Vec2::new(p.pos.x, p.pos.z) - pos).length() * 1.5);
        let crowd = 1.0 + (assigned[k] as f32 / fair).powi(2) * 0.6;
        let score = want / (1.0 + dist / 140.0) / crowd * b.rng.range(0.8, 1.2);
        if score > best.1 {
            best = (k, score);
        }
    }
    best.0
}

/// Soldier `i`'s controls for this tick.
pub fn think(b: &mut Battle, i: usize) -> Controls {
    let mut brain = b.brains[i].clone();
    let controls = think_with(b, i, &mut brain);
    b.brains[i] = brain;
    controls
}

fn think_with(b: &mut Battle, i: usize, brain: &mut Brain) -> Controls {
    let me = b.soldiers[i].clone();
    let info = me.info();
    let stats = me.melee();
    let mut c = Controls {
        yaw: me.yaw,
        pitch: me.pitch,
        ..Controls::default()
    };
    if brain.yaw.is_nan() {
        brain.yaw = me.yaw;
    }
    let skill = brain.skill;
    let ti = team_index(me.team);

    // Objective.
    brain.objective_t -= DT;
    if brain.objective_t <= 0.0 || brain.objective >= b.points.len() {
        brain.objective = choose_objective(b, i);
        brain.objective_t = b.rng.range(12.0, 25.0);
    } else if let Some(p) = b.points.get(brain.objective) {
        // A taken banner with no enemy near frees most of its takers.
        if p.owner == Some(me.team)
            && p.counts[1 - ti] == 0
            && brain.objective_t > 4.0
            && b.rng.chance(0.01)
        {
            brain.objective_t = 0.0;
        }
    }

    // Targets.
    brain.retarget_t -= DT;
    let ranged = info.ranged.is_some() && me.ammo + me.loaded as u32 > 0;
    let sight = match brain.order {
        Some(Order::Charge) => 160.0,
        Some(Order::Hold(_)) if !ranged => 14.0,
        _ if ranged => 95.0,
        _ if me.mount.is_some() => 70.0,
        _ => 28.0,
    };
    if let Some(t) = brain.target {
        let ts = &b.soldiers[t];
        if !ts.alive || (ts.pos - me.pos).length() > sight * 1.3 {
            brain.target = None;
        }
    }
    if brain.retarget_t <= 0.0 {
        brain.retarget_t = b.rng.range(0.4, 0.9);
        let mut engaged = std::collections::HashMap::<usize, u32>::new();
        let mut best: Option<(usize, f32)> = None;
        let eye = me.eye();
        let mut candidates = Vec::new();
        b.grid.near(me.pos, sight, |j| candidates.push(j));
        for j in candidates {
            let o = &b.soldiers[j];
            if !o.alive || o.team == me.team {
                continue;
            }
            let d = (o.pos - me.pos).length();
            if d > sight {
                continue;
            }
            let load = *engaged.entry(j).or_insert_with(|| {
                b.brains
                    .iter()
                    .enumerate()
                    .filter(|(k, br)| *k != i && br.target == Some(j) && b.soldiers[*k].alive)
                    .count() as u32
            });
            let mut score = d + load as f32 * if ranged { 2.0 } else { 3.5 };
            if o.is_player {
                score -= 3.0;
            }
            if brain.target == Some(j) {
                score -= 2.0;
            }
            if best.is_none_or(|(_, bs)| score < bs)
                && (d < 6.0 || b.physics.line_of_sight(eye, o.pos + Vec3::Y * 1.3))
            {
                best = Some((j, score));
            }
        }
        brain.target = best.map(|(j, _)| j);
    }

    // Threats: the nearest enemy winding up or striking at me.
    let mut threat: Option<(usize, AttackDir, f32)> = None;
    {
        let soldiers = &b.soldiers;
        b.grid.near(me.pos, 4.0, |j| {
            let o = &soldiers[j];
            if !o.alive || o.team == me.team {
                return;
            }
            let Some(dir) = o.action.attacking() else {
                return;
            };
            let d = me.pos - o.pos;
            let dist = d.length();
            if dist > o.melee().reach + 1.2 {
                return;
            }
            if o.forward()
                .dot(Vec3::new(d.x, 0.0, d.z).normalize_or_zero())
                < 0.6
            {
                return;
            }
            if threat.is_none_or(|(_, _, td)| dist < td) {
                threat = Some((j, dir, dist));
            }
        });
    }
    match threat {
        Some((j, _, _)) if brain.threat != Some(j) => {
            brain.threat = Some(j);
            brain.threat_t = 0.0;
            let base = 0.2 + 0.7 * skill + if me.has_shield() { 0.12 } else { 0.0 };
            brain.will_block = b.rng.chance(base.min(0.93));
            let (_, dir, _) = threat.unwrap();
            brain.block_dir = if b.rng.chance(0.25 + 0.7 * skill) {
                dir.mirrored()
            } else {
                *b.rng.pick(&AttackDir::ALL)
            };
        }
        Some((_, dir, _)) => {
            brain.threat_t += DT;
            // A good fighter follows a feint into the real blow.
            if brain.threat_t > 0.3 && b.rng.chance(skill * 0.05) {
                brain.block_dir = dir.mirrored();
            }
        }
        None => {
            brain.threat = None;
        }
    }
    let reaction = 0.32 - 0.22 * skill;
    let blocking = brain.threat.is_some()
        && brain.will_block
        && brain.threat_t > reaction
        && me.wield == Wield::Melee;
    if blocking {
        brain.block_hold = 0.2 + 0.2 * skill;
    } else {
        brain.block_hold -= DT;
    }

    brain.attack_cool -= DT;
    brain.kick_cool -= DT;
    let mut want = Vec2::ZERO;
    let mut face: Option<f32> = None;
    let mut face_pitch = 0.0;
    let pos2 = Vec2::new(me.pos.x, me.pos.z);

    let target = brain.target.map(|t| (t, b.soldiers[t].clone()));
    let mut fighting = false;
    if let (Some((_, t)), Some(m)) = (&target, me.mount) {
        fighting = ride(
            b,
            brain,
            &me,
            t,
            m,
            &mut c,
            &mut want,
            &mut face,
            &mut face_pitch,
        );
    } else if let Some((tj, t)) = &target {
        let to = t.pos - me.pos;
        let dist = Vec2::new(to.x, to.z).length();
        let use_bow = ranged && dist > 9.0;
        if use_bow != (me.wield == Wield::Ranged)
            && !matches!(me.action, Action::Switch { .. })
            && matches!(me.action, Action::Idle)
        {
            c.switch_weapon = true;
        }
        if me.wield == Wield::Ranged && use_bow {
            fighting = true;
            // Shoot while advancing on the objective; close in if too far, step back if too
            // close.
            if dist > 75.0 {
                want = Vec2::new(to.x, to.z).normalize_or_zero();
            } else if dist < 14.0 {
                want = -Vec2::new(to.x, to.z).normalize_or_zero() * 0.6;
            } else if brain.objective < b.points.len() && brain.order.is_none() {
                let p = &b.points[brain.objective];
                let goal = Vec2::new(p.pos.x, p.pos.z) + brain.slot;
                let pos2 = Vec2::new(me.pos.x, me.pos.z);
                if (goal - pos2).length() > POINT_RADIUS * 0.7 && dist > 22.0 {
                    let way = b
                        .nav
                        .direction(p.field, pos2)
                        .unwrap_or((goal - pos2).normalize_or_zero());
                    want = way * 0.8;
                }
            }
            let r = ranged_stats(info.ranged.unwrap_or(RangedWeapon::CompositeBow));
            if brain.aim.is_none() {
                let err = (1.0 - skill) * 0.035 + dist * 0.00012;
                brain.aim = Some((b.rng.normal() * err, b.rng.normal() * err * 0.7));
                brain.aim_hold = r.draw + b.rng.range(0.05, 0.6);
            }
            let (ey, ep) = brain.aim.unwrap_or((0.0, 0.0));
            let aim_point = t.pos + Vec3::Y * 1.2;
            let eye = me.eye();
            let flight = dist / r.speed;
            let lead = aim_point + t.vel * flight * (0.4 + 0.6 * skill);
            let d = lead - eye;
            let dx = Vec2::new(d.x, d.z).length();
            let pitch = ballistic(r.speed, dx, d.y, 9.81).unwrap_or(0.6);
            face = Some(angle_to(eye, lead) + ey);
            face_pitch = pitch + ep;
            let aligned = wrap(face.unwrap_or(0.0) - me.yaw).abs() < 0.06;
            match me.action {
                Action::Aim { t: held } => {
                    c.attack = held < brain.aim_hold;
                    if !c.attack {
                        brain.aim = None;
                    }
                }
                Action::Idle => c.attack = aligned && me.loaded,
                _ => {}
            }
        } else if me.wield == Wield::Melee {
            fighting = dist < 24.0;
            let reach = stats.reach;
            let ideal = reach * 0.78;
            face = Some(angle_to(me.pos, t.pos));
            let dir2 = Vec2::new(to.x, to.z).normalize_or_zero();
            if dist > ideal + 0.35 {
                let rush = if dist > 6.0 { 1.0 } else { 0.85 };
                want = dir2 * rush;
            } else if dist < ideal - 0.45 {
                want = -dir2 * 0.7;
            }
            // Circle the foe.
            brain.strafe_t -= DT;
            if brain.strafe_t <= 0.0 {
                brain.strafe_t = b.rng.range(0.8, 2.6);
                brain.strafe = match b.rng.below(3) {
                    0 => 0.0,
                    1 => 1.0,
                    _ => -1.0,
                };
            }
            if dist < reach + 2.0 {
                want += dir2.perp() * brain.strafe * 0.35;
            }
            // Blows.
            let in_reach = dist < reach + 0.25 && to.y.abs() < 1.4;
            match me.action {
                Action::Ready { dir, t: held } => {
                    let hold = brain.windup.map(|(_, h)| h).unwrap_or(stats.windup);
                    c.attack = held < hold && !(blocking && held < stats.windup * 0.8);
                    if blocking && held < stats.windup * 0.8 {
                        c.block = true;
                        c.block_dir = Some(brain.block_dir);
                    }
                    let _ = dir;
                    if !c.attack {
                        brain.windup = None;
                        brain.attack_cool = b.rng.range(0.35, 1.5) * (1.35 - skill);
                    }
                }
                Action::Idle | Action::Block { .. } if !blocking && brain.block_hold <= 0.0 => {
                    if in_reach && brain.attack_cool <= 0.0 {
                        let dirs: Vec<AttackDir> = AttackDir::ALL
                            .into_iter()
                            .filter(|d| stats.damage[d.index()] > 0.0)
                            .collect();
                        let dir = if stats.damage[AttackDir::Thrust.index()]
                            > stats.damage[AttackDir::Left.index()]
                            && b.rng.chance(0.7)
                        {
                            AttackDir::Thrust
                        } else {
                            *b.rng.pick(&dirs)
                        };
                        let hold = stats.windup + b.rng.range(0.0, 0.45) * (1.2 - skill);
                        brain.windup = Some((dir, hold));
                        c.attack = true;
                        c.attack_dir = Some(dir);
                    } else if in_reach
                        && brain.kick_cool <= 0.0
                        && matches!(t.action, Action::Block { t: bt, .. } if bt > 0.7)
                        && b.rng.chance(0.02 + 0.04 * skill)
                    {
                        c.kick = true;
                        brain.kick_cool = 4.0;
                    }
                }
                _ => {}
            }
            if (blocking || brain.block_hold > 0.0) && !matches!(me.action, Action::Ready { .. }) {
                c.block = true;
                c.block_dir = Some(brain.block_dir);
                c.attack = false;
            }
            let _ = tj;
        }
    }

    if !fighting {
        // Make for the objective.
        brain.aim = None;
        if ranged
            && me.wield == Wield::Melee
            && matches!(me.action, Action::Idle)
            && b.rng.chance(0.02)
        {
            c.switch_weapon = true;
        }
        let leader = b.soldiers[brain.leader].pos;
        let (field, goal) = if let Some(Order::FollowMe) = brain.order {
            // Close about the player, a few paces behind.
            let back = Vec2::new(
                b.soldiers[brain.leader].yaw.sin(),
                b.soldiers[brain.leader].yaw.cos(),
            );
            (
                usize::MAX,
                Vec2::new(leader.x, leader.z) + back * 4.0 + brain.slot * 0.5,
            )
        } else if let Some(Order::Hold(at)) = brain.order {
            (usize::MAX, at + brain.slot * 0.4)
        } else if brain.objective < b.points.len() {
            let p = &b.points[brain.objective];
            (p.field, Vec2::new(p.pos.x, p.pos.z) + brain.slot)
        } else {
            let base = b.spec.bases[ti];
            (b.base_fields[ti], base)
        };
        let to_goal = goal - pos2;
        if to_goal.length() < 3.0 {
            // Hold the ground: mill about a little, watch the likely approach.
            brain.wander_t -= DT;
            if brain.wander_t <= 0.0 {
                brain.wander_t = b.rng.range(2.0, 6.0);
                brain.wander = if b.rng.chance(0.4) {
                    Vec2::new(b.rng.range(-1.0, 1.0), b.rng.range(-1.0, 1.0)) * 0.3
                } else {
                    Vec2::ZERO
                };
            }
            want = brain.wander;
            let enemy_base = b.spec.bases[1 - ti];
            face = Some(angle_to(
                me.pos,
                Vec3::new(enemy_base.x, me.pos.y, enemy_base.y),
            ));
        } else {
            let near_goal = (Vec2::new(goal.x, goal.y) - pos2).length() < POINT_RADIUS + 4.0;
            let dir = if near_goal {
                Some(to_goal.normalize_or_zero())
            } else {
                if field == usize::MAX {
                    Some(to_goal.normalize_or_zero())
                } else {
                    b.nav
                        .direction(field, pos2)
                        .or_else(|| Some(to_goal.normalize_or_zero()))
                }
            };
            if let Some(d) = dir {
                want = d;
                face = Some((-d.x).atan2(-d.y));
            }
            let far_from_enemy = brain.target.is_none();
            c.sprint = far_from_enemy && to_goal.length() > 25.0;
        }
    }

    // Keep a little room from friends.
    {
        let soldiers = &b.soldiers;
        let mut push = Vec2::ZERO;
        b.grid.near(me.pos, 1.5, |j| {
            if j == i {
                return;
            }
            let o = &soldiers[j];
            if !o.alive || o.team != me.team {
                return;
            }
            let d = Vec2::new(me.pos.x - o.pos.x, me.pos.z - o.pos.z);
            let l = d.length();
            if l < 1.1 && l > 1e-3 {
                push += d / l * (1.1 - l);
            }
        });
        want += push * 1.2;
    }

    // Unstick.
    if want.length() > 0.3 {
        let moved = (me.pos - brain.last_pos).length();
        if moved < 0.01 {
            brain.stuck_t += DT;
        } else {
            brain.stuck_t = (brain.stuck_t - DT * 2.0).max(0.0);
        }
        if brain.stuck_t > 0.8 {
            brain.stuck_t = 0.0;
            brain.unstick_t = 0.9;
            let side = if b.rng.chance(0.5) { 1.0 } else { -1.0 };
            brain.unstick = want.normalize_or_zero().perp() * side;
            c.jump = b.rng.chance(0.3);
        }
    }
    brain.last_pos = me.pos;
    if brain.unstick_t > 0.0 {
        brain.unstick_t -= DT;
        want = brain.unstick + want * 0.3;
    }

    // Turn and convert to local movement.
    let turn_rate = (4.0 + 6.0 * skill) * DT;
    if let Some(f) = face {
        brain.yaw = turn_toward(brain.yaw, f, turn_rate);
    }
    brain.pitch += (face_pitch - brain.pitch) * 0.2;
    c.yaw = brain.yaw;
    c.pitch = brain.pitch;
    let fwd = Vec2::new(-c.yaw.sin(), -c.yaw.cos());
    let right = Vec2::new(c.yaw.cos(), -c.yaw.sin());
    let w = if want.length() > 1.0 {
        want.normalize()
    } else {
        want
    };
    c.movement = Vec2::new(w.dot(right), w.dot(fwd));
    if let Some(m) = me.mount {
        // A horse is steered, not walked: rein toward the wanted way, pace by how far off it is.
        let moving = want.length() > 0.15;
        let desired = if moving {
            (-want.x).atan2(-want.y)
        } else {
            m.heading
        };
        let diff = wrap(desired - m.heading);
        let pace = if !moving {
            0.0
        } else if diff.abs() > 1.6 {
            0.35
        } else {
            w.length().max(0.6)
        };
        c.movement = Vec2::new((-diff * 2.5).clamp(-1.0, 1.0), pace);
        if brain.unstick_t > 0.0 {
            // Stalled against a wall or a press of men: back the horse and wheel it.
            c.movement = Vec2::new(brain.strafe.signum().max(0.0) * 2.0 - 1.0, -1.0);
        }
        c.jump = false;
    }
    c
}

/// The launch elevation that carries a missile at `speed` over horizontal distance `dx` to a
/// height difference `dy` (the flatter of the two arcs).
pub fn ballistic(speed: f32, dx: f32, dy: f32, g: f32) -> Option<f32> {
    let v2 = speed * speed;
    let disc = v2 * v2 - g * (g * dx * dx + 2.0 * dy * v2);
    if disc < 0.0 || dx < 1e-3 {
        return None;
    }
    Some(((v2 - disc.sqrt()) / (g * dx)).atan())
}

/// A rider's fight with `t`: lancers charge through and wheel about, sabre riders cut as they
/// pass, horse archers circle at a bowshot and loose. Writes the wanted way and the look;
/// returns whether it is fighting (else it rides for its objective).
#[allow(clippy::too_many_arguments)]
fn ride(
    b: &mut Battle,
    brain: &mut Brain,
    me: &Soldier,
    t: &Soldier,
    m: Mount,
    c: &mut Controls,
    want: &mut Vec2,
    face: &mut Option<f32>,
    face_pitch: &mut f32,
) -> bool {
    let info = me.info();
    let stats = me.melee();
    let to = t.pos - me.pos;
    let dist = Vec2::new(to.x, to.z).length();
    let dir2 = Vec2::new(to.x, to.z).normalize_or_zero();
    let heading = Vec2::new(-m.heading.sin(), -m.heading.cos());
    let skill = brain.skill;
    let archer = info.ranged.is_some() && me.ammo + me.loaded as u32 > 0;
    if archer {
        if me.wield != Wield::Ranged && matches!(me.action, Action::Idle) {
            c.switch_weapon = true;
        }
        // Circle at a bowshot: away when pressed, closer when far, around otherwise.
        let around = dir2.perp() * brain.strafe.signum().max(0.5);
        *want = if dist < 18.0 {
            (-dir2 + around * 0.6).normalize_or_zero()
        } else if dist > 48.0 {
            (dir2 + around * 0.3).normalize_or_zero()
        } else {
            around
        };
        c.sprint = dist < 14.0;
        brain.strafe_t -= DT;
        if brain.strafe_t <= 0.0 {
            brain.strafe_t = b.rng.range(5.0, 12.0);
            brain.strafe = if b.rng.chance(0.5) { 1.0 } else { -1.0 };
        }
        if me.wield == Wield::Ranged && dist < 75.0 {
            let r = ranged_stats(info.ranged.unwrap_or(RangedWeapon::CompositeBow));
            if brain.aim.is_none() {
                let err = (1.0 - skill) * 0.04 + dist * 0.00015 + 0.01;
                brain.aim = Some((b.rng.normal() * err, b.rng.normal() * err * 0.7));
                brain.aim_hold = r.draw + b.rng.range(0.05, 0.4);
            }
            let (ey, ep) = brain.aim.unwrap_or((0.0, 0.0));
            let eye = me.eye();
            let aim_point = t.pos + Vec3::Y * (1.2 + t.rise());
            let lead = aim_point + (t.vel - me.vel) * (dist / r.speed) * (0.4 + 0.6 * skill);
            let d = lead - eye;
            let pitch = ballistic(r.speed, Vec2::new(d.x, d.z).length(), d.y, 9.81).unwrap_or(0.5);
            *face = Some(angle_to(eye, lead) + ey);
            *face_pitch = pitch + ep;
            let aligned = wrap(face.unwrap_or(0.0) - me.yaw).abs() < 0.08;
            match me.action {
                Action::Aim { t: held } => {
                    c.attack = held < brain.aim_hold;
                    if !c.attack {
                        brain.aim = None;
                    }
                }
                Action::Idle => c.attack = aligned && me.loaded,
                _ => {}
            }
        } else {
            *face = Some((-want.x).atan2(-want.y));
        }
        return true;
    }
    // Shock: ride at the foe, through and beyond, then wheel about.
    if me.wield != Wield::Melee && matches!(me.action, Action::Idle) {
        c.switch_weapon = true;
    }
    brain.pass_t -= DT;
    let ahead = heading.dot(dir2);
    if dist < 3.0 && brain.pass_t <= 0.0 {
        brain.pass_t = b.rng.range(1.6, 2.6);
    }
    if brain.pass_t > 0.0 {
        *want = heading;
        c.sprint = true;
    } else {
        let lead = Vec2::new(t.vel.x, t.vel.z) * (dist / m.speed.max(3.0)).min(1.0) * 0.5;
        *want = (dir2 * dist + lead).normalize_or_zero();
        c.sprint = dist > 6.0 || stats.reach > 2.0;
    }
    *face = Some(angle_to(me.pos, t.pos));
    if info.melee == MeleeWeapon::Lance {
        // Couch the lance for the charge; it strikes by itself at the gallop.
        let charging = dist < 26.0 && ahead > 0.3 && brain.pass_t <= 0.0;
        c.attack =
            charging && m.speed > 3.5 && matches!(me.action, Action::Idle | Action::Ready { .. });
        c.attack_dir = Some(AttackDir::Thrust);
        *face = Some(m.heading);
    } else {
        // Cut on the side the foe passes.
        let side = Vec2::new(-heading.y, heading.x).dot(dir2);
        let dir = if side > 0.0 {
            AttackDir::Left
        } else {
            AttackDir::Right
        };
        match me.action {
            Action::Idle if dist < 7.0 && ahead > 0.0 && brain.attack_cool <= 0.0 => {
                c.attack = true;
                c.attack_dir = Some(dir);
            }
            Action::Ready { t: held, .. } => {
                c.attack = !(dist < stats.reach + 1.0 && held >= stats.windup) && held < 2.5;
                if !c.attack {
                    brain.attack_cool = b.rng.range(0.6, 1.4);
                }
            }
            _ => {}
        }
    }
    true
}

/// What the player can command the men around him.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// Close about the player and go where he goes.
    FollowMe,
    /// Hold this ground and fight only what comes to it.
    Hold(Vec2),
    /// Fall upon the nearest enemy, wherever he is.
    Charge,
}
