//! A besiegers' camp as it is drawn. The simulation pitches tents without a look at the siege
//! engines, so at Acre, Jerusalem and Beirut some stand partly in one. Its battles depend on
//! where they are, so it keeps them; what is drawn gives way, within the ground a tent holds.

use crusader_sim::layout::{Block, BlockKind, Layout, Prop, PropKind};
use crusader_sim::terrain::Terrain;
use glam::{Vec2, Vec3, Vec3Swizzles};

/// The ground an engine works on, in its own frame (metres, thrown toward +z), its arm and its
/// crew's elbow room included.
fn ground(kind: PropKind) -> Option<[Vec2; 2]> {
    match kind {
        PropKind::Trebuchet => Some([Vec2::new(-2.85, -6.85), Vec2::new(2.85, 3.7)]),
        PropKind::Mangonel => Some([Vec2::new(-1.75, -2.1), Vec2::new(1.75, 2.1)]),
        _ => None,
    }
}

/// From a footprint's frame (x along its width, z toward its front) to the world.
fn to_world(at: Vec3, yaw: f32, p: Vec2) -> Vec2 {
    let (s, c) = yaw.sin_cos();
    at.xz() + Vec2::new(p.x * c + p.y * s, -p.x * s + p.y * c)
}

fn to_local(at: Vec3, yaw: f32, p: Vec2) -> Vec2 {
    let ((s, c), d) = (yaw.sin_cos(), p - at.xz());
    Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c)
}

/// What of `shape` lies beyond `at` along `axis`, toward `side`.
fn cut(shape: &[Vec2], axis: usize, at: f32, side: f32) -> Vec<Vec2> {
    let mut left = Vec::new();
    for (k, &a) in shape.iter().enumerate() {
        let b = shape[(k + 1) % shape.len()];
        let (da, db) = (side * (a[axis] - at), side * (b[axis] - at));
        if da >= 0.0 {
            left.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            left.push(a.lerp(b, da / (da - db)));
        }
    }
    left
}

/// The largest part of a tent's ground that `engine` leaves it, in the tent's frame.
fn beside(tent: &Block, [low, high]: [Vec2; 2], engine: &Prop) -> [Vec2; 2] {
    let Some([a, b]) = ground(engine.kind) else {
        return [low, high];
    };
    let mut taken: Vec<Vec2> = [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)]
        .map(|p| to_local(tent.center, tent.yaw, to_world(engine.pos, engine.yaw, p)))
        .into();
    for axis in 0..2 {
        taken = cut(&taken, axis, low[axis], 1.0);
        taken = cut(&taken, axis, high[axis], -1.0);
    }
    if taken.len() < 3 {
        return [low, high];
    }
    let (from, to) = taken
        .iter()
        .fold((high, low), |(f, t), p| (f.min(*p), t.max(*p)));
    [
        [low, Vec2::new(from.x, high.y)],
        [Vec2::new(to.x, low.y), high],
        [low, Vec2::new(high.x, from.y)],
        [Vec2::new(low.x, to.y), high],
    ]
    .into_iter()
    .max_by(|[a, b], [c, d]| {
        (b - a)
            .element_product()
            .total_cmp(&(d - c).element_product())
    })
    .expect("four sides")
}

/// The field as it is drawn: a tent that stands partly in an engine is narrower, and where the
/// engine leaves no room for one its stores lie in the open.
#[must_use]
pub fn drawn(layout: &Layout, terrain: &Terrain) -> Layout {
    let mut out = layout.clone();
    let engines: Vec<Prop> = layout
        .props
        .iter()
        .filter(|p| ground(p.kind).is_some())
        .copied()
        .collect();
    out.blocks.retain_mut(|tent| {
        if tent.kind != BlockKind::Tent {
            return true;
        }
        let half = tent.half.xz();
        let whole = [-half, half];
        let [low, high] = engines
            .iter()
            .fold(whole, |room, engine| beside(tent, room, engine));
        if [low, high] == whole {
            return true;
        }
        let room = high - low;
        if room.min_element() > 3.0 {
            let middle = to_world(tent.center, tent.yaw, (low + high) / 2.0);
            tent.center = Vec3::new(middle.x, tent.center.y, middle.y);
            tent.half = Vec3::new(room.x / 2.0, tent.half.y, room.y / 2.0);
            return true;
        }
        let goods = [
            PropKind::Woodpile,
            PropKind::Sacks,
            PropKind::Crate,
            PropKind::Barrel,
        ];
        let spots = [-0.72, 0.0, 0.72]
            .into_iter()
            .flat_map(|x| [-0.78, -0.26, 0.26, 0.78].map(|z| Vec2::new(x, z) * half))
            .map(|p| to_world(tent.center, tent.yaw, p))
            .filter(|&p| {
                engines.iter().all(|e| {
                    let [a, b] = ground(e.kind).expect("an engine");
                    let p = to_local(e.pos, e.yaw, p);
                    (p.clamp(a, b) - p).length() > 0.35
                })
            });
        for (k, p) in spots.enumerate() {
            out.props.push(Prop {
                kind: goods[k % goods.len()],
                pos: Vec3::new(p.x, terrain.height(p.x, p.y), p.y),
                yaw: tent.yaw + k as f32 * 1.9,
                scale: 1.0,
            });
        }
        false
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crusader_sim::layout;
    use crusader_sim::maps::{MapId, spec};

    /// No tent is drawn in an engine, and none is drawn off the ground it holds.
    #[test]
    fn tents_stand_clear_of_the_engines_on_their_own_ground() {
        let (mut narrower, mut gone) = (0, 0);
        for id in MapId::ALL {
            let spec = spec(id);
            let terrain = Terrain::generate(&spec);
            let layout = layout::build(&spec, &terrain);
            let drawn = drawn(&layout, &terrain);
            let tents = |l: &Layout| -> Vec<Block> {
                let tents = l.blocks.iter().filter(|b| b.kind == BlockKind::Tent);
                tents.cloned().collect()
            };
            let (before, after) = (tents(&layout), tents(&drawn));
            gone += before.len() - after.len();
            for tent in &after {
                let half = tent.half.xz();
                for engine in &drawn.props {
                    let [low, high] = beside(tent, [-half, half], engine);
                    assert!((high - low).distance(half * 2.0) < 0.01, "{id:?}: {tent:?}");
                }
                let held = before.iter().any(|b| {
                    tent.corners()
                        .into_iter()
                        .all(|c| b.contains_xz(c.lerp(tent.center.xz(), 0.001), 0.0))
                });
                assert!(held, "{id:?}: {tent:?}");
                narrower += usize::from(!before.iter().any(|b| b.center == tent.center));
            }
            let stores = drawn.props.len() - layout.props.len();
            assert_eq!(stores > 0, before.len() > after.len(), "{id:?}: {stores}");
        }
        assert!(narrower > 0 && gone > 0, "{narrower} narrower, {gone} gone");
    }
}
