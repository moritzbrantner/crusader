//! The battle's HUD and its screens: reinforcements and banners, the crosshair with the
//! direction of the blow being wound and of the one coming, health and arms, the map, the kill
//! feed, the deployment screen after death, the roll of the fallen (Tab), pause and the end.

use std::cmp::Reverse;

use crate::wgpu;
use glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::material::{Sampler, TextureData};
use render_engine::world::TextureId;
use render_engine::world::World;
use winit::keyboard::KeyCode;

use crusader_sim::Battle;
use crusader_sim::Team;
use crusader_sim::battle::team_index;
use crusader_sim::soldier::*;
use crusader_sim::terrain::Ground;

use crate::game::{Assets, Input, Session};
use crate::sound::Cue;
use crate::ui::{Align, Font, Ui, rgba};

/// A single soft edge mask leaves the centre clear during combat.
pub fn vignette(world: &mut World) -> TextureId {
    let size = 128;
    let mut pixels = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let uv = (Vec2::new(x as f32, y as f32) + 0.5) * (2.0 / size as f32) - 1.0;
            let a = ((uv.length() - 0.45) / 0.88).clamp(0.0, 1.0);
            pixels.extend_from_slice(&[255, 255, 255, (255.0 * a * a * (3.0 - 2.0 * a)) as u8]);
        }
    }
    world.add_texture(&TextureData {
        width: size as u32,
        height: size as u32,
        levels: vec![pixels],
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        sampler: Sampler::default(),
    })
}

fn team_rgba(team: Option<Team>, a: f32) -> Vec4 {
    match team {
        Some(Team::Crusaders) => rgba(196, 40, 32, a),
        Some(Team::Saracens) => rgba(40, 150, 70, a),
        None => rgba(100, 91, 77, a),
    }
}

fn feed_color(team: Team) -> Vec4 {
    match team {
        Team::Crusaders => rgba(255, 152, 125, 1.0),
        Team::Saracens => rgba(142, 229, 161, 1.0),
    }
}

pub fn letter(k: usize) -> char {
    (b'A' + k as u8) as char
}

/// A top-down map of the playable square: ground colours with hill shading.
pub fn map_texture(world: &mut World, b: &Battle) -> TextureId {
    map_texture_of(world, &b.spec, &b.terrain, &b.layout)
}

pub fn map_texture_of(
    world: &mut World,
    spec: &crusader_sim::maps::MapSpec,
    terrain: &crusader_sim::terrain::Terrain,
    layout: &crusader_sim::layout::Layout,
) -> TextureId {
    let size = 256u32;
    let half = spec.play_half;

    let mut rgba8 = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let p = Vec2::new(
                (x as f32 + 0.5) / size as f32 * 2.0 - 1.0,
                (y as f32 + 0.5) / size as f32 * 2.0 - 1.0,
            ) * half;
            let g = terrain.ground_at(p.x, p.y);
            let base: [f32; 3] = match g {
                Ground::Sand | Ground::Beach => [0.82, 0.74, 0.55],
                Ground::DryGrass => [0.62, 0.56, 0.36],
                Ground::Grass => [0.42, 0.52, 0.3],
                Ground::Dirt => [0.6, 0.5, 0.38],
                Ground::Rock => [0.5, 0.46, 0.42],
                Ground::Scree => [0.58, 0.54, 0.48],
                Ground::Field => [0.5, 0.4, 0.3],
            };
            let n = terrain.normal(p.x, p.y);
            let shade = (n.dot(Vec3::new(-0.5, 0.75, -0.45).normalize()) * 1.15).clamp(0.35, 1.2);
            let mut c = [base[0] * shade, base[1] * shade, base[2] * shade];
            if terrain.underwater(p.x, p.y) {
                c = [0.18, 0.32, 0.4];
            }
            if layout
                .blocks
                .iter()
                .any(|blk| blk.solid && blk.half.y > 0.5 && blk.contains_xz(p, 0.0))
            {
                c = [0.85, 0.8, 0.7];
            }
            let k = ((y * size + x) * 4) as usize;
            for i in 0..3 {
                rgba8[k + i] = (c[i].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
            }
            rgba8[k + 3] = 255;
        }
    }
    world.add_texture(&TextureData {
        width: size,
        height: size,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        levels: vec![rgba8],
        sampler: Sampler::default(),
    })
}

pub const CLASS_KEYS: [KeyCode; 6] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
];

/// Keyboard on the battle screens; returns whether the player leaves.
pub fn input(s: &mut Session, assets: &mut Assets, world: &mut World, input: &Input) -> bool {
    let _ = (assets, world);
    let me = s.battle.player();
    if !s.paused && !me.vitals.alive && s.battle.winner.is_none() {
        let classes = classes(me.role.team);
        for (k, key) in CLASS_KEYS.into_iter().enumerate() {
            if input.hit(key)
                && let Some(&class) = classes.get(k)
            {
                s.class_choice = class;
            }
        }
        if (input.hit(KeyCode::Space) || input.hit(KeyCode::Enter)) && s.death_t > 3.0 {
            let (class, choice) = (s.class_choice, s.spawn_choice);
            crate::game::request_spawn(s, class, choice);
        }
    }
    if s.battle.winner.is_some() && s.ended_t > 2.0 && input.hit(KeyCode::Enter) {
        return true;
    }
    if s.drill.as_ref().is_some_and(|d| d.done()) && input.hit(KeyCode::Enter) {
        return true;
    }
    s.leave_requested
}

/// A right-handed view and an OpenGL-style perspective, for placing HUD markers over the world.
fn view_projection(eye: Vec3, target: Vec3, fov_y: f32, aspect: f32) -> Mat4 {
    let f = (target - eye).normalize_or(Vec3::NEG_Z);
    let s = f.cross(Vec3::Y).normalize_or(Vec3::X);
    let u = s.cross(f);
    let view = Mat4::from_cols(
        Vec4::new(s.x, u.x, -f.x, 0.0),
        Vec4::new(s.y, u.y, -f.y, 0.0),
        Vec4::new(s.z, u.z, -f.z, 0.0),
        Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    );
    let (near, far) = (0.1f32, 2000.0f32);
    let t = 1.0 / (fov_y / 2.0).tan();
    let proj = Mat4::from_cols(
        Vec4::new(t / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, t, 0.0, 0.0),
        Vec4::new(0.0, 0.0, (far + near) / (near - far), -1.0),
        Vec4::new(0.0, 0.0, 2.0 * far * near / (near - far), 0.0),
    );
    proj * view
}

fn project(view_proj: Mat4, p: Vec3, size: Vec2) -> Option<Vec2> {
    let c = view_proj * p.extend(1.0);
    if c.w <= 0.05 {
        return None;
    }
    let ndc = c.truncate() / c.w;
    if ndc.x.abs() > 1.2 || ndc.y.abs() > 1.2 {
        return None;
    }
    Some(Vec2::new(
        (ndc.x * 0.5 + 0.5) * size.x,
        (0.5 - ndc.y * 0.5) * size.y,
    ))
}

/// Stack the labels of aligned poles, leaving room for the distance below each.
fn banner_position(mut at: Vec2, placed: &[Vec2], k: f32) -> Vec2 {
    while placed
        .iter()
        .any(|p| (p.x - at.x).abs() < 52.0 * k && (p.y - at.y).abs() < 50.0 * k)
    {
        at.y -= 52.0 * k;
    }
    at
}

