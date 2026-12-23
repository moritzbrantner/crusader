//! The ground: a square heightfield generated from a map's [`TerrainSpec`] with rust-kernels'
//! simplex noise, flattened under banners, camps and towns, cut by roads, valleys and the sea,
//! and classified into ground kinds for drawing and footsteps.
//!
//! Cells are split along the diagonal from (+x, -z) to (-x, +z), as physics-engine (and
//! Rapier) split heightfield cells, so [`Terrain::height`] is exactly the surface the soldiers
//! stand on.

use glam::{Vec2, Vec3};
use hash_kernels::derive_key;
use noise_kernels::{Lattice, simplex2};

use crate::maps::{Biome, MapSpec, Settlement};
use crate::maths::Exact;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Ground {
    Sand,
    DryGrass,
    Grass,
    Dirt,
    Rock,
    Beach,
    Scree,
    Field,
}

/// Sea level, where the map has a sea.
pub const WATER_LEVEL: f32 = 0.0;

#[derive(Clone, Debug)]
pub struct Terrain {
    /// The low (x, z) corner.
    pub origin: Vec2,
    pub cell: f32,
    /// Samples per side.
    pub n: usize,
    /// Heights, row-major: row `j` (z) then column `i` (x).
    pub heights: Vec<f32>,
    pub ground: Vec<Ground>,
    pub has_sea: bool,
    pub biome: Biome,
}

/// A disc the generator levels: buildings, banners and camps stand on flat ground.
#[derive(Clone, Copy, Debug)]
pub struct Pad {
    pub at: Vec2,
    pub radius: f32,
    /// Extra height over the local average (a raised citadel, a sunken square).
    pub raise: f32,
}

struct Noise {
    broad: Lattice,
    detail: Lattice,
    rock: Lattice,
    patch: Lattice,
    warp: Lattice,
}

