//! What stands on a field out of the scenery kit: tents, palisades, camp and town goods, siege
//! engines, palms and cypresses, and the wheat sown on its fields. Each piece stands on the
//! ground under it, within the box the simulation blocks.

use std::f32::consts::{PI, TAU};

use glam::{EulerRot, Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::mesh::MeshData;

use crusader_sim::Team;
use crusader_sim::layout::{Block, Prop, PropKind};
use crusader_sim::maps::Biome;
use crusader_sim::rng::Rng;
use crusader_sim::terrain::Terrain;

use crate::kit::{Kit, Stands};
use crate::mesh::srgb;

/// The cloths of the market, the awnings' stripes among them.
const CLOTHS: [(u8, u8, u8); 6] = [
    (143, 50, 38),
    (47, 90, 102),
    (168, 119, 47),
    (93, 107, 58),
    (122, 59, 76),
    (181, 154, 106),
];

pub fn dye(team: Team) -> Vec3 {
    match team {
        Team::Crusaders => srgb(156, 47, 34),
        Team::Saracens => srgb(31, 95, 76),
    }
    .truncate()
}

pub struct Furnisher<'a> {
    pub kit: &'a Kit,
    pub terrain: &'a Terrain,
    pub biome: Biome,
    /// Each camp's tents, to know whose goods lie beside them.
    pub camps: Vec<(Vec3, Team)>,
    pub stands: Stands,
    rng: Rng,
}

impl<'a> Furnisher<'a> {
    pub fn new(kit: &'a Kit, terrain: &'a Terrain, biome: Biome) -> Self {
        Self {
            kit,
            terrain,
            biome,
            camps: Vec::new(),
            stands: Stands::default(),
            rng: Rng::new(1187),
        }
    }

    fn put(&mut self, name: &str, at: Mat4) {
        self.stands.add(self.kit, name, at, Vec3::ONE);
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        self.rng.range(low, high)
    }

    fn ground(&self, at: Vec3) -> Vec3 {
        at.with_y(self.terrain.height(at.x, at.z))
    }

    /// The ground's tilt under `at`, `share` of it.
    fn lean(&self, at: Vec3, share: f32) -> Quat {
        let n = self.terrain.normal(at.x, at.z);
        Quat::from_rotation_arc(Vec3::Y, Vec3::Y.lerp(n, share).normalize())
    }

    fn team_at(&self, at: Vec3) -> Team {
        self.camps
            .iter()
            .min_by(|a, b| {
                a.0.distance_squared(at)
                    .total_cmp(&b.0.distance_squared(at))
            })
            .map_or(Team::Crusaders, |c| c.1)
    }

    /// Stands `prop` on the field; false when the kit has nothing for its kind.
    pub fn prop(&mut self, prop: &Prop) -> bool {
        let (at, s) = (prop.pos, prop.scale);
        let mut size = Vec3::splat(s);
        let mut lean = 0.8;
        let mut cloth = Vec3::ONE;
        let name = match prop.kind {
            PropKind::Palm => {
                lean = 0.0;
                size *= self.between(1.0, 1.25);
                ["palm0", "palm1"][self.rng.below(2)]
            }
            PropKind::Cypress => {
                lean = 0.0;
                size.y *= self.between(0.9, 1.15);
                "cypress"
            }
            PropKind::Olive => ["olive0", "olive1"][self.rng.below(2)],
            PropKind::Oak => ["oak0", "oak1"][self.rng.below(2)],
            PropKind::Acacia => "acacia",
            PropKind::Scrub => match self.biome {
                Biome::Green | Biome::Coastal => "scrub2",
                _ => ["scrub0", "scrub1"][self.rng.below(2)],
            },
            PropKind::Thistle => {
                size *= self.between(0.8, 1.15);
                "thistle"
            }
            PropKind::Rock | PropKind::Boulder => {
                self.boulder(
                    at,
                    prop.yaw,
                    if prop.kind == PropKind::Rock {
                        0.68
                    } else {
                        1.5
                    } * s,
                );
                return true;
            }
            PropKind::Crate => "crate",
            PropKind::Barrel => "barrel",
            PropKind::Haystack => {
                lean = 0.5;
                "haystack"
            }
            PropKind::Well => {
                lean = 0.0;
                "well"
            }
            PropKind::Brazier => {
                lean = 0.0;
                "brazier"
            }
            PropKind::WeaponRack => {
                cloth = dye(self.team_at(at));
                "rack"
            }
            PropKind::Cart => "cart",
            PropKind::Stall => {
                lean = 0.0;
                let (r, g, b) = *self.rng.pick(&CLOTHS);
                cloth = srgb(r, g, b).truncate();
                "stall"
            }
            PropKind::Jars => "jars",
            PropKind::Sacks => "sacks",
            PropKind::Woodpile => "woodpile",
            // The engines move (`crusader_cues::engines`).
            PropKind::Trebuchet | PropKind::Mangonel => return true,
            PropKind::Banner(_) | PropKind::Crops => return false,
        };
        let turn = self.lean(at, lean) * Quat::from_rotation_y(prop.yaw);
        let at = Mat4::from_scale_rotation_translation(size, turn, at);
        self.stands.add(self.kit, name, at, cloth);
        true
    }