pub fn draw(
    s: &mut Session,
    assets: &mut Assets,
    world: &mut World,
    ui: &mut Ui,
    size: Vec2,
    camera: &render_engine::scene::Camera,
) {
    if assets.bindings.held("map")
        && s.battle.player().vitals.alive
        && !s.paused
        && !s.show_scores
        && s.battle.winner.is_none()
    {
        tactical_map(s, assets, world, ui);
        return;
    }
    let base_scale = ui.scale;
    if s.battle.player().vitals.alive && !s.paused && s.battle.winner.is_none() {
        ui.scale *= s.options.hud_scale as f32 / 100.;
    }
    let k = ui.scale;
    let fonts = &mut assets.fonts;
    let b = &s.battle;
    let me = b.player();
    let my_team = me.role.team;
    let center = size / 2.0;
    let (eye, target, fov) = (camera.eye, camera.target, camera.fov_y);
    let training = s.drill.is_some();
    let vp = view_projection(eye, target, fov, size.x / size.y);

    // Banners in the world: their letter over the pole, with the distance.
    let mut placed = Vec::with_capacity(b.points.len());
    for (i, p) in b.points.iter().enumerate().filter(|_| !training) {
        if let Some(sp) = project(vp, p.pos + Vec3::Y * 7.5, size) {
            let sp = banner_position(sp, &placed, k);
            placed.push(sp);
            let d = (p.pos - eye).length();
            let r = 15.0 * k;
            ui.panel(
                sp - Vec2::splat(r),
                Vec2::splat(r * 2.0),
                team_rgba(p.owner, 0.85),
                r,
            );
            ui.text(
                world,
                fonts,
                sp + Vec2::new(0.0, 6.0 * k),
                17.0 * k,
                Font::Bold,
                rgba(255, 250, 235, 1.0),
                Align::Center,
                &letter(i).to_string(),
            );
            ui.panel(
                sp + Vec2::new(-25., 15.) * k,
                Vec2::new(50., 19.) * k,
                rgba(17, 14, 10, 0.83),
                3. * k,
            );
            ui.text(
                world,
                fonts,
                sp + Vec2::new(0.0, r + 14.0 * k),
                13.0 * k,
                Font::Bold,
                rgba(255, 242, 210, 1.),
                Align::Center,
                &format!("{:.0} m", d),
            );
        }
    }
    // On the training ground: a marker over whoever the lesson is about.
    if let Some(t) = s.drill.as_ref().and_then(|d| d.target(b))
        && let Some(sp) = project(vp, t + Vec3::Y * 2.1, size)
    {
        let r = 7.0 * k;
        let bob = (s.battle.time * 4.0).sin() * 3.0 * k;
        ui.panel(
            sp + Vec2::new(-r, -r + bob),
            Vec2::splat(r * 2.0),
            rgba(245, 200, 90, 0.95),
            r * 0.4,
        );
    }
    // Friends: a small marker over their heads.
    for o in &b.soldiers {
        if !o.vitals.alive || o.role.team != my_team || o.role.id as usize == b.player {
            continue;
        }
        let d = (o.motion.pos - eye).length();
        if d > 45.0 {
            continue;
        }
        if let Some(sp) = project(vp, o.motion.pos + Vec3::Y * 2.15, size) {
            let a = (1.0 - d / 45.0).clamp(0.2, 0.8);
            let r = 4.0 * k;
            ui.panel(
                sp - Vec2::splat(r),
                Vec2::splat(r * 2.0),
                rgba(120, 190, 255, a),
                r * 0.3,
            );
        }
    }

    // Reinforcements and banners along the top (not on the training ground).
    if !training {
        campaign_strip(ui, world, fonts, b);
    }

    // Messages.
    let deploying = !me.vitals.alive && b.winner.is_none();
    for (i, m) in s
        .messages
        .iter()
        .rev()
        .take(if deploying { 0 } else { 4 })
        .enumerate()
    {
        let a = (1.0 - (m.t - 3.5).max(0.0) / 1.5).clamp(0.0, 1.0);
        let col = Vec4::new(m.color.x, m.color.y, m.color.z, a);
        ui.shadowed(
            world,
            fonts,
            Vec2::new(center.x, 130.0 * k + i as f32 * 30.0 * k),
            22.0 * k,
            Font::Bold,
            col,
            Align::Center,
            &m.text,
        );
    }

    // Kill feed.
    let now = b.time;
    for (i, e) in b
        .kill_feed
        .iter()
        .rev()
        .filter(|e| now - e.time < 8.0)
        .take(6)
        .enumerate()
    {
        let y = 100.0 * k + i as f32 * 24.0 * k;
        let x = size.x - 24.0 * k;
        let mid = if e.headshot {
            "  headshot  "
        } else {
            "  slew  "
        };
        let victim_col = feed_color(e.victim.1);
        let width = ui.measure(fonts, Font::Bold, 14.0 * k, &e.victim.0)
            + e.killer.as_ref().map_or_else(
                || ui.measure(fonts, Font::Regular, 14.0 * k, e.weapon),
                |(name, _)| ui.measure(fonts, Font::Bold, 14.0 * k, name),
            )
            + ui.measure(fonts, Font::Regular, 13.0 * k, mid);
        ui.panel(
            Vec2::new(x - width - 8.0 * k, y - 16.0 * k),
            Vec2::new(width + 16.0 * k, 22.0 * k),
            rgba(15, 12, 9, 0.66),
            3.0 * k,
        );
        let w = ui.shadowed(
            world,
            fonts,
            Vec2::new(x, y),
            14.0 * k,
            Font::Bold,
            victim_col,
            Align::Right,
            &e.victim.0,
        );
        let w2 = ui.shadowed(
            world,
            fonts,
            Vec2::new(x - w, y),
            13.0 * k,
            Font::Regular,
            rgba(220, 210, 190, 0.9),
            Align::Right,
            mid,
        );
        if let Some((name, team)) = &e.killer {
            ui.shadowed(
                world,
                fonts,
                Vec2::new(x - w - w2, y),
                14.0 * k,
                Font::Bold,
                feed_color(*team),
                Align::Right,
                name,
            );
        } else {
            ui.shadowed(
                world,
                fonts,
                Vec2::new(x - w - w2, y),
                14.0 * k,
                Font::Bold,
                rgba(200, 200, 200, 1.0),
                Align::Right,
                e.weapon,
            );
        }
        if e.by_player || e.of_player {
            ui.rect(
                Vec2::new(x + 6.0 * k, y - 12.0 * k),
                Vec2::new(3.0 * k, 14.0 * k),
                rgba(240, 200, 90, 1.0),
            );
        }
    }

    if me.vitals.alive {
        draw_alive(s, ui, size, assets.vignette, camera);
        draw_status(s, assets, world, ui, size);
    }
    ui.scale = base_scale;
    let b = &s.battle;
    if b.winner.is_none() && !b.player().vitals.alive && !s.paused {
        draw_deploy(s, assets, world, ui, size);
    }
    let fonts = &mut assets.fonts;
    if s.show_scores {
        draw_scores(s, fonts, world, ui, size);
    }
    if let Some(d) = &s.drill
        && !s.paused
        && d.draw(ui, world, fonts, size, &assets.bindings)
    {
        s.leave_requested = true;
    }
    if let Some(st) = s.remote.as_ref().and_then(|r| r.status.as_deref()) {
        ui.shadowed(
            world,
            fonts,
            Vec2::new(size.x / 2.0, 64.0 * k),
            18.0 * k,
            Font::Bold,
            rgba(240, 170, 120, 1.0),
            Align::Center,
            st,
        );
    }
    if s.options.show_fps {
        ui.shadowed(
            world,
            fonts,
            Vec2::new(size.x - 14.0 * k, 26.0 * k),
            14.0 * k,
            Font::Bold,
            rgba(240, 235, 200, 0.95),
            Align::Right,
            &format!("{:.0} fps", s.fps),
        );
    }
    if s.paused {
        draw_pause(s, fonts, world, ui, size);
    }
    if s.battle.winner.is_some() {
        draw_end(s, fonts, world, ui, size);
    }
    let _ = fonts;
}

