//! Scenes set up to be looked at: every class in a row, two men fighting, and a battle played
//! through the real input path.

use glam::Vec2;
use render_engine::world::World;

use super::save;
use crate::args::{Args, Near};
use crate::bindings;
use crate::game::{Game, Screen};
use crate::input::Input;
use crate::session::Session;

/// Where to stand, and what to look at, to see a prop or block of the field by its name.
pub(super) fn before(s: &Session, near: &Near) -> Option<(glam::Vec3, glam::Vec3)> {
    let named = |kind: &dyn std::fmt::Debug| {
        let kind = format!("{kind:?}").to_lowercase();
        kind.split('(').next() == Some(near.name.as_str())
    };
    let battle = &s.battle;
    let props = battle.layout.props.iter().filter(|p| named(&p.kind));
    let blocks = battle.layout.blocks.iter().filter(|b| named(&b.kind));
    // An arrow that has struck something is named `arrow`.
    let arrows = battle.stuck.iter().filter(|_| near.name == "arrow");
    let (at, yaw) = props
        .map(|p| (p.pos + glam::Vec3::Y, p.yaw))
        .chain(blocks.map(|b| (b.center, b.yaw)))
        .chain(arrows.map(|a| (a.pos - a.dir * 0.3, 0.0)))
        .nth(near.nth)?;
    let bearing = yaw + near.bearing.to_radians();
    let mut eye = at + glam::Vec3::new(bearing.sin(), 0.0, bearing.cos()) * near.distance;
    eye.y = battle.terrain.height(eye.x, eye.z) + near.height;
    Some((eye, at))
}

/// Lets the engine `near` names throw a stone, whatever its battery is about.
pub(super) fn throw(s: &mut Session, near: &Near) {
    use crusader_sim::layout::PropKind;
    let b = &mut s.battle;
    let mut engine = b.layout.props.iter().filter(|p| match p.kind {
        PropKind::Trebuchet => near.name == "trebuchet",
        PropKind::Mangonel => near.name == "mangonel",
        _ => false,
    });
    if let Some(p) = engine.nth(near.nth) {
        let heavy = p.kind == PropKind::Trebuchet;
        let ahead = glam::Vec3::new(p.yaw.sin(), 0.0, p.yaw.cos());
        b.stone = Some(crusader_sim::siege::Stone {
            from: p.pos + glam::Vec3::Y * if heavy { 6.0 } else { 3.0 },
            target: p.pos + ahead * if heavy { 150.0 } else { 90.0 },
            launched: b.time,
            heavy,
        });
    }
}

