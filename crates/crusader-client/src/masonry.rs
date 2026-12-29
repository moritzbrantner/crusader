//! City walls, towers and keeps, laid course by course round the simulation's own boxes, so a
//! wall is seen exactly where it blocks. A course is one bed of stones out of the scenery kit's
//! photographed walls: which bed follows which, and where along its length it begins, is drawn
//! once for every height, so no pattern repeats and courses run on from block to block and round
//! corners. Large blocks make the battered foot, dressed stones the corners, ledges, brackets and
//! battlements. Gates get their arch, a raised portcullis and a box machicolation, and the walls
//! toward a besieger timber hoardings.

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use noise_kernels::{Lattice, simplex2};
use render_engine::mesh::MeshData;

use crusader_sim::layout::{Block, BlockKind, Layout, PropKind, Stone};
use crusader_sim::rng::{Rng, hash01};
use crusader_sim::terrain::Terrain;

use crate::kit::{ASHLAR, BASALT, EARTH, Kit, RUBBLE, SMALLSTONE, Stands, metres};

/// The beds of the kit's photographed walls: where each begins, as shares of the picture's
/// height from its top, the joint's middle.
const ASHLAR_BEDS: [f32; 8] = [0.013, 0.1654, 0.319, 0.474, 0.6276, 0.7461, 0.8607, 1.013];
const SMALL_BEDS: [f32; 6] = [0.5846, 0.6758, 0.7552, 0.832, 0.9141, 1.0013];
const BASALT_BEDS: [f32; 14] = [
    0.0, 0.0742, 0.151, 0.224, 0.2995, 0.3841, 0.4727, 0.5417, 0.6133, 0.6914, 0.7734, 0.8464,
    0.9258, 1.0,
];

/// How far a wall's foot stands out, and how high its slope reaches.
const BATTER: f32 = 0.24;
const TALUS: f32 = 2.3;
/// Below this a wall is a chapel's or a ruin's, without a walk on top.
const WALK: f32 = 1.2;

struct Course {
    low: f32,
    high: f32,
    surface: usize,
    /// The bed's top and foot in its picture.
    v: (f32, f32),
    /// Where along the picture it begins.
    shift: f32,
    /// How much larger than life the stones are.
    size: f32,
}

/// The courses of one kind of masonry at every height a field may have.
fn courses(stone: Stone, foot: bool) -> Vec<Course> {
    const LOW: f32 = -70.0;
    const HIGH: f32 = 130.0;
    let mut rng = Rng::new(0x5_70E5 + u64::from(foot) + 2 * u64::from(stone == Stone::Basalt));
    let mut out = Vec::new();
    let mut y = LOW;
    let mut small = 0;
    while y < HIGH {
        // Bands of smaller stone lie between the large, as walls were raised and mended.
        if small == 0 && !foot && rng.chance(0.09) {
            small = 3 + rng.below(4);
        }
        let (surface, beds) = match stone {
            Stone::Basalt => (BASALT, &BASALT_BEDS[..]),
            _ if small > 0 => (SMALLSTONE, &SMALL_BEDS[..]),
            _ => (ASHLAR, &ASHLAR_BEDS[..]),
        };
        small = usize::saturating_sub(small, 1);
        let bed = rng.below(beds.len() - 1);
        let size = match (stone, foot) {
            (Stone::Basalt, true) => 2.1,
            (Stone::Basalt, false) => 1.45,
            (_, true) => 1.55,
            _ => 1.0,
        } * rng.range(0.94, 1.08);
        let v = (beds[bed], beds[bed + 1]);
        let high = y + (v.1 - v.0) * metres(surface) * size;
        out.push(Course {
            low: y,
            high,
            surface,
            v,
            shift: rng.f32(),
            size,
        });
        y = high;
    }
    out
}

/// An upright face from `a` to `b`, left to right as seen from outside.
#[derive(Clone, Copy)]
struct Face {
    a: Vec3,
    b: Vec3,
    along: Vec3,
    out: Vec3,
    length: f32,
}

impl Face {
    fn new(a: Vec3, b: Vec3) -> Self {
        let length = a.distance(b);
        let along = (b - a) / length.max(1e-4);
        Self {
            a,
            b,
            along,
            out: along.cross(Vec3::Y),
            length,
        }
    }

    /// The point `t` metres right of its middle, `out` before it, at height `y`.
    fn at(&self, t: f32, out: f32, y: f32) -> Vec3 {
        ((self.a + self.b) * 0.5 + self.along * t + self.out * out).with_y(y)
    }

