//! What stands on a battlefield: walls, towers, houses, tents and the trees, scrub and rocks
//! between them, raised from the map's seed on its generated terrain.
//!
//! Solid pieces are oriented boxes: physics-engine collides with them, the navigation grid
//! routes around them and the client draws them in their material. Props are drawn as
//! models; the larger ones (trunks, boulders) block movement with a small box.
//!
//! Houses lie on the 2 m grid of asset-tooling's sandstone kit with storeys of
//! [`HOUSE_STOREY`]: every house block's half extents are whole metres (a whole number of
//! modules along each side). Cities are laid out in insulae: terraces of one and two storey
//! houses round courtyards, between lanes at least 3 m wide and main streets to the gates,
//! the breach and the market.

use glam::{Vec2, Vec3};

use crate::Team;
use crate::maps::{Biome, MapId, MapSpec, Settlement};
use crate::maths::Exact;
use crate::rng::{Rng, hash01};
use crate::terrain::{Terrain, polyline_distance};

/// One storey of a house, as the sandstone kit's wall modules stand.
pub const HOUSE_STOREY: f32 = 4.0;

/// How far a ground floor's walls stand above the bottom of its block (the block sinks
/// that far into the ground as a footing).
const FOOTING: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stone {
    /// Pale Levantine limestone and sandstone ashlar.
    Ashlar,
    /// Dark volcanic basalt (Galilee).
    Basalt,
    /// Lime-washed plaster over rubble.
    Plaster,
    /// Mud brick.
    MudBrick,
    Wood,
    /// Canvas of a team's tents.
    Canvas(Team),
    /// Broken masonry.
    Rubble,
    /// Lead sheeting over a great dome.
    Lead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Wall,
    Tower,
    House,
    Merlon,
    Rubble,
    Palisade,
    FieldWall,
    Tent,
    Stair,
    Keep,
    /// A dome on a drum over a flat roof (drawn, not solid): the box bounds drum and cupola,
    /// `half.x` its radius.
    Dome,
}

/// An oriented box.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub center: Vec3,
    pub half: Vec3,
    /// Rotation about +Y, radians.
    pub yaw: f32,
    pub stone: Stone,
    pub kind: BlockKind,
    /// Whether soldiers and arrows collide with it.
    pub solid: bool,
}

impl Block {
    /// The block's footprint corners in (x, z).
    pub fn corners(&self) -> [Vec2; 4] {
        let (s, c) = self.yaw.sine_cosine();
        let ax = Vec2::new(c, -s) * self.half.x;
        let az = Vec2::new(s, c) * self.half.z;
        let o = Vec2::new(self.center.x, self.center.z);
        [o - ax - az, o + ax - az, o + ax + az, o - ax + az]
    }

    /// Whether (x, z) lies inside the footprint grown by `margin`.
    pub fn contains_xz(&self, p: Vec2, margin: f32) -> bool {
        let d = p - Vec2::new(self.center.x, self.center.z);
        // Most points asked about are nowhere near, however the block is turned.
        let reach = self.half.x + self.half.z + 2.0 * margin.max(0.0) + 0.01;
        if d.length_squared() > reach * reach {
            return false;
        }
        let (s, c) = self.yaw.sine_cosine();
        let lx = d.x * c - d.y * s;
        let lz = d.x * s + d.y * c;
        lx.abs() <= self.half.x + margin && lz.abs() <= self.half.z + margin
    }

    pub fn top(&self) -> f32 {
        self.center.y + self.half.y
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropKind {
    Olive,
    Palm,
    Cypress,
    Oak,
    Acacia,
    Scrub,
    Thistle,
    Rock,
    Boulder,
    Crate,
    Barrel,
    Haystack,
    Well,
    Brazier,
    Banner(Team),
    WeaponRack,
    Cart,
    Trebuchet,
    /// A market stall under a striped awning.
    Stall,
    /// Amphorae and jars standing together.
    Jars,
    /// Sacks of grain.
    Sacks,
    /// A torsion-less traction catapult, smaller than the trebuchet.
    Mangonel,
    /// A patch of standing grain, 8 × 6 m.
    Crops,
    /// Stacked firewood and timber.
    Woodpile,
}

#[derive(Clone, Copy, Debug)]
pub struct Prop {
    pub kind: PropKind,
    pub pos: Vec3,
    pub yaw: f32,
    pub scale: f32,
}

impl Prop {
    /// The radius of the trunk or body soldiers bump into, if any.
    pub fn collision_radius(&self) -> Option<f32> {
        let r = match self.kind {
            PropKind::Olive => 0.35,
            PropKind::Palm => 0.3,
            PropKind::Cypress => 0.3,
            PropKind::Oak => 0.5,
            PropKind::Acacia => 0.25,
            PropKind::Boulder => 1.3,
            PropKind::Rock => 0.6,
            PropKind::Crate => 0.5,
            PropKind::Barrel => 0.4,
            PropKind::Haystack => 1.1,
            PropKind::Well => 1.1,
            PropKind::Cart => 1.0,
            PropKind::Trebuchet => 2.5,
            PropKind::WeaponRack => 0.5,
            PropKind::Stall => 1.3,
            PropKind::Mangonel => 1.8,
            PropKind::Woodpile => 0.8,
            PropKind::Scrub
            | PropKind::Thistle
            | PropKind::Brazier
            | PropKind::Banner(_)
            | PropKind::Jars
            | PropKind::Sacks
            | PropKind::Crops => {
                return None;
            }
        };
        Some(r * self.scale)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub blocks: Vec<Block>,
    pub props: Vec<Prop>,
}

/// What crowns a house's flat roof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Roof {
    /// Flat, behind its parapet.
    Flat,
    /// A dome on a low drum.
    Dome,
    /// A small roof room over the stair.
    Hut,
}

struct Builder<'a> {
    spec: &'a MapSpec,
    terrain: &'a Terrain,
    rng: Rng,
    layout: Layout,
    /// Circles kept clear: banners, gates, streets.
    keep_clear: Vec<(Vec2, f32)>,
}

/// From a footprint's frame (x along its width, z toward its front) to the world.
fn local_to_world(center: Vec2, yaw: f32, l: Vec2) -> Vec2 {
    let (s, c) = yaw.sine_cosine();
    center + Vec2::new(l.x * c + l.y * s, -l.x * s + l.y * c)
}

impl Builder<'_> {
    fn ground(&self, p: Vec2) -> f32 {
        self.terrain.height(p.x, p.y)
    }