fn fbm(lattice: &Lattice, p: Vec2, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0f64, 1.0f64, 1.0f64, 0.0f64);
    for _ in 0..octaves {
        sum += amp * simplex2(lattice, p.x as f64 * freq, p.y as f64 * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    (sum / norm) as f32
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance from `p` to a polyline.
pub fn polyline_distance(p: Vec2, line: &[Vec2]) -> f32 {
    let mut best = f32::MAX;
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
        best = best.min((a + ab * t - p).length());
    }
    best
}

fn road_distance(spec: &MapSpec, p: Vec2) -> f32 {
    spec.roads
        .iter()
        .map(|r| polyline_distance(p, r))
        .fold(f32::MAX, f32::min)
}

impl Terrain {
    pub fn generate(spec: &MapSpec) -> Self {
        let key = |label: &[u8]| Lattice::new(derive_key(spec.seed, b"crusader.terrain", label));
        let noise = Noise {
            broad: key(b"broad"),
            detail: key(b"detail"),
            rock: key(b"rock"),
            patch: key(b"patch"),
            warp: key(b"warp"),
        };
        let cell = 2.0;
        let n = (spec.size / cell) as usize + 1;
        let half = spec.size / 2.0;
        let origin = Vec2::splat(-half);
        let t = &spec.terrain;

        // The height before anything is levelled, and how much of a ridge of rock is there.
        let raw = |p: Vec2| -> (f32, f32) {
            let warp = Vec2::new(
                fbm(&noise.warp, p / 200.0, 2),
                fbm(&noise.warp, p / 200.0 + Vec2::splat(31.7), 2),
            ) * 25.0;
            let q = p + warp;
            let mut h = t.base
                + t.rolling_amp * fbm(&noise.broad, q / t.rolling_scale, 4)
                + t.detail_amp * 0.5 * fbm(&noise.detail, p / 11.0, 3);
            for hill in &t.hills {
                let d = (q - hill.at).length() / hill.radius;
                h += hill.height * (-(d * 1.4).power(2.0 * hill.plateau)).exponential();
            }
            // Rock outcrops: ridged noise breaking through where rockiness allows.
            let ridge = 1.0 - fbm(&noise.rock, p / 38.0, 3).abs() * 2.0;
            h += t.rockiness * 2.2 * smoothstep(0.7, 0.98, ridge);
            if let Some((line, width, depth)) = &t.valley {
                let d = polyline_distance(q, line);
                h -= depth * (1.0 - smoothstep(width * 0.3, width * 1.6, d));
            }
            // The rim beyond the playable square rises into hills (except toward the sea).
            let edge = p.x.abs().max(p.y.abs());
            let rim = smoothstep(spec.play_half + 15.0, half - 10.0, edge);
            let mut rim_height = if rim > 0.0 {
                rim * (14.0 + 10.0 * fbm(&noise.broad, p / 60.0, 3))
            } else {
                0.0
            };
            if let Some(sea) = spec.terrain.sea {
                let s = p.dot(sea.toward) - sea.shore;
                rim_height *= 1.0 - smoothstep(-120.0, -40.0, s);
                // The coast: a beach falling into the sea.
                let beach = smoothstep(-70.0, -10.0, s);
                if beach > 0.0 {
                    let beach_top = 1.6 + 0.6 * fbm(&noise.detail, p / 30.0, 2);
                    h = h * (1.0 - beach) + beach_top * beach;
                }
                let under = smoothstep(-12.0, 40.0, s);
                h = h * (1.0 - under) + (-5.0) * under;
            }
            (h + rim_height, ridge)
        };

        let mut heights = Vec::with_capacity(n * n);
        let mut ridges = Vec::with_capacity(n * n);
        let mut roads = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                let p = origin + Vec2::new(i as f32, j as f32) * cell;
                let (height, ridge) = raw(p);
                heights.push(height);
                ridges.push(ridge);
                roads.push(road_distance(spec, p));
            }
        }

        // Level the pads: each to its local average height.
        let pads = pads(spec);
        for pad in &pads {
            let mut sum = 0.0;
            let mut count = 0.0;
            for k in 0..24 {
                let a = k as f32 / 24.0 * std::f32::consts::TAU;
                for r in [0.0, 0.5, 1.0] {
                    sum += raw(pad.at + Vec2::new(a.cosine(), a.sine()) * pad.radius * r).0;
                    count += 1.0;
                }
            }
            let target = sum / count + pad.raise;
            let reach = pad.radius * 1.6;
            let (i0, i1, j0, j1) = span(origin, cell, n, pad.at, reach);
            for j in j0..j1 {
                for i in i0..i1 {
                    let p = origin + Vec2::new(i as f32, j as f32) * cell;
                    let d = (p - pad.at).length();
                    let w = 1.0 - smoothstep(pad.radius * 0.8, reach, d);
                    let h = &mut heights[j * n + i];
                    *h += (target - *h) * w;
                }
            }
        }

        // Every slope a man can climb: relax the ground of the playable square (and a margin)
        // until no step between neighbouring samples is steeper than about 38 degrees, as
        // thermal erosion would. Hills keep their shape; their flanks become walkable.
        let max_step = cell * 0.78;
        let reach = spec.play_half + 12.0;
        let near: Vec<usize> = (1..n - 1)
            .filter(|&i| (origin.x + i as f32 * cell).abs() <= reach)
            .collect();
        // A row can only move once something in it or beside it has moved since it was last still.
        let mut stirred = vec![true; n];
        for _ in 0..60 {
            let mut moved = 0.0f32;
            for &j in &near {
                if !std::mem::take(&mut stirred[j]) {
                    continue;
                }
                let mut stirs = false;
                for &i in &near {
                    let k = j * n + i;
                    for nk in [k + 1, k - 1, k + n, k - n] {
                        let d = heights[k] - heights[nk];
                        if d > max_step {
                            let shift = (d - max_step) * 0.5;
                            heights[k] -= shift;
                            heights[nk] += shift;
                            moved += shift;
                            stirs = true;
                        }
                    }
                }
                if stirs {
                    // It changed the rows beside it too, and those have neighbours of their own.
                    stirred[j.saturating_sub(2)..(j + 3).min(n)].fill(true);
                }
            }
            if moved < 0.01 {
                break;
            }
        }

        // Roads sink a little into the ground and smooth it.
        let mut terrain = Terrain {
            origin,
            cell,
            n,
            heights,
            ground: vec![Ground::Dirt; n * n],
            has_sea: spec.terrain.sea.is_some(),
            biome: spec.biome,
        };
        let smoothed = terrain.blurred(3);
        for j in 0..n {
            for i in 0..n {
                let k = j * n + i;
                let w = 1.0 - smoothstep(2.0, 6.0, roads[k]);
                terrain.heights[k] += (smoothed[k] - 0.15 - terrain.heights[k]) * w;
            }
        }

        // Ground kinds.
        for j in 0..n {
            for i in 0..n {
                let p = terrain.sample_pos(i, j);
                let k = j * n + i;
                let h = terrain.heights[k];
                let normal = terrain.normal(p.x, p.y);
                let slope = 1.0 - normal.y;
                let (road, ridge) = (roads[k], ridges[k]);
                // Noise only where it can decide something; it stays within about -1..1.
                let patch = || fbm(&noise.patch, p / 24.0, 3);
                let fine = || fbm(&noise.detail, p / 5.0, 2);
                let valley = spec
                    .terrain
                    .valley
                    .as_ref()
                    .map(|(line, w, _)| polyline_distance(p, line) / w)
                    .unwrap_or(f32::MAX);
                let rocky = slope > 0.36
                    || (spec.terrain.rockiness > 0.2
                        && ridge > 0.75
                        && ridge > 0.88 + 0.08 * fine());
                let g = if road < 4.0 && road < 2.4 + fine() * 1.2 {
                    Ground::Dirt
                } else if terrain.has_sea && h < 2.6 {
                    if h < 0.6 { Ground::Beach } else { Ground::Sand }
                } else if rocky {
                    if slope > 0.4 || ridge > 0.88 {
                        Ground::Rock
                    } else {
                        Ground::Scree
                    }
                } else {
                    match spec.biome {
                        Biome::Arid => {
                            if valley < 0.5 {
                                Ground::Scree
                            } else {
                                let patch = patch();
                                if patch > 0.25 {
                                    Ground::Dirt
                                } else if patch < -0.35 {
                                    Ground::Grass
                                } else {
                                    Ground::DryGrass
                                }
                            }
                        }
                        Biome::Coastal => {
                            let patch = patch();
                            if patch > 0.35 {
                                Ground::DryGrass
                            } else if patch < -0.4 {
                                Ground::Field
                            } else {
                                Ground::Grass
                            }
                        }
                        Biome::Green => {
                            if valley < 0.45 {
                                Ground::Grass
                            } else {
                                let patch = patch();
                                if patch > 0.4 {
                                    Ground::Field
                                } else if patch < -0.45 {
                                    Ground::Dirt
                                } else {
                                    Ground::Grass
                                }
                            }
                        }
                        Biome::Desert => {
                            if valley < 0.6 {
                                Ground::Scree
                            } else if patch() > 0.3 {
                                Ground::DryGrass
                            } else {
                                Ground::Sand
                            }
                        }
                    }
                };
                terrain.ground[k] = g;
            }
        }

        // Pads under towns and camps are trodden earth.
        for pad in &pads {
            let (i0, i1, j0, j1) = span(origin, cell, n, pad.at, pad.radius);
            for j in j0..j1 {
                for i in i0..i1 {
                    let p = terrain.sample_pos(i, j);
                    let d = (p - pad.at).length() / pad.radius;
                    let jitter = fbm(&noise.detail, p / 4.0, 2) * 0.3;
                    if d + jitter < 0.75 {
                        let k = j * n + i;
                        if !matches!(terrain.ground[k], Ground::Rock) {
                            terrain.ground[k] = Ground::Dirt;
                        }
                    }
                }
            }
        }
        terrain
    }

    pub fn sample_pos(&self, i: usize, j: usize) -> Vec2 {
        self.origin + Vec2::new(i as f32, j as f32) * self.cell
    }

    fn blurred(&self, radius: usize) -> Vec<f32> {
        let n = self.n;
        let mut tmp = vec![0.0; n * n];
        let mut out = vec![0.0; n * n];
        for j in 0..n {
            for i in 0..n {
                let (lo, hi) = (i.saturating_sub(radius), (i + radius).min(n - 1));
                let s: f32 = (lo..=hi).map(|x| self.heights[j * n + x]).sum();
                tmp[j * n + i] = s / (hi - lo + 1) as f32;
            }
        }
        for j in 0..n {
            for i in 0..n {
                let (lo, hi) = (j.saturating_sub(radius), (j + radius).min(n - 1));
                let s: f32 = (lo..=hi).map(|y| tmp[y * n + i]).sum();
                out[j * n + i] = s / (hi - lo + 1) as f32;
            }
        }
        out
    }

    pub fn at(&self, i: usize, j: usize) -> f32 {
        self.heights[j.min(self.n - 1) * self.n + i.min(self.n - 1)]
    }

    /// The surface height at (x, z), on the same triangles physics walks on.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let fx = ((x - self.origin.x) / self.cell).clamp(0.0, (self.n - 1) as f32 - 1e-4);
        let fz = ((z - self.origin.y) / self.cell).clamp(0.0, (self.n - 1) as f32 - 1e-4);
        let (i, j) = (fx as usize, fz as usize);
        let (u, w) = (fx - i as f32, fz - j as f32);
        let h00 = self.at(i, j);
        let h10 = self.at(i + 1, j);
        let h01 = self.at(i, j + 1);
        let h11 = self.at(i + 1, j + 1);
        // The B–C diagonal, from (+x, -z) to (-x, +z), as physics-engine splits cells.
        if u + w <= 1.0 {
            h00 + (h10 - h00) * u + (h01 - h00) * w
        } else {
            h11 + (h01 - h11) * (1.0 - u) + (h10 - h11) * (1.0 - w)
        }
    }

    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        let e = self.cell;
        let hx = self.height(x + e, z) - self.height(x - e, z);
        let hz = self.height(x, z + e) - self.height(x, z - e);
        Vec3::new(-hx, 2.0 * e, -hz).normalize()
    }

    pub fn ground_at(&self, x: f32, z: f32) -> Ground {
        let i = (((x - self.origin.x) / self.cell).round().max(0.0) as usize).min(self.n - 1);
        let j = (((z - self.origin.y) / self.cell).round().max(0.0) as usize).min(self.n - 1);
        self.ground[j * self.n + i]
    }

    pub fn half_size(&self) -> f32 {
        (self.n - 1) as f32 * self.cell / 2.0
    }

    /// Whether a point is under the sea.
    pub fn underwater(&self, x: f32, z: f32) -> bool {
        self.has_sea && self.height(x, z) < WATER_LEVEL - 0.3
    }
}

