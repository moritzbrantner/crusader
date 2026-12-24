//! One battle being played: the player's hand in it, the fixed steps, and what its events mean to
//! him.

use glam::{Vec2, Vec3, Vec4};
use render_engine::world::World;
use winit::keyboard::KeyCode;

use crusader_sim::battle::{Event, TICK, team_index};
use crusader_sim::soldier::*;
use crusader_sim::{Battle, BattleConfig};

use crate::assets::Assets;
use crate::fx::Effects;
use crate::input::Input;
use crate::scenery::Scenery;
use crate::sound::Cue;
use crate::ui::Ui;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    FirstPerson,
    Shoulder,
    /// Looking at the player from in front (captures and inspection).
    Front,
}

pub struct Message {
    pub text: String,
    pub color: Vec4,
    pub t: f32,
}

/// Local frames can be shorter than a simulation tick.
#[derive(Default)]
struct Presses {
    jump: bool,
    attack: bool,
    block: bool,
    kick: bool,
    switch: bool,
}

impl Presses {
    fn record(&mut self, input: Controls) {
        self.jump |= input.jump;
        self.attack |= input.attack;
        self.block |= input.block;
        self.kick |= input.kick;
        self.switch |= input.switch_weapon;
    }

    fn consume(&mut self, mut held: Controls) -> Controls {
        held.jump = std::mem::take(&mut self.jump);
        held.attack |= std::mem::take(&mut self.attack);
        held.block |= std::mem::take(&mut self.block);
        held.kick = std::mem::take(&mut self.kick);
        held.switch_weapon = std::mem::take(&mut self.switch);
        held
    }
}