    /// A stone `r` metres across half, with what split off it.
    fn boulder(&mut self, at: Vec3, yaw: f32, r: f32) {
        let size = Vec3::new(self.between(0.9, 1.1), self.between(0.8, 1.15), 1.0) * r;
        let name = ["boulder0", "boulder1", "boulder2", "boulder3", "boulder4"];
        let turn = self.lean(at, 1.0) * Quat::from_rotation_y(yaw);
        let place = Mat4::from_scale_rotation_translation(size, turn, at - Vec3::Y * r * 0.24);
        let kind = self.rng.below(name.len());
        self.put(name[kind], place);
        for _ in 0..if r > 1.0 { 3 } else { 1 } {
            let round = Quat::from_rotation_y(self.between(0.0, TAU)) * Vec3::Z;
            let (away, small) = (self.between(1.0, 1.7), self.between(0.1, 0.3) * r);
            let p = self.ground(at + round * r * away) - Vec3::Y * small * 0.25;
            let turn = Quat::from_rotation_y(self.between(0.0, TAU));
            let kind = self.rng.below(name.len());
            self.put(
                name[kind],
                Mat4::from_scale_rotation_translation(Vec3::splat(small), turn, p),
            );
        }
    }

    /// Broken masonry: one great block and what came down with it.
    pub fn rubble(&mut self, b: &Block) {
        let half = b.half;
        let foot = b.center.y - half.y;
        let turn = Quat::from_euler(
            EulerRot::YXZ,
            b.yaw,
            self.between(-0.3, 0.3),
            self.between(-0.3, 0.3),
        );
        let place = Mat4::from_scale_rotation_translation(
            Vec3::new(half.x * 1.15, half.y * 2.5, half.z * 1.15),
            turn,
            b.center.with_y(foot - half.y * 0.3),
        );
        let kind = self.rng.below(5);
        self.put(&format!("boulder{kind}"), place);
        let reach = half.x.max(half.z);
        for _ in 0..5 {
            let round = Quat::from_rotation_y(self.between(0.0, TAU)) * Vec3::Z;
            let r = self.between(0.12, 0.34);
            let away = self.between(0.7, 1.5);
            let p = self.ground(b.center + round * reach * away);
            let turn = Quat::from_rotation_y(self.between(0.0, TAU));
            let place = Mat4::from_scale_rotation_translation(
                Vec3::new(r, r * 0.8, r * 1.2),
                turn,
                p - Vec3::Y * r * 0.3,
            );
            let kind = self.rng.below(5);
            self.put(&format!("boulder{kind}"), place);
        }
    }

    pub fn tent(&mut self, b: &Block, team: Team) {
        let big = b.half.z > 3.5;
        let (name, w, d) = if big {
            ("tent_big", 3.2, 4.5)
        } else {
            ("tent_small", 2.0, 2.6)
        };
        let at = self.ground(b.center);
        let size = Vec3::new(b.half.x / w, 1.0, b.half.z / d);
        // Half of them open to the other side: the box is the same either way round.
        let turn = if self.rng.chance(0.5) { PI } else { 0.0 };
        let place = Mat4::from_scale_rotation_translation(
            size,
            self.lean(at, 0.5) * Quat::from_rotation_y(b.yaw + turn),
            at,
        );
        self.stands.add(self.kit, name, place, dye(team));
    }