/// Stands one soldier of every class in a row before a still camera, frozen in `pose`
/// (idle, ready, swing, block, aim, ride, dead), for inspecting the figures; `close` before one of
/// them.
pub(super) fn lineup(s: &mut Session, pose: &str, close: Option<crusader_sim::soldier::Class>) {
    use crusader_sim::soldier::{Action, AttackDir, Class, Side, Wield, class_info, melee_stats};
    let b = &mut s.battle;
    let at = b.points[1].pos;
    let classes = [
        Class::Knight,
        Class::Sergeant,
        Class::Crossbowman,
        Class::Hospitaller,
        Class::Mamluk,
        Class::Spearman,
        Class::Archer,
        Class::Ghulam,
        Class::Templar,
        Class::HorseArcher,
        Class::CamelArcher,
    ];
    for mut s in &mut b.soldiers {
        s.vitals.alive = false;
    }
    b.corpses.clear();
    for (k, class) in classes.into_iter().enumerate() {
        let i = if k < 4 || k == 8 {
            k + 1
        } else {
            b.config.army_size + k - 3
        };
        let x = (k as f32 - 5.0) * 2.0;
        let p = glam::Vec3::new(at.x + x, b.terrain.height(at.x + x, at.z) + 0.02, at.z);
        let mut sol = b.soldiers.at_mut(i);
        sol.vitals.alive = true;
        sol.role.class = class;
        *sol.motion = crusader_sim::army::Motion {
            pos: p,
            prev_pos: p,
            vel: glam::Vec3::ZERO,
            yaw: 0.0,
            prev_yaw: 0.0,
            pitch: 0.0,
            grounded: true,
            ..*sol.motion
        };
        sol.saddle.mount = class.mounted().then_some(crusader_sim::soldier::Mount {
            health: 100.0,
            heading: 0.0,
            speed: if pose == "ride" { 7.5 } else { 0.0 },
            trample_t: 1.0,
            gait: 0.0,
        });
        let info = class_info(class);
        sol.hands.wield = if info.ranged.is_some() && pose == "aim" {
            Wield::Ranged
        } else {
            Wield::Melee
        };
        let dirs = [
            AttackDir::Slash(Side::RIGHT),
            AttackDir::Slash(Side::LEFT),
            AttackDir::Slash(Side::from_degrees(135.0)),
            AttackDir::Stab { high: k % 8 > 3 },
        ];
        let dir = melee_stats(info.melee).able(dirs[k % dirs.len()], class.mounted());
        sol.hands.action = match pose {
            "ready" => Action::Ready { dir, t: 1.0 },
            "swing" => Action::Swing {
                dir,
                t: 0.17,
                charge: 0.0,
                led: 0,
            },
            "block" => Action::Block {
                dir: dirs[k % 4].guard(),
                t: 1.0,
            },
            "aim" => Action::Aim { t: 1.0 },
            _ => Action::Idle,
        };
    }
    if pose == "dead" {
        for mut sol in &mut b.soldiers {
            if !std::mem::take(&mut sol.vitals.alive) {
                continue;
            }
            let body = crusader_sim::battle::Corpse {
                team: sol.role.team,
                class: sol.role.class,
                look: sol.persona.look,
                pos: sol.motion.pos,
                yaw: sol.motion.yaw,
                fall: glam::Vec3::new(0.4, 0.0, -0.9),
                died_at: b.time - 9.0,
                horse: false,
            };
            b.corpses.push(body);
            if sol.saddle.mount.is_some() {
                b.corpses.push(crusader_sim::battle::Corpse {
                    horse: true,
                    ..body
                });
            }
        }
    }
    b.player = b.config.army_size + 7;
    s.paused = true;
    s.hide_hud = true;
    s.fixed_camera = Some((
        at + glam::Vec3::new(0.0, 1.9, -9.5),
        at + glam::Vec3::new(0.0, 1.1, 0.0),
    ));
    if let Some(k) = close.and_then(|c| classes.iter().position(|x| *x == c)) {
        let x = at.x + (k as f32 - 5.0) * 2.0;
        let feet = glam::Vec3::new(x, b.terrain.height(x, at.z), at.z);
        let (from, up) = if classes[k].mounted() {
            (glam::Vec3::new(1.6, 1.9, -3.4), 1.35)
        } else {
            (glam::Vec3::new(0.7, 1.5, -1.9), 1.0)
        };
        s.fixed_camera = Some((feet + from, feet + glam::Vec3::Y * up));
    }
}