    /// The lowest ground under a footprint, so a building never floats.
    fn footing(&self, center: Vec2, half: Vec2, yaw: f32) -> f32 {
        let mut low = f32::MAX;
        for (u, v) in [
            (-1.0, -1.0),
            (1.0, -1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (0.0, 0.0),
        ] {
            let p = local_to_world(center, yaw, Vec2::new(u * half.x, v * half.y));
            low = low.min(self.ground(p));
        }
        low
    }

    fn clear(&self, p: Vec2, r: f32) -> bool {
        self.keep_clear
            .iter()
            .all(|(c, cr)| (p - *c).length() > r + cr)
            && self
                .layout
                .blocks
                .iter()
                .all(|b| !b.contains_xz(p, r + 0.5))
    }

    fn on_road(&self, p: Vec2, margin: f32) -> bool {
        self.spec
            .roads
            .iter()
            .any(|r| polyline_distance(p, r) < 3.5 + margin)
    }

    /// Whether a footprint keeps clear of the reserved circles (by `margin.0` more), of the
    /// roads, and of the solid blocks: houses may touch houses, anything else stays
    /// `margin.1` away.
    fn lot_clear(&self, center: Vec2, half: Vec2, yaw: f32, margin: (f32, f32)) -> bool {
        let (circles, margin) = margin;
        let (s, c) = yaw.sine_cosine();
        for (p, r) in &self.keep_clear {
            let d = *p - center;
            let l = Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c);
            let outside = (l.abs() - half).max(Vec2::ZERO).length();
            if outside < r + circles {
                return false;
            }
        }
        let n = (half.x.ceil() as i32, half.y.ceil() as i32);
        for j in -n.1..=n.1 {
            for i in -n.0..=n.0 {
                let l = Vec2::new(
                    (i as f32).clamp(-half.x, half.x),
                    (j as f32).clamp(-half.y, half.y),
                );
                let p = local_to_world(center, yaw, l);
                if (i.abs() == n.0 || j.abs() == n.1) && self.on_road(p, margin.min(1.0)) {
                    return false;
                }
                if self.terrain.underwater(p.x, p.y) {
                    return false;
                }
                for b in self.layout.blocks.iter().filter(|b| b.solid) {
                    let m = if b.kind == BlockKind::House {
                        -0.05
                    } else {
                        margin
                    };
                    if b.contains_xz(p, m) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// The ground's greatest rise across a footprint.
    fn relief(&self, center: Vec2, half: Vec2, yaw: f32) -> f32 {
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for (u, v) in [
            (-1.0, -1.0),
            (1.0, -1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (0.0, 0.0),
        ] {
            let h = self.ground(local_to_world(
                center,
                yaw,
                Vec2::new(u * half.x, v * half.y),
            ));
            lo = lo.min(h);
            hi = hi.max(h);
        }
        hi - lo
    }

    /// A building or wall box standing on the ground, sunk a little into it.
    fn block(&mut self, center: Vec2, half: Vec3, yaw: f32, stone: Stone, kind: BlockKind) {
        let base = self.footing(center, Vec2::new(half.x, half.z), yaw) - FOOTING;
        let top = self.ground(center).max(base + FOOTING) + half.y * 2.0 - FOOTING;
        let h = (top - base) / 2.0;
        self.layout.blocks.push(Block {
            center: Vec3::new(center.x, base + h, center.y),
            half: Vec3::new(half.x, h, half.z),
            yaw,
            stone,
            kind,
            solid: true,
        });
    }

    fn prop(&mut self, kind: PropKind, p: Vec2, yaw: f32, scale: f32) {
        let y = self.ground(p);
        self.layout.props.push(Prop {
            kind,
            pos: Vec3::new(p.x, y, p.y),
            yaw,
            scale,
        });
    }

    /// A curtain wall from `a` to `b` with merlons, leaving `gaps` (centre along the wall in
    /// metres from `a`, half width) open.
    fn wall(
        &mut self,
        a: Vec2,
        b: Vec2,
        height: f32,
        thick: f32,
        stone: Stone,
        gaps: &[(f32, f32)],
    ) {
        let d = b - a;
        let len = d.length();
        let dir = d / len;
        let yaw = (-dir.y).angle(dir.x);
        // Walk the wall in pieces so it follows the ground and so gaps can be cut.
        let piece = 6.0;
        let count = (len / piece).ceil() as usize;
        for k in 0..count {
            let s0 = k as f32 * len / count as f32;
            let s1 = (k + 1) as f32 * len / count as f32;
            let mid = (s0 + s1) / 2.0;
            if gaps.iter().any(|(g, w)| (mid - g).abs() < *w) {
                continue;
            }
            let center = a + dir * mid;
            let half_len = (s1 - s0) / 2.0 + 0.05;
            self.block(
                center,
                Vec3::new(half_len, height / 2.0, thick / 2.0),
                yaw,
                stone,
                BlockKind::Wall,
            );
            // Merlons along both edges of the wall walk.
            let top = self.layout.blocks.last().map(|b| b.top()).unwrap_or(0.0);
            let merlons = ((s1 - s0) / 2.2).floor() as usize;
            for m in 0..merlons {
                let along = s0 + (m as f32 + 0.5) * (s1 - s0) / merlons as f32;
                for side in [-1.0f32, 1.0] {
                    let normal = Vec2::new(-dir.y, dir.x) * side * (thick / 2.0 - 0.3);
                    let c = a + dir * along + normal;
                    self.layout.blocks.push(Block {
                        center: Vec3::new(c.x, top + 0.55, c.y),
                        half: Vec3::new(0.5, 0.55, 0.3),
                        yaw,
                        stone,
                        kind: BlockKind::Merlon,
                        solid: false,
                    });
                }
            }
        }
    }

    fn tower(&mut self, at: Vec2, half: f32, height: f32, yaw: f32, stone: Stone) {
        self.block(
            at,
            Vec3::new(half, height / 2.0, half),
            yaw,
            stone,
            BlockKind::Tower,
        );
        let top = self.layout.blocks.last().map(|b| b.top()).unwrap_or(0.0);
        let n = ((half * 2.0) / 2.0).floor().max(2.0) as usize;
        for side in 0..4 {
            for m in 0..n {
                let t = (m as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let (lx, lz) = match side {
                    0 => (t * half, -half + 0.3),
                    1 => (t * half, half - 0.3),
                    2 => (-half + 0.3, t * half),
                    _ => (half - 0.3, t * half),
                };
                let p = local_to_world(at, yaw, Vec2::new(lx, lz));
                self.layout.blocks.push(Block {
                    center: Vec3::new(p.x, top + 0.6, p.y),
                    half: Vec3::new(0.45, 0.6, 0.45),
                    yaw,
                    stone,
                    kind: BlockKind::Merlon,
                    solid: false,
                });
            }
        }
    }

    /// A dome of `radius` on a drum `drum` high, its foot at `roof` over `at`.
    fn dome(&mut self, at: Vec2, roof: f32, radius: f32, drum: f32, stone: Stone) {
        let hh = (drum + radius) / 2.0;
        self.layout.blocks.push(Block {
            center: Vec3::new(at.x, roof + hh, at.y),
            half: Vec3::new(radius, hh, radius),
            yaw: 0.0,
            stone,
            kind: BlockKind::Dome,
            solid: false,
        });
    }

    /// A Levantine house on the sandstone kit's grid: `half` (whole metres, so a whole number
    /// of 2 m modules along each side) by `storeys` of [`HOUSE_STOREY`], its front (the door)
    /// toward local +z, a flat roof behind a parapet and on it a dome, a stair hut or nothing.
    /// A second storey covers the whole house (always when `full`) or one end of it. Returns
    /// the height of its top roof.
    #[allow(clippy::too_many_arguments)]
    fn town_house(
        &mut self,
        at: Vec2,
        half: (u32, u32),
        yaw: f32,
        stone: Stone,
        storeys: u32,
        roof: Roof,
        full: bool,
    ) -> f32 {
        let (w, d) = (half.0 as f32, half.1 as f32);
        self.block(
            at,
            Vec3::new(w, HOUSE_STOREY / 2.0 + FOOTING / 2.0, d),
            yaw,
            stone,
            BlockKind::House,
        );
        let ground_floor = self.layout.blocks[self.layout.blocks.len() - 1];
        let mut top = ground_floor.center.y - ground_floor.half.y + FOOTING + HOUSE_STOREY;
        let (mut tw, mut tc) = (w, at);
        if storeys >= 2 {
            let (uw, shift) = if !full && w >= 3.0 && self.rng.chance(0.55) {
                let uw = (w / 2.0).ceil();
                let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                (uw, (w - uw) * side)
            } else {
                (w, 0.0)
            };
            let up = local_to_world(at, yaw, Vec2::new(shift, 0.0));
            self.layout.blocks.push(Block {
                center: Vec3::new(up.x, top + HOUSE_STOREY / 2.0, up.y),
                half: Vec3::new(uw, HOUSE_STOREY / 2.0, d),
                yaw,
                stone,
                kind: BlockKind::House,
                solid: true,
            });
            top += HOUSE_STOREY;
            tw = uw;
            tc = up;
        }
        match roof {
            Roof::Flat => {}
            Roof::Dome => {
                let r = tw.min(d) * 0.72;
                let dome_stone = if stone == Stone::MudBrick {
                    Stone::MudBrick
                } else {
                    Stone::Plaster
                };
                self.dome(tc, top + 0.28, r, 0.35, dome_stone);
            }
            Roof::Hut if tw >= 2.0 && d >= 2.0 => {
                // A 2 × 2 m room over the stair in a back corner.
                let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                let l = Vec2::new(side * (tw - 1.0), -(d - 1.0));
                let p = local_to_world(tc, yaw, l);
                self.layout.blocks.push(Block {
                    center: Vec3::new(p.x, top + HOUSE_STOREY / 2.0 - 0.6, p.y),
                    half: Vec3::new(1.0, HOUSE_STOREY / 2.0, 1.0),
                    yaw,
                    stone,
                    kind: BlockKind::House,
                    solid: true,
                });
            }
            Roof::Hut => {}
        }
        top
    }

    /// A storey count and roof for a house of `half`, by chance.
    fn house_style(&mut self, half: (u32, u32), two_storeys: f32) -> (u32, Roof) {
        // A narrow house stays low: two storeys and a roof room on 4 m make a tower.
        let wide = half.0.max(half.1) >= 3;
        let storeys = if wide && self.rng.chance(two_storeys) {
            2
        } else {
            1
        };
        let roll = self.rng.f32();
        let roof = if roll < 0.22 && half.0.min(half.1) >= 2 {
            Roof::Dome
        } else if roll < 0.4 && (storeys == 1 || half.0.min(half.1) >= 3) {
            Roof::Hut
        } else {
            Roof::Flat
        };
        (storeys, roof)
    }

    /// A free-standing house of a size the kit's grid allows, kept clear of its neighbours.
    fn house(&mut self, at: Vec2, yaw: f32, stone: Stone) -> bool {
        let w = [2u32, 3, 3, 4][self.rng.below(4)];
        let d = [2u32, 2, 3][self.rng.below(3)];
        if !self.lot_clear(at, Vec2::new(w as f32, d as f32), yaw, (1.6, 1.6))
            || self.relief(at, Vec2::new(w as f32, d as f32), yaw) > 2.5
        {
            return false;
        }
        let (storeys, roof) = self.house_style((w, d), 0.25);
        self.town_house(at, (w, d), yaw, stone, storeys, roof, false);
        true
    }

    fn tent(&mut self, at: Vec2, yaw: f32, team: Team, big: bool) {
        let (w, d, h): (f32, f32, f32) = if big {
            (3.2, 4.5, 3.4)
        } else {
            (2.0, 2.6, 2.3)
        };
        if !self.clear(at, w.max(d)) {
            return;
        }
        let y = self.ground(at);
        self.layout.blocks.push(Block {
            center: Vec3::new(at.x, y + h / 2.0 - 0.1, at.y),
            half: Vec3::new(w, h / 2.0, d),
            yaw,
            stone: Stone::Canvas(team),
            kind: BlockKind::Tent,
            solid: true,
        });
    }

    /// A palisade of stakes from `a` to `b` in 3 m panels, leaving out any panel that would
    /// block a reserved place.
    fn palisade(&mut self, a: Vec2, b: Vec2) {
        let d = b - a;
        let len = d.length();
        if len < 1.0 {
            return;
        }
        let dir = d / len;
        let yaw = (-dir.y).angle(dir.x);
        let n = (len / 3.0).round().max(1.0) as usize;
        for k in 0..n {
            let p = a + dir * ((k as f32 + 0.5) * len / n as f32);
            if !self.clear(p, 1.5) || self.on_road(p, 0.5) {
                continue;
            }
            self.block(
                p,
                Vec3::new(len / n as f32 / 2.0, 1.3, 0.2),
                yaw,
                Stone::Wood,
                BlockKind::Palisade,
            );
        }
    }

    /// Props of `kinds` scattered round `at` within `r`, where there is room.
    fn clutter(&mut self, at: Vec2, r: f32, count: usize, kinds: &[PropKind]) {
        for _ in 0..count {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let p = at + Vec2::new(a.cosine(), a.sine()) * self.rng.range(r * 0.3, r);
            let kind = *self.rng.pick(kinds);
            if self.clear(p, 0.9) && !self.on_road(p, 0.0) {
                let (yaw, s) = (self.rng.range(0.0, 6.3), self.rng.range(0.9, 1.1));
                self.prop(kind, p, yaw, s);
            }
        }
    }

    /// A team's camp: tents in rows, banners, braziers, crates and racks, stores and a
    /// palisade behind; a besieger's camp also its engines.
    fn camp(&mut self, at: Vec2, team: Team, facing: Vec2) {
        let yaw = (-facing.y).angle(facing.x);
        self.prop(PropKind::Banner(team), at + facing * 4.0, yaw, 1.4);
        let side = Vec2::new(-facing.y, facing.x);
        for row in 0..2 {
            for k in -2i32..=2 {
                if k == 0 && row == 0 {
                    continue;
                }
                let p = at - facing * (10.0 + row as f32 * 10.0) + side * (k as f32 * 9.0);
                let big = (k == 0 && row == 1) || self.rng.chance(0.25);
                self.tent(p, yaw + std::f32::consts::FRAC_PI_2, team, big);
            }
        }
        for k in 0..6 {
            let a = k as f32 / 6.0 * std::f32::consts::TAU + 0.4;
            let p = at + Vec2::new(a.cosine(), a.sine()) * 7.0;
            let kind = match k % 3 {
                0 => PropKind::Crate,
                1 => PropKind::Barrel,
                _ => PropKind::WeaponRack,
            };
            if self.clear(p, 1.0) {
                self.prop(kind, p, a, 1.0);
            }
        }
        self.prop(PropKind::Brazier, at + side * 5.0, 0.0, 1.0);
        self.prop(PropKind::Brazier, at - side * 5.0, 0.0, 1.0);
        // Stores between the tents: sacks, jars, firewood, a cart.
        for (k, kind) in [
            PropKind::Sacks,
            PropKind::Jars,
            PropKind::Woodpile,
            PropKind::Cart,
            PropKind::Sacks,
            PropKind::Barrel,
        ]
        .into_iter()
        .enumerate()
        {
            let s = if k % 2 == 0 { 1.0 } else { -1.0 };
            let p = at - facing * (15.0 + (k / 2) as f32 * 2.5) + side * s * (22.5 + k as f32);
            if self.clear(p, 1.2) {
                let yaw = self.rng.range(0.0, 6.3);
                self.prop(kind, p, yaw, 1.0);
            }
        }
        // A palisade behind the camp, away from towns (a city's walls are its defence).
        if (at - self.spec.settlement_at).length() > 75.0 {
            let back = at - facing * 28.0;
            for (from, to) in [(-24.0, -8.0), (-6.0, 6.0), (8.0, 24.0)] {
                self.palisade(back + side * from, back + side * to);
            }
            for s in [-1.0f32, 1.0] {
                self.palisade(
                    back + side * s * 26.0 + facing * 2.0,
                    at - facing * 6.0 + side * s * 30.0,
                );
            }
        }
        self.keep_clear.push((at, 6.0));
    }

    /// A besieger's engines: trebuchets and mangonels at `at`, aimed toward `target`.
    fn siege_engines(&mut self, at: Vec2, target: Vec2) {
        let toward = (target - at).normalize_or(Vec2::Y);
        let side = Vec2::new(-toward.y, toward.x);
        // Props face local +z; the engines throw that way.
        let yaw = toward.x.angle(toward.y);
        for (k, (kind, off)) in [
            (PropKind::Trebuchet, -16.0),
            (PropKind::Mangonel, -6.0),
            (PropKind::Mangonel, 6.0),
            (PropKind::Trebuchet, 16.0),
        ]
        .into_iter()
        .enumerate()
        {
            let p = at + side * off + toward * if k % 2 == 0 { 0.0 } else { 4.0 };
            let r = if kind == PropKind::Trebuchet {
                4.0
            } else {
                2.6
            };
            if self.clear(p, r) && !self.on_road(p, 1.0) {
                let turn = self.rng.range(-0.1, 0.1);
                self.prop(kind, p, yaw + turn, 1.0);
                // Ammunition and timber beside it.
                let q = p - toward * 4.5 + side * 2.0;
                if self.clear(q, 1.0) {
                    self.prop(PropKind::Woodpile, q, yaw, 0.9);
                }
                let q = p - toward * 4.0 - side * 2.4;
                if self.clear(q, 1.0) {
                    self.prop(PropKind::Boulder, q, yaw, 0.35);
                }
            }
        }
        // A screen of stakes before them.
        let front = at + toward * 11.0;
        self.palisade(front - side * 22.0, front - side * 3.0);
        self.palisade(front + side * 3.0, front + side * 22.0);
    }
}

/// Raises the map's buildings, camps and vegetation.
pub fn build(spec: &MapSpec, terrain: &Terrain) -> Layout {
    let mut b = Builder {
        spec,
        terrain,
        rng: Rng::new(spec.seed ^ 0x1A_70),
        layout: Layout::default(),
        keep_clear: Vec::new(),
    };
    for point in &spec.points {
        b.keep_clear.push((point.at, 9.0));
    }
    let teams = [Team::Crusaders, Team::Saracens];
    for (t, base) in spec.bases.iter().enumerate() {
        let toward = (-*base).normalize_or_zero();
        b.camp(*base, teams[t], toward);
    }
    match spec.settlement {
        Settlement::WalledCity => walled_city(&mut b),
        Settlement::Village => village(&mut b, Stone::Basalt),
        Settlement::RuinedTown => ruined_town(&mut b),
        Settlement::Farmsteads => farmsteads(&mut b),
        Settlement::Castle => castle(&mut b),
    }
    countryside(&mut b);
    // Banners mark every capture point (the client tints them by owner).
    scatter(&mut b);
    // Walls and houses may have gone up against goods set down before them. Away with those a
    // man no longer fits past.
    let Layout { blocks, props } = &mut b.layout;
    props.retain(|p| {
        let reach = p.collision_radius().unwrap_or(0.0) + 2.0 * crate::physics::SOLDIER_RADIUS;
        let at = Vec2::new(p.pos.x, p.pos.z);
        !is_small_goods(p.kind) || !blocks.iter().any(|b| b.solid && b.contains_xz(at, reach))
    });
    b.layout
}

/// A lane or street through a city: kept clear by a chain of circles `half` wide.
fn street(b: &mut Builder, from: Vec2, to: Vec2, half: f32) {
    let len = (to - from).length();
    let n = (len / 1.5).ceil().max(1.0) as usize;
    for k in 0..=n {
        b.keep_clear
            .push((from.lerp(to, k as f32 / n as f32), half));
    }
}

/// Lays houses along the edge of an insula from `start` along `dir` for `len` metres, their
/// fronts toward `out` and `depth` deep: widths of 4, 6 or 8 m (2, 3 or 4 modules) side by
/// side, the odd gap left as an alley.
#[allow(clippy::too_many_arguments)]
fn terrace(
    b: &mut Builder,
    start: Vec2,
    dir: Vec2,
    len: f32,
    out: Vec2,
    depth: u32,
    stone_pick: &dyn Fn(&mut Rng) -> Stone,
    two_storeys: f32,
) {
    let yaw = out.x.angle(out.y);
    let mut at = 0.0;
    while len - at >= 4.0 {
        let room = ((len - at) / 2.0).floor() as u32;
        let mut w = [2u32, 3, 3, 4][b.rng.below(4)].min(room);
        if room - w == 1 {
            // Never leave a strip too narrow for a house; take it into this one if the grid
            // allows, or leave it as an alley.
            w = (w + 1).min(4);
        }
        // The house's local x runs along -dir or dir as its yaw makes it; it is symmetric.
        let center = start + dir * (at + w as f32) - out * depth as f32;
        let half = Vec2::new(w as f32, depth as f32);
        // Fronts may stand on the street's edge; walls and towers keep a lane.
        if b.lot_clear(center, half, yaw, (-0.05, 2.6)) {
            let stone = stone_pick(&mut b.rng);
            let (storeys, roof) = b.house_style((w, depth), two_storeys);
            b.town_house(center, (w, depth), yaw, stone, storeys, roof, false);
        }
        at += w as f32 * 2.0;
        if b.rng.chance(0.12) {
            // An alley between houses.
            at += 2.0;
        }
    }
}

fn walled_city(b: &mut Builder) {
    let c = b.spec.settlement_at;
    let h = 55.0;
    let (x0, x1, z0, z1) = (c.x - h, c.x + h, c.y - h, c.y + h);
    let stone = Stone::Ashlar;
    // The south gate opens on the western lane.
    let pitch = 24.0;
    let south_gate = h - pitch;
    // East wall (toward the siege) with the breach; south wall with the gate.
    let breach = b
        .spec
        .points
        .iter()
        .find(|p| p.name.contains("Breach"))
        .map(|p| p.at);
    let breach_along = breach.map(|p| (p.y - z1).abs()).unwrap_or(40.0);
    b.wall(
        Vec2::new(x1, z1),
        Vec2::new(x1, z0),
        9.0,
        3.6,
        stone,
        &[(breach_along, 6.5)],
    );
    b.wall(
        Vec2::new(x1, z1),
        Vec2::new(x0, z1),
        9.0,
        3.6,
        stone,
        &[(h, 3.2)],
    );
    b.wall(Vec2::new(x0, z1), Vec2::new(x0, z0), 9.0, 3.6, stone, &[]);
    b.wall(
        Vec2::new(x0, z0),
        Vec2::new(x1, z0),
        9.0,
        3.6,
        stone,
        &[(south_gate, 3.0)],
    );
    // Towers: corners (the Accursed Tower is the north-east... here the corner nearest the
    // siege camp), and along the walls, avoiding the openings.
    for (p, s) in [
        (Vec2::new(x1, z1), 6.0),
        (Vec2::new(x0, z1), 4.5),
        (Vec2::new(x0, z0), 4.5),
        (Vec2::new(x1, z0), 4.5),
    ] {
        b.tower(p, s, 15.0, 0.0, stone);
    }
    for k in 1..4 {
        let t = k as f32 * 2.0 * h / 4.0;
        if (t - breach_along).abs() > 14.0 {
            b.tower(Vec2::new(x1, z1 - t), 3.6, 12.5, 0.0, stone);
        }
        if (t - h).abs() > 10.0 {
            b.tower(Vec2::new(x1 - t, z1), 3.6, 12.5, 0.0, stone);
        }
        b.tower(Vec2::new(x0, z1 - t), 3.6, 12.5, 0.0, stone);
        if (t - south_gate).abs() > 9.0 {
            b.tower(Vec2::new(x0 + t, z0), 3.6, 12.5, 0.0, stone);
        }
    }
    // Gatehouse towers either side of the gates.
    for s in [-1.0f32, 1.0] {
        b.tower(Vec2::new(c.x + s * 6.6, z1), 3.0, 12.0, 0.0, stone);
        b.tower(
            Vec2::new(x0 + south_gate + s * 6.4, z0),
            3.0,
            12.0,
            0.0,
            stone,
        );
    }
    // Rubble in the breach, and the approach kept clear.
    let mut breach_street = None;
    if let Some(p) = breach {
        let gap = Vec2::new(x1, p.y);
        for k in 0..9 {
            let off = Vec2::new(b.rng.range(-5.0, 6.0), b.rng.range(-5.5, 5.5));
            let q = gap + off;
            let y = b.ground(q);
            let half = Vec3::new(
                b.rng.range(0.5, 1.3),
                b.rng.range(0.25, 0.6),
                b.rng.range(0.5, 1.2),
            );
            b.layout.blocks.push(Block {
                center: Vec3::new(q.x, y + half.y * 0.6, q.y),
                half,
                yaw: b.rng.range(0.0, 3.0),
                stone: Stone::Rubble,
                kind: BlockKind::Rubble,
                solid: k % 3 == 0,
            });
        }
        b.keep_clear.push((gap, 8.0));
        b.keep_clear.push((gap - Vec2::new(12.0, 0.0), 6.0));
        breach_street = Some(Vec2::new(x1 - 4.0, p.y.clamp(z0 + 6.0, z1 - 6.0)));
    }
    b.keep_clear.push((Vec2::new(c.x, z1), 7.0));
    b.keep_clear.push((Vec2::new(c.x, z1 - 10.0), 6.0));
    b.keep_clear.push((Vec2::new(x0 + south_gate, z0), 6.0));
    // Streets: a cross through the market (to the north gate and along the city), the lane
    // from the south gate, the street from the breach, and a lane every `pitch` metres.
    let inner = h - 5.5;
    let lines: Vec<(f32, f32)> = vec![
        (-inner, 0.0),
        (-pitch, 2.0),
        (0.0, 3.2),
        (pitch, 1.6),
        (inner, 0.0),
    ];
    for &(o, hw) in &lines[1..lines.len() - 1] {
        street(
            b,
            Vec2::new(c.x + o, z0 + 3.0),
            Vec2::new(c.x + o, z1 - 3.0),
            hw,
        );
        street(
            b,
            Vec2::new(x0 + 3.0, c.y + o),
            Vec2::new(x1 - 3.0, c.y + o),
            if o == 0.0 { 3.2 } else { 1.6 },
        );
    }
    if let Some(from) = breach_street {
        street(b, from, c, 3.2);
    }
    // The market: stalls round the square before it is reserved, a well in the middle.
    market(b, c);
    b.keep_clear.push((c, 15.0));
    // The city's landmark fills one insula south-east of the market.
    let landmark = Vec2::new(c.x + 12.8, c.y - 37.5);
    city_landmark(b, landmark);
    b.keep_clear.push((landmark, 11.5));
    // Houses in terraces round the edges of each insula.
    let jerusalem = b.spec.id == MapId::Jerusalem;
    let stone_pick = move |r: &mut Rng| {
        let ashlar = if jerusalem { 0.75 } else { 0.55 };
        if r.chance(ashlar) {
            Stone::Ashlar
        } else {
            Stone::Plaster
        }
    };
    for i in 0..lines.len() - 1 {
        for j in 0..lines.len() - 1 {
            let (xa, xb) = (
                c.x + lines[i].0 + lines[i].1,
                c.x + lines[i + 1].0 - lines[i + 1].1,
            );
            let (za, zb) = (
                c.y + lines[j].0 + lines[j].1,
                c.y + lines[j + 1].0 - lines[j + 1].1,
            );
            insula(b, (xa, xb), (za, zb), &stone_pick);
        }
    }
    // Siege engines before the walls.
    let camp = b
        .spec
        .points
        .iter()
        .find(|p| p.name.contains("Camp"))
        .map(|p| p.at)
        .unwrap_or(Vec2::new(70.0, 95.0));
    let besiegers = b.spec.attacker.unwrap_or(Team::Crusaders);
    let toward_city = (c - camp).normalize();
    let side = Vec2::new(-toward_city.y, toward_city.x);
    b.siege_engines(camp + toward_city * 14.0 + side * 4.0, c);
    // The besiegers' tents around the camp point.
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let p = camp + Vec2::new(a.cosine(), a.sine()) * b.rng.range(16.0, 26.0);
        let big = b.rng.chance(0.3);
        b.tent(p, a, besiegers, big);
    }
    b.clutter(
        camp,
        24.0,
        14,
        &[
            PropKind::Sacks,
            PropKind::Jars,
            PropKind::Crate,
            PropKind::Barrel,
            PropKind::Woodpile,
            PropKind::Cart,
        ],
    );
    // A palisade before the camp.
    for k in -6i32..=6 {
        if k.abs() <= 1 {
            continue;
        }
        let p = camp + toward_city * 30.0 + side * (k as f32 * 3.0);
        let yaw = (-side.y).angle(side.x);
        if b.clear(p, 1.0) && !b.on_road(p, 0.5) {
            b.block(
                p,
                Vec3::new(1.5, 1.3, 0.2),
                yaw,
                Stone::Wood,
                BlockKind::Palisade,
            );
        }
    }
    // Gardens and fields outside the walls.
    farmland(b, c, 85.0, 150.0, 5, Stone::Ashlar);
}

/// An insula between lanes: terraces along its four edges, fronts to the street, and a
/// courtyard (with a tree, as often as not) in the middle.
fn insula(
    b: &mut Builder,
    (xa, xb): (f32, f32),
    (za, zb): (f32, f32),
    stone: &dyn Fn(&mut Rng) -> Stone,
) {
    let (wx, wz) = (xb - xa, zb - za);
    if wx < 4.0 || wz < 4.0 {
        return;
    }
    // Depth of the rows along the north and south edges: 6 or 8 m (3 or 4 modules), or the
    // whole insula when it is thin.
    let deep = |r: &mut Rng, room: f32| -> u32 {
        let d = if r.chance(0.5) { 3 } else { 4 };
        d.min((room / 2.0).floor() as u32).max(2)
    };
    let two = 0.35;
    if wz < 12.0 {
        let d = ((wz / 2.0).floor() as u32).clamp(2, 4);
        terrace(b, Vec2::new(xa, zb), Vec2::X, wx, Vec2::Y, d, stone, two);
        return;
    }
    let dn = deep(&mut b.rng, wz / 2.0);
    let ds = deep(&mut b.rng, wz / 2.0);
    // North (+z) and south (-z) rows run the insula's full width.
    terrace(b, Vec2::new(xa, zb), Vec2::X, wx, Vec2::Y, dn, stone, two);
    terrace(
        b,
        Vec2::new(xa, za),
        Vec2::X,
        wx,
        Vec2::NEG_Y,
        ds,
        stone,
        two,
    );
    // East and west rows between them, when there is room.
    let (z_lo, z_hi) = (za + ds as f32 * 2.0, zb - dn as f32 * 2.0);
    let span = z_hi - z_lo;
    if span >= 4.0 && wx >= 14.0 {
        for (x, out) in [(xa, Vec2::NEG_X), (xb, Vec2::X)] {
            let d = if b.rng.chance(0.5) { 2 } else { 3 };
            terrace(b, Vec2::new(x, z_lo), Vec2::Y, span, out, d, stone, two);
        }
    }
    // A palm or an olive in the courtyard.
    let yard = Vec2::new((xa + xb) / 2.0, (z_lo + z_hi) / 2.0);
    if span >= 3.0 && b.clear(yard, 1.2) && b.rng.chance(0.6) {
        let kind = if b.rng.chance(0.6) {
            PropKind::Palm
        } else {
            PropKind::Olive
        };
        let (yaw, s) = (b.rng.range(0.0, 6.3), b.rng.range(0.7, 0.95));
        b.prop(kind, yard, yaw, s);
    }
}

/// Stalls under striped awnings in the corners of the market square between its streets,
/// facing in, with their goods; carts and barrels at its edges.
fn market(b: &mut Builder, c: Vec2) {
    b.prop(PropKind::Well, c, 0.0, 1.0);
    // Away from the streets, but not from the square itself; a banner keeps a smaller ring
    // than houses must (stalls are low and soldiers fight among them).
    let free = |b: &Builder, p: Vec2, r: f32| {
        b.keep_clear
            .iter()
            .filter(|(_, cr)| *cr < 14.0)
            .all(|(q, cr)| {
                let cr = if *cr >= 8.0 { cr - 2.5 } else { *cr };
                (p - *q).length() > r + cr
            })
            && b.layout
                .blocks
                .iter()
                .all(|blk| !blk.contains_xz(p, r + 0.5))
    };
    for (sx, sz) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        for (x, z) in [(8.0, 8.0), (12.5, 5.6), (5.6, 12.5)] {
            let p = c + Vec2::new(sx * x, sz * z);
            if !free(b, p, 1.2) {
                continue;
            }
            let inward = (c - p).normalize();
            b.prop(PropKind::Stall, p, inward.x.angle(inward.y), 1.0);
            // Goods beside and behind it.
            let side = Vec2::new(-inward.y, inward.x);
            for (off, kind) in [
                (side * 2.0 - inward * 0.6, PropKind::Jars),
                (-side * 2.0 - inward * 0.8, PropKind::Sacks),
                (-inward * 2.2, PropKind::Crate),
            ] {
                if b.rng.chance(0.55) && free(b, p + off, 0.4) {
                    let (yaw, s) = (b.rng.range(0.0, 6.3), b.rng.range(0.85, 1.1));
                    b.prop(kind, p + off, yaw, s);
                }
            }
        }
    }
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        let p = c + Vec2::new(a.cosine(), a.sine()) * 14.5;
        if free(b, p, 1.2) {
            let kind = if k % 2 == 0 {
                PropKind::Cart
            } else {
                PropKind::Barrel
            };
            b.prop(kind, p, a + 1.4, 1.0);
        }
    }
}

/// The city's great building: in Jerusalem a domed hall on its own ground, lead over an
/// octagonal drum; in Acre a citadel tower over a hall with two domes.
fn city_landmark(b: &mut Builder, at: Vec2) {
    if b.spec.id == MapId::Jerusalem {
        let top = b.town_house(at, (7, 7), 0.0, Stone::Ashlar, 2, Roof::Flat, true) + 0.28;
        b.dome(at, top, 5.4, 2.4, Stone::Lead);
        for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            b.dome(at + Vec2::new(x, z) * 5.6, top, 0.9, 0.6, Stone::Plaster);
        }
        // Cypresses before its door.
        for s in [-1.0f32, 1.0] {
            let p = at + Vec2::new(s * 4.0, 9.2);
            if b.clear(p, 0.6) {
                b.prop(PropKind::Cypress, p, 0.0, 0.9);
            }
        }
    } else {
        b.tower(at + Vec2::new(4.0, -2.0), 5.0, 21.0, 0.0, Stone::Ashlar);
        let hall = at + Vec2::new(-4.5, 4.0);
        let roof = b.town_house(hall, (5, 4), 0.0, Stone::Plaster, 1, Roof::Flat, true) + 0.28;
        for s in [-1.0f32, 1.0] {
            b.dome(
                hall + Vec2::new(s * 2.5, 0.0),
                roof,
                2.2,
                0.5,
                Stone::Plaster,
            );
        }
    }
}

fn village(b: &mut Builder, stone: Stone) {
    let c = b.spec.settlement_at;
    b.prop(PropKind::Well, c + Vec2::new(4.0, 3.0), 0.0, 1.0);
    let mut placed = 0;
    let mut tries = 0;
    while placed < 18 && tries < 500 {
        tries += 1;
        let a = b.rng.range(0.0, std::f32::consts::TAU);
        let r = b.rng.range(12.0, 36.0);
        let p = c + Vec2::new(a.cosine(), a.sine()) * r;
        // Houses face the well.
        let yaw = (-a.cosine()).angle(-a.sine()) + b.rng.range(-0.2, 0.2);
        let s = if b.rng.chance(0.7) {
            stone
        } else {
            Stone::MudBrick
        };
        if b.house(p, yaw, s) {
            placed += 1;
        }
    }
    // Low field walls running out from the village.
    for k in 0..6 {
        let a = k as f32 / 6.0 * std::f32::consts::TAU + b.rng.range(-0.3, 0.3);
        let from = c + Vec2::new(a.cosine(), a.sine()) * 42.0;
        let to = from + Vec2::new(a.cosine(), a.sine()).perp() * b.rng.range(14.0, 30.0);
        field_wall(b, from, to, stone);
    }
    b.clutter(
        c,
        24.0,
        10,
        &[
            PropKind::Haystack,
            PropKind::Cart,
            PropKind::Jars,
            PropKind::Sacks,
            PropKind::Woodpile,
        ],
    );
    farmland(b, c, 46.0, 95.0, 7, stone);
}

fn field_wall(b: &mut Builder, from: Vec2, to: Vec2, stone: Stone) {
    let d = to - from;
    let len = d.length();
    let dir = d / len;
    let yaw = (-dir.y).angle(dir.x);
    let pieces = (len / 4.0).ceil() as usize;
    for k in 0..pieces {
        if b.rng.chance(0.07) {
            continue;
        }
        let p = from + dir * ((k as f32 + 0.5) * len / pieces as f32);
        if !b.clear(p, 1.5) || b.on_road(p, 0.5) {
            continue;
        }
        let h = b.rng.range(0.45, 0.65);
        b.block(
            p,
            Vec3::new(len / pieces as f32 / 2.0, h, 0.35),
            yaw,
            stone,
            BlockKind::FieldWall,
        );
    }
}

/// Fields round a settlement between `r0` and `r1`: standing grain and orchards behind low
/// walls on gentle ground.
fn farmland(b: &mut Builder, c: Vec2, r0: f32, r1: f32, count: usize, stone: Stone) {
    let mut made = 0;
    for _ in 0..count * 14 {
        if made >= count {
            break;
        }
        let a = b.rng.range(0.0, std::f32::consts::TAU);
        let p = c + Vec2::new(a.cosine(), a.sine()) * b.rng.range(r0, r1);
        let half = Vec2::new(b.rng.range(7.0, 12.0), b.rng.range(5.0, 8.0));
        let yaw = a + b.rng.range(-0.25, 0.25);
        let outside = p.x.abs().max(p.y.abs()) > b.spec.play_half - 6.0;
        // Terraced hillsides are farmed too: the grain lies along the slope (the client tilts
        // each patch to the ground), but not over a steep bank.
        if outside
            || b.relief(p, half, yaw) > 4.0
            || b.terrain.normal(p.x, p.y).y < 0.93
            || !b.lot_clear(p, half + Vec2::splat(1.0), yaw, (2.5, 2.5))
        {
            continue;
        }
        if b.rng.chance(0.6) {
            crop_field(b, p, half, yaw);
        } else {
            orchard(b, p, half, yaw);
        }
        // Walls on two or three sides, with a gate gap.
        let corners = [
            Vec2::new(-half.x, -half.y),
            Vec2::new(half.x, -half.y),
            Vec2::new(half.x, half.y),
            Vec2::new(-half.x, half.y),
        ]
        .map(|l| local_to_world(p, yaw, l * 1.08));
        let skip = b.rng.below(4);
        for k in 0..4 {
            if k == skip {
                continue;
            }
            let (from, to) = (corners[k], corners[(k + 1) % 4]);
            if k == (skip + 2) % 4 {
                let mid = from.lerp(to, 0.5);
                let dir = (to - from).normalize();
                field_wall(b, from, mid - dir * 1.6, stone);
                field_wall(b, mid + dir * 1.6, to, stone);
            } else {
                field_wall(b, from, to, stone);
            }
        }
        made += 1;
    }
}

/// Standing grain over a rectangle, in 8 × 6 m patches.
fn crop_field(b: &mut Builder, at: Vec2, half: Vec2, yaw: f32) {
    let (nx, nz) = (
        ((half.x * 2.0) / 8.0).floor().max(1.0) as i32,
        ((half.y * 2.0) / 6.0).floor().max(1.0) as i32,
    );
    for j in 0..nz {
        for i in 0..nx {
            let l = Vec2::new(
                (i as f32 + 0.5) * 8.0 - nx as f32 * 4.0,
                (j as f32 + 0.5) * 6.0 - nz as f32 * 3.0,
            );
            let p = local_to_world(at, yaw, l);
            b.prop(PropKind::Crops, p, yaw, 1.0);
        }
    }
    if b.rng.chance(0.5) {
        let p = local_to_world(at, yaw, Vec2::new(half.x + 2.5, 0.0));
        if b.clear(p, 1.2) {
            b.prop(PropKind::Haystack, p, 0.0, 0.8);
        }
    }
}

/// Trees in rows over a rectangle: olives, or date palms on the coast and in the desert.
fn orchard(b: &mut Builder, at: Vec2, half: Vec2, yaw: f32) {
    let kind = match b.spec.biome {
        Biome::Coastal | Biome::Desert => PropKind::Palm,
        _ => PropKind::Olive,
    };
    let step = 6.0;
    let (nx, nz) = ((half.x * 2.0 / step) as i32, (half.y * 2.0 / step) as i32);
    for j in 0..nz {
        for i in 0..nx {
            let l = Vec2::new(
                (i as f32 + 0.5) * step - nx as f32 * step / 2.0,
                (j as f32 + 0.5) * step - nz as f32 * step / 2.0,
            ) + Vec2::new(b.rng.range(-0.6, 0.6), b.rng.range(-0.6, 0.6));
            let p = local_to_world(at, yaw, l);
            if b.rng.chance(0.9) && b.clear(p, 0.8) {
                let (ry, s) = (b.rng.range(0.0, 6.3), b.rng.range(0.75, 1.05));
                b.prop(kind, p, ry, s);
            }
        }
    }
}

/// A ruined house or chapel: broken walls of uneven height in an L or a U, and rubble.
fn ruin(b: &mut Builder, at: Vec2, yaw: f32, stone: Stone) -> bool {
    let half = Vec2::new(b.rng.range(3.0, 6.0), b.rng.range(2.5, 4.5));
    if !b.lot_clear(at, half + Vec2::splat(2.5), yaw, (2.5, 2.5)) || b.relief(at, half, yaw) > 2.0 {
        return false;
    }
    let sides = if b.rng.chance(0.5) { 2 } else { 3 };
    let corners = [
        Vec2::new(-half.x, -half.y),
        Vec2::new(half.x, -half.y),
        Vec2::new(half.x, half.y),
        Vec2::new(-half.x, half.y),
    ];
    let first = b.rng.below(4);
    for k in 0..sides {
        let (a, z) = (corners[(first + k) % 4], corners[(first + k + 1) % 4]);
        let len = (z - a).length();
        let n = (len / 2.0).ceil() as usize;
        for m in 0..n {
            if b.rng.chance(0.2) {
                continue;
            }
            let l = a.lerp(z, (m as f32 + 0.5) / n as f32);
            let p = local_to_world(at, yaw, l);
            let along = (z - a).normalize();
            let piece_yaw = yaw + (-along.y).angle(along.x);
            let height = b.rng.range(0.6, 3.2) * (1.0 - 0.5 * (m as f32 / n as f32 - 0.5).abs());
            b.block(
                p,
                Vec3::new(len / n as f32 / 2.0, height / 2.0, 0.4),
                piece_yaw,
                stone,
                BlockKind::FieldWall,
            );
        }
    }
    for _ in 0..5 {
        let l = Vec2::new(
            b.rng.range(-half.x - 2.0, half.x + 2.0),
            b.rng.range(-half.y - 2.0, half.y + 2.0),
        );
        let p = local_to_world(at, yaw, l);
        let y = b.ground(p);
        let h = Vec3::new(
            b.rng.range(0.3, 0.9),
            b.rng.range(0.15, 0.4),
            b.rng.range(0.3, 0.8),
        );
        b.layout.blocks.push(Block {
            center: Vec3::new(p.x, y + h.y * 0.5, p.y),
            half: h,
            yaw: b.rng.range(0.0, 3.0),
            stone: Stone::Rubble,
            kind: BlockKind::Rubble,
            solid: false,
        });
    }
    true
}

fn ruined_town(b: &mut Builder) {
    let c = b.spec.settlement_at;
    let h = 32.0;
    let stone = Stone::Ashlar;
    let corners = [
        c + Vec2::new(-h, -h),
        c + Vec2::new(h, -h),
        c + Vec2::new(h, h),
        c + Vec2::new(-h, h),
    ];
    for k in 0..4 {
        let (a, z) = (corners[k], corners[(k + 1) % 4]);
        // Broken walls: random gaps, varying height.
        let len = (z - a).length();
        let mut gaps = vec![];
        let mut s = 6.0;
        while s < len - 6.0 {
            if b.rng.chance(0.3) {
                gaps.push((s, b.rng.range(2.5, 5.0)));
            }
            s += 9.0;
        }
        if k == 2 {
            gaps.push((len / 2.0, 3.5));
        }
        let height = b.rng.range(3.5, 6.5);
        b.wall(a, z, height, 2.4, stone, &gaps);
        let tall = b.rng.range(6.0, 10.0);
        b.tower(a, 3.4, tall, 0.0, stone);
    }
    b.keep_clear.push((c + Vec2::new(0.0, h), 6.0));
    b.keep_clear.push((c, 12.0));
    let mut placed = 0;
    for k in 0..40 {
        if placed >= 14 {
            break;
        }
        let p = c + Vec2::new(
            b.rng.range(-h + 6.0, h - 6.0),
            b.rng.range(-h + 6.0, h - 6.0),
        );
        let s = if k % 3 == 0 {
            Stone::Plaster
        } else {
            Stone::Ashlar
        };
        let yaw = [0.0, std::f32::consts::FRAC_PI_2, std::f32::consts::PI][b.rng.below(3)];
        if k % 4 == 3 {
            if ruin(b, p, yaw, Stone::Ashlar) {
                placed += 1;
            }
        } else if b.house(p, yaw, s) {
            placed += 1;
        }
    }
    for _ in 0..12 {
        let p = c + Vec2::new(b.rng.range(-h, h), b.rng.range(-h, h));
        if b.clear(p, 1.0) {
            let y = b.ground(p);
            let half = Vec3::new(
                b.rng.range(0.4, 1.2),
                b.rng.range(0.2, 0.5),
                b.rng.range(0.4, 1.0),
            );
            b.layout.blocks.push(Block {
                center: Vec3::new(p.x, y + half.y * 0.5, p.y),
                half,
                yaw: b.rng.range(0.0, 3.0),
                stone: Stone::Rubble,
                kind: BlockKind::Rubble,
                solid: false,
            });
        }
    }
    b.clutter(
        c,
        28.0,
        10,
        &[
            PropKind::Jars,
            PropKind::Crate,
            PropKind::Cart,
            PropKind::Sacks,
        ],
    );
    farmland(b, c, 45.0, 90.0, 4, Stone::Ashlar);
}

fn farmsteads(b: &mut Builder) {
    let c = b.spec.settlement_at;
    // The chapel: nave walls with a door gap, an apse block, roofless.
    let stone = Stone::Ashlar;
    let (w, l) = (5.0, 9.0);
    let yaw = 0.3f32;
    let local = |x: f32, z: f32| local_to_world(c, yaw, Vec2::new(x, z));
    b.wall(local(-w, -l), local(w, -l), 5.5, 0.9, stone, &[]);
    b.wall(local(w, -l), local(w, l), 5.0, 0.9, stone, &[(9.0, 2.4)]);
    b.wall(local(-w, l), local(-w, -l), 4.2, 0.9, stone, &[(5.0, 2.4)]);
    b.wall(local(w, l), local(-w, l), 6.0, 0.9, stone, &[(w, 2.4)]);
    b.block(
        local(0.0, -l - 2.0),
        Vec3::new(2.5, 3.0, 2.0),
        yaw,
        stone,
        BlockKind::Keep,
    );
    b.keep_clear.push((c, 4.0));
    // Farmhouses around the hill, each with its yard.
    for k in 0..7 {
        let a = k as f32 * 0.9 + 0.5;
        for _ in 0..4 {
            let p = c + Vec2::new(a.cosine(), a.sine()) * b.rng.range(28.0, 62.0);
            let s = if k % 2 == 0 {
                Stone::Plaster
            } else {
                Stone::MudBrick
            };
            if b.house(p, a, s) {
                b.clutter(
                    p,
                    9.0,
                    3,
                    &[
                        PropKind::Haystack,
                        PropKind::Woodpile,
                        PropKind::Cart,
                        PropKind::Sacks,
                    ],
                );
                break;
            }
        }
    }
    for k in 0..8 {
        let a = k as f32 * 0.8;
        let from = c + Vec2::new(a.cosine(), a.sine()) * b.rng.range(40.0, 120.0);
        let to = from + Vec2::new(a.sine(), -a.cosine()) * b.rng.range(15.0, 35.0);
        field_wall(b, from, to, Stone::Ashlar);
    }
    for _ in 0..8 {
        let p = c + Vec2::new(b.rng.range(-90.0, 90.0), b.rng.range(-90.0, 90.0));
        if b.clear(p, 2.0) {
            let (yaw, scale) = (b.rng.range(0.0, 6.0), b.rng.range(0.8, 1.2));
            b.prop(PropKind::Haystack, p, yaw, scale);
        }
    }
    farmland(b, c, 30.0, 120.0, 9, Stone::Ashlar);
}

fn castle(b: &mut Builder) {
    let c = b.spec.settlement_at;
    let (hx, hz) = (28.0, 20.0);
    let stone = Stone::Basalt;
    let a = c + Vec2::new(-hx, -hz);
    let bb = c + Vec2::new(hx, -hz);
    let cc = c + Vec2::new(hx, hz);
    let d = c + Vec2::new(-hx, hz);
    b.wall(a, bb, 11.0, 3.6, stone, &[]);
    b.wall(bb, cc, 11.0, 3.6, stone, &[]);
    b.wall(cc, d, 11.0, 3.6, stone, &[(hx, 3.2)]);
    b.wall(d, a, 11.0, 3.6, stone, &[]);
    for p in [a, bb, cc, d] {
        b.tower(p, 5.0, 16.0, 0.0, stone);
    }
    b.tower(c + Vec2::new(-6.0, hz), 3.5, 14.0, 0.0, stone);
    b.tower(c + Vec2::new(6.0, hz), 3.5, 14.0, 0.0, stone);
    b.keep_clear.push((c + Vec2::new(0.0, hz), 6.0));
    b.keep_clear.push((c + Vec2::new(0.0, hz - 9.0), 6.0));
    b.block(
        c + Vec2::new(-12.0, -8.0),
        Vec3::new(7.0, 9.0, 6.0),
        0.0,
        stone,
        BlockKind::Keep,
    );
    for _ in 0..12 {
        let p = c + Vec2::new(
            b.rng.range(-hx + 5.0, hx - 5.0),
            b.rng.range(-hz + 5.0, hz - 6.0),
        );
        b.house(p, 0.0, Stone::Ashlar);
    }
    b.clutter(
        c + Vec2::new(4.0, 6.0),
        10.0,
        8,
        &[
            PropKind::Barrel,
            PropKind::Crate,
            PropKind::Sacks,
            PropKind::Woodpile,
        ],
    );
    // The besiegers' camp in the wadi: tents, engines facing the castle, stores.
    let camp = b
        .spec
        .points
        .iter()
        .find(|p| p.name == "Besiegers' Camp")
        .map(|p| p.at)
        .unwrap_or(Vec2::new(20.0, 115.0));
    let toward = (c - camp).normalize_or(Vec2::NEG_Y);
    b.siege_engines(camp + toward * 24.0, c);
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let p = camp + Vec2::new(a.cosine(), a.sine()) * b.rng.range(15.0, 24.0);
        let big = b.rng.chance(0.3);
        b.tent(p, a, Team::Saracens, big);
    }
    b.clutter(
        camp,
        22.0,
        12,
        &[
            PropKind::Sacks,
            PropKind::Jars,
            PropKind::Woodpile,
            PropKind::Cart,
            PropKind::Barrel,
        ],
    );
    let mid = b
        .spec
        .points
        .iter()
        .find(|p| p.name == "Dry Well")
        .map(|p| p.at)
        .unwrap_or(Vec2::ZERO);
    b.prop(PropKind::Well, mid + Vec2::new(3.0, 2.0), 0.0, 1.0);
    let mut placed = 0;
    for k in 0..16 {
        if placed >= 6 {
            break;
        }
        let a = k as f32 * 1.1;
        let p = mid + Vec2::new(a.cosine(), a.sine()) * b.rng.range(17.0, 26.0);
        if b.house(p, a, Stone::MudBrick) {
            placed += 1;
        }
    }
    // Date palms round the well.
    for k in 0..7 {
        let a = k as f32 * 0.9 + 0.3;
        let p = mid + Vec2::new(a.cosine(), a.sine()) * b.rng.range(11.0, 15.0);
        if b.clear(p, 1.0) {
            let s = b.rng.range(0.8, 1.1);
            b.prop(PropKind::Palm, p, a, s);
        }
    }
}

/// The open country beyond the settlement: ruins, and olive groves on the Mount of Olives.
fn countryside(b: &mut Builder) {
    let stone = match b.spec.biome {
        Biome::Arid => Stone::Basalt,
        _ => Stone::Ashlar,
    };
    let half = b.spec.play_half;
    let mut made = 0;
    for _ in 0..60 {
        if made >= 5 {
            break;
        }
        let p = Vec2::new(
            b.rng.range(-half + 10.0, half - 10.0),
            b.rng.range(-half + 10.0, half - 10.0),
        );
        let far = b.spec.points.iter().all(|q| (q.at - p).length() > 30.0)
            && b.spec.bases.iter().all(|q| (*q - p).length() > 45.0)
            && (p - b.spec.settlement_at).length() > 70.0;
        let yaw = b.rng.range(0.0, 3.0);
        if far && ruin(b, p, yaw, stone) {
            made += 1;
        }
    }
    if let Some(olives) = b.spec.points.iter().find(|p| p.name == "Mount of Olives") {
        let at = olives.at;
        for k in 0..4 {
            let a = k as f32 * std::f32::consts::FRAC_PI_2 + 0.6;
            let p = at + Vec2::new(a.cosine(), a.sine()) * 28.0;
            let half = Vec2::new(10.0, 8.0);
            if b.lot_clear(p, half, a, (2.0, 2.0)) {
                orchard(b, p, half, a);
            }
        }
    }
}

/// A smooth field in 0..1 from the seed, `cell` metres across, for patchy vegetation.
fn patch(seed: u64, p: Vec2, cell: f32) -> f32 {
    let q = p / cell;
    let i = q.floor();
    let f = q - i;
    let s = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i64, i.y as i64);
    let a = hash01(seed, x, y);
    let b = hash01(seed, x + 1, y);
    let c = hash01(seed, x, y + 1);
    let d = hash01(seed, x + 1, y + 1);
    let top = a + (b - a) * s.x;
    let bottom = c + (d - c) * s.x;
    top + (bottom - top) * s.y
}