/// Part of a ring about `center`: `half` degrees to both sides of `side`.
fn arc(ui: &mut Ui, center: Vec2, radius: f32, side: Side, half: f32, width: f32, col: Vec4) {
    let step = (width * 0.5 / radius).to_degrees();
    let n = (half / step).ceil() as i32;
    for j in -n..=n {
        let a = (side.degrees() + half * j as f32 / n.max(1) as f32).to_radians();
        let at = center + Vec2::new(a.sin(), -a.cos()) * radius;
        ui.panel(
            at - Vec2::splat(width * 0.5),
            Vec2::splat(width),
            col,
            width * 0.5,
        );
    }
}

fn draw_alive(
    s: &Session,
    ui: &mut Ui,
    size: Vec2,
    vignette: TextureId,
    camera: &render_engine::scene::Camera,
) {
    // Fonts are borrowed through the session-free path below.
    let k = ui.scale;
    let center = size / 2.0;
    let b = &s.battle;
    let me = b.player();
    let info = me.info();
    let life = (me.vitals.health / info.health).clamp(0.0, 1.0);
    let danger = ((0.4 - life) / 0.4).max(0.0);
    let pulse = 0.48 + 0.08 * (b.time * 6.0).sin();
    let opacity = (s.hurt_flash * 0.85 + danger * pulse).min(0.92);
    if opacity > 0.0 {
        ui.image(Vec2::ZERO, size, vignette, rgba(125, 6, 9, opacity));
    }
    if s.hurt_flash > 0.0 {
        let view = camera.target - camera.eye;
        let forward = Vec2::new(view.x, view.z).normalize_or_zero();
        let source = Vec2::new(s.hit_from.x, s.hit_from.z).normalize_or_zero();
        let bearing = Vec2::new(forward.perp_dot(source), -forward.dot(source));
        for j in -8..=8 {
            let offset = j as f32 * 0.045;
            let at = center + Vec2::from_angle(offset).rotate(bearing) * 92.0 * k;
            let radius = (4.5 - offset.abs() * 8.0) * k;
            ui.panel(
                at - Vec2::splat(radius),
                Vec2::splat(2.0 * radius),
                rgba(255, 60, 35, s.hurt_flash.sqrt()),
                radius,
            );
        }
    }
    // Crosshair.
    let white = Vec4::new(1.0, 0.97, 0.9, 0.85);
    match (me.hands.wield, me.hands.action) {
        (Wield::Ranged, Action::Aim { t }) => {
            let r = ranged_stats(info.ranged.unwrap_or(RangedWeapon::CompositeBow));
            let focal = size.y * 0.5 / (camera.fov_y * 0.5).tan();
            let gap = (r.aim_spread(t, me.motion.vel) * focal * 1.6).clamp(4.0 * k, 75.0 * k);
            let white = if t >= r.draw {
                rgba(255, 221, 141, 1.0)
            } else {
                white
            };
            for d in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                let p = center + d * (gap + 6.0 * k);
                let sz = if d.x != 0.0 {
                    Vec2::new(10.0 * k, 2.0 * k)
                } else {
                    Vec2::new(2.0 * k, 10.0 * k)
                };
                let pad = Vec2::splat(k.max(1.));
                ui.rect(p - sz / 2. - pad, sz + pad * 2., rgba(0, 0, 0, 0.72));
                ui.rect(p - sz / 2.0, sz, white);
            }
        }
        _ => {
            ui.panel(
                center - Vec2::splat(4. * k),
                Vec2::splat(8. * k),
                rgba(0, 0, 0, 0.72),
                4. * k,
            );
            ui.panel(
                center - Vec2::splat(2.5 * k),
                Vec2::splat(5.0 * k),
                white,
                2.5 * k,
            );
        }
    }
    if let Action::Reload { t, dur } = me.hands.action {
        let origin = center + Vec2::new(-34.0, 30.0) * k;
        ui.rect(origin, Vec2::new(68.0, 5.0) * k, rgba(18, 13, 9, 0.8));
        ui.rect(
            origin,
            Vec2::new(68.0 * (t / dur).clamp(0.0, 1.0), 5.0) * k,
            rgba(243, 204, 130, 1.0),
        );
    }
    // The blow being wound: an arc on its side of the ring that grows until it can be let go. A
    // stab is a ring about the crosshair.
    if let Some(dir) = me.hands.action.attacking() {
        let ready = match me.hands.action {
            Action::Ready { t, .. } => (t / me.melee().windup).min(1.0),
            _ => 1.0,
        };
        let col = if ready >= 1.0 {
            rgba(255, 220, 120, 0.95)
        } else {
            rgba(255, 255, 255, 0.5)
        };
        match dir {
            AttackDir::Slash(side) => {
                arc(
                    ui,
                    center,
                    38.0 * k,
                    Side::ABOVE,
                    180.0,
                    1.5 * k,
                    rgba(255, 255, 255, 0.16),
                );
                arc(ui, center, 38.0 * k, side, 6.0 + 24.0 * ready, 5.0 * k, col);
            }
            AttackDir::Stab { high } => {
                arc(ui, center, 12.0 * k, Side::ABOVE, 180.0, 2.5 * k, col);
                let from = if high { Side::ABOVE } else { Side::BELOW };
                arc(ui, center, 38.0 * k, from, 7.0, 5.0 * k, col);
            }
        }
    }
    if let Action::Block { dir, t } = me.hands.action {
        let shield = me.fighter().has_shield();
        let col = if (GUARD_START..=PARRY_WINDOW).contains(&t) {
            rgba(255, 215, 119, 1.0)
        } else {
            rgba(140, 200, 255, 0.9)
        };
        if shield {
            arc(ui, center, 30.0 * k, Side::ABOVE, 180.0, 2.0 * k, col);
        }
        // As far as it covers.
        arc(ui, center, 42.0 * k, dir, Side::COVERS, 4.0 * k, col);
    }
    // The blow coming: red where the guard has to go. A stab also closes about the crosshair.
    if let Some((dir, strength)) = s.incoming {
        let col = Vec4::new(0.9, 0.1, 0.05, 0.4 + 0.5 * strength);
        arc(ui, center, 58.0 * k, dir.guard(), 20.0, 6.0 * k, col);
        if matches!(dir, AttackDir::Stab { .. }) {
            arc(ui, center, 16.0 * k, Side::ABOVE, 180.0, 3.0 * k, col);
        }
    }
    if s.hit_marker > 0.0 {
        let a = s.hit_marker / 0.25;
        let col = if s.hit_kill {
            Vec4::new(1.0, 0.25, 0.15, a)
        } else {
            Vec4::new(1.0, 1.0, 1.0, a)
        };
        for d in [
            Vec2::new(1.0, 1.0),
            Vec2::new(-1.0, 1.0),
            Vec2::new(1.0, -1.0),
            Vec2::new(-1.0, -1.0),
        ] {
            for j in 0..4 {
                let p = center + d * (9.0 + j as f32 * 2.5) * k;
                ui.rect(p - Vec2::splat(1.5 * k), Vec2::splat(3.0 * k), col);
            }
        }
    }
}

