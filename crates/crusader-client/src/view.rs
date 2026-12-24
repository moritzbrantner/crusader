//! A frame of a battle: the camera, everything it may see, and the light it stands in.

use glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::scene::*;
use render_engine::world::{Appearance, Instance, MeshId, ShadowCasting, World};

use crusader_sim::army::{Motion, Soldier};
use crusader_sim::battle::TICK;
use crusader_sim::maps::{self, Lighting};
use crusader_sim::soldier::*;

use crate::assets::Assets;
use crate::daylight::{fog_color_for, lighting_for};
use crate::figures;
use crate::fx::Effects;
use crate::session::{CameraMode, Session};
use crate::sound::Cue;
use crate::ui::Ui;

pub struct Frame {
    /// Cloud shade drifting over the field, for the viewport.
    pub clouds: Option<render_engine::cloud_shadows::CloudShadows>,
    pub scene: Scene,
    pub instances: Vec<Instance>,
}

pub fn inst(
    mesh: MeshId,
    material: render_engine::world::MaterialId,
    m: Mat4,
    tint: Vec3,
    shadow: bool,
) -> Instance {
    Instance {
        mesh,
        material,
        world_from_local: m,
        skin: None,
        shadow: if shadow {
            ShadowCasting::ALL
        } else {
            ShadowCasting::NONE
        },
        appearance: Appearance { tint, fade: 1.0 },
        previous_world_from_local: None,
    }
}

/// The camera for this frame: eye and target.
fn camera(s: &mut Session, alpha: f32, now: f32) -> (Vec3, Vec3) {
    if let Some(fixed) = s.fixed_camera {
        return fixed;
    }
    let b = &s.battle;
    let me = b.player();
    if me.vitals.alive {
        let motion = me.motion;
        let feet = motion.prev_pos.lerp(motion.pos, alpha);
        let look = Vec3::new(
            -s.yaw.sin() * s.pitch.cos(),
            s.pitch.sin(),
            -s.yaw.cos() * s.pitch.cos(),
        );
        let speed = Vec2::new(motion.vel.x, motion.vel.z).length();
        let stride = (motion.gait * std::f32::consts::TAU * 2.0).sin();
        let bob = stride * 0.025 * (speed / 4.0).min(1.0);
        let eye = feet + Vec3::Y * (EYE_HEIGHT + me.saddle.rise() + bob);
        match s.mode {
            CameraMode::FirstPerson => {
                // A blow taken jolts the view.
                let jolt = s.hurt_flash * s.hurt_flash * 0.06;
                let shake = Vec3::new((now * 61.0).sin(), (now * 47.0).cos() * 0.5, 0.0) * jolt;
                let eye = eye + look * 0.08 + shake;
                (eye, eye + look)
            }
            CameraMode::Front => {
                let f = Vec3::new(-s.yaw.sin(), 0.0, -s.yaw.cos());
                let r = Vec3::new(s.yaw.cos(), 0.0, -s.yaw.sin());
                if me.saddle.mount.is_some() {
                    let cam = feet + f * 3.65 + r * 2.7 + Vec3::Y * 1.95;
                    return (cam, feet + Vec3::Y * 1.42);
                }
                let cam = feet + f * 3.0 + r * 1.3 + Vec3::Y * 1.75;
                (cam, feet + Vec3::Y * 1.1)
            }
            CameraMode::Shoulder => {
                let right = Vec3::new(s.yaw.cos(), 0.0, -s.yaw.sin());
                let (distance, lift) = if me.saddle.mount.is_some() {
                    (4.5, 0.72)
                } else {
                    (3.1, 0.38)
                };
                let mut cam = eye - look * distance + right * 0.66 + Vec3::Y * lift;
                let ground = b.terrain.height(cam.x, cam.z) + 0.4;
                cam.y = cam.y.max(ground);
                if let Some(hit) = b.physics.ray(eye, cam - eye) {
                    cam = eye + (cam - eye) * (hit.fraction - 0.05).max(0.1);
                }
                (cam, cam + look)
            }
        }
    } else {
        // Dead: a slow overview turning above the chosen spawn.
        let options = b.spawn_options(me.role.team);
        let at = options
            .iter()
            .find(|o| o.0 == s.spawn_choice)
            .map(|o| o.1)
            .unwrap_or(options[0].1);
        if s.death_t < 2.5
            && let Some(c) = b
                .corpses
                .iter()
                .rev()
                .find(|c| c.team == me.role.team && (c.pos - me.motion.pos).length() < 0.5)
        {
            let a = now * 0.3;
            let eye = c.pos + Vec3::new(a.cos() * 3.5, 2.4 + s.death_t * 0.8, a.sin() * 3.5);
            return (eye, c.pos);
        }
        let a = now * 0.05;
        let eye = at + Vec3::new(a.cos() * 45.0, 32.0, a.sin() * 45.0);
        (eye, at + Vec3::Y * 2.0)
    }
}