/// Vegetation and rocks over the open ground, by biome, in patches: thickets and bare
/// stretches, rocky outcrops, groves.
fn scatter(b: &mut Builder) {
    let spec = b.spec;
    let half = spec.size / 2.0 - 4.0;
    let spacing = 4.0;
    let n = (half * 2.0 / spacing) as i64;
    let seed = spec.seed;
    for j in 0..n {
        for i in 0..n {
            let jitter =
                Vec2::new(hash01(seed, i, j * 3 + 1), hash01(seed, i * 7 + 2, j)) * spacing;
            let p = Vec2::new(-half + i as f32 * spacing, -half + j as f32 * spacing) + jitter;
            let roll = hash01(seed ^ 0x55, i, j);
            let edge = p.x.abs().max(p.y.abs());
            let outside = edge > spec.play_half;
            if b.terrain.underwater(p.x, p.y) || b.ground(p) < 1.2 && b.terrain.has_sea {
                // Palms near the beach.
                if b.terrain.has_sea && b.ground(p) > 0.8 && roll < 0.02 {
                    b.prop(PropKind::Palm, p, roll * 300.0, 0.8 + roll * 10.0);
                }
                continue;
            }
            if spec.roads.iter().any(|r| polyline_distance(p, r) < 4.0) {
                continue;
            }
            if !b
                .keep_clear
                .iter()
                .all(|(c, r)| (p - *c).length() > r + 2.0)
            {
                continue;
            }
            if b.layout.blocks.iter().any(|blk| blk.contains_xz(p, 2.0)) {
                continue;
            }
            let slope = 1.0 - b.terrain.normal(p.x, p.y).y;
            let ground = b.terrain.ground_at(p.x, p.y);
            let rocky = matches!(
                ground,
                crate::terrain::Ground::Rock | crate::terrain::Ground::Scree
            );
            let yaw = hash01(seed ^ 0x77, i, j) * std::f32::consts::TAU;
            let s = 0.7 + hash01(seed ^ 0x99, i, j) * 0.7;
            // Thickets and bare ground: a broad patch field scales the density, a finer one
            // picks where the trees gather.
            let thicket = patch(seed ^ 0x1234, p, 34.0);
            let grove = patch(seed ^ 0x4321, p, 18.0);
            let density = if outside { 1.6 } else { 1.0 } * (0.35 + 1.5 * thicket * thicket);
            let kind = match spec.biome {
                Biome::Arid => {
                    if rocky && roll < 0.1 * density {
                        Some(if roll < 0.025 {
                            PropKind::Boulder
                        } else {
                            PropKind::Rock
                        })
                    } else if roll < 0.06 * density {
                        Some(PropKind::Scrub)
                    } else if roll < 0.085 * density {
                        Some(PropKind::Thistle)
                    } else if roll < 0.085 * density + 0.02 * grove * grove && slope < 0.2 {
                        Some(PropKind::Acacia)
                    } else if roll > 0.995 - 0.004 * thicket {
                        Some(PropKind::Boulder)
                    } else {
                        None
                    }
                }
                Biome::Coastal => {
                    // The forest of Arsuf inland (east).
                    let forest = p.x > 70.0 && hash01(seed ^ 0x33, i / 6, j / 6) > 0.25;
                    if forest && roll < 0.14 * density.max(0.8) {
                        Some(if roll < 0.11 {
                            PropKind::Oak
                        } else {
                            PropKind::Scrub
                        })
                    } else if roll < 0.04 * density {
                        Some(PropKind::Scrub)
                    } else if roll < 0.04 * density + 0.012 * grove {
                        Some(PropKind::Palm)
                    } else if roll < 0.055 * density && grove > 0.6 {
                        Some(PropKind::Oak)
                    } else if rocky && roll < 0.07 {
                        Some(PropKind::Rock)
                    } else {
                        None
                    }
                }
                Biome::Green => {
                    // Olive groves in rows on gentle slopes.
                    let olive_grove = hash01(
                        seed ^ 0x44,
                        (p.x / 40.0).floor() as i64,
                        (p.y / 40.0).floor() as i64,
                    ) > 0.55;
                    if olive_grove && slope < 0.15 && i % 2 == 0 && j % 2 == 0 && roll < 0.8 {
                        Some(PropKind::Olive)
                    } else if roll < 0.04 * density {
                        Some(PropKind::Scrub)
                    } else if roll < 0.05 * density {
                        Some(PropKind::Cypress)
                    } else if roll < 0.05 * density + 0.025 * grove * grove {
                        Some(PropKind::Oak)
                    } else if rocky && roll < 0.08 {
                        Some(PropKind::Rock)
                    } else {
                        None
                    }
                }
                Biome::Desert => {
                    if rocky && roll < 0.12 * density {
                        Some(if roll < 0.035 {
                            PropKind::Boulder
                        } else {
                            PropKind::Rock
                        })
                    } else if roll < 0.035 * density {
                        Some(PropKind::Scrub)
                    } else if roll < 0.035 * density + 0.015 {
                        Some(PropKind::Thistle)
                    } else if roll > 0.996 && slope < 0.1 {
                        Some(PropKind::Acacia)
                    } else {
                        None
                    }
                }
            };
            if let Some(kind) = kind {
                // Keep trunks off the banners' and camps' approaches.
                if kind_blocks(kind) && !b.clear(p, 1.5) {
                    continue;
                }
                b.prop(kind, p, yaw, s);
            }
        }
    }
}