    /// Sharpened logs, each in its own ground, lashed to rails with struts behind them.
    pub fn palisade(&mut self, b: &Block) {
        let frame = Quat::from_rotation_y(b.yaw);
        let on = |x: f32, z: f32| b.center + frame * Vec3::new(x, 0.0, z);
        let (half, top) = (b.half.x, b.top());
        let n = (half * 2.0 / 0.235).round();
        for i in 0..n as usize {
            let x = -half + (i as f32 + 0.5) * half * 2.0 / n + self.between(-0.02, 0.02);
            let z = self.between(-0.035, 0.035);
            let foot = self.ground(on(x, z));
            let tall = (top + self.between(-0.16, 0.16) - foot.y).clamp(1.35, 2.6) + 0.05;
            let w = self.between(0.9, 1.12);
            let turn = Quat::from_euler(
                EulerRot::XZY,
                self.between(-0.025, 0.025),
                self.between(-0.02, 0.02),
                self.between(0.0, TAU),
            );
            let place = Mat4::from_scale_rotation_translation(
                Vec3::new(w, tall, w),
                turn,
                foot - Vec3::Y * 0.05,
            );
            let kind = ["log0", "log1"][self.rng.below(2)];
            self.put(kind, place);
        }
        const REACH: f32 = 1.75;
        let spans = (half * 2.0 / 3.0).round().max(1.0);
        let wide = half * 2.0 / spans;
        for s in 0..spans as usize {
            let x = -half + s as f32 * wide;
            let ends = [x, x + wide].map(|x| self.ground(on(x, -0.17)));
            for height in [0.3, 0.74] {
                let [a, c] = ends.map(|e| e + Vec3::Y * REACH * height);
                self.put("rail", rail(a, c, 1.0));
                for along in [0.08, 0.5, 0.92] {
                    let at = a.lerp(c, along) + frame * Vec3::Z * 0.09;
                    self.put("lashing", Mat4::from_rotation_translation(frame, at));
                }
            }
            let high = self.ground(on(x + wide * 0.5, -0.2)) + Vec3::Y * REACH * 0.74;
            let low = self.ground(on(x + wide * 0.5, -1.25)) - Vec3::Y * 0.1;
            self.put("rail", rail(low, high, 1.1));
        }
    }

    /// Drilled rows of ripe wheat over a field of 8 × 6 m, every tuft on its own ground, as one
    /// mesh about the field's middle.
    pub fn wheat(&mut self, field: &Prop) -> MeshData {
        let tuft = &self.kit.wheat;
        let (across, rows) = (24, 17);
        let frame = Quat::from_rotation_y(field.yaw);
        let tint = match self.biome {
            Biome::Green => Vec3::new(0.86, 0.92, 0.72),
            Biome::Coastal => Vec3::new(1.0, 0.98, 0.9),
            Biome::Arid | Biome::Desert => Vec3::new(1.12, 1.02, 0.92),
        };
        let mut out = MeshData::default();
        for j in 0..rows {
            for i in 0..across {
                let along = (i as f32 + 0.5) / across as f32 - 0.5;
                let over = (j as f32 + 0.5) / rows as f32 - 0.5;
                let spot = Vec3::new(
                    along * 8.0 + self.rng.range(-0.07, 0.07),
                    0.0,
                    over * 6.0 + self.rng.range(-0.05, 0.05),
                );
                let at = field.pos + frame * spot;
                let foot = self.terrain.height(at.x, at.z) - field.pos.y;
                let turn = Quat::from_rotation_y(field.yaw + self.rng.range(-0.6, 0.6));
                let size = Vec3::new(self.rng.range(0.85, 1.1), self.rng.range(0.8, 1.05), 1.0);
                let ripe = tint * self.rng.range(0.88, 1.1);
                let from = out.positions.len() as u32;
                let place = |p: &Vec3| turn * (*p * size) + (frame * spot).with_y(foot);
                out.positions.extend(tuft.positions.iter().map(place));
                out.normals.extend(tuft.normals.iter().map(|n| turn * *n));
                out.uvs.extend_from_slice(&tuft.uvs);
                out.colors
                    .extend(tuft.colors.iter().map(|c| *c * ripe.extend(1.0)));
                let phase = (self.rng.f32() * 255.0) as u8;
                out.wind
                    .extend(tuft.wind.iter().map(|w| [w[0], w[1], phase, 0]));
                out.indices.extend(tuft.indices.iter().map(|k| k + from));
            }
        }
        out
    }
}

