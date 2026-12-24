//! The field from above: the painted map, the tactical map held up in battle, and the small one.

use glam::{Vec2, Vec3, Vec4};
use render_engine::material::{Sampler, TextureData};
use render_engine::world::{TextureId, World};

use crusader_sim::Battle;
use crusader_sim::Team;
use crusader_sim::terrain::Ground;

use super::{letter, plate, team_rgba};
use crate::assets::Assets;
use crate::session::Session;
use crate::ui::{Align, Font, Ui, rgba};
use crate::wgpu;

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

pub(super) fn tactical_map(s: &Session, assets: &mut Assets, world: &mut World, ui: &mut Ui) {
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

pub(super) fn compass_bearing(yaw: f32) -> u32 {
    (-yaw.to_degrees()).rem_euclid(360.).round() as u32 % 360
}

pub(super) fn draw_map(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compass_matches_the_north_up_map() {
        for (degrees, expected) in [(0_f32, 0), (-90., 90), (90., 270), (180., 180), (360.1, 0)] {
            assert_eq!(compass_bearing(degrees.to_radians()), expected);
        }
    }
}