/// Distance to the sightline between the camera and the player's torso.
/// Dither friendly obstructions only, leaving opponents fully visible.
fn ally_visibility(eye: Vec3, focus: Vec3, feet: Vec3, mounted: bool) -> f32 {
    let line = focus - eye;
    let horizontal = Vec2::new(line.x, line.z);
    let offset = feet - eye;
    let t = (Vec2::new(offset.x, offset.z).dot(horizontal) / horizontal.length_squared().max(0.01))
        .clamp(0., 1.);
    let at = eye + t * line;
    let height = if mounted { 2.6 } else { 1.95 };
    let nearest = feet + Vec3::Y * (at.y - feet.y).clamp(0., height);
    let radius = if mounted { 0.87 } else { 0.53 };
    let clear = ((at.distance(nearest) - radius) / 0.42).clamp(0., 1.);
    clear.max(((t - 0.78) / 0.22).clamp(0., 1.))
}

pub fn build_frame(
    s: &mut Session,
    assets: &mut Assets,
    world: &mut World,
    size: Vec2,
    now: f32,
    ui: &mut Ui,
) -> Frame {
    let alpha = match &s.remote {
        Some(r) => r.alpha(),
        None => (s.acc / TICK).clamp(0.0, 1.0),
    };
    let (eye, target) = camera(s, alpha, now);
    s.last_cam = (eye, (target - eye).normalize_or(Vec3::NEG_Z));
    let b = &s.battle;
    let mut instances = Vec::with_capacity(4096);
    if let Some(stone) = b.stone {
        let scale = if stone.heavy { 1.25 } else { 0.85 };
        instances.push(inst(
            assets.stone,
            assets.mats.rock,
            Mat4::from_scale_rotation_translation(
                Vec3::splat(scale),
                glam::Quat::from_rotation_x(b.time * 4.),
                stone.position(b.time),
            ),
            Vec3::splat(0.55),
            true,
        ));
    }
    let view_dir = (target - eye).normalize_or(Vec3::NEG_Z);
    let frame_dt = s.frame_dt;
    let fov_y = (if s.mode == CameraMode::FirstPerson {
        s.options.fov
    } else {
        s.options.fov - 7.0
    })
    .to_radians()
        + b.player()
            .saddle
            .mount
            .map_or(0.0, |m| (m.speed - 5.0).max(0.0) * 0.012);
    let player = b.player();
    let between = |m: &Motion| m.prev_pos.lerp(m.pos, alpha);
    let focus = between(player.motion) + Vec3::Y * (1.4 + player.saddle.rise());
    let shown = |i: usize, sol: Soldier| {
        if i == b.player
            || sol.role.team != player.role.team
            || !player.vitals.alive
            || s.fixed_camera.is_some()
            || s.mode == CameraMode::FirstPerson
            || sol.motion.pos.distance_squared(eye) > 49.
        {
            return 1.0;
        }
        let mounted = sol.saddle.mount.is_some();
        ally_visibility(eye, focus, between(sol.motion), mounted)
    };
    for (i, sol) in b.soldiers.iter().enumerate() {
        if sol.vitals.alive
            && sol.role.class == Class::CamelArcher
            && let Some(m) = sol.saddle.mount
        {
            let pos = between(sol.motion);
            if pos.distance_squared(eye) < 220. * 220. {
                let root = Mat4::from_translation(pos)
                    * Mat4::from_rotation_y(m.heading + std::f32::consts::PI);
                let first_part = instances.len();
                assets.camel.draw(
                    &mut instances,
                    assets.mats.cloth,
                    root,
                    m.gait,
                    m.speed,
                    pos.distance_squared(eye) < 1600.,
                );
                let fade = shown(i, sol);
                for part in &mut instances[first_part..] {
                    part.appearance.fade = fade;
                }
            }
        }
    }
    for c in b
        .corpses
        .iter()
        .filter(|c| c.horse && c.class == Class::CamelArcher)
    {
        let root = Mat4::from_translation(c.pos + Vec3::Y * 0.43)
            * Mat4::from_rotation_y(c.yaw)
            * Mat4::from_rotation_z(1.56)
            * Mat4::from_translation(-Vec3::Y * 1.3);
        assets
            .camel
            .draw(&mut instances, assets.mats.cloth, root, 0., 0., false);
    }
    let view = figures::View {
        eye,
        dir: view_dir,
        alpha,
        step: if s.remote.is_some() {
            crate::net::NET_INTERVAL
        } else {
            TICK
        },
        // Nobody stirs while the battle is held, but for a still picture they take their pose.
        dt: if s.paused && s.remote.is_none() && s.fixed_camera.is_none() {
            0.0
        } else {
            frame_dt
        },
        zoom: size.y / (1560.0 * (fov_y * 0.5).tan()),
        look: (s.yaw, s.pitch),
        first_person: s.mode == CameraMode::FirstPerson && s.fixed_camera.is_none(),
    };
    assets.figures.draw(world, &mut instances, b, &view, shown);
    // Blood spreading beneath the fallen.
    for c in b.corpses.iter().filter(|c| !c.horse) {
        if (c.pos - eye).length() > 60.0 {
            continue;
        }
        let spread = ((b.time - c.died_at) / 6.0).clamp(0.05, 1.0).sqrt()
            * (0.55 + (c.look % 5) as f32 * 0.06);
        let n = b.terrain.normal(c.pos.x, c.pos.z);
        let at = c.pos + c.fall * 0.7 + Vec3::Y * 0.03;
        let at = Vec3::new(at.x, b.terrain.height(at.x, at.z) + 0.03, at.z);
        let m = Mat4::from_scale_rotation_translation(
            Vec3::new(spread, 1.0, spread),
            glam::Quat::from_rotation_arc(Vec3::Y, n) * glam::Quat::from_rotation_y(c.look as f32),
            at,
        );
        instances.push(inst(assets.pool, assets.mats.blood, m, Vec3::ONE, false));
    }
    if let Some(v) = &assets.vegetation {
        v.draw(&b.layout.props, b.spec.biome, eye, view_dir, &mut instances);
    }
    // Missiles in flight and stuck.
    for p in &b.projectiles {
        let dir = p.vel.normalize_or(Vec3::NEG_Z);
        let tail = p.pos - dir * 0.8 + p.vel * TICK * alpha;
        assets.figures.missile(&mut instances, tail, dir);
    }
    for st in &b.stuck {
        if (st.pos - eye).length() < 70.0 {
            let tail = st.pos - st.dir * 0.62;
            assets.figures.missile(&mut instances, tail, st.dir);
        }
    }
    let m = &assets.mats;
    // Banners of the capture points, painted for who holds them.
    // Three cloth phases shared across the field. The breeze veers without spinning the poles.
    for flag in &mut assets.flags {
        flag.update(world, now);
    }
    for (i, p) in b.points.iter().enumerate() {
        let base = Mat4::from_translation(p.pos);
        instances.push(inst(assets.pole, m.shaft, base, Vec3::ONE, true));
        // The flag hangs lower while it is being taken.
        let height = 5.0 + p.progress.abs() * 1.2;
        let fm = Mat4::from_translation(p.pos + Vec3::new(0.05, height, 0.0))
            * Mat4::from_rotation_y(0.45 + 0.16 * (now * 0.55 + p.pos.x * 0.018).sin());
        // Painted cloth: the cross, the Sultan's green and gold, or plain linen while neutral.
        instances.push(inst(
            assets.flags[i % assets.flags.len()].mesh,
            m.arms.flag_of(p.owner),
            fm,
            Vec3::ONE,
            true,
        ));
    }
    // Besieged cities burn: flames lick over a few roofs and black smoke climbs over the walls.
    let mut fires: Vec<Vec3> = Vec::new();
    if b.spec.settlement == crusader_sim::maps::Settlement::WalledCity {
        for (k, blk) in b.layout.blocks.iter().enumerate() {
            if blk.kind != crusader_sim::layout::BlockKind::House || k % 12 != 4 {
                continue;
            }
            let top = Vec3::new(blk.center.x, blk.top(), blk.center.z);
            fires.push(top);
            let d = (top - eye).length();
            if d < 220.0 {
                // A tongue of flame somewhere over the roof, several a frame.
                let n = (90.0 * frame_dt).ceil() as u32;
                for j in 0..n {
                    let t = now * 7.3 + k as f32 * 1.7 + j as f32 * 2.39;
                    let off = Vec3::new(
                        t.sin() * blk.half.x * 0.6,
                        0.4,
                        (t * 1.37).cos() * blk.half.z * 0.6,
                    );
                    Effects::burst(world, assets.fx.fire, 2, top + off);
                }
            }
            if d < 700.0 && ((now * 3.0 + k as f32 * 0.31) % 1.0) < frame_dt * 3.0 {
                Effects::burst(world, assets.fx.plume, 3, top + Vec3::Y * 1.5);
            }
        }
    }
    // Dust thrown up by galloping horses.
    for (i, sol) in b.soldiers.iter().enumerate() {
        let pos = sol.motion.pos;
        if let (true, Some(m)) = (sol.vitals.alive, sol.saddle.mount)
            && m.speed > 4.0
            && (pos - eye).length() < 80.0
            && ((now * 5.0 + i as f32 * 0.37) % 1.0) < frame_dt * 5.0
        {
            Effects::burst(world, assets.fx.dust, 2, pos + Vec3::Y * 0.15);
            if (pos - eye).length() < 30.0 {
                s.cues.push(Cue::Hoof(pos));
            }
        }
    }
    // Light: the map's sun and sky; braziers burn in the camps.
    let spec = &b.spec;
    let lighting = lighting_for(spec.lighting, b.hour, b.time);
    // Keep twilight light at the horizon while the eye adapts. Exposure is
    // logarithmic, so a linear fade in lux would wash out the last minute.
    let dusk = ((11.6 - lighting.ev100) / (11.6 - 1.2)).clamp(0., 1.);
    let night = dusk >= 1.;
    let sunlight = (1. - dusk) * (-10.4 * dusk).exp2();
    let sun_dir = maps::sun_direction(&Lighting {
        sun_elevation: lighting.sun_elevation.max(2.),
        ..lighting
    });
    if !night {
        let mut clouds = assets.sky.instance(eye, lighting.sun_elevation, now);
        clouds.appearance.fade = 1. - dusk;
        instances.push(clouds);
    }
    let mut point_lights = Vec::new();
    if dusk > 0. {
        // By night the banners are lit by braziers.
        for p in &b.points {
            if (p.pos - eye).length() < 90.0 {
                let flicker = 1.0 + 0.12 * (now * 11.0 + p.pos.x).sin();
                point_lights.push(PointLight {
                    position: p.pos + Vec3::new(1.5, 2.2, 1.5),
                    color: Vec3::new(1.0, 0.55, 0.22),
                    intensity: 22000.0 * flicker * dusk,
                    range: 24.0,
                    radius: 0.3,
                    shadows: None,
                });
            }
        }
    }
    for f in &fires {
        if (*f - eye).length() < 90.0 && point_lights.len() < 6 {
            let flicker = 1.0 + 0.25 * (now * 9.0 + f.x).sin() * (now * 5.1 + f.z).sin();
            point_lights.push(PointLight {
                position: *f + Vec3::Y * 1.2,
                color: Vec3::new(1.0, 0.45, 0.12),
                intensity: 60000.0 * flicker,
                range: 22.0,
                radius: 0.5,
                shadows: None,
            });
        }
    }
    for prop in b
        .layout
        .props
        .iter()
        .filter(|p| p.kind == crusader_sim::layout::PropKind::Brazier)
    {
        if (prop.pos - eye).length() < 60.0 && point_lights.len() < 8 {
            let flicker =
                1.0 + 0.15 * (now * 13.0 + prop.pos.x).sin() * (now * 7.3 + prop.pos.z).sin();
            point_lights.push(PointLight {
                position: prop.pos + Vec3::Y * 1.5,
                color: Vec3::new(1.0, 0.55, 0.2),
                intensity: 9000.0 * flicker,
                range: 14.0,
                radius: 0.2,
                shadows: None,
            });
        }
        // Smoke from the coals, a puff now and then.
        if (prop.pos - eye).length() < 120.0
            && ((now * 3.0 + prop.pos.x * 0.37) % 1.0) < frame_dt * 3.0
        {
            Effects::burst(world, assets.fx.smoke, 1, prop.pos + Vec3::Y * 1.4);
        }
    }
    let haze = lighting.haze;
    let fog_color = fog_color_for(spec.biome, lighting.sun_elevation);
    let scene = Scene {
        camera: Camera {
            eye,
            target,
            fov_y,
            near: 0.05,
            ev100: lighting.ev100
                + std::env::var("CRUSADER_EV")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                    .unwrap_or(0.0),
            shadow_filter: ShadowFilter::Gaussian,
            tonemapping: match std::env::var("CRUSADER_TONEMAP").as_deref() {
                Ok("agx") => Tonemapping::AgX,
                Ok("aces") => Tonemapping::AcesFitted,
                _ => Tonemapping::TonyMcMapface,
            },
        },
        clear_color: fog_color.truncate(),
        sun: (!night).then_some(Sun {
            direction: -sun_dir,
            color: Vec3::new(1.0, 0.69, 0.39).lerp(
                Vec3::new(1., 0.96, 0.90),
                (lighting.sun_elevation / 35.0).clamp(0.0, 1.0),
            ),
            illuminance: RAW_SUNLIGHT * sunlight,
            shadows: Some(SunShadows {
                max_distance: s.options.quality.shadow_distance(),
                first_cascade_far_bound: 12.0,
                ..SunShadows::DEFAULT
            }),
        }),
        moon: (dusk > 0.).then(|| Moon {
            direction: -Vec3::new(-0.4, 0.75, 0.5).normalize(),
            color: Vec3::new(0.75, 0.8, 1.0),
            // Leave enough fill to read a guard beyond the banner fires.
            illuminance: 1.6 * dusk,
        }),
        sky: Some(Sky {
            ground_albedo: Vec3::new(0.23, 0.19, 0.14),
            environment_intensity: Some(if night { 1. } else { 1.09 }),
            ..Default::default()
        }),
        point_lights,
        spot_lights: Vec::new(),
        shadow_maps: ShadowMapSizes::default(),
        ambient: Ambient {
            color: Vec3::ONE,
            brightness: 0.0,
        },
        environment: None,
        fog: std::env::var_os("CRUSADER_NOFOG").is_none().then_some(Fog {
            color: fog_color,
            directional_light_color: Vec4::new(1.0, 0.85, 0.6, 0.6) * (1. - dusk),
            directional_light_exponent: 12.0,
            falloff: FogFalloff::from_visibility(haze * 1.65),
        }),
        overlay: Vec::new(),
        time: now,
    };
    if !s.hide_hud {
        crate::hud::draw(s, assets, world, ui, size, &scene.camera);
    }
    let clouds = match s.battle.spec.biome {
        crusader_sim::maps::Biome::Green => Some(0.5),
        crusader_sim::maps::Biome::Coastal => Some(0.35),
        crusader_sim::maps::Biome::Arid => Some(0.2),
        crusader_sim::maps::Biome::Desert => None,
    }
    .map(|coverage| render_engine::cloud_shadows::CloudShadows {
        coverage,
        ..Default::default()
    });
    Frame {
        scene,
        instances,
        clouds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_clears_the_path_to_the_player() {
        let eye = Vec3::new(0., 2.2, 3.);
        let focus = Vec3::Y * 1.45;
        let between = Vec3::Z * 1.5;
        assert_eq!(ally_visibility(eye, focus, between, false), 0.);
        assert_eq!(
            ally_visibility(eye, focus, between + Vec3::X * 2., true),
            1.
        );
        assert_eq!(ally_visibility(eye, focus, -Vec3::Z, true), 1.);
    }
}