/// A rail, 1 m long along x in the kit, from `a` to `b`.
fn rail(a: Vec3, b: Vec3, thick: f32) -> Mat4 {
    let along = b - a;
    Mat4::from_scale_rotation_translation(
        Vec3::new(along.length(), thick, thick),
        Quat::from_rotation_arc(Vec3::X, along.normalize_or(Vec3::X)),
        (a + b) * 0.5,
    )
}

/// Dry stone round fields and what is left of ruined houses: courses that slump, a broken top
/// and a wider foot. Neighbouring lengths meet at one height.
pub fn field_wall(b: &Block, out: &mut crate::mesh::Builder, rng: &mut Rng) {
    let frame = Mat4::from_rotation_translation(Quat::from_rotation_y(b.yaw), b.center);
    let (hx, hz, top) = (b.half.x, b.half.z, b.half.y);
    let foot = -b.half.y;
    let ruin = hz > 0.38;
    let n = ((hx * 2.0 / 0.4).round() as usize).max(2);
    let mut tops: Vec<f32> = (0..=n)
        .map(|_| {
            top + if ruin {
                rng.range(-0.45, 0.16)
            } else {
                rng.range(-0.14, 0.08)
            }
        })
        .collect();
    for (i, x) in [(0, -hx), (n, hx)] {
        let end = frame.transform_point3(Vec3::X * x);
        let seam = ((end.x * 2.0).round() * 12.9 + (end.z * 2.0).round() * 78.2).sin();
        tops[i] = top + seam * 0.07 - if ruin { 0.1 } else { 0.0 };
    }
    // Eight points round the section, from the outer foot over the top to the inner foot.
    const ROUND: usize = 8;
    let shade = Vec4::ONE * rng.range(0.86, 1.02);
    let mut rings = Vec::with_capacity(n + 1);
    for (i, top) in tops.iter().enumerate() {
        let x = -hx + i as f32 / n as f32 * hx * 2.0;
        let mut jut = || rng.range(-0.06, 0.06);
        let middle = (foot + top) * 0.5 + 0.2;
        rings.push([
            Vec3::new(x, foot - 0.3, hz + 0.07),
            Vec3::new(x, middle, hz + jut()),
            Vec3::new(x, top - 0.08, hz * 0.92 + jut()),
            Vec3::new(x, *top, hz * 0.62),
            Vec3::new(x, *top + jut() * 0.5, -hz * 0.62),
            Vec3::new(x, top - 0.08, -hz * 0.92 + jut()),
            Vec3::new(x, middle, -hz + jut()),
            Vec3::new(x, foot - 0.3, -hz - 0.07),
        ]);
    }
    let mut quad = |q: [Vec3; 4]| {
        let q = q.map(|p| frame.transform_point3(p));
        let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(Vec3::Y);
        let ids = q.map(|p| {
            // Earth and damp at the foot.
            let low = ((p.y - b.center.y - foot) / 0.9).clamp(0.0, 1.0);
            out.vertex(p, n, Vec2::ZERO, (shade * (0.55 + 0.45 * low)).with_w(1.0))
        });
        out.quad(ids[0], ids[1], ids[2], ids[3]);
    };
    for pair in rings.windows(2) {
        for r in 0..ROUND - 1 {
            quad([pair[0][r], pair[1][r], pair[1][r + 1], pair[0][r + 1]]);
        }
    }
    for (ring, flip) in [(rings[0], false), (rings[n], true)] {
        for r in 0..ROUND / 2 - 1 {
            let mut q = [
                ring[r],
                ring[r + 1],
                ring[ROUND - 2 - r],
                ring[ROUND - 1 - r],
            ];
            if flip {
                q.reverse();
            }
            quad(q);
        }
    }
}