/// Draws the bottom HUD that needs fonts: health, arms, and the map.
pub fn draw_status(s: &Session, assets: &mut Assets, world: &mut World, ui: &mut Ui, size: Vec2) {
    let k = ui.scale;
    let fonts = &mut assets.fonts;
    let b = &s.battle;
    let me = b.player();
    if !me.vitals.alive {
        return;
    }
    if let Some(aim) = b.siege_aim(b.player, s.yaw) {
        let engine = if aim.heavy { "Trebuchet" } else { "Mangonel" };
        let action = if aim.wait > 0. {
            format!("Reloading  {:.0} s", aim.wait.ceil())
        } else {
            assets.bindings.hints("{engine}  ·  Fire")
        };
        ui.shadowed(
            world,
            fonts,
            Vec2::new(size.x * 0.5, size.y * 0.69),
            20. * k,
            Font::Bold,
            rgba(255, 215, 145, 1.),
            Align::Center,
            &format!("{engine}   ·   {}   ·   {action}", b.points[aim.point].name),
        );
    }
    if let Some(stone) = b.stone
        && me.motion.pos.distance(stone.target) < stone.radius() + 7.
    {
        ui.shadowed(
            world,
            fonts,
            Vec2::new(size.x * 0.5, size.y * 0.33),
            24. * k,
            Font::Bold,
            rgba(255, 163, 86, 1.),
            Align::Center,
            &format!(
                "Incoming stone  ·  Clear the banner  ·  {:.1} s",
                stone.remaining(b.time).max(0.)
            ),
        );
    }
    if let Some((text, time)) = s.guard_feedback {
        ui.shadowed(
            world,
            fonts,
            size * 0.5 + Vec2::Y * 80.0 * k,
            19.0 * k,
            Font::Bold,
            rgba(255, 220, 150, (time * 6.0).min(1.0)),
            Align::Center,
            text,
        );
    }
    if s.drill.is_none()
        && let Some((i, p)) = b
            .points
            .iter()
            .enumerate()
            .find(|(_, p)| p.contains(me.motion.pos))
    {
        let side = team_index(me.role.team);
        let friendly = p.counts[side];
        let enemy = p.counts[1 - side];
        let secure = p.secure_for(me.role.team);
        let state = if secure
            && me
                .info()
                .ranged
                .is_some_and(|r| me.quiver.ammo < ranged_stats(r).ammo)
        {
            "Resupplying"
        } else if secure && p.progress.abs() >= 0.999 {
            "Secure"
        } else if friendly == enemy {
            "Contested"
        } else if friendly < enemy {
            "Outnumbered"
        } else if p.owner == Some(me.role.team) {
            "Defending"
        } else if p.owner.is_some() {
            "Neutralising"
        } else {
            "Capturing"
        };
        let center = Vec2::new(size.x * 0.5, size.y - 150.0 * k);
        let label = format!("{}  ·  {}  ·  {state}", letter(i), p.name);
        let w = (ui.measure(fonts, Font::Bold, 18.0 * k, &label) + 36.0 * k).max(390.0 * k);
        ui.panel(
            center - Vec2::new(w / 2.0, 40.0 * k),
            Vec2::new(w, 76.0 * k),
            rgba(17, 15, 12, 0.82),
            5.0 * k,
        );
        ui.text(
            world,
            fonts,
            center - Vec2::Y * 14.0 * k,
            18.0 * k,
            Font::Bold,
            rgba(255, 233, 183, 1.0),
            Align::Center,
            &label,
        );
        ui.text(
            world,
            fonts,
            center + Vec2::Y * 24.0 * k,
            15.0 * k,
            Font::Regular,
            rgba(247, 237, 211, 1.0),
            Align::Center,
            &format!("{friendly} friendly    /    {enemy} enemy"),
        );
        let progress = if side == 0 { p.progress } else { -p.progress };
        let width = w * 0.45;
        ui.rect(
            center - Vec2::new(width, 4.0 * k),
            Vec2::new(width * 2.0, 8.0 * k),
            rgba(83, 73, 60, 1.0),
        );
        let color = if progress >= 0.0 {
            me.role.team
        } else {
            me.role.team.enemy()
        };
        ui.rect(
            center + Vec2::new(width * progress.min(0.0), -4.0 * k),
            Vec2::new(width * progress.abs(), 8.0 * k),
            team_rgba(Some(color), 1.0),
        );
        ui.rect(
            center - Vec2::new(1.0, 7.0) * k,
            Vec2::new(2.0, 14.0) * k,
            rgba(255, 242, 199, 1.0),
        );
    }
    vitals(s, assets, world, ui);
}

// Warm brass rules and dark backplates keep the same contrast in sun and shadow.
fn plate(ui: &mut Ui, pos: Vec2, size: Vec2) {
    let k = ui.scale;
    ui.panel(pos + Vec2::Y * 3. * k, size, rgba(0, 0, 0, 0.42), 5. * k);
    ui.panel(pos, size, rgba(22, 19, 16, 0.93), 4. * k);
    ui.frame(pos, size, 1.3 * k, rgba(170, 137, 87, 0.85));
    for x in [pos.x, pos.x + size.x - 28. * k] {
        ui.rect(
            Vec2::new(x, pos.y),
            Vec2::new(28., 2.) * k,
            rgba(243, 204, 134, 1.),
        );
    }
}

fn meter(ui: &mut Ui, p: Vec2, sz: Vec2, value: f32, color: Vec4, reverse: bool, segments: usize) {
    let filled = sz.x * value.clamp(0., 1.);
    ui.rect(p, sz, rgba(73, 62, 49, 1.));
    let x = if reverse { sz.x - filled } else { 0. };
    ui.rect(p + Vec2::X * x, Vec2::new(filled, sz.y), color);
    ui.rect(
        p + Vec2::X * x,
        Vec2::new(filled, ui.scale * 1.5),
        rgba(255, 235, 188, 0.35),
    );
    for i in 1..segments {
        ui.rect(
            p + Vec2::X * (sz.x * i as f32 / segments as f32),
            Vec2::new(ui.scale.max(1.), sz.y),
            rgba(21, 17, 13, 0.8),
        );
    }
}

fn standard(ui: &mut Ui, team: Team, pos: Vec2) {
    let k = ui.scale;
    let base = team_rgba(Some(team), 1.);
    let ivory = rgba(255, 239, 197, 1.);
    ui.rect(pos, Vec2::new(34., 38.) * k, base);
    for j in 0..8 {
        let inset = j as f32 * 2.;
        ui.rect(
            pos + Vec2::new(inset, 38. + j as f32) * k,
            Vec2::new(34. - 2. * inset, 1.1) * k,
            base,
        );
    }
    match team {
        Team::Crusaders => {
            ui.rect(pos + Vec2::new(14., 6.) * k, Vec2::new(6., 27.) * k, ivory);
            ui.rect(pos + Vec2::new(6., 13.) * k, Vec2::new(22., 6.) * k, ivory);
        }
        Team::Saracens => {
            ui.panel(
                pos + Vec2::new(5., 7.) * k,
                Vec2::splat(24. * k),
                ivory,
                12. * k,
            );
            ui.panel(
                pos + Vec2::new(11., 5.) * k,
                Vec2::splat(22. * k),
                base,
                11. * k,
            );
        }
    }
}