/// Plays a battle through the real input path: deploy with Space, turn with mouse motion toward
/// the nearest enemy, advance with W, wind blows with a flick of the mouse and the left button.
pub(super) fn scripted(
    game: &mut Game,
    world: &mut World,
    gpu: &render_engine::headless::Headless,
    viewport: &mut render_engine::renderer::Viewport,
    size: Vec2,
    args: &Args,
    path: &str,
) {
    use winit::keyboard::KeyCode;
    let dt = 1.0 / 30.0;
    let frames = (args.seconds / dt) as usize;
    let mut input = Input::default();
    let mut hits = 0;
    let mut swings = 0;
    let mut phase = 0usize;
    let mut previous = [false; 3];
    for f in 0..frames {
        input.end_frame();
        let mut held = [false; 3];
        let Screen::Battle(s) = &mut game.screen else {
            break;
        };
        let b = &s.battle;
        let me = b.player();
        let here = me.motion.pos;
        if !me.vitals.alive {
            input.pressed.push(KeyCode::Space);
        } else {
            // The nearest enemy.
            let target = b
                .soldiers
                .iter()
                .filter(|o| o.vitals.alive && o.role.team != me.role.team)
                .min_by(|a, c| {
                    let away = |o: &crusader_sim::army::Soldier| (o.motion.pos - here).length();
                    away(a).total_cmp(&away(c))
                });
            if let Some(t) = target {
                let to = t.motion.pos - here;
                // Follow the field's routes out of camp until a foe is within sight.
                let dist = to.length();
                let (eye, theirs) = (me.fighter().eye(), t.fighter().eye());
                let close = dist < 35.0 && b.physics.line_of_sight(eye, theirs);
                let field = b.base_fields[crusader_sim::battle::team_index(t.role.team)];
                let direction = if close {
                    None
                } else {
                    b.nav.direction(field, Vec2::new(here.x, here.z))
                }
                .unwrap_or(Vec2::new(to.x, to.z));
                let want = (-direction.x).atan2(-direction.y);
                let mut d = want - s.yaw;
                while d > std::f32::consts::PI {
                    d -= std::f32::consts::TAU;
                }
                while d < -std::f32::consts::PI {
                    d += std::f32::consts::TAU;
                }
                // Mouse motion turns the view: yaw -= dx * sensitivity.
                input.mouse_delta.x = (-d / game.options.sensitivity).clamp(-60.0, 60.0);
                if !close || dist > 7.0 {
                    held[0] = true;
                }
                if !close || dist > 1.6 {
                    held[1] = true;
                }
                if close && dist < 3.0 {
                    // A blow every 0.9 s: flick right, hold, release.
                    phase = (phase + 1) % 27;
                    if phase < 2 {
                        input.mouse_delta.x += 30.0;
                    }
                    if phase == 2 {
                        swings += 1;
                    }
                    held[2] = (2..14).contains(&phase);
                }
            }
        }
        for (i, key) in [
            bindings::key(KeyCode::ShiftLeft),
            bindings::key(KeyCode::KeyW),
            bindings::mouse(0),
        ]
        .into_iter()
        .enumerate()
        {
            if previous[i] != held[i] {
                input.edges.push((key, held[i]));
            }
        }
        previous = held;
        let frame = game.frame(world, &input, dt, size);
        if let Screen::Battle(s) = &game.screen {
            hits = s.battle.player().record.kills;
        }
        if f + 1 == frames {
            viewport.set_cloud_shadows(frame.clouds);
            let image = gpu
                .render(viewport, world, &frame.scene, &frame.instances)
                .expect("render");
            save(path, image.width, image.height, &image.rgba);
        }
    }
    if let Screen::Battle(s) = &game.screen {
        let me = s.battle.player();
        println!(
            "scripted: {swings} blows wound, {hits} kills, {} deaths, alive {}, class {:?}",
            me.record.deaths, me.vitals.alive, me.role.class
        );
    }
}

/// Two fighters face off alone, watched from the side: for judging blows and their animation.
pub(super) fn duel(s: &mut Session) {
    use crusader_sim::soldier::{Action, Class, Wield};
    let b = &mut s.battle;
    let at = b.points[1].pos;
    for mut sol in &mut b.soldiers {
        if sol.vitals.alive {
            b.physics.remove_soldier(sol.role.id);
        }
        sol.vitals.alive = false;
        sol.vitals.respawn_at = f32::MAX;
        sol.record.deaths = 1;
    }
    b.corpses.clear();
    b.tickets = [10_000, 10_000];
    for (k, (i, class)) in [
        (1usize, Class::Knight),
        (b.config.army_size + 1, Class::Mamluk),
    ]
    .into_iter()
    .enumerate()
    {
        let z = at.z + if k == 0 { 1.0 } else { -1.0 };
        let p = glam::Vec3::new(at.x, b.terrain.height(at.x, z) + 0.02, z);
        let yaw = if k == 0 { 0.0 } else { std::f32::consts::PI };
        let mut sol = b.soldiers.at_mut(i);
        sol.vitals.alive = true;
        sol.vitals.health = 300.0;
        sol.role.class = class;
        sol.motion.pos = p;
        sol.motion.prev_pos = p;
        sol.motion.yaw = yaw;
        sol.motion.prev_yaw = yaw;
        sol.hands.action = Action::Idle;
        sol.hands.wield = Wield::Melee;
        sol.saddle.mount = None;
        sol.brain.reset();
        b.physics
            .set_soldier_radius(sol.role.id, crusader_sim::physics::SOLDIER_RADIUS);
        b.physics.add_soldier(sol.role.id, p);
    }
    b.player = b.config.army_size + 7;
    s.hide_hud = true;
    s.fixed_camera = Some((
        at + glam::Vec3::new(4.2, 1.6, 0.0),
        at + glam::Vec3::new(0.0, 1.1, 0.0),
    ));
}