/// Goods a man bumps into but navigation does not see.
fn is_small_goods(kind: PropKind) -> bool {
    matches!(
        kind,
        PropKind::Crate | PropKind::Barrel | PropKind::WeaponRack
    )
}

fn kind_blocks(kind: PropKind) -> bool {
    !matches!(kind, PropKind::Scrub | PropKind::Thistle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::{self, MapId};

    /// A footprint reaches into its corners whichever way it is turned.
    #[test]
    fn a_block_holds_the_points_its_turned_footprint_covers() {
        let mut inside = 0;
        for k in 0..40_000 {
            let at = |n: i64, lo: f32, hi: f32| lo + (hi - lo) * hash01(7, k, n);
            let block = Block {
                center: Vec3::new(at(0, -90.0, 90.0), 0.0, at(1, -90.0, 90.0)),
                half: Vec3::new(at(2, 0.1, 20.0), 1.0, at(3, 0.1, 20.0)),
                yaw: at(4, -7.0, 7.0),
                stone: Stone::Wood,
                kind: BlockKind::Wall,
                solid: true,
            };
            let margin = at(5, -0.05, 6.0);
            let l = Vec2::new(at(6, -1.1, 1.1), at(7, -1.1, 1.1))
                * (Vec2::new(block.half.x, block.half.z) + margin);
            let own = Vec2::new(block.center.x, block.center.z);
            let p = local_to_world(own, block.yaw, l);
            let near = |a: f32, b: f32| (a.abs() - b - margin).abs() < 1e-3;
            if near(l.x, block.half.x) || near(l.y, block.half.z) {
                continue;
            }
            let covers = l.x.abs() <= block.half.x + margin && l.y.abs() <= block.half.z + margin;
            inside += usize::from(covers);
            assert_eq!(
                block.contains_xz(p, margin),
                covers,
                "{block:?} {p} {margin}"
            );
        }
        assert!(inside > 10_000, "{inside}");
    }

    #[test]
    fn houses_lie_on_the_kit_grid() {
        for id in MapId::ALL {
            let spec = maps::spec(id);
            let terrain = Terrain::generate(&spec);
            let layout = build(&spec, &terrain);
            let houses: Vec<&Block> = layout
                .blocks
                .iter()
                .filter(|b| b.kind == BlockKind::House)
                .collect();
            assert!(!houses.is_empty(), "{id:?} has houses");
            for b in houses {
                assert!(
                    b.half.x.fract() == 0.0
                        && b.half.z.fract() == 0.0
                        && b.half.x >= 1.0
                        && b.half.z >= 1.0
                        && b.half.y >= HOUSE_STOREY / 2.0 - 0.01,
                    "{id:?}: house {:?} off the kit's grid",
                    b.half
                );
            }
        }
    }

    /// Navigation sees no goods this small, so it leads men between them and a wall (#30).
    #[test]
    fn a_man_fits_between_small_goods_and_walls() {
        let mut tight = Vec::new();
        for id in MapId::ALL {
            let spec = maps::spec(id);
            let layout = build(&spec, &Terrain::generate(&spec));
            for p in layout.props.iter().filter(|p| is_small_goods(p.kind)) {
                let at = Vec2::new(p.pos.x, p.pos.z);
                let reach = p.collision_radius().unwrap() + 2.0 * crate::physics::SOLDIER_RADIUS;
                if let Some(b) = layout
                    .blocks
                    .iter()
                    .find(|b| b.solid && b.contains_xz(at, reach))
                {
                    tight.push(format!("{id:?}: {:?} at {at} by a {:?}", p.kind, b.kind));
                }
            }
        }
        assert!(tight.is_empty(), "{tight:#?}");
    }

    #[test]
    fn cities_are_built_up() {
        for id in [MapId::Acre, MapId::Jerusalem] {
            let spec = maps::spec(id);
            let terrain = Terrain::generate(&spec);
            let layout = build(&spec, &terrain);
            let count = |k: BlockKind| layout.blocks.iter().filter(|b| b.kind == k).count();
            let stalls = layout
                .props
                .iter()
                .filter(|p| p.kind == PropKind::Stall)
                .count();
            assert!(
                count(BlockKind::House) >= 70,
                "{id:?}: {} houses",
                count(BlockKind::House)
            );
            assert!(
                count(BlockKind::Dome) >= 4,
                "{id:?}: {} domes",
                count(BlockKind::Dome)
            );
            assert!(stalls >= 4, "{id:?}: {stalls} stalls");
        }
    }

    #[test]
    fn the_country_is_farmed_and_furnished() {
        for id in MapId::ALL {
            let spec = maps::spec(id);
            let terrain = Terrain::generate(&spec);
            let layout = build(&spec, &terrain);
            let props = |k: PropKind| layout.props.iter().filter(|p| p.kind == k).count();
            let blocks = |k: BlockKind| layout.blocks.iter().filter(|b| b.kind == k).count();
            eprintln!(
                "{id:?}: {} props, {} blocks; crops {}, olives {}, palms {}, ruins/field walls {}, \
                 palisade {}, engines {}, stalls {}, houses {}, domes {}",
                layout.props.len(),
                layout.blocks.len(),
                props(PropKind::Crops),
                props(PropKind::Olive),
                props(PropKind::Palm),
                blocks(BlockKind::FieldWall),
                blocks(BlockKind::Palisade),
                props(PropKind::Trebuchet) + props(PropKind::Mangonel),
                props(PropKind::Stall),
                blocks(BlockKind::House),
                blocks(BlockKind::Dome),
            );
            assert!(blocks(BlockKind::Palisade) > 0, "{id:?}: no palisade");
            if matches!(
                spec.settlement,
                Settlement::Village | Settlement::Farmsteads
            ) {
                assert!(props(PropKind::Crops) >= 8, "{id:?}: no fields");
            }
            if spec.attacker.is_some() {
                assert!(
                    props(PropKind::Trebuchet) + props(PropKind::Mangonel) >= 2,
                    "{id:?}: no siege engines"
                );
            }
        }
    }
}