fn campaign_strip(ui: &mut Ui, world: &mut World, fonts: &mut crate::ui::Fonts, b: &Battle) {
    let k = ui.scale;
    let width = 524. + b.points.len() as f32 * 46.;
    let start = Vec2::new((ui.size.x - width * k) * 0.5, 17. * k);
    plate(ui, start, Vec2::new(width, 79.) * k);
    let remaining = (crusader_sim::battle::MATCH_SECONDS - b.time)
        .ceil()
        .max(0.) as u32;
    let clock = if remaining == 0 && b.winner.is_none() {
        "Overtime".to_owned()
    } else {
        format!("{:02}:{:02}", remaining / 60, remaining % 60)
    };
    ui.text(
        world,
        fonts,
        start + Vec2::new(width * 0.5, 71.) * k,
        17. * k,
        Font::Bold,
        rgba(255, 223, 157, 1.),
        Align::Center,
        &clock,
    );
    for (i, team) in [Team::Crusaders, Team::Saracens].into_iter().enumerate() {
        let left = i == 0;
        let x = if left { 60. } else { width - 243. };
        let at = |dx, y| start + Vec2::new(x + dx, y) * k;
        standard(
            ui,
            team,
            start + Vec2::new(if left { 13. } else { width - 47. }, 11.) * k,
        );
        let own = team == b.player().role.team;
        let shade = if own {
            rgba(255, 223, 157, 1.)
        } else {
            rgba(225, 219, 207, 1.)
        };
        ui.text(
            world,
            fonts,
            at(if left { 0. } else { 183. }, 32.),
            17. * k,
            Font::Bold,
            shade,
            if left { Align::Left } else { Align::Right },
            team.name(),
        );
        ui.text(
            world,
            fonts,
            at(if left { 183. } else { 0. }, 34.),
            25. * k,
            Font::Bold,
            rgba(255, 247, 224, 1.),
            if left { Align::Right } else { Align::Left },
            &b.tickets[i].max(0).to_string(),
        );
        meter(
            ui,
            at(0., 45.),
            Vec2::new(183., 10.) * k,
            b.tickets[i] as f32 / b.start_tickets[i].max(1) as f32,
            team_rgba(Some(team), 1.),
            left,
            5,
        );
    }
    for (i, p) in b.points.iter().enumerate() {
        let pos = start + Vec2::new(266. + 46. * i as f32, 7.) * k;
        let contested = p.counts.iter().all(|n| *n > 0);
        ui.panel(pos, Vec2::splat(37. * k), team_rgba(p.owner, 1.), 5. * k);
        let border = if contested {
            rgba(255, 207, 83, 1.)
        } else {
            rgba(229, 212, 176, 0.55)
        };
        ui.frame(
            pos,
            Vec2::splat(37. * k),
            if contested { 3. * k } else { k },
            border,
        );
        ui.text(
            world,
            fonts,
            pos + Vec2::new(18.5, 25.) * k,
            19. * k,
            Font::Bold,
            rgba(255, 249, 230, 1.),
            Align::Center,
            &letter(i).to_string(),
        );
        if p.progress.abs() < 0.999 || contested {
            let team = if p.progress >= 0. {
                Team::Crusaders
            } else {
                Team::Saracens
            };
            meter(
                ui,
                pos + Vec2::Y * 42. * k,
                Vec2::new(37., 4.) * k,
                p.progress.abs(),
                team_rgba(Some(team), 1.),
                false,
                1,
            );
        }
    }
}

fn tactical_map(s: &Session, assets: &mut Assets, world: &mut World, ui: &mut Ui) {
    let b = &s.battle;
    let k = ui.scale;
    let origin = ui.size * 0.5 - Vec2::new(610., 382.) * k;
    let at = |x, y| origin + Vec2::new(x, y) * k;
    ui.rect(Vec2::ZERO, ui.size, rgba(8, 6, 5, 0.65));
    plate(ui, origin, Vec2::new(1220., 764.) * k);
    draw_map(s, assets, world, ui, at(25., 25.), 714. * k, true);
    let gold = rgba(242, 201, 133, 1.);
    let white = rgba(251, 241, 213, 1.);
    let fonts = &mut assets.fonts;
    ui.text(
        world,
        fonts,
        at(780., 72.),
        30. * k,
        Font::Title,
        white,
        Align::Left,
        b.spec.name,
    );
    ui.text(
        world,
        fonts,
        at(780., 112.),
        16. * k,
        Font::Bold,
        gold,
        Align::Left,
        &format!(
            "{}   /   {}   /   {:02}:{:02}",
            b.spec.date,
            b.player().role.team.name(),
            b.time as u32 / 60,
            b.time as u32 % 60
        ),
    );
    for (i, p) in b.points.iter().enumerate() {
        let y = 156. + i as f32 * 92.;
        ui.rect(
            at(780., y),
            Vec2::new(406., 1.) * k,
            rgba(137, 111, 75, 0.75),
        );
        ui.panel(
            at(780., y + 18.),
            Vec2::splat(44. * k),
            team_rgba(p.owner, 1.),
            4. * k,
        );
        ui.text(
            world,
            fonts,
            at(802., y + 48.),
            23. * k,
            Font::Bold,
            white,
            Align::Center,
            &letter(i).to_string(),
        );
        ui.text(
            world,
            fonts,
            at(840., y + 34.),
            18. * k,
            Font::Bold,
            white,
            Align::Left,
            p.name,
        );
        let status = if b.stone.is_some_and(|v| v.target == p.pos) {
            "Incoming stone"
        } else if p.counts.iter().all(|n| *n > 0) {
            "Contested"
        } else {
            p.owner.map_or("Neutral", Team::name)
        };
        ui.text(
            world,
            fonts,
            at(840., y + 62.),
            16. * k,
            Font::Regular,
            gold,
            Align::Left,
            &format!(
                "{}   ·   {:.0} m",
                status,
                p.pos.distance(b.player().motion.pos)
            ),
        );
    }
    ui.text(
        world,
        fonts,
        at(780., 663.),
        16. * k,
        Font::Bold,
        gold,
        Align::Left,
        "NORTH UP   /   YOU IN GOLD   /   YOUR MEN IN GREEN",
    );
    ui.text(
        world,
        fonts,
        at(780., 706.),
        17. * k,
        Font::Regular,
        white,
        Align::Left,
        &assets
            .bindings
            .hints("{follow} Follow    {hold} Hold    {charge} Charge"),
    );
}

fn compass_bearing(yaw: f32) -> u32 {
    (-yaw.to_degrees()).rem_euclid(360.).round() as u32 % 360
}

#[test]
fn compass_matches_the_north_up_map() {
    for (degrees, expected) in [(0_f32, 0), (-90., 90), (90., 270), (180., 180), (360.1, 0)] {
        assert_eq!(compass_bearing(degrees.to_radians()), expected);
    }
}