    /// A piece whose back lies on the face, at that point.
    fn place(&self, t: f32, out: f32, y: f32) -> Mat4 {
        Mat4::from_rotation_translation(self.turn(), self.at(t, out, y))
    }

    fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.out.x.atan2(self.out.z))
    }
}

/// The four faces of a block: +z, +x, -z and -x in its own frame.
fn faces(b: &Block) -> [Face; 4] {
    let turn = Quat::from_rotation_y(b.yaw);
    let (x, z) = (b.half.x, b.half.z);
    let corner = |x: f32, z: f32| (b.center + turn * Vec3::new(x, 0.0, z)).with_y(0.0);
    let c = [corner(-x, z), corner(x, z), corner(x, -z), corner(-x, -z)];
    std::array::from_fn(|k| Face::new(c[k], c[(k + 1) % 4]))
}

/// The way between two towers.
struct Gate {
    middle: Vec3,
    /// From one tower to the other.
    across: Vec3,
    half: f32,
    /// Half the wall's thickness.
    thick: f32,
    ground: f32,
    top: f32,
    stone: Stone,
}

pub struct Mason<'a> {
    kit: &'a Kit,
    terrain: &'a Terrain,
    /// What may bury a face.
    solid: Vec<&'a Block>,
    /// Where stones are thrown from, if the place is besieged.
    engines: Vec<Vec3>,
    /// Where broken masonry lies: walls that end there have been breached.
    fallen: Vec<Vec3>,
    ladders: HashMap<(bool, bool), Vec<Course>>,
    cells: HashMap<(usize, i32, i32), MeshData>,
    rng: Rng,
}

const WEAR: Lattice = Lattice::new(0x3a50_22e1);

fn noise(p: Vec2) -> f32 {
    simplex2(&WEAR, f64::from(p.x), f64::from(p.y)) as f32
}

/// The tint of a wall's courses and of its dressed stones.
fn tints(stone: Stone) -> (Vec3, Vec3) {
    match stone {
        Stone::Basalt => (Vec3::new(1.5, 1.42, 1.32), Vec3::new(0.46, 0.43, 0.41)),
        _ => (Vec3::new(1.0, 0.95, 0.88), Vec3::new(1.0, 0.96, 0.89)),
    }
}

impl<'a> Mason<'a> {
    pub fn new(kit: &'a Kit, terrain: &'a Terrain, layout: &'a Layout) -> Self {
        let solid = layout.blocks.iter().filter(|b| {
            matches!(
                b.kind,
                BlockKind::Wall | BlockKind::Tower | BlockKind::Keep | BlockKind::House
            )
        });
        let engines = layout
            .props
            .iter()
            .filter(|p| matches!(p.kind, PropKind::Trebuchet | PropKind::Mangonel));
        let fallen = layout.blocks.iter();
        let fallen = fallen.filter(|b| b.kind == BlockKind::Rubble);
        let mut ladders = HashMap::new();
        for basalt in [false, true] {
            for foot in [false, true] {
                let stone = if basalt { Stone::Basalt } else { Stone::Ashlar };
                ladders.insert((basalt, foot), courses(stone, foot));
            }
        }
        Self {
            kit,
            terrain,
            solid: solid.collect(),
            engines: engines.map(|p| p.pos).collect(),
            fallen: fallen.map(|b| b.center).collect(),
            ladders,
            cells: HashMap::new(),
            rng: Rng::new(0xA5_41A2),
        }
    }

    /// Whether `p` lies inside another block than `own`.
    fn buried(&self, p: Vec3, own: &Block) -> bool {
        self.solid.iter().any(|b| {
            !std::ptr::eq(*b, own)
                && p.y < b.top()
                && p.y > b.center.y - b.half.y
                && b.contains_xz(Vec2::new(p.x, p.z), 0.05)
        })
    }

    fn cell(&mut self, surface: usize, at: Vec3) -> &mut MeshData {
        let area = |v: f32| (v / 64.0).floor() as i32;
        self.cells
            .entry((surface, area(at.x), area(at.z)))
            .or_default()
    }