/// One battle being played.
pub struct Session {
    pub battle: Battle,
    pub scenery: Scenery,
    pub acc: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub mode: CameraMode,
    /// Recent mouse motion, for the direction of blows and blocks.
    pub swing_hint: Vec2,
    pub last_dir: AttackDir,
    pub messages: Vec<Message>,
    pub hit_marker: f32,
    pub hit_kill: bool,
    pub hurt_flash: f32,
    pub hit_from: Vec3,
    pub guard_feedback: Option<(&'static str, f32)>,
    pending: Presses,
    pub paused: bool,
    pub show_scores: bool,
    pub spawn_choice: usize,
    pub class_choice: Class,
    pub death_t: f32,
    pub map_texture: render_engine::world::TextureId,
    pub cues: Vec<Cue>,
    pub autopilot: bool,
    pub ended_t: f32,
    pub incoming: Option<(AttackDir, f32)>,
    pub last_cam: (Vec3, Vec3),
    pub leave_requested: bool,
    /// The last frame's length, for animation.
    pub frame_dt: f32,
    /// A camera held still (inspection captures).
    pub fixed_camera: Option<(Vec3, Vec3)>,
    pub hide_hud: bool,
    /// The player's options (mouse, field of view, ...), changed from the pause screen too.
    pub options: crate::settings::Options,
    /// The training ground's lessons, when this is training.
    pub drill: Option<crate::training::Drill>,
    /// The campaign battle (index into [`crate::campaign::BATTLES`]) this is, if any.
    pub campaign: Option<usize>,
    /// Whether the pause screen shows the options.
    pub options_open: bool,
    /// Smoothed frames per second, for the counter.
    pub fps: f32,
    /// Whether this battle's outcome has been written to the campaign.
    pub recorded: bool,
    /// The link to the host, when the battle is fought over the network.
    pub remote: Option<crate::net::Remote>,
}

/// A battle ready to play: the simulation, its scenery in the world and its map.
pub fn make_session(
    world: &mut World,
    assets: &Assets,
    config: BattleConfig,
    autopilot: bool,
    class: Option<Class>,
) -> Session {
    let mut battle = Battle::new(config);
    battle.autopilot = autopilot;
    let veg = &assets.vegetation;
    let skip = |k| veg.as_ref().is_some_and(|v| v.draws(k));
    let scenery = Scenery::build(
        world,
        &assets.mats,
        &battle.terrain,
        &battle.layout,
        &skip,
        assets.houses.as_ref(),
    );
    let map_texture = crate::hud::map_texture(world, &battle);
    let player_class = battle.player_class;
    let yaw = {
        let b = battle.spec.bases[team_index(config.player_team)];
        (b.x).atan2(b.y)
    };
    let mut session = Session {
        battle,
        scenery,
        acc: 0.0,
        yaw,
        pitch: 0.0,
        mode: CameraMode::FirstPerson,
        swing_hint: Vec2::ZERO,
        last_dir: AttackDir::Right,
        messages: Vec::new(),
        hit_marker: 0.0,
        hit_kill: false,
        hurt_flash: 0.0,
        hit_from: Vec3::ZERO,
        guard_feedback: None,
        pending: Presses::default(),
        paused: false,
        show_scores: false,
        spawn_choice: 0,
        class_choice: player_class,
        death_t: 10.0,
        map_texture,
        cues: Vec::new(),
        autopilot,
        ended_t: 0.0,
        incoming: None,
        last_cam: (Vec3::ZERO, Vec3::NEG_Z),
        leave_requested: false,
        frame_dt: 1.0 / 60.0,
        fixed_camera: None,
        hide_hud: false,
        options: crate::settings::Settings::open(None).options(),
        drill: None,
        campaign: None,
        options_open: false,
        fps: 60.0,
        recorded: false,
        remote: None,
    };
    session.spawn_choice = session.battle.points.len();
    if autopilot {
        let class = class.unwrap_or(session.class_choice);
        session.battle.spawn_player(class, session.spawn_choice);
    }
    session
}

fn dir_from(hint: Vec2, last: AttackDir) -> AttackDir {
    if hint.length() < 3.0 {
        return last;
    }
    if hint.y.abs() > hint.x.abs() * 0.8 {
        if hint.y < 0.0 {
            AttackDir::Overhead
        } else {
            AttackDir::Thrust
        }
    } else if hint.x > 0.0 {
        AttackDir::Right
    } else {
        AttackDir::Left
    }
}

/// Input and simulation for a battle frame; true when the player leaves the battle.
#[allow(clippy::too_many_arguments)]
pub fn battle_frame(
    s: &mut Session,
    assets: &mut Assets,
    world: &mut World,
    input: &Input,
    dt: f32,
    ui: &mut Ui,
    now: f32,
) -> bool {
    let sensitivity = s.options.sensitivity
        * if matches!(s.battle.player().hands.action, Action::Aim { .. }) {
            s.options.aim_scale as f32 / 100.
        } else {
            1.
        };
    let invert = if s.options.invert_y { -1.0 } else { 1.0 };
    let _ = ui;
    s.frame_dt = dt.min(0.1);
    if input.focus_lost {
        s.paused = true;
        s.swing_hint = Vec2::ZERO;
    }
    if input.hit(KeyCode::Escape) {
        if s.options_open {
            s.options_open = false;
        } else {
            s.paused = !s.paused;
        }
    }
    use crate::bindings::Context;
    let alive = s.battle.player().vitals.alive;
    let context = if s.paused || s.autopilot || s.battle.winner.is_some() {
        Context::Inactive
    } else if alive {
        Context::Combat
    } else {
        Context::Deployment
    };
    let keys = &mut assets.bindings;
    keys.tick(input, context, now);
    s.show_scores = keys.held("scores");
    if keys.pressed("skip")
        && let Some(d) = &mut s.drill
    {
        d.skip();
    }
    if context == Context::Combat && keys.pressed("view") {
        s.mode = match s.mode {
            CameraMode::FirstPerson => CameraMode::Shoulder,
            CameraMode::Shoulder | CameraMode::Front => CameraMode::FirstPerson,
        };
    }
    if context == Context::Combat {
        s.yaw -= input.mouse_delta.x * sensitivity;
        s.pitch = (s.pitch - input.mouse_delta.y * sensitivity * invert).clamp(-1.4, 1.4);
    }
    // Direction of blows: recent mouse motion, faded over a tenth of a second.
    s.swing_hint = s.swing_hint * (-dt / 0.12).exp() + input.mouse_delta;
    let mut c = Controls {
        yaw: s.yaw,
        pitch: s.pitch,
        ..Controls::default()
    };
    if context == Context::Combat {
        c.movement = keys.movement();
        c.sprint = keys.held("sprint");
        c.jump = keys.pressed("jump");
        c.attack = keys.held("attack") || keys.pressed("attack");
        c.block = keys.held("guard") || keys.pressed("guard");
        if keys.pressed("attack")
            || keys.pressed("guard")
            || (c.block && s.swing_hint.length() > 6.)
        {
            s.last_dir = dir_from(s.swing_hint, s.last_dir);
        }
        c.attack_dir = Some(s.last_dir);
        c.block_dir = Some(s.last_dir);
        c.kick = keys.pressed("kick");
        // Orders to the men around (Mount & Blade's F1 to F3).
        use crusader_sim::ai::Order;
        for (key, order, shout) in [
            ("follow", Order::FollowMe, "Follow me!"),
            ("hold", Order::Hold(Vec2::ZERO), "Hold this ground!"),
            ("charge", Order::Charge, "Charge!"),
        ] {
            if keys.pressed(key) {
                if let Some(r) = &mut s.remote {
                    r.order(order);
                    s.messages.push(Message {
                        text: shout.to_string(),
                        color: Vec4::new(0.95, 0.9, 0.7, 1.0),
                        t: 0.0,
                    });
                    continue;
                }
                let heard = s.battle.order(order);
                let text = if heard == 0 {
                    format!("{shout}  (no one hears you)")
                } else {
                    format!("{shout}  {heard} men obey")
                };
                s.messages.push(Message {
                    text,
                    color: Vec4::new(0.95, 0.9, 0.7, 1.0),
                    t: 0.0,
                });
                if order == Order::Charge {
                    s.cues.push(Cue::Horn);
                }
            }
        }
        if keys.pressed("engine") {
            if let Some(remote) = &mut s.remote {
                remote.command(crusader_sim::wire::OrderKind::FireEngine);
            } else {
                s.battle.fire_engine(s.battle.player, s.yaw);
            }
        }
        c.switch_weapon = keys.pressed("switch");
    }
    // Keep a soldier's input across the ticks of this frame, but presses only once.
    if s.remote.is_none() && alive && !s.paused && !s.autopilot {
        s.pending.record(c);
    } else {
        s.pending = Presses::default();
    }
    let previous_capacity = s.battle.player().command().capacity;
    // A solo battle waits for the first deployment. Network hosts keep ticking.
    if s.remote.is_none()
        && !alive
        && s.battle.player().record.deaths == 0
        && !s.autopilot
        && s.drill.is_none()
    {
        s.acc = 0.;
        return !s.paused && crate::hud::input(s, assets, world, input);
    }
    s.acc += dt.min(0.1);
    let mut steps = 0;
    if let Some(r) = &mut s.remote {
        // Over the network: the host ticks the battle; this frame's controls go to it.
        let controls = if s.paused {
            Controls {
                yaw: s.yaw,
                pitch: s.pitch,
                ..Controls::default()
            }
        } else {
            c
        };
        let events = r.frame(&mut s.battle, controls, dt);
        s.battle.events.extend(events);
        handle_events(s, assets, world);
        s.acc = 0.0;
    }
    while s.remote.is_none() && s.acc >= TICK && !s.paused {
        s.acc -= TICK;
        s.battle.player_controls = s.pending.consume(c);
        s.battle.tick();
        steps += 1;
        handle_events(s, assets, world);
        if let Some(d) = &mut s.drill {
            d.update(&mut s.battle, TICK);
            if std::mem::take(&mut d.advanced) {
                s.cues.push(Cue::Captured(true));
            }
        }
        if steps > 6 {
            s.acc = 0.0;
            break;
        }
    }
    if let Some((_, remaining)) = &mut s.guard_feedback {
        *remaining -= dt;
        if *remaining <= 0.0 {
            s.guard_feedback = None;
        }
    }
    if s.paused {
        s.acc = 0.0;
    }
    // Keep the camera's yaw on the body when a brain drives it.
    if s.autopilot && s.battle.player().vitals.alive {
        s.yaw = s.battle.player().motion.yaw;
        s.pitch = s.battle.player().motion.pitch;
    }
    s.hit_marker = (s.hit_marker - dt).max(0.0);
    s.hurt_flash = (s.hurt_flash - dt * 1.5).max(0.0);
    for m in &mut s.messages {
        m.t += dt;
    }
    s.messages.retain(|m| m.t < 5.0);
    if !s.battle.player().vitals.alive {
        s.death_t += dt;
        // A soldier fighting by his own brain goes back in by himself.
        if s.autopilot && s.death_t > 4.0 && s.battle.winner.is_none() {
            let class = s.class_choice;
            if s.battle.spawn_player(class, s.spawn_choice) {
                s.yaw = s.battle.player().motion.yaw;
                s.pitch = 0.0;
            }
        }
    } else {
        s.death_t = 0.0;
    }
    let command = s.battle.player().command();
    if command.capacity > previous_capacity && s.drill.is_none() && !s.autopilot {
        s.messages.push(Message {
            text: format!(
                "Promoted to {}   ·   Command {} troops within {:.0} m",
                command.title, command.capacity, command.range
            ),
            color: Vec4::new(1., 0.86, 0.55, 1.),
            t: 0.,
        });
    }
    if s.battle.winner.is_some() {
        s.ended_t += dt;
    }
    // The blow coming at the player, for the HUD's warning.
    s.incoming = None;
    let me = s.battle.player();
    if me.vitals.alive {
        for o in &s.battle.soldiers {
            if !o.vitals.alive || o.role.team == me.role.team {
                continue;
            }
            if let Some(dir) = o.hands.action.attacking() {
                let d = me.motion.pos - o.motion.pos;
                if d.length() < o.melee().reach + 1.0
                    && o.motion.forward().dot(d.normalize_or_zero()) > 0.6
                {
                    let k = match o.hands.action {
                        Action::Ready { t, .. } => (t / o.melee().windup).min(1.0) * 0.6,
                        _ => 1.0,
                    };
                    if s.incoming.is_none_or(|(_, strength)| k > strength) {
                        s.incoming = Some((dir, k));
                    }
                }
            }
        }
    }
    let _ = now;
    crate::hud::input(s, assets, world, input)
}

fn handle_events(s: &mut Session, assets: &mut Assets, world: &mut World) {
    let player = s.battle.player;
    let events: Vec<Event> = std::mem::take(&mut s.battle.events);
    for e in events {
        if let Some(d) = &mut s.drill {
            d.observe(&s.battle, &e);
        }
        let soldier = |i: usize| s.battle.soldiers.at(i);
        let away = |from: usize, to: usize| {
            (soldier(to).motion.pos - soldier(from).motion.pos).normalize_or_zero()
        };
        match e {
            Event::Hit {
                attacker,
                victim,
                pos,
                damage,
                ranged,
                part,
                ..
            } => {
                if part != BodyPart::Horse {
                    let push = away(attacker, victim) * (damage * 0.045).min(2.2);
                    assets.figures.jolt(victim, push);
                }
                Effects::burst(world, assets.fx.blood, (damage * 0.6) as u32 + 6, pos);
                if attacker == player {
                    s.hit_marker = 0.25;
                    s.hit_kill = !soldier(victim).vitals.alive;
                }
                if victim == player {
                    s.hit_from = soldier(attacker).motion.pos - soldier(player).motion.pos;
                    s.hurt_flash = (s.hurt_flash + damage / 60.0).min(1.0);
                }
                s.cues.push(if ranged {
                    Cue::ArrowFlesh(pos)
                } else {
                    Cue::Flesh(pos, damage)
                });
            }
            Event::Blocked {
                pos,
                shield,
                attacker,
                defender,
                parry,
            } => {
                let way = away(attacker, defender);
                assets.figures.jolt(defender, way * 0.8);
                assets.figures.jolt(attacker, way * -0.7);
                if defender == player && parry {
                    s.guard_feedback = Some(("Parry · Counter now", 0.85));
                } else if attacker == player {
                    s.guard_feedback = Some((if parry { "Parried" } else { "Blocked" }, 0.55));
                }
                Effects::burst(world, assets.fx.sparks, if shield { 6 } else { 16 }, pos);
                s.cues.push(if shield {
                    Cue::ShieldBlock(pos)
                } else {
                    Cue::SteelBlock(pos)
                });
            }
            Event::Clang { pos, .. } => {
                Effects::burst(world, assets.fx.sparks, 10, pos);
                Effects::burst(world, assets.fx.dust, 3, pos);
                s.cues.push(Cue::Clang(pos));
            }
            Event::Kick {
                attacker,
                victim,
                pos,
            } => {
                let push = away(attacker, victim) * 1.6;
                assets.figures.jolt(victim, push);
                s.cues.push(Cue::Kick(pos));
            }
            Event::Shot { pos, bolt, .. } => s.cues.push(if bolt {
                Cue::Crossbow(pos)
            } else {
                Cue::Bow(pos)
            }),
            Event::Swing { pos, heavy, .. } => s.cues.push(Cue::Swing(pos, heavy)),
            Event::MissileStuck {
                pos,
                on_shield,
                soldier,
            } => {
                if soldier.is_none() {
                    Effects::burst(world, assets.fx.dust, 2, pos);
                    s.cues.push(Cue::ArrowGround(pos));
                } else if on_shield {
                    s.cues.push(Cue::ArrowShield(pos));
                }
            }
            Event::Death {
                victim,
                killer,
                pos,
            } => {
                Effects::burst(world, assets.fx.dust, 5, pos + Vec3::Y * 0.2);
                s.cues.push(Cue::Death(pos));
                if victim == player {
                    s.death_t = 0.0;
                    let by = killer
                        .map(|k| soldier(k).persona.name.clone())
                        .unwrap_or_else(|| "the battle".into());
                    s.messages.push(Message {
                        text: format!("Slain by {by}"),
                        color: Vec4::new(0.9, 0.3, 0.25, 1.0),
                        t: 0.0,
                    });
                    s.spawn_choice = s.battle.points.len();
                }
                if killer == Some(player) {
                    let name = soldier(victim).persona.name.clone();
                    s.messages.push(Message {
                        text: format!("You slew {name}"),
                        color: Vec4::new(0.95, 0.85, 0.6, 1.0),
                        t: 0.0,
                    });
                }
            }
            Event::Captured { point, team } => {
                let name = s.battle.points[point].name;
                let me = s.battle.player().role.team;
                let (text, color) = match team {
                    Some(t) if t == me => (format!("{name} taken"), Vec4::new(0.6, 0.9, 0.55, 1.0)),
                    Some(_) => (
                        format!("{name} lost to the enemy"),
                        Vec4::new(0.95, 0.4, 0.3, 1.0),
                    ),
                    None => (
                        format!("{name} neutralised"),
                        Vec4::new(0.9, 0.85, 0.7, 1.0),
                    ),
                };
                s.messages.push(Message {
                    text,
                    color,
                    t: 0.0,
                });
                s.cues.push(Cue::Captured(team == Some(me)));
            }
            Event::Wave { team } => {
                if team == s.battle.player().role.team {
                    s.cues.push(Cue::Horn);
                }
            }
            Event::Victory { team } => {
                s.cues
                    .push(Cue::Victory(team == s.battle.player().role.team));
            }
            Event::ShieldBroken { soldier, pos } => {
                Effects::burst(world, assets.fx.dust, 10, pos);
                Effects::burst(world, assets.fx.sparks, 6, pos);
                s.cues.push(Cue::ShieldBlock(pos));
                s.cues.push(Cue::Clang(pos));
                if soldier == player {
                    s.messages.push(Message {
                        text: "Your shield splinters".into(),
                        color: Vec4::new(0.95, 0.5, 0.3, 1.0),
                        t: 0.0,
                    });
                }
            }
            Event::StoneImpact { pos } => {
                Effects::burst(world, assets.fx.dust, 65, pos + Vec3::Y * 0.4);
                s.cues.push(Cue::ShieldBlock(pos));
            }
            Event::Dismounted { soldier, pos } => {
                Effects::burst(world, assets.fx.dust, 8, pos + Vec3::Y * 0.3);
                s.cues.push(Cue::Death(pos));
                if soldier == player {
                    s.messages.push(Message {
                        text: "Your mount is down".into(),
                        color: Vec4::new(0.95, 0.5, 0.3, 1.0),
                        t: 0.0,
                    });
                }
            }
            Event::Spawn { soldier } if soldier == player => {
                // Look where the soldier faces as he takes the field.
                s.yaw = s.battle.soldiers.at(soldier).motion.yaw;
                s.pitch = 0.0;
            }
            Event::Jump { .. } | Event::Spawn { .. } => {}
        }
    }
}

/// What a finished battle leaves behind: the campaign's progress, the training done.
pub fn record(settings: &mut crate::settings::Settings, s: &Session) {
    if let Some(d) = &s.drill
        && d.done()
    {
        settings.set_trained();
    }
    if let (Some(index), Some(winner)) = (s.campaign, s.battle.winner) {
        let c = settings.campaign();
        if c.next == index {
            let me = s.battle.player();
            let won = winner == me.role.team;
            let (kills, deaths) = (me.record.kills, me.record.deaths);
            settings.set_campaign(crate::campaign::after_battle(c, won, kills, deaths));
        }
    }
}

/// Deploys the player as `class` at spawn option `choice`: at once in a local battle, by asking
/// the host over the network.
pub fn request_spawn(s: &mut Session, class: Class, choice: usize) {
    if let Some(r) = &mut s.remote {
        r.request_spawn(class, choice);
        s.cues.push(Cue::Click);
        return;
    }
    if s.battle.spawn_player(class, choice) {
        s.yaw = s.battle.player().motion.yaw;
        s.pitch = 0.0;
        s.cues.push(Cue::Click);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_frames_keep_presses_until_one_tick_consumes_them() {
        let mut pending = Presses::default();
        pending.record(Controls {
            jump: true,
            attack: true,
            block: true,
            kick: true,
            ..Controls::default()
        });
        pending.record(Controls {
            switch_weapon: true,
            ..Controls::default()
        });
        let held = Controls {
            sprint: true,
            ..Controls::default()
        };
        let first = pending.consume(held);
        assert!(first.jump && first.attack && first.block);
        assert!(first.kick && first.switch_weapon && first.sprint);
        let next = pending.consume(held);
        assert!(!next.jump && !next.attack && !next.block);
        assert!(!next.kick && !next.switch_weapon && next.sprint);
    }
}