fn vitals(s: &Session, assets: &mut Assets, world: &mut World, ui: &mut Ui) {
    let b = &s.battle;
    let me = b.player();
    let info = me.info();
    let k = ui.scale;
    let extra = usize::from(info.shield.is_some()) + usize::from(me.saddle.mount.is_some());
    let height = 111. + extra as f32 * 24. + if s.options.show_hints { 36. } else { 0. };
    let pos = Vec2::new(28. * k, ui.size.y - (height + 27.) * k);
    let at = |x, y| pos + Vec2::new(x, y) * k;
    let gold = rgba(241, 201, 129, 1.);
    let white = rgba(255, 244, 218, 1.);
    let fonts = &mut assets.fonts;
    plate(ui, pos, Vec2::new(409., height) * k);
    standard(ui, me.role.team, at(16., 13.));
    ui.text(
        world,
        fonts,
        at(65., 35.),
        22. * k,
        Font::Bold,
        white,
        Align::Left,
        info.name,
    );
    ui.text(
        world,
        fonts,
        at(392., 35.),
        19. * k,
        Font::Bold,
        white,
        Align::Right,
        &format!("{:.0} / {:.0}", me.vitals.health.ceil(), info.health),
    );
    let health = me.vitals.health / info.health;
    meter(
        ui,
        at(65., 45.),
        Vec2::new(327., 13.) * k,
        health,
        if health < 0.3 {
            rgba(255, 66, 34, 1.)
        } else {
            rgba(207, 53, 40, 1.)
        },
        false,
        10,
    );
    let mut y = 86.;
    let mut gauge = |title: &str, value: f32, color| {
        ui.text(
            world,
            fonts,
            at(17., y),
            15. * k,
            Font::Bold,
            gold,
            Align::Left,
            title,
        );
        meter(
            ui,
            at(104., y - 10.),
            Vec2::new(226., 8.) * k,
            value,
            color,
            false,
            5,
        );
        ui.text(
            world,
            fonts,
            at(392., y),
            15. * k,
            Font::Bold,
            white,
            Align::Right,
            &format!("{:.0}%", 100. * value.clamp(0., 1.)),
        );
        y += 24.;
    };
    if let Some(kind) = info.shield {
        let full = if kind == ShieldKind::Kite {
            SHIELD_HP_KITE
        } else {
            SHIELD_HP_ROUND
        };
        gauge(
            "Shield",
            me.vitals.shield_hp / full,
            rgba(134, 182, 214, 1.),
        );
    }
    if let Some(m) = me.saddle.mount {
        gauge(
            if me.role.class == Class::CamelArcher {
                "Camel"
            } else {
                "Horse"
            },
            m.health / me.role.class.mount_health(),
            rgba(219, 159, 80, 1.),
        );
    }
    let weapon = match me.hands.wield {
        Wield::Melee => melee_stats(info.melee).name,
        Wield::Ranged => ranged_stats(info.ranged.unwrap_or(RangedWeapon::CompositeBow)).name,
    };
    ui.text(
        world,
        fonts,
        at(17., y + 5.),
        19. * k,
        Font::Bold,
        white,
        Align::Left,
        weapon,
    );
    if let Some(r) = info.ranged {
        let unit = if r == RangedWeapon::Crossbow {
            "bolts"
        } else {
            "arrows"
        };
        ui.text(
            world,
            fonts,
            at(392., y + 5.),
            19. * k,
            Font::Bold,
            if me.quiver.ammo < 4 {
                rgba(255, 139, 92, 1.)
            } else {
                gold
            },
            Align::Right,
            &format!("{} {unit}", me.quiver.ammo),
        );
    } else if let Some(m) = me.saddle.mount {
        ui.text(
            world,
            fonts,
            at(392., y + 5.),
            17. * k,
            Font::Bold,
            gold,
            Align::Right,
            &format!("{:.1} m/s", m.speed.abs()),
        );
    }
    if s.options.show_hints {
        let tip = match (
            me.hands.wield,
            info.ranged.is_some(),
            me.saddle.mount.is_some(),
        ) {
            _ if me.fighter().braced() => "Braced   ·   Face the charge and hold still",
            _ if info.melee == MeleeWeapon::Spear => "Stand still and hold {guard} to brace",
            (Wield::Melee, _, true) if info.melee == MeleeWeapon::Lance => {
                "{sprint} gallop   ·   Hold {attack} to couch lance"
            }
            (Wield::Melee, true, _) => "{attack} strike   ·   {switch} ranged weapon",
            (Wield::Ranged, _, _) if matches!(me.hands.action, Action::Reload { .. }) => {
                "Reloading   ·   {switch} draw sidearm"
            }
            (Wield::Ranged, _, _) => "Hold {attack} to aim   ·   {switch} draw sidearm",
            _ => "{attack} strike   ·   {guard} guard   ·   {kick} kick",
        };
        let text = assets.bindings.hints(tip);
        let px = (15. * k)
            .min(15. * k * 377. * k / ui.measure(fonts, Font::Regular, 15. * k, &text).max(1.));
        ui.rect(
            at(16., y + 18.),
            Vec2::new(377., 1.) * k,
            rgba(152, 121, 79, 0.65),
        );
        ui.text(
            world,
            fonts,
            at(17., y + 44.),
            px,
            Font::Regular,
            gold,
            Align::Left,
            &text,
        );
    }
    if s.drill.is_none() {
        let command = me.command();
        let (n, action) = b.following().map_or((0, "under command"), |(order, n)| {
            (
                n,
                match order {
                    crusader_sim::ai::Order::FollowMe => "following",
                    crusader_sim::ai::Order::Hold(_) => "holding ground",
                    crusader_sim::ai::Order::Charge => "charging",
                },
            )
        });
        ui.shadowed(
            world,
            fonts,
            at(0., -15.),
            17. * k,
            Font::Bold,
            gold,
            Align::Left,
            &format!(
                "{}   ·   {n}/{} {action}   ·   {:.0} m",
                command.title, command.capacity, command.range
            ),
        );
    }
    let ms = 230. * k;
    let mp = ui.size - Vec2::splat(ms + 30. * k);
    plate(ui, mp - Vec2::new(6., 42.) * k, Vec2::new(242., 278.) * k);
    let bearing = compass_bearing(s.yaw);
    let dir = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][((bearing + 22) / 45 % 8) as usize];
    ui.text(
        world,
        fonts,
        mp + Vec2::new(5., -15.) * k,
        16. * k,
        Font::Bold,
        white,
        Align::Left,
        &format!("{dir}  {bearing:03}°"),
    );
    ui.text(
        world,
        fonts,
        mp + Vec2::new(224., -15.) * k,
        15. * k,
        Font::Bold,
        gold,
        Align::Right,
        &assets.bindings.hints("{map}  Map"),
    );
    draw_map(s, assets, world, ui, mp, ms, true);
}

fn draw_map(
    s: &Session,
    assets: &mut Assets,
    world: &mut World,
    ui: &mut Ui,
    pos: Vec2,
    size: f32,
    live: bool,
) {
    let k = ui.scale;
    let b = &s.battle;
    let large = size > 400. * k;
    let marker = if large { 1.65 * k } else { k };
    let half = b.spec.play_half;
    let to_map = |p: Vec3| pos + (Vec2::new(p.x, p.z) / half * 0.5 + Vec2::splat(0.5)) * size;
    ui.panel(
        pos - Vec2::splat(4.0 * k),
        Vec2::splat(size + 8.0 * k),
        rgba(10, 8, 6, 0.7),
        6.0 * k,
    );
    ui.image(
        pos,
        Vec2::splat(size),
        s.map_texture,
        Vec4::new(1.0, 1.0, 1.0, 0.95),
    );
    let me = b.player();
    if let Some(stone) = b.stone {
        let r = 14. * k;
        ui.panel(
            to_map(stone.target) - Vec2::splat(r),
            Vec2::splat(2. * r),
            rgba(255, 91, 21, 0.8),
            r,
        );
    }
    if live {
        for o in &b.soldiers {
            if !o.vitals.alive || o.role.id as usize == b.player {
                continue;
            }
            // Friends always; enemies only near (they are spotted).
            let team = o.role.team;
            let near = (o.motion.pos - me.motion.pos).length() < 40.0;
            if team != me.role.team && !near {
                continue;
            }
            let p = to_map(o.motion.pos);
            let col = if o.brain.order.is_some() && o.brain.leader == b.player {
                rgba(104, 255, 155, 1.)
            } else if team == me.role.team {
                rgba(110, 180, 255, 0.9)
            } else {
                team_rgba(Some(team), 0.95)
            };
            if large {
                ui.rect(
                    p - Vec2::splat(2.2 * marker),
                    Vec2::splat(4.4 * marker),
                    rgba(17, 14, 10, 0.7),
                );
            }
            ui.rect(
                p - Vec2::splat(1.5 * marker),
                Vec2::splat(3.0 * marker),
                col,
            );
        }
    }
    for (i, p) in b.points.iter().enumerate() {
        let c = to_map(p.pos);
        let r = if size > 400. * k { 13. } else { 10. } * k;
        ui.panel(
            c - Vec2::splat(r),
            Vec2::splat(r * 2.0),
            team_rgba(p.owner, 0.95),
            r,
        );
        ui.text(
            world,
            &mut assets.fonts,
            c + Vec2::new(0.0, 4.0 * k),
            14.0 * k,
            Font::Bold,
            rgba(255, 250, 235, 1.0),
            Align::Center,
            &letter(i).to_string(),
        );
    }
    for (t, base) in b.spec.bases.iter().enumerate() {
        let c = to_map(Vec3::new(base.x, 0.0, base.y));
        let team = if t == 0 {
            Team::Crusaders
        } else {
            Team::Saracens
        };
        ui.rect(
            c - Vec2::splat(5.0 * k),
            Vec2::splat(10.0 * k),
            team_rgba(Some(team), 0.9),
        );
    }
    if me.vitals.alive {
        let p = to_map(me.motion.pos);
        let f = Vec2::new(-s.yaw.sin(), -s.yaw.cos());
        for (pad, color) in [(2., rgba(24, 16, 8, 1.)), (0., rgba(255, 224, 70, 1.))] {
            for j in 0..=4 {
                let r = (if j == 0 { 5. } else { 2. } + pad) * marker;
                let at = p + f * (j as f32 * 3.5 * marker);
                ui.panel(at - Vec2::splat(r), Vec2::splat(2. * r), color, r);
            }
        }
    }
}