    /// A flat four-cornered piece, counter-clockwise from its lower left, `uv` in repeats.
    fn quad(&mut self, surface: usize, p: [Vec3; 4], uv: [Vec2; 4], tint: [Vec3; 4], along: Vec3) {
        let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize_or(Vec3::Y);
        let mesh = self.cell(surface, p[0]);
        let from = mesh.positions.len() as u32;
        for k in 0..4 {
            mesh.positions.push(p[k]);
            mesh.normals.push(n);
            mesh.uvs.push(uv[k]);
            mesh.colors.push(tint[k].extend(1.0));
            mesh.tangents.push(along.extend(1.0));
        }
        mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|k| from + k));
    }

    /// One of the kit's cut stones, laid into the wall.
    fn stone(&mut self, name: &str, at: Mat4, tint: Vec3) {
        let kit = self.kit;
        let (surface, stone) = kit.stone(name);
        let mesh = self.cell(surface, at.w_axis.truncate());
        let from = mesh.positions.len() as u32;
        let turn = at.inverse().transpose();
        let mirrored = at.determinant() < 0.0;
        mesh.positions
            .extend(stone.positions.iter().map(|p| at.transform_point3(*p)));
        mesh.normals.extend(
            stone
                .normals
                .iter()
                .map(|n| turn.transform_vector3(*n).normalize_or(Vec3::Y)),
        );
        mesh.tangents.extend(stone.tangents.iter().map(|t| {
            at.transform_vector3(t.truncate())
                .normalize_or(Vec3::X)
                .extend(if mirrored { -t.w } else { t.w })
        }));
        mesh.uvs.extend_from_slice(&stone.uvs);
        mesh.colors
            .extend(stone.colors.iter().map(|c| *c * tint.extend(1.0)));
        for t in stone.indices.as_chunks::<3>().0 {
            let t = if mirrored { [t[0], t[2], t[1]] } else { *t };
            mesh.indices.extend(t.map(|k| k + from));
        }
    }

    /// The courses of `face` between `low` and `high`, standing out by `push` of the height;
    /// `open` is the half width left out round the face's middle.
    #[allow(clippy::too_many_arguments)]
    fn lay(
        &mut self,
        face: &Face,
        (low, high): (f32, f32),
        foot: bool,
        stone: Stone,
        ground: f32,
        push: &dyn Fn(f32) -> f32,
        open: &dyn Fn(f32) -> f32,
    ) {
        let (tint, _) = tints(stone);
        let ladder = std::mem::take(
            self.ladders
                .get_mut(&(stone == Stone::Basalt, foot))
                .expect("a ladder of courses"),
        );
        let first = ladder.partition_point(|c| c.high <= low);
        let columns = (face.length / 2.6).ceil().max(1.0) as usize;
        for course in ladder[first..].iter().take_while(|c| c.low < high) {
            let y = [course.low.max(low), course.high.min(high)];
            let wide = metres(course.surface) * course.size;
            let v = y.map(|y| {
                let t = (course.high - y) / (course.high - course.low);
                course.v.0 + (course.v.1 - course.v.0) * t
            });
            let at = |t: f32, k: usize| {
                let out = push(y[k]);
                // Sloping faces widen toward the foot, to meet round the corner.
                let t = t * (1.0 + 2.0 * out / face.length);
                face.at(t, out, y[k])
            };
            let bed = hash01(77, (course.low * 100.0) as i64, 0) - 0.5;
            let shade = |p: Vec3| {
                let across = face.along.dot(p);
                let broad = noise(Vec2::new(across + p.z * 0.3, p.y * 1.4) / 11.0);
                let streak = noise(Vec2::new(across / 1.1, p.y / 9.0));
                let damp = ((p.y - ground) / 1.6).clamp(0.0, 1.0);
                let rain = ((high - p.y) / 2.5).clamp(0.0, 1.0);
                let k = 0.92 + 0.13 * broad + 0.07 * bed;
                let k = k * (0.64 + 0.36 * damp) * (1.0 - 0.13 * (1.0 - rain) * (1.0 + streak));
                // Warmer where the sun has baked it, greyer where water runs.
                tint * k * Vec3::new(1.0 + 0.035 * broad, 1.0, 1.0 - 0.05 * broad)
            };
            let half = face.length * 0.5;
            let gap = open((y[0] + y[1]) * 0.5).max(0.0);
            for k in 0..columns {
                let [t0, t1] = [k, k + 1].map(|k| -half + face.length * k as f32 / columns as f32);
                // Round an arch, what lies left and right of its curve.
                let runs = if gap <= 0.0 {
                    [Some((t0, t1)), None]
                } else {
                    [
                        (t0 < -gap).then_some((t0, t1.min(-gap))),
                        (t1 > gap).then_some((t0.max(gap), t1)),
                    ]
                };
                for (t0, t1) in runs.into_iter().flatten() {
                    let p = [at(t0, 0), at(t1, 0), at(t1, 1), at(t0, 1)];
                    let u = |t: f32| (face.along.dot(face.a) + half + t) / wide + course.shift;
                    let uv = [
                        Vec2::new(u(t0), v[0]),
                        Vec2::new(u(t1), v[0]),
                        Vec2::new(u(t1), v[1]),
                        Vec2::new(u(t0), v[1]),
                    ];
                    self.quad(course.surface, p, uv, p.map(shade), face.along);
                }
            }
        }
        *self
            .ladders
            .get_mut(&(stone == Stone::Basalt, foot))
            .expect("a ladder of courses") = ladder;
    }

    /// Dressed stones up the corner where `left` meets `right` (its right end).
    fn corner(&mut self, left: &Face, low: f32, high: f32, push: &dyn Fn(f32) -> f32, tint: Vec3) {
        let mut y = low;
        let mut long = self.rng.chance(0.5);
        while y < high - 0.15 {
            let tall = self.rng.range(0.38, 0.56).min(high - y);
            let out = push(y + tall * 0.5);
            let corner = left.at(left.length * 0.5 + out, out, y);
            // The stone shows its length on one face, then on the other.
            let mut turn = Mat4::from_quat(left.turn());
            if !long {
                turn *= Mat4::from_cols(Vec4::Z, Vec4::Y, Vec4::X, Vec4::W);
            }
            let size = Vec3::new(self.rng.range(0.85, 1.2), tall / 0.45, 1.0);
            let name = ["quoin0", "quoin1", "quoin2"][self.rng.below(3)];
            let shade = tint * self.rng.range(0.9, 1.06) * (0.7 + 0.3 * ((y - low) / 1.6).min(1.0));
            self.stone(
                name,
                Mat4::from_translation(corner) * turn * Mat4::from_scale(size),
                shade,
            );
            y += tall;
            long = !long;
        }
    }

    /// A ledge of moulded slabs along the top of a face.
    fn ledge(&mut self, face: &Face, y: f32, reach: f32, tint: Vec3) {
        let length = face.length + 2.0 * reach;
        let n = (length / 1.25).round().max(1.0);
        for k in 0..n as usize {
            let t = -length * 0.5 + (k as f32 + 0.5) * length / n;
            let size = Vec3::new(length / n / 1.2, 1.0, 1.0);
            let shade = tint * self.rng.range(0.9, 1.05);
            let at = face.place(t, 0.0, y) * Mat4::from_scale(size);
            self.stone("string_slab", at, shade);
        }
    }

    /// Where a wall was brought down: its rubble core laid bare, and what is left of its courses
    /// sticking out of it.
    fn core(&mut self, face: &Face, low: f32, high: f32, stone: Stone) {
        let (columns, rows) = (6, 14);
        let size = metres(RUBBLE);
        let mut spots = Vec::new();
        for j in 0..=rows {
            for i in 0..=columns {
                let (u, v) = (i as f32 / columns as f32, j as f32 / rows as f32);
                let rim = i == 0 || i == columns || j == 0 || j == rows;
                let out = if rim {
                    0.0
                } else {
                    self.rng.range(-0.05, 0.42)
                };
                let y = low + (high - low) * v;
                spots.push(face.at((u - 0.5) * face.length, out, y));
            }
        }
        let tint = tints(stone).1 * 0.86;
        for j in 0..rows {
            for i in 0..columns {
                let k = j * (columns + 1) + i;
                let p = [k, k + 1, k + columns + 2, k + columns + 1].map(|k| spots[k]);
                let uv = p.map(|p| Vec2::new(face.along.dot(p), -p.y) / size);
                let damp = |p: Vec3| 0.6 + 0.4 * ((p.y - low - 0.6) / 1.8).clamp(0.0, 1.0);
                self.quad(RUBBLE, p, uv, p.map(|p| tint * damp(p)), face.along);
            }
        }
        for _ in 0..26 {
            let t = self.rng.range(-0.46, 0.46) * face.length;
            let y = self.rng.range(low + 0.7, high - 0.4);
            let name = ["quoin0", "quoin1", "quoin2"][self.rng.below(3)];
            let turn = Quat::from_rotation_y(self.rng.range(-0.25, 0.25));
            let shade = tint * self.rng.range(0.9, 1.15);
            let at = face.place(t, self.rng.range(0.15, 0.5), y) * Mat4::from_quat(turn);
            self.stone(name, at, shade);
        }
    }

    /// Whether a merlon stands on a breast wall, as those of a wall with a walk do.
    pub fn on_breast(&self, merlon: &Block) -> bool {
        let at = Vec2::new(merlon.center.x, merlon.center.z);
        !self
            .solid
            .iter()
            .any(|b| b.kind == BlockKind::Wall && b.half.z < WALK && b.contains_xz(at, 0.0))
    }

    /// A low box in the masonry: a breast wall. `x` and `z` in the block's frame.
    fn breast(&mut self, b: &Block, x: (f32, f32), z: (f32, f32), y: (f32, f32), stone: Stone) {
        let part = Block {
            center: b.center
                + Quat::from_rotation_y(b.yaw)
                    * Vec3::new((x.0 + x.1) * 0.5, 0.0, (z.0 + z.1) * 0.5),
            half: Vec3::new((x.1 - x.0) * 0.5, 1.0, (z.1 - z.0) * 0.5),
            ..*b
        };
        for face in faces(&part) {
            self.lay(&face, y, false, stone, y.0 - 2.0, &|_| 0.0, &|_| 0.0);
        }
        self.floor(&part, y.1, tints(stone).0 * 1.02);
    }

    /// A level surface over a block's plan.
    fn floor(&mut self, b: &Block, y: f32, tint: Vec3) {
        let turn = Quat::from_rotation_y(b.yaw);
        let (x, z) = (b.half.x, b.half.z);
        let p = [(-x, z), (x, z), (x, -z), (-x, -z)]
            .map(|(x, z)| (b.center + turn * Vec3::new(x, 0.0, z)).with_y(y));
        let uv = p.map(|p| Vec2::new(p.x, p.z) / metres(EARTH));
        let shade = p.map(|p| tint * (0.95 + 0.12 * noise(Vec2::new(p.x, p.z) / 7.0)));
        self.quad(EARTH, p, uv, shade, Vec3::X);
    }

    /// Raises a wall, tower or keep. What is set on it goes to `stands`.
    pub fn raise(&mut self, b: &Block, stands: &mut Stands) {
        let sides = faces(b);
        let low = sides
            .iter()
            .map(|f| self.terrain.height(f.a.x, f.a.z))
            .fold(f32::MAX, f32::min);
        let ground = low.max(b.center.y - b.half.y);
        let (bottom, top) = (b.center.y - b.half.y - 0.4, b.top());
        let walk = b.half.z >= WALK;
        // The slope ends on one level along a wall, stepping where the ground does.
        let sloped = walk && top - ground > TALUS + 2.0;
        let talus = ((ground + TALUS) / 0.8).round() * 0.8;
        let reach = if b.kind == BlockKind::Wall {
            BATTER
        } else {
            BATTER * 1.4
        };
        let push = move |y: f32| {
            if sloped {
                reach * ((talus - y) / (talus - ground)).clamp(0.0, 1.15)
            } else {
                0.0
            }
        };
        let (_, dressed) = tints(b.stone);
        let seen = sides.map(|f| {
            !([-0.45, 0.0, 0.45].iter().all(|t| {
                self.buried(f.at(t * f.length, 0.12, top - 0.3), b)
                    && self.buried(f.at(t * f.length, 0.12, ground + 1.0), b)
            }))
        });
        let torn: [bool; 4] = std::array::from_fn(|k| {
            let near = |p: &Vec3| p.with_y(0.0).distance(sides[k].at(0.0, 0.0, 0.0)) < 7.0;
            seen[k] && b.kind == BlockKind::Wall && k % 2 == 1 && self.fallen.iter().any(near)
        });
        for (k, face) in sides.iter().enumerate() {
            if !seen[k] {
                continue;
            }
            if torn[k] {
                self.core(face, bottom, top, b.stone);
                continue;
            }
            let from = if sloped {
                self.lay(face, (bottom, talus), true, b.stone, ground, &push, &|_| {
                    0.0
                });
                talus
            } else {
                bottom
            };
            self.lay(face, (from, top), false, b.stone, ground, &push, &|_| 0.0);
            if sloped {
                self.ledge(face, talus + 0.03, 0.0, dressed * 0.96);
            }
            if walk && (b.kind != BlockKind::Wall || k.is_multiple_of(2)) {
                self.ledge(
                    face,
                    top + 0.02,
                    if b.kind == BlockKind::Wall { 0.0 } else { 0.12 },
                    dressed,
                );
            }
            // Corners that both faces show.
            let next = (k + 1) % 4;
            let bare = !self.buried(face.at(face.length * 0.5 + 0.3, 0.3, top - 1.0), b)
                && !self.buried(face.at(face.length * 0.5 + 0.3, -0.5, top - 1.0), b)
                && !self.buried(face.at(face.length * 0.5 - 0.5, 0.3, top - 1.0), b);
            if seen[next] && bare && !torn[next] {
                self.corner(face, bottom, top - 0.2, &push, dressed);
            }
            self.openings(b, k, face, ground, stands);
        }
        self.floor(b, top, Vec3::new(0.94, 0.9, 0.84));
        if walk {
            self.crown(b, &sides, &seen, stands);
        }
    }

    /// Loops and windows in a face.
    fn openings(&mut self, b: &Block, k: usize, face: &Face, ground: f32, stands: &mut Stands) {
        let tall = b.top() - ground;
        let clear = |m: &Self, t: f32, y: f32| {
            !m.buried(face.at(t, 0.5, y + 0.7), b) && !m.buried(face.at(t, 1.4, y + 0.7), b)
        };
        match b.kind {
            BlockKind::Wall => {
                if k.is_multiple_of(2) && b.half.z >= WALK && tall > 5.0 && self.rng.chance(0.55) {
                    let y = ground + 3.4;
                    if clear(self, 0.0, y) {
                        stands.add(self.kit, "slit", face.place(0.0, 0.03, y), Vec3::ONE);
                    }
                }
            }
            _ => {
                let rows: &[f32] = if tall > 11.0 { &[0.34, 0.66] } else { &[0.5] };
                for (r, share) in rows.iter().enumerate() {
                    let y = ground + tall * share;
                    let spots: &[f32] = if face.length > 8.0 {
                        &[-0.24, 0.24]
                    } else {
                        &[0.0]
                    };
                    for t in spots.iter().map(|t| t * face.length) {
                        if clear(self, t, y) {
                            let name = if r > 0 { "window_arch" } else { "slit" };
                            stands.add(self.kit, name, face.place(t, 0.03, y), Vec3::ONE);
                        }
                    }
                }
            }
        }
    }

    /// The top of a wall or tower: a breast wall on brackets, hoardings toward the enemy, and a
    /// keep's own merlons, which the simulation does not lay.
    fn crown(&mut self, b: &Block, sides: &[Face; 4], seen: &[bool; 4], stands: &mut Stands) {
        let top = b.top();
        let (x, z) = (b.half.x, b.half.z);
        let breast = (top - 0.02, top + 0.4);
        if b.kind == BlockKind::Wall {
            self.breast(b, (-x, x), (z - 0.6, z), breast, b.stone);
            self.breast(b, (-x, x), (-z, 0.6 - z), breast, b.stone);
        } else {
            self.breast(b, (-x, x), (z - 0.66, z), breast, b.stone);
            self.breast(b, (-x, x), (-z, 0.66 - z), breast, b.stone);
            self.breast(b, (x - 0.66, x), (0.66 - z, z - 0.66), breast, b.stone);
            self.breast(b, (-x, 0.66 - x), (0.66 - z, z - 0.66), breast, b.stone);
        }
        for (k, face) in sides.iter().enumerate() {
            if !seen[k] || (b.kind == BlockKind::Wall && k % 2 == 1) {
                continue;
            }
            if b.kind != BlockKind::Wall {
                let n = (face.length / 0.95).round();
                for i in 0..n as usize {
                    let t = -face.length * 0.5 + (i as f32 + 0.5) * face.length / n;
                    let at = face.place(t, 0.0, top - 0.22)
                        * Mat4::from_scale(Vec3::new(1.0, 0.8, 0.36));
                    stands.add_tinted(self.kit, "corbel", at, tints(b.stone).1);
                }
            }
            if b.kind == BlockKind::Keep {
                let n = (face.length / 2.0).floor();
                for i in 0..n as usize {
                    let t = ((i as f32 + 0.5) / n - 0.5) * face.length;
                    let name = merlon(b.stone);
                    stands.add(self.kit, name, face.place(t, -0.3, top + 0.38), Vec3::ONE);
                }
            }
            if self.threatened(face, top) && b.kind == BlockKind::Wall {
                let wide = face.length * 0.5;
                for s in [-0.5, 0.5] {
                    let at = face.place(s * wide, 0.0, top + 0.1)
                        * Mat4::from_scale(Vec3::new(wide / 3.0, 1.0, 1.0));
                    stands.add(self.kit, "hoarding", at, Vec3::ONE);
                }
            }
        }
    }

    /// Whether engines stand before a face, near enough to be shot at.
    fn threatened(&mut self, face: &Face, top: f32) -> bool {
        let at = face.at(0.0, 0.0, top);
        let near = self.engines.iter().any(|e| {
            let to = (*e - at).with_y(0.0);
            to.length() < 125.0 && to.normalize_or_zero().dot(face.out) > 0.55
        });
        // Not every stretch has been covered.
        near && hash01(9, at.x as i64, at.z as i64) < 0.62
    }

    /// The gates between two towers: an arch over the whole way through, wall above it with
    /// battlements, a raised portcullis in it and a box machicolation before it. All of it is
    /// above a rider's lance.
    pub fn gates(&mut self, layout: &Layout, stands: &mut Stands) {
        let towers: Vec<&Block> = layout
            .blocks
            .iter()
            .filter(|b| b.kind == BlockKind::Tower)
            .collect();
        for (i, a) in towers.iter().enumerate() {
            for b in &towers[i + 1..] {
                let to = (b.center - a.center).with_y(0.0);
                let gap = to.length() - a.half.x - b.half.x;
                let straight = to.x.abs() < 0.1 || to.z.abs() < 0.1;
                if !straight || a.yaw != 0.0 || !(4.0..9.0).contains(&gap) {
                    continue;
                }
                let middle = (a.center + b.center) * 0.5;
                let walls = || self.solid.iter().filter(|w| w.kind == BlockKind::Wall);
                if walls().any(|w| w.contains_xz(Vec2::new(middle.x, middle.z), 0.5)) {
                    continue;
                }
                let Some(wall) = walls().min_by(|p, q| {
                    let far = |w: &Block| w.center.distance_squared(middle);
                    far(p).total_cmp(&far(q))
                }) else {
                    continue;
                };
                let gate = Gate {
                    middle,
                    across: to.normalize(),
                    half: gap * 0.5 + 0.25,
                    thick: wall.half.z,
                    ground: self.terrain.height(middle.x, middle.z),
                    top: wall.top() + 0.5,
                    stone: wall.stone,
                };
                self.gate(&gate, stands);
            }
        }
    }

    fn gate(&mut self, gate: &Gate, stands: &mut Stands) {
        let &Gate {
            middle,
            across,
            half,
            thick,
            ground,
            stone,
            ..
        } = gate;
        let spring = ground + 4.2;
        let top = gate.top.max(ground + 9.0);
        let rise = (half * 0.92).min(3.4);
        // A pointed arch: two arcs that meet over the middle.
        let curve = move |s: f32| {
            let a = s.abs() * std::f32::consts::FRAC_PI_2;
            let point = 1.0 + 0.1 * (1.0 - s.abs()).powi(2);
            Vec2::new(s.signum() * half * a.sin(), rise * a.cos() * point)
        };
        let open = move |y: f32| {
            let up = ((y - spring) / rise).clamp(0.0, 1.2);
            if up >= 1.1 {
                0.0
            } else {
                half * (1.0 - (up / 1.1).powi(2)).max(0.0).sqrt()
            }
        };
        let dressed = tints(stone).1;
        let yaw = across.z.atan2(across.x);
        let block = Block {
            center: middle.with_y(top - 1.0),
            half: Vec3::new(half, 1.0, thick),
            yaw: -yaw,
            stone,
            kind: BlockKind::Wall,
            solid: false,
        };
        let sides = faces(&block);
        for k in [0, 2] {
            let face = sides[k];
            self.lay(&face, (spring, top), false, stone, ground, &|_| 0.0, &open);
            self.ledge(&face, top + 0.02, 0.0, dressed);
            // The ring of cut stones round the arch.
            let steps = (half * 3.1 / 0.42).round() as i32;
            for i in 0..steps {
                let s = (i as f32 + 0.5) / steps as f32 * 2.0 - 1.0;
                let (p, q) = (curve(s - 0.01), curve(s + 0.01));
                let lean = (q - p).normalize_or(Vec2::X);
                let at = curve(s);
                let turn = Quat::from_rotation_z(lean.y.atan2(lean.x));
                let place = face.place(at.x, 0.0, spring + at.y) * Mat4::from_quat(turn);
                let shade = dressed * self.rng.range(0.88, 1.06);
                self.stone("voussoir", place, shade);
            }
        }
        // The vault between them.
        let steps = 18;
        let face = sides[0];
        for i in 0..steps {
            let [p, q] = [i, i + 1].map(|i| curve(i as f32 / steps as f32 * 2.0 - 1.0));
            let at = |c: Vec2, out: f32| face.at(c.x, out, spring + c.y);
            let deep = -2.0 * thick;
            let corners = [at(p, deep), at(q, deep), at(q, 0.0), at(p, 0.0)];
            let run = |c: Vec2| c.x.atan2(c.y) * half / metres(SMALLSTONE);
            let uv = [
                Vec2::new(run(p), 0.0),
                Vec2::new(run(q), 0.0),
                Vec2::new(run(q), -deep / metres(SMALLSTONE)),
                Vec2::new(run(p), -deep / metres(SMALLSTONE)),
            ];
            let surface = if stone == Stone::Basalt {
                BASALT
            } else {
                SMALLSTONE
            };
            let tint = tints(stone).0 * 0.72;
            let along = (corners[1] - corners[0]).normalize_or(Vec3::X);
            self.quad(surface, corners, uv, [tint; 4], along);
        }
        self.floor(&block, top, Vec3::new(0.94, 0.9, 0.84));
        let breast = (top - 0.02, top + 0.4);
        self.breast(&block, (-half, half), (thick - 0.6, thick), breast, stone);
        self.breast(&block, (-half, half), (-thick, 0.6 - thick), breast, stone);
        for k in [0, 2] {
            let face = sides[k];
            let n = (face.length / 2.0).floor();
            for i in 0..n as usize {
                let t = ((i as f32 + 0.5) / n - 0.5) * face.length;
                let name = merlon(stone);
                stands.add(self.kit, name, face.place(t, -0.3, top + 0.38), Vec3::ONE);
            }
        }
        // Outside is where the land lies away from the houses.
        let homes = |f: &Face| {
            let at = f.at(0.0, 9.0, ground);
            let houses = self.solid.iter().filter(|b| b.kind == BlockKind::House);
            houses.filter(|b| b.center.distance(at) < 26.0).count()
        };
        let outer = if homes(&sides[0]) <= homes(&sides[2]) {
            sides[0]
        } else {
            sides[2]
        };
        stands.add_tinted(
            self.kit,
            "brattice",
            outer.place(0.0, 0.0, top - 1.1),
            if stone == Stone::Basalt {
                dressed * 1.3
            } else {
                Vec3::ONE
            },
        );
        let size = Vec3::new(half / 3.5, 1.0, 1.0);
        let grate = outer.place(0.0, -0.9, spring + 0.9) * Mat4::from_scale(size);
        stands.add(self.kit, "portcullis", grate, Vec3::ONE);
    }

    /// The walls laid, a mesh for each surface and 64 m of the field.
    pub fn finish(self) -> impl Iterator<Item = (usize, MeshData)> {
        self.cells
            .into_iter()
            .map(|((surface, _, _), mesh)| (surface, mesh))
    }
}