fn span(origin: Vec2, cell: f32, n: usize, at: Vec2, reach: f32) -> (usize, usize, usize, usize) {
    let lo = ((at - Vec2::splat(reach) - origin) / cell)
        .floor()
        .max(Vec2::ZERO);
    let hi = ((at + Vec2::splat(reach) - origin) / cell).ceil() + Vec2::ONE;
    (
        lo.x as usize,
        (hi.x as usize).min(n),
        lo.y as usize,
        (hi.y as usize).min(n),
    )
}

/// The discs a map levels: banners, camps and its settlement.
pub fn pads(spec: &MapSpec) -> Vec<Pad> {
    let mut pads = Vec::new();
    match spec.settlement {
        Settlement::Village => pads.push(Pad {
            at: spec.settlement_at,
            radius: 38.0,
            raise: 0.0,
        }),
        Settlement::WalledCity => {
            pads.push(Pad {
                at: spec.settlement_at,
                radius: 85.0,
                raise: 0.0,
            });
        }
        Settlement::RuinedTown => pads.push(Pad {
            at: spec.settlement_at,
            radius: 42.0,
            raise: 0.0,
        }),
        Settlement::Farmsteads => pads.push(Pad {
            at: spec.settlement_at,
            radius: 22.0,
            raise: 0.5,
        }),
        Settlement::Castle => pads.push(Pad {
            at: spec.settlement_at,
            radius: 34.0,
            raise: 1.0,
        }),
    }
    for point in &spec.points {
        if (point.at - spec.settlement_at).length() > 30.0 {
            pads.push(Pad {
                at: point.at,
                radius: 13.0,
                raise: 0.0,
            });
        }
    }
    for base in spec.bases {
        pads.push(Pad {
            at: base,
            radius: 26.0,
            raise: 0.0,
        });
    }
    pads
}
