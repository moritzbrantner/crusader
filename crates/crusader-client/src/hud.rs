//! The battle's HUD and its screens: reinforcements and banners, the crosshair with the
//! direction of the blow being wound and of the one coming, health and arms, the map, the kill
//! feed, the deployment screen after death, the roll of the fallen (Tab), pause and the end.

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
    if !s.paused && !me.alive && s.battle.winner.is_none() {
        let classes = classes(me.team);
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
    let k = ui.scale;
    let fonts = &mut assets.fonts;
    let b = &s.battle;
    let me = b.player();
    let my_team = me.team;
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
            ui.shadowed(
                world,
                fonts,
                sp + Vec2::new(0.0, r + 15.0 * k),
                13.0 * k,
                Font::Regular,
                rgba(240, 230, 210, 0.9),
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
        if !o.alive || o.team != my_team || o.is_player {
            continue;
        }
        let d = (o.pos - eye).length();
        if d > 45.0 {
            continue;
        }
        if let Some(sp) = project(vp, o.pos + Vec3::Y * 2.15, size) {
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
        let top = 18.0 * k;
        let bar_w = 230.0 * k;
        let bar_h = 14.0 * k;
        let np = b.points.len() as f32;
        let strip = np * 40.0 * k;
        let total = bar_w * 2.0 + strip + 40.0 * k;
        let x0 = center.x - total / 2.0;
        ui.panel(
            Vec2::new(x0 - 12.0 * k, top - 10.0 * k),
            Vec2::new(total + 24.0 * k, 58.0 * k),
            rgba(10, 8, 6, 0.55),
            8.0 * k,
        );
        for (t, team) in [Team::Crusaders, Team::Saracens].into_iter().enumerate() {
            let start = b.start_tickets[t].max(1) as f32;
            let frac = (b.tickets[t] as f32 / start).clamp(0.0, 1.0);
            let x = if t == 0 {
                x0
            } else {
                x0 + bar_w + strip + 40.0 * k
            };
            ui.rect(
                Vec2::new(x, top + 18.0 * k),
                Vec2::new(bar_w, bar_h),
                rgba(30, 26, 22, 0.9),
            );
            let fill = bar_w * frac;
            let fx = if t == 0 { x + bar_w - fill } else { x };
            ui.rect(
                Vec2::new(fx, top + 18.0 * k),
                Vec2::new(fill, bar_h),
                team_rgba(Some(team), 0.95),
            );
            let label = format!("{}  {}", team.name(), b.tickets[t]);
            let align = if t == 0 { Align::Right } else { Align::Left };
            let tx = if t == 0 { x + bar_w } else { x };
            let col = if team == my_team {
                rgba(255, 245, 220, 1.0)
            } else {
                rgba(220, 210, 190, 0.9)
            };
            ui.shadowed(
                world,
                fonts,
                Vec2::new(tx, top + 12.0 * k),
                15.0 * k,
                Font::Bold,
                col,
                align,
                &label,
            );
        }
        for (i, p) in b.points.iter().enumerate() {
            let cx = x0 + bar_w + 20.0 * k + (i as f32 + 0.5) * 40.0 * k;
            let r = 14.0 * k;
            let c = Vec2::new(cx, top + 25.0 * k);
            ui.panel(
                c - Vec2::splat(r + 2.0),
                Vec2::splat(r * 2.0 + 4.0),
                rgba(0, 0, 0, 0.6),
                r + 2.0,
            );
            ui.panel(
                c - Vec2::splat(r),
                Vec2::splat(r * 2.0),
                team_rgba(p.owner, 0.95),
                r,
            );
            ui.text(
                world,
                fonts,
                c + Vec2::new(0.0, 6.0 * k),
                16.0 * k,
                Font::Bold,
                rgba(255, 250, 235, 1.0),
                Align::Center,
                &letter(i).to_string(),
            );
            // Progress toward the side gaining it.
            let prog = p.progress;
            if p.owner.is_none() || prog.abs() < 0.999 {
                let w = 26.0 * k;
                ui.rect(
                    c + Vec2::new(-w / 2.0, r + 4.0 * k),
                    Vec2::new(w, 3.0 * k),
                    rgba(0, 0, 0, 0.7),
                );
                let team = if prog >= 0.0 {
                    Team::Crusaders
                } else {
                    Team::Saracens
                };
                ui.rect(
                    c + Vec2::new(-w / 2.0, r + 4.0 * k),
                    Vec2::new(w * prog.abs(), 3.0 * k),
                    team_rgba(Some(team), 1.0),
                );
            }
        }
    }

    // Messages.
    let deploying = !me.alive && b.winner.is_none();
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

    if me.alive {
        draw_alive(s, ui, size, assets.vignette, camera);
        draw_status(s, assets, world, ui, size);
    }
    let b = &s.battle;
    if b.winner.is_none() && !b.player().alive && !s.paused {
        draw_deploy(s, assets, world, ui, size);
    }
    let fonts = &mut assets.fonts;
    if s.show_scores {
        draw_scores(s, fonts, world, ui, size);
    }
    if let Some(d) = &s.drill
        && !s.paused
        && d.draw(ui, world, fonts, size)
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

fn dir_offset(d: AttackDir) -> Vec2 {
    match d {
        AttackDir::Left => Vec2::new(-1.0, 0.0),
        AttackDir::Right => Vec2::new(1.0, 0.0),
        AttackDir::Overhead => Vec2::new(0.0, -1.0),
        AttackDir::Thrust => Vec2::new(0.0, 1.0),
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
    let life = (me.health / info.health).clamp(0.0, 1.0);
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
    match (me.wield, me.action) {
        (Wield::Ranged, Action::Aim { t }) => {
            let r = ranged_stats(info.ranged.unwrap_or(RangedWeapon::CompositeBow));
            let focal = size.y * 0.5 / (camera.fov_y * 0.5).tan();
            let gap = (r.aim_spread(t, me.vel) * focal * 1.6).clamp(4.0 * k, 75.0 * k);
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
                ui.rect(p - sz / 2.0, sz, white);
            }
        }
        _ => {
            ui.panel(
                center - Vec2::splat(2.5 * k),
                Vec2::splat(5.0 * k),
                white,
                2.5 * k,
            );
        }
    }
    if let Action::Reload { t, dur } = me.action {
        let origin = center + Vec2::new(-34.0, 30.0) * k;
        ui.rect(origin, Vec2::new(68.0, 5.0) * k, rgba(18, 13, 9, 0.8));
        ui.rect(
            origin,
            Vec2::new(68.0 * (t / dur).clamp(0.0, 1.0), 5.0) * k,
            rgba(243, 204, 130, 1.0),
        );
    }
    // The blow being wound: a bar on its side of the crosshair.
    if let Some(dir) = me.action.attacking() {
        let off = dir_offset(dir);
        let p = center + off * 34.0 * k;
        let sz = if off.x != 0.0 {
            Vec2::new(5.0 * k, 26.0 * k)
        } else {
            Vec2::new(26.0 * k, 5.0 * k)
        };
        let ready = match me.action {
            Action::Ready { t, .. } => (t / me.melee().windup).min(1.0),
            _ => 1.0,
        };
        let col = if ready >= 1.0 {
            rgba(255, 220, 120, 0.95)
        } else {
            rgba(255, 255, 255, 0.5)
        };
        ui.rect(p - sz / 2.0, sz, col);
    }
    if let Action::Block { dir, t } = me.action {
        let shield = me.has_shield();
        let col = if (GUARD_START..=PARRY_WINDOW).contains(&t) {
            rgba(255, 215, 119, 1.0)
        } else {
            rgba(140, 200, 255, 0.9)
        };
        if shield {
            ui.frame(
                center - Vec2::splat(30.0 * k),
                Vec2::splat(60.0 * k),
                2.0 * k,
                col,
            );
        }
        if !shield || t <= PARRY_WINDOW {
            let off = dir_offset(dir);
            let p = center + off * 42.0 * k;
            let sz = if off.x != 0.0 {
                Vec2::new(4.0 * k, 34.0 * k)
            } else {
                Vec2::new(34.0 * k, 4.0 * k)
            };
            ui.rect(p - sz / 2.0, sz, col);
        }
    }
    // The blow coming: red on the side it comes from (block that way without a shield).
    if let Some((dir, strength)) = s.incoming {
        let off = dir_offset(dir);
        // An attacker's right is the defender's left.
        let off = Vec2::new(-off.x, off.y);
        let p = center + off * 58.0 * k;
        let sz = if off.x != 0.0 {
            Vec2::new(6.0 * k, 40.0 * k)
        } else {
            Vec2::new(40.0 * k, 6.0 * k)
        };
        ui.rect(
            p - sz / 2.0,
            sz,
            Vec4::new(0.9, 0.1, 0.05, 0.4 + 0.5 * strength),
        );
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
    if !me.alive {
        return;
    }
    if let Some(aim) = b.siege_aim(b.player, s.yaw) {
        let engine = if aim.heavy { "Trebuchet" } else { "Mangonel" };
        let action = if aim.wait > 0. {
            format!("Reloading  {:.0} s", aim.wait.ceil())
        } else {
            "G  ·  Fire".to_string()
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
        && me.pos.distance(stone.target) < stone.radius() + 7.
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
            .find(|(_, p)| p.contains(me.pos))
    {
        let side = team_index(me.team);
        let friendly = p.counts[side];
        let enemy = p.counts[1 - side];
        let secure = p.secure_for(me.team);
        let state = if secure
            && me
                .info()
                .ranged
                .is_some_and(|r| me.ammo < ranged_stats(r).ammo)
        {
            "Resupplying"
        } else if secure && p.progress.abs() >= 0.999 {
            "Secure"
        } else if friendly == enemy {
            "Contested"
        } else if friendly < enemy {
            "Outnumbered"
        } else if p.owner == Some(me.team) {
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
            me.team
        } else {
            me.team.enemy()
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
    let info = me.info();
    let life = (me.health / info.health).clamp(0.0, 1.0);
    let x = 30.0 * k;
    let y = size.y - 90.0 * k;
    ui.panel(
        Vec2::new(x - 12.0 * k, y - 34.0 * k),
        Vec2::new(408.0 * k, 92.0 * k),
        rgba(10, 8, 6, 0.55),
        8.0 * k,
    );
    ui.shadowed(
        world,
        fonts,
        Vec2::new(x, y - 10.0 * k),
        18.0 * k,
        Font::Bold,
        rgba(245, 232, 200, 1.0),
        Align::Left,
        info.name,
    );
    let arm = match me.wield {
        Wield::Melee => melee_stats(info.melee).name.to_string(),
        Wield::Ranged => {
            let r = ranged_stats(info.ranged.unwrap_or(RangedWeapon::CompositeBow));
            format!(
                "{}  {} {}",
                r.name,
                me.ammo,
                if info.ranged == Some(RangedWeapon::Crossbow) {
                    "bolts"
                } else {
                    "arrows"
                }
            )
        }
    };
    ui.shadowed(
        world,
        fonts,
        Vec2::new(x + 380.0 * k, y - 10.0 * k),
        14.0 * k,
        Font::Regular,
        rgba(220, 210, 185, 1.0),
        Align::Right,
        &arm,
    );
    ui.rect(
        Vec2::new(x, y + 4.0 * k),
        Vec2::new(380.0 * k, 12.0 * k),
        rgba(30, 20, 18, 0.9),
    );
    let hcol = if life > 0.35 {
        rgba(200, 50, 40, 1.0)
    } else {
        rgba(240, 70, 50, 1.0)
    };
    ui.rect(
        Vec2::new(x, y + 4.0 * k),
        Vec2::new(380.0 * k * life, 12.0 * k),
        hcol,
    );
    // The shield: what is left of it, over the health bar.
    if let Some(kind) = info.shield {
        let full = if kind == ShieldKind::Kite {
            SHIELD_HP_KITE
        } else {
            SHIELD_HP_ROUND
        };
        let sl = (me.shield_hp / full).clamp(0.0, 1.0);
        ui.rect(
            Vec2::new(x, y),
            Vec2::new(380.0 * k, 3.0 * k),
            rgba(30, 20, 18, 0.9),
        );
        ui.rect(
            Vec2::new(x, y),
            Vec2::new(380.0 * k * sl, 3.0 * k),
            rgba(150, 130, 100, 1.0),
        );
    }
    // The horse: its health under the rider's.
    if let Some(m) = me.mount {
        let hl = (m.health / me.class.mount_health()).clamp(0.0, 1.0);
        ui.rect(
            Vec2::new(x, y + 19.0 * k),
            Vec2::new(380.0 * k, 5.0 * k),
            rgba(30, 20, 18, 0.9),
        );
        ui.rect(
            Vec2::new(x, y + 19.0 * k),
            Vec2::new(380.0 * k * hl, 5.0 * k),
            rgba(170, 120, 60, 1.0),
        );
    }
    let tip = match (me.wield, info.ranged.is_some(), me.mount.is_some()) {
        _ if me.braced() => "Spear braced  ·  Face the charge and hold still",
        _ if info.melee == MeleeWeapon::Spear => {
            "Stand still and hold RMB to brace against a charge"
        }
        (Wield::Melee, _, true) if info.melee == MeleeWeapon::Lance => {
            "Shift gallop · Hold LMB at speed to couch your lance"
        }
        (Wield::Melee, _, true) => "W/S pace · A/D rein · Shift gallop · LMB strike",
        (Wield::Melee, true, _) => "X: take up your missile weapon",
        (Wield::Ranged, _, _) if matches!(me.action, Action::Reload { .. }) => {
            "Reloading · X to draw melee weapon"
        }
        (Wield::Ranged, _, _) => "Hold LMB to draw, release to loose · X: melee",
        _ => "LMB strike · RMB guard · F kick",
    };
    ui.shadowed(
        world,
        fonts,
        Vec2::new(x, y + 38.0 * k),
        12.0 * k,
        Font::Regular,
        rgba(210, 200, 175, 0.85),
        Align::Left,
        tip,
    );
    if let Some((order, n)) = b.following() {
        let what = match order {
            crusader_sim::ai::Order::FollowMe => "follow you",
            crusader_sim::ai::Order::Hold(_) => "hold their ground",
            crusader_sim::ai::Order::Charge => "charge",
        };
        ui.shadowed(
            world,
            fonts,
            Vec2::new(x, y - 42.0 * k),
            13.0 * k,
            Font::Bold,
            rgba(240, 225, 170, 0.95),
            Align::Left,
            &format!("{n} men {what}  ·  F1 follow · F2 hold · F3 charge"),
        );
    }
    // The map.
    let ms = 210.0 * k;
    let mp = Vec2::new(size.x - ms - 24.0 * k, size.y - ms - 24.0 * k);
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
            if !o.alive || o.is_player {
                continue;
            }
            // Friends always; enemies only near (they are spotted).
            let near = (o.pos - me.pos).length() < 40.0;
            if o.team != me.team && !near {
                continue;
            }
            let p = to_map(o.pos);
            let col = if o.team == me.team {
                rgba(110, 180, 255, 0.9)
            } else {
                team_rgba(Some(o.team), 0.95)
            };
            ui.rect(p - Vec2::splat(1.5 * k), Vec2::splat(3.0 * k), col);
        }
    }
    for (i, p) in b.points.iter().enumerate() {
        let c = to_map(p.pos);
        let r = 8.0 * k;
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
            11.0 * k,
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
    if me.alive {
        let p = to_map(me.pos);
        ui.panel(
            p - Vec2::splat(4.0 * k),
            Vec2::splat(8.0 * k),
            rgba(255, 240, 120, 1.0),
            4.0 * k,
        );
        let f = Vec2::new(-s.yaw.sin(), -s.yaw.cos());
        for j in 1..4 {
            ui.rect(
                p + f * (j as f32 * 4.0 * k) - Vec2::splat(1.2 * k),
                Vec2::splat(2.4 * k),
                rgba(255, 240, 120, 0.9),
            );
        }
    }
}

fn draw_deploy(s: &mut Session, assets: &mut Assets, world: &mut World, ui: &mut Ui, size: Vec2) {
    let k = ui.scale;
    ui.quads.clear();
    ui.rect(Vec2::ZERO, size, rgba(8, 6, 4, 0.68));
    // A change of side over the network gives another soldier, of the other side's classes.
    let side = s.battle.player().team;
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
    let team = me.team;
    crate::lobby::roster(ui, world, &mut assets.fonts, s);
    let title = if me.deaths == 0 {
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
    let controls = "WASD move (on horseback: W/S pace, A/D rein) · Shift run or gallop · Space jump · Mouse look · LMB strike: move the mouse left, right, up or down first to choose the blow · RMB block (match the red marker without a shield) · F kick · X change arms · F1 follow me · F2 hold · F3 charge · V view · Tab roll · Esc pause";
    ui.paragraph(
        world,
        &mut assets.fonts,
        Vec2::new(size.x / 2.0 - 640.0 * k, size.y - 70.0 * k),
        1280.0 * k,
        14.0 * k,
        Font::Regular,
        rgba(220, 205, 175, 0.9),
        controls,
    );
}

fn me_deaths(s: &Session) -> u32 {
    s.battle.player().deaths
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
            .filter(|o| o.team == team)
            .collect();
        list.sort_by(|a, b| b.kills.cmp(&a.kills).then(a.deaths.cmp(&b.deaths)));
        for (i, o) in list.iter().take(20).enumerate() {
            let y = pos.y + 70.0 * k + i as f32 * 27.0 * k;
            let col = if o.is_player {
                rgba(255, 225, 120, 1.0)
            } else if o.alive {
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
                &format!("{}  ({})", o.name, class_info(o.class).name),
            );
            ui.text(
                world,
                fonts,
                Vec2::new(x + 400.0 * k, y),
                14.0 * k,
                Font::Bold,
                col,
                Align::Right,
                &format!("{} / {}", o.kills, o.deaths),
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
        let origin = Vec2::new(size.x / 2.0 - w / 2.0, size.y / 2.0 - 260.0 * k);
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
    let (title, col) = if winner == me.team {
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
    let mine = format!("You slew {} and fell {} times.", me.kills, me.deaths);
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
        let won = winner == me.team;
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