/// The kit's merlon for a wall's stone.
pub fn merlon(stone: Stone) -> &'static str {
    if stone == Stone::Basalt {
        "merlon_basalt"
    } else {
        "merlon"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courses_follow_each_other_without_a_gap_and_seldom_repeat() {
        for stone in [Stone::Ashlar, Stone::Basalt] {
            for foot in [false, true] {
                let ladder = courses(stone, foot);
                for pair in ladder.windows(2) {
                    assert_eq!(pair[0].high, pair[1].low);
                    let tall = pair[0].high - pair[0].low;
                    assert!((0.15..0.75).contains(&tall), "a course {tall} m high");
                    assert_ne!(pair[0].shift, pair[1].shift);
                }
            }
        }
    }

    #[test]
    fn a_face_looks_out_of_its_block() {
        let b = Block {
            center: Vec3::new(3.0, 4.0, -2.0),
            half: Vec3::new(3.0, 4.0, 1.8),
            yaw: 0.7,
            stone: Stone::Ashlar,
            kind: BlockKind::Wall,
            solid: true,
        };
        for face in faces(&b) {
            let middle = face.at(0.0, 0.0, 4.0);
            assert!((middle - b.center).dot(face.out) > 1.7);
            let ahead = face.turn() * Vec3::Z;
            assert!(ahead.distance(face.out) < 1e-4);
        }
    }
}