fn draw_deploy(s: &mut Session, assets: &mut Assets, world: &mut World, ui: &mut Ui, size: Vec2) {
    let k = ui.scale;
    ui.quads.clear();
    ui.rect(Vec2::ZERO, size, rgba(8, 6, 4, 0.68));
    // A change of side over the network gives another soldier, of the other side's classes.
    let side = s.battle.player().role.team;
    if !classes(side).contains(&s.class_choice) {
        s.class_choice = classes(side)[0];
    }
    if s.remote.is_some() {
        let bw = Vec2::new(260.0 * k, 40.0 * k);
        let other = side.enemy();
        if ui.button(
            world,
            &mut assets.fonts,
            Vec2::new(size.x / 2.0 - bw.x / 2.0, 168.0 * k),
            bw,
            &format!("Fight for the {} instead", other.name()),
            false,
            15.0 * k,
        ) && let Some(r) = &mut s.remote
        {
            r.request_side(other);
        }
    }
    let b = &s.battle;
    let me = b.player();
    let team = me.role.team;
    crate::lobby::roster(ui, world, &mut assets.fonts, s);
    let title = if me.record.deaths == 0 {
        b.spec.name
    } else {
        "You have fallen"
    };
    ui.shadowed(
        world,
        &mut assets.fonts,
        Vec2::new(size.x / 2.0, 120.0 * k),
        40.0 * k,
        Font::Title,
        rgba(245, 225, 180, 1.0),
        Align::Center,
        title,
    );
    let tickets = b.tickets[team_index(team)];
    ui.shadowed(
        world,
        &mut assets.fonts,
        Vec2::new(size.x / 2.0, 155.0 * k),
        17.0 * k,
        Font::Regular,
        rgba(220, 205, 175, 1.0),
        Align::Center,
        &format!("{} reinforcements remain to the {}", tickets, team.name()),
    );
    // Classes.
    let card = Vec2::new(300.0 * k, 82.0 * k);
    let x = size.x / 2.0 - 640.0 * k;
    let mut y = 210.0 * k;
    for (i, class) in classes(team).iter().copied().enumerate() {
        let info = class_info(class);
        let pos = Vec2::new(x, y);
        let selected = s.class_choice == class;
        let hover = ui.hovered(pos, card);
        ui.panel(
            pos,
            card,
            if selected {
                rgba(120, 30, 22, 0.9)
            } else if hover {
                rgba(60, 48, 34, 0.9)
            } else {
                rgba(24, 20, 16, 0.85)
            },
            6.0 * k,
        );
        ui.frame(
            pos,
            card,
            1.5,
            if selected {
                rgba(230, 190, 110, 1.0)
            } else {
                rgba(140, 110, 70, 0.6)
            },
        );
        ui.text(
            world,
            &mut assets.fonts,
            pos + Vec2::new(16.0 * k, 32.0 * k),
            22.0 * k,
            Font::Bold,
            rgba(250, 238, 210, 1.0),
            Align::Left,
            &format!("{}  {}", i + 1, info.name),
        );
        ui.paragraph(
            world,
            &mut assets.fonts,
            pos + Vec2::new(16.0 * k, 53.0 * k),
            card.x - 30.0 * k,
            13.0 * k,
            Font::Regular,
            rgba(215, 200, 170, 1.0),
            info.role,
        );
        if hover && ui.clicked {
            s.class_choice = class;
            s.cues.push(Cue::Click);
        }
        y += card.y + 12.0 * k;
    }
    // Where to deploy: the map with the spawn points.
    let ms = 520.0 * k;
    let mp = Vec2::new(size.x / 2.0 - 300.0 * k, 222.0 * k);
    draw_map(s, assets, world, ui, mp, ms, false);
    let b = &s.battle;
    let half = b.spec.play_half;
    let mut options = b.spawn_options(team);
    if s.class_choice.mounted() {
        s.spawn_choice = b.points.len();
        options.retain(|(index, _, _)| *index == s.spawn_choice);
    }
    for (index, at, name) in options {
        let c = mp + (Vec2::new(at.x, at.z) / half * 0.5 + Vec2::splat(0.5)) * ms;
        let r = 16.0 * k;
        let selected = s.spawn_choice == index;
        let hover = ui.hovered(c - Vec2::splat(r), Vec2::splat(r * 2.0));
        ui.frame(
            c - Vec2::splat(r),
            Vec2::splat(r * 2.0),
            if selected { 3.0 * k } else { 1.5 * k },
            if selected {
                rgba(255, 230, 130, 1.0)
            } else {
                rgba(255, 255, 255, if hover { 0.9 } else { 0.5 })
            },
        );
        if selected || hover {
            ui.shadowed(
                world,
                &mut assets.fonts,
                c + Vec2::new(0.0, -r - 6.0 * k),
                14.0 * k,
                Font::Bold,
                rgba(255, 240, 200, 1.0),
                Align::Center,
                name,
            );
        }
        if hover && ui.clicked {
            s.spawn_choice = index;
            s.cues.push(Cue::Click);
        }
    }
    if !s
        .battle
        .spawn_options(team)
        .iter()
        .any(|o| o.0 == s.spawn_choice)
    {
        s.spawn_choice = s.battle.points.len();
    }
    // Deploy.
    let ready = s.death_t > 3.0 || me_deaths(s) == 0;
    let label = if ready {
        "Deploy  (Space)".to_string()
    } else {
        format!("Deploy in {:.0}", (3.0 - s.death_t).max(0.0).ceil())
    };
    let bp = Vec2::new(size.x / 2.0 + 260.0 * k, 222.0 * k + ms + 20.0 * k);
    if ui.button(
        world,
        &mut assets.fonts,
        bp - Vec2::new(260.0 * k, 0.0),
        Vec2::new(260.0 * k, 52.0 * k),
        &label,
        ready,
        20.0 * k,
    ) && ready
    {
        let (class, choice) = (s.class_choice, s.spawn_choice);
        crate::game::request_spawn(s, class, choice);
    }
    let controls=assets.bindings.hints("{forward} {left} {back} {right} move   ·   {sprint} sprint   ·   {jump} jump   ·   {attack} attack   ·   {guard} guard   ·   {kick} kick   ·   {switch} weapon   ·   {map} map   ·   {view} camera   ·   {scores} scores   ·   Esc pause");
    ui.paragraph(
        world,
        &mut assets.fonts,
        Vec2::new(size.x / 2.0 - 640.0 * k, size.y - 70.0 * k),
        1280.0 * k,
        14.0 * k,
        Font::Regular,
        rgba(220, 205, 175, 0.9),
        &controls,
    );
}

fn me_deaths(s: &Session) -> u32 {
    s.battle.player().record.deaths
}

