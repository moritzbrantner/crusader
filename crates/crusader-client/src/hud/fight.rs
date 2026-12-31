//! How the fight stands, drawn where it is fought: a mark over every foe near enough to matter,
//! an arrow toward the dangers out of sight, and under the crosshair the one thing to do next.
//! What they say is worked out in `crusader_cues::coach`.

use glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::world::World;

use crusader_cues::coach::{Foe, Tone};
use crusader_sim::soldier::*;

use super::{arc, project};
use crate::assets::Assets;
use crate::session::Session;
use crate::ui::{Align, Font, Ui, rgba};

const DANGER: Vec4 = Vec4::new(0.95, 0.16, 0.07, 1.0);
const FAR_DANGER: Vec4 = Vec4::new(1.0, 0.48, 0.1, 1.0);
const CHANCE: Vec4 = Vec4::new(1.0, 0.78, 0.25, 1.0);
const GUARDED: Vec4 = Vec4::new(0.48, 0.73, 1.0, 1.0);
const FOE: Vec4 = Vec4::new(0.96, 0.87, 0.76, 0.6);
const SHADE: Vec4 = Vec4::new(0.0, 0.0, 0.0, 0.6);

fn dot(ui: &mut Ui, at: Vec2, r: f32, col: Vec4) {
    ui.panel(at - Vec2::splat(r), Vec2::splat(2.0 * r), col, r);
}

fn line(ui: &mut Ui, from: Vec2, to: Vec2, width: f32, col: Vec4) {
    let n = (from.distance(to) / (width * 0.4)).ceil().max(1.0);
    for j in 0..=n as i32 {
        dot(ui, from.lerp(to, j as f32 / n), width * 0.5, col);
    }
}

/// An arrowhead with its point at `tip`, pointing along `way`, on a dark edge.
fn arrow(ui: &mut Ui, tip: Vec2, way: Vec2, long: f32, width: f32, col: Vec4) {
    for (w, c) in [(width * 1.7, SHADE), (width, col)] {
        for side in [way.perp(), -way.perp()] {
            line(ui, tip, tip - (way - side) * long * 0.7, w, c);
        }
    }
}

/// The marks over the foes' heads, and arrows round the crosshair to dangers out of the picture.
pub fn marks(
    s: &Session,
    ui: &mut Ui,
    size: Vec2,
    camera: &render_engine::scene::Camera,
    view: Mat4,
) {
    let b = &s.battle;
    let (k, center) = (ui.scale, size / 2.0);
    for m in &s.coach.marks {
        let Some(o) = b.soldiers.get(m.id) else {
            continue;
        };
        let head = o.motion.pos + Vec3::Y * (2.25 + o.saddle.rise());
        let shown =
            project(view, head, size).filter(|p| p.cmpge(Vec2::ZERO).all() && p.cmple(size).all());
        let Some(at) = shown else {
            if m.foe.danger() {
                let to = o.motion.pos - b.player().motion.pos;
                let look = camera.target - camera.eye;
                let look = Vec2::new(look.x, look.z).normalize_or_zero();
                let to = Vec2::new(to.x, to.z).normalize_or_zero();
                let way = Vec2::new(look.perp_dot(to), -look.dot(to));
                let col = match m.foe {
                    Foe::Strikes { .. } => DANGER,
                    _ => FAR_DANGER,
                };
                arrow(ui, center + way * 112.0 * k, way, 20.0 * k, 6.0 * k, col);
            }
            continue;
        };
        // Smaller farther off, but never too small to read.
        let k = k * (5.0 / head.distance(camera.eye)).clamp(0.7, 1.25);
        match m.foe {
            Foe::Strikes { guard, stab, now } => {
                dot(ui, at, 17.0 * k, SHADE);
                arc(ui, at, 14.0 * k, Side::ABOVE, 180.0, 1.5 * k, DANGER);
                let col = if now { CHANCE } else { DANGER };
                arc(ui, at, 14.0 * k, guard, 38.0, 6.0 * k, col);
                if stab {
                    dot(ui, at, 4.5 * k, col);
                }
            }
            Foe::Charges => {
                for j in 0..2 {
                    let tip = at + Vec2::Y * (j as f32 * 11.0 - 4.0) * k;
                    arrow(ui, tip, Vec2::Y, 15.0 * k, 5.0 * k, FAR_DANGER);
                }
            }
            Foe::Aims => {
                dot(ui, at, 12.0 * k, SHADE);
                arc(ui, at, 9.0 * k, Side::ABOVE, 180.0, 2.5 * k, FAR_DANGER);
                dot(ui, at, 3.0 * k, FAR_DANGER);
            }
            Foe::Open if m.reach => {
                let bob = (b.time * 9.0).sin() * 2.5 * k;
                let tip = at + Vec2::Y * (6.0 * k + bob);
                arrow(ui, tip, Vec2::Y, 18.0 * k, 5.5 * k, CHANCE);
            }
            Foe::Guards { at: side, shield } => {
                dot(ui, at, 11.0 * k, SHADE);
                let half = if shield { 180.0 } else { b.rules.covers };
                arc(ui, at, 9.0 * k, side, half, 3.5 * k, GUARDED);
            }
            Foe::Open | Foe::Stands => {
                let (r, col) = if m.reach { (5.0, CHANCE) } else { (3.2, FOE) };
                dot(ui, at, (r + 1.5) * k, SHADE);
                dot(ui, at, r * k, col);
            }
        }
    }
}

/// The advice under the crosshair, and on the ring which way to pull the weapon for it.
pub fn advice(s: &Session, assets: &mut Assets, world: &mut World, ui: &mut Ui, size: Vec2) {
    let Some(advice) = s.coach.advice else {
        return;
    };
    let k = ui.scale;
    let center = size / 2.0;
    let col = match advice.tone() {
        Tone::Danger => rgba(255, 128, 96, 1.0),
        Tone::Chance => rgba(255, 208, 96, 1.0),
        Tone::Calm => rgba(255, 244, 220, 0.9),
    };
    if let Some(side) = advice.pull() {
        let way = side.vec() * Vec2::new(1.0, -1.0);
        line(
            ui,
            center + way * 14.0 * k,
            center + way * 26.0 * k,
            3.5 * k,
            col,
        );
        arrow(ui, center + way * 32.0 * k, way, 11.0 * k, 3.5 * k, col);
    }
    let text = assets.bindings.hints(&advice.text());
    let at = center + Vec2::Y * 116.0 * k;
    let px = 20.0 * k;
    let wide = ui.measure(&assets.fonts, Font::Bold, px, &text) + 28.0 * k;
    ui.panel(
        at - Vec2::new(wide * 0.5, 21.0 * k),
        Vec2::new(wide, 30.0 * k),
        rgba(15, 12, 9, 0.66),
        4.0 * k,
    );
    ui.text(
        world,
        &mut assets.fonts,
        at,
        px,
        Font::Bold,
        col,
        Align::Center,
        &text,
    );
}