fn draw_scores(
    s: &Session,
    fonts: &mut crate::ui::Fonts,
    world: &mut World,
    ui: &mut Ui,
    size: Vec2,
) {
    let k = ui.scale;
    let w = 900.0 * k;
    let pos = Vec2::new(size.x / 2.0 - w / 2.0, 140.0 * k);
    ui.panel(pos, Vec2::new(w, 640.0 * k), rgba(10, 8, 6, 0.82), 8.0 * k);
    for (t, team) in [Team::Crusaders, Team::Saracens].into_iter().enumerate() {
        let x = pos.x + 24.0 * k + t as f32 * w / 2.0;
        let st = s.battle.stats[t];
        ui.text(
            world,
            fonts,
            Vec2::new(x, pos.y + 36.0 * k),
            22.0 * k,
            Font::Bold,
            team_rgba(Some(team), 1.0),
            Align::Left,
            team.name(),
        );
        ui.text(
            world,
            fonts,
            Vec2::new(x + 400.0 * k, pos.y + 36.0 * k),
            14.0 * k,
            Font::Regular,
            rgba(220, 205, 175, 1.0),
            Align::Right,
            &format!("{} slain · {} banners taken", st.kills, st.captures),
        );
        let mut list: Vec<_> = s
            .battle
            .soldiers
            .iter()
            .filter(|o| o.role.team == team)
            .collect();
        list.sort_by_key(|o| (Reverse(o.record.kills), o.record.deaths));
        for (i, o) in list.iter().take(20).enumerate() {
            let y = pos.y + 70.0 * k + i as f32 * 27.0 * k;
            let col = if o.role.is_player {
                rgba(255, 225, 120, 1.0)
            } else if o.vitals.alive {
                rgba(235, 225, 200, 1.0)
            } else {
                rgba(150, 140, 125, 1.0)
            };
            ui.text(
                world,
                fonts,
                Vec2::new(x, y),
                14.0 * k,
                Font::Regular,
                col,
                Align::Left,
                &format!("{}  ({})", o.persona.name, o.info().name),
            );
            ui.text(
                world,
                fonts,
                Vec2::new(x + 400.0 * k, y),
                14.0 * k,
                Font::Bold,
                col,
                Align::Right,
                &format!("{} / {}", o.record.kills, o.record.deaths),
            );
        }
    }
}

fn draw_pause(
    s: &mut Session,
    fonts: &mut crate::ui::Fonts,
    world: &mut World,
    ui: &mut Ui,
    size: Vec2,
) {
    let k = ui.scale;
    ui.rect(Vec2::ZERO, size, rgba(6, 4, 2, 0.6));
    if s.options_open {
        let w = 760.0 * k;
        let origin = Vec2::new(size.x / 2.0 - w / 2.0, size.y / 2.0 - 380.0 * k);
        let bottom = crate::menu::options_panel(ui, world, fonts, &mut s.options, origin);
        let bw = Vec2::new(220.0 * k, 50.0 * k);
        if ui.button(
            world,
            fonts,
            Vec2::new(size.x / 2.0 - bw.x / 2.0, bottom + 20.0 * k),
            bw,
            "Back",
            false,
            19.0 * k,
        ) {
            s.options_open = false;
        }
        return;
    }
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, size.y / 2.0 - 120.0 * k),
        48.0 * k,
        Font::Title,
        rgba(245, 225, 180, 1.0),
        Align::Center,
        "Paused",
    );
    let bw = Vec2::new(300.0 * k, 52.0 * k);
    let x = size.x / 2.0 - bw.x / 2.0;
    if ui.button(
        world,
        fonts,
        Vec2::new(x, size.y / 2.0 - 60.0 * k),
        bw,
        "Resume",
        false,
        20.0 * k,
    ) {
        s.paused = false;
    }
    if ui.button(
        world,
        fonts,
        Vec2::new(x, size.y / 2.0 + 10.0 * k),
        bw,
        "Leave the field",
        false,
        20.0 * k,
    ) {
        s.leave_requested = true;
    }
    if ui.button(
        world,
        fonts,
        Vec2::new(x, size.y / 2.0 + 80.0 * k),
        bw,
        "Options",
        false,
        20.0 * k,
    ) {
        s.options_open = true;
    }
}

fn draw_end(
    s: &mut Session,
    fonts: &mut crate::ui::Fonts,
    world: &mut World,
    ui: &mut Ui,
    size: Vec2,
) {
    let k = ui.scale;
    let Some(winner) = s.battle.winner else {
        return;
    };
    let a = (s.ended_t / 1.5).min(1.0);
    ui.rect(Vec2::ZERO, size, rgba(6, 4, 2, 0.55 * a));
    let me = s.battle.player();
    let (title, col) = if winner == me.role.team {
        ("Victory", rgba(250, 215, 120, a))
    } else {
        ("Defeat", rgba(220, 80, 60, a))
    };
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, size.y / 2.0 - 90.0 * k),
        84.0 * k,
        Font::Title,
        col,
        Align::Center,
        title,
    );
    let line = format!(
        "The {} hold the field of {}.",
        winner.name(),
        s.battle.spec.name
    );
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, size.y / 2.0 - 30.0 * k),
        22.0 * k,
        Font::Regular,
        rgba(235, 220, 190, a),
        Align::Center,
        &line,
    );
    let mine = format!(
        "{}   ·   {} kills   ·   {} captures   ·   {} deaths",
        me.command().title,
        me.record.kills,
        me.record.captures,
        me.record.deaths
    );
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, size.y / 2.0 + 6.0 * k),
        18.0 * k,
        Font::Regular,
        rgba(220, 205, 175, a),
        Align::Center,
        &mine,
    );
    // In the campaign: what this battle means for the war.
    let mut button_y = size.y / 2.0 + 50.0 * k;
    if s.remote.is_some() {
        let left = (crusader_server::host::INTERMISSION - s.ended_t).max(0.0);
        ui.shadowed(
            world,
            fonts,
            Vec2::new(size.x / 2.0, size.y / 2.0 + 40.0 * k),
            20.0 * k,
            Font::Bold,
            rgba(240, 210, 130, a),
            Align::Center,
            &format!("The next field in {left:.0} s"),
        );
        button_y += 36.0 * k;
    }
    if let Some(index) = s.campaign {
        let won = winner == me.role.team;
        let line = match (won, crate::campaign::BATTLES.get(index + 1)) {
            (true, Some(next)) => format!(
                "The campaign marches on to {}.",
                crusader_sim::maps::spec(next.map).name
            ),
            (true, None) => "The war is won.".to_string(),
            (false, _) => "The campaign waits: this field must be fought again.".to_string(),
        };
        ui.shadowed(
            world,
            fonts,
            Vec2::new(size.x / 2.0, size.y / 2.0 + 40.0 * k),
            20.0 * k,
            Font::Bold,
            if won {
                rgba(240, 210, 130, a)
            } else {
                rgba(230, 150, 120, a)
            },
            Align::Center,
            &line,
        );
        button_y += 36.0 * k;
    }
    if s.ended_t > 2.0 {
        let bw = Vec2::new(320.0 * k, 52.0 * k);
        if ui.button(
            world,
            fonts,
            Vec2::new(size.x / 2.0 - bw.x / 2.0, button_y),
            bw,
            if s.remote.is_some() {
                "Leave the battle  (Enter)"
            } else {
                "Return to camp  (Enter)"
            },
            false,
            20.0 * k,
        ) {
            s.leave_requested = true;
        }
    }
}

#[test]
fn aligned_banners_and_distances_are_separate_at_each_scale() {
    for k in [0.4, 1.0, 2.0] {
        let first = Vec2::new(340.0, 420.0);
        let second = banner_position(first, &[first], k);
        let third = banner_position(first, &[first, second], k);
        assert!(first.y - second.y >= 50.0 * k && second.y - third.y >= 50.0 * k);
        let other = first + Vec2::X * 55.0 * k;
        assert_eq!(banner_position(other, &[first, second], k), other);
    }
}
