//! Navigation: a walkability grid over the playable square and one flow field per
//! destination (every banner and both camps), so hundreds of soldiers find their way through
//! gates, breaches and streets with one lookup each.

use glam::Vec2;

use crate::layout::Layout;
use crate::maths::Exact;
use crate::terrain::Terrain;

pub const NAV_CELL: f32 = 2.0;
/// Buckets of the distance search: more than any step costs or seed is away.
const RING: usize = 32;

pub struct Nav {
    pub origin: Vec2,
    pub n: usize,
    pub walkable: Vec<bool>,
    /// One distance field per destination, in decimetres (u32::MAX unreachable).
    fields: Vec<Vec<u32>>,
}

const NEIGHBOURS: [(i32, i32, u32); 8] = [
    (1, 0, 10),
    (-1, 0, 10),
    (0, 1, 10),
    (0, -1, 10),
    (1, 1, 14),
    (1, -1, 14),
    (-1, 1, 14),
    (-1, -1, 14),
];

impl Nav {
    pub fn new(terrain: &Terrain, layout: &Layout, play_half: f32, destinations: &[Vec2]) -> Self {
        let half = play_half + 6.0;
        let n = (half * 2.0 / NAV_CELL) as usize + 1;
        let origin = Vec2::splat(-half);
        let cell = |i: usize, j: usize| origin + Vec2::new(i as f32, j as f32) * NAV_CELL;
        let mut walkable = vec![true; n * n];
        for j in 0..n {
            for i in 0..n {
                let p = cell(i, j);
                walkable[j * n + i] =
                    terrain.normal(p.x, p.y).y > 0.66 && !terrain.underwater(p.x, p.y);
            }
        }
        // What stands on the ground blocks the cells it covers: only those within its reach are
        // looked at, not the whole map for every wall.
        let mut block = |at: Vec2, reach: f32, covers: &dyn Fn(Vec2) -> bool| {
            // Off the map a cast from `f32` stops at 0, which leaves nothing to visit.
            let first = (at - reach - origin) / NAV_CELL;
            let end = ((at + reach - origin) / NAV_CELL).ceil() + 1.0;
            for j in first.y as usize..(end.y as usize).min(n) {
                for i in first.x as usize..(end.x as usize).min(n) {
                    #[cfg(test)]
                    tests::COVER_TESTS.set(tests::COVER_TESTS.get() + 1);
                    if walkable[j * n + i] && covers(cell(i, j)) {
                        walkable[j * n + i] = false;
                    }
                }
            }
        };
        for b in layout.blocks.iter().filter(|b| b.solid && b.half.y > 0.5) {
            let at = Vec2::new(b.center.x, b.center.z);
            let reach = Vec2::new(b.half.x, b.half.z).length() + 1.0;
            block(at, reach, &|p| b.contains_xz(p, 0.45));
        }
        for prop in &layout.props {
            if let Some(r) = prop.collision_radius().filter(|r| *r > 0.9) {
                let at = Vec2::new(prop.pos.x, prop.pos.z);
                block(at, r + 1.0, &|p| (at - p).length() < r + 0.4);
            }
        }
        let mut nav = Self {
            origin,
            n,
            walkable,
            fields: Vec::new(),
        };
        for &d in destinations {
            let field = nav.distances(d);
            nav.fields.push(field);
        }
        nav
    }

    pub fn cell_of(&self, p: Vec2) -> Option<(usize, usize)> {
        let f = (p - self.origin) / NAV_CELL;
        let (i, j) = (f.x.round(), f.y.round());
        if i < 0.0 || j < 0.0 || i >= self.n as f32 || j >= self.n as f32 {
            return None;
        }
        Some((i as usize, j as usize))
    }

    pub fn is_walkable(&self, p: Vec2) -> bool {
        self.cell_of(p)
            .is_some_and(|(i, j)| self.walkable[j * self.n + i])
    }

    /// Every cell's distance to `target`: Dijkstra over a ring of buckets, one a decimetre
    /// (Dial 1969). A step costs 10 or 14 and the seeds lie within 20, so whatever waits is within
    /// [`RING`] of the distance being settled, and shortest distances are the same in any order.
    fn distances(&self, target: Vec2) -> Vec<u32> {
        let n = self.n;
        let mut dist = vec![u32::MAX; n * n];
        let mut ring: [Vec<u32>; RING] = std::array::from_fn(|_| Vec::new());
        let mut waiting = 0usize;
        // Seed the walkable cells near the destination.
        if let Some((ti, tj)) = self.cell_of(target) {
            for dj in -2i32..=2 {
                for di in -2i32..=2 {
                    let (i, j) = (ti as i32 + di, tj as i32 + dj);
                    if i < 0 || j < 0 || i >= n as i32 || j >= n as i32 {
                        continue;
                    }
                    let k = j as usize * n + i as usize;
                    if self.walkable[k] {
                        let d = ((di * di + dj * dj) as f32).sqrt() as u32 * 10;
                        dist[k] = d;
                        ring[d as usize % RING].push(k as u32);
                        waiting += 1;
                    }
                }
            }
        }
        let mut d = 0u32;
        while waiting > 0 {
            let Some(k) = ring[d as usize % RING].pop() else {
                d += 1;
                continue;
            };
            waiting -= 1;
            let k = k as usize;
            // Reached by a shorter way since.
            if d > dist[k] {
                continue;
            }
            let (i, j) = ((k % n) as i32, (k / n) as i32);
            for (di, dj, cost) in NEIGHBOURS {
                let (ni, nj) = (i + di, j + dj);
                if ni < 0 || nj < 0 || ni >= n as i32 || nj >= n as i32 {
                    continue;
                }
                let nk = nj as usize * n + ni as usize;
                if !self.walkable[nk] {
                    continue;
                }
                // No cutting corners past blocked cells.
                if di != 0 && dj != 0 {
                    let a = j as usize * n + ni as usize;
                    let b = nj as usize * n + i as usize;
                    if !self.walkable[a] || !self.walkable[b] {
                        continue;
                    }
                }
                let nd = d + cost;
                if nd < dist[nk] {
                    dist[nk] = nd;
                    ring[nd as usize % RING].push(nk as u32);
                    waiting += 1;
                }
            }
        }
        dist
    }

    /// Remaining path length to destination `field` in metres (approximate).
    pub fn distance(&self, field: usize, p: Vec2) -> Option<f32> {
        let (i, j) = self.cell_of(p)?;
        let d = self.fields[field][j * self.n + i];
        (d != u32::MAX).then_some(d as f32 / 10.0 * NAV_CELL)
    }

    /// The direction to walk from `p` toward destination `field`, or `None` when there is no
    /// path (or `p` is already there).
    pub fn direction(&self, field: usize, p: Vec2) -> Option<Vec2> {
        let dist = &self.fields[field];
        let n = self.n;
        let (ci, cj) = self.cell_of(p)?;
        let here = dist[cj * n + ci];
        // Smooth the descent: weight every lower neighbour by how much lower it is, sampled
        // around the exact position so neighbouring soldiers do not walk in single file.
        let mut best: Option<(u32, Vec2)> = None;
        let mut sum = Vec2::ZERO;
        for (di, dj, _) in NEIGHBOURS {
            let (ni, nj) = (ci as i32 + di, cj as i32 + dj);
            if ni < 0 || nj < 0 || ni >= n as i32 || nj >= n as i32 {
                continue;
            }
            let d = dist[nj as usize * n + ni as usize];
            if d == u32::MAX {
                continue;
            }
            let cell = self.origin + Vec2::new(ni as f32, nj as f32) * NAV_CELL;
            let to = (cell - p).normalize_or_zero();
            if here != u32::MAX && d < here {
                sum += to * (here - d) as f32;
            }
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, to));
            }
        }
        if here == u32::MAX {
            // Standing somewhere unwalkable: step toward the best reachable neighbour.
            return best.map(|(_, to)| to);
        }
        if here < 30 {
            return None;
        }
        let dir = sum.normalize_or_zero();
        if dir == Vec2::ZERO {
            best.map(|(_, to)| to)
        } else {
            Some(dir)
        }
    }

    /// The nearest walkable point to `p` (spiralling outward), for spawns.
    pub fn nearest_walkable(&self, p: Vec2) -> Vec2 {
        if self.is_walkable(p) {
            return p;
        }
        for r in 1..30 {
            for k in 0..(8 * r) {
                let a = k as f32 / (8 * r) as f32 * std::f32::consts::TAU;
                let q = p + Vec2::new(a.cosine(), a.sine()) * (r as f32 * NAV_CELL * 0.5);
                if self.is_walkable(q) {
                    return q;
                }
            }
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::maps::{self, MapId};

    thread_local! { pub(super) static COVER_TESTS: Cell<usize> = const { Cell::new(0) }; }

    /// What [`Nav::new`] computes, the plain way: every cell against everything on the map, and
    /// a heap.
    fn reference(terrain: &Terrain, layout: &Layout, play_half: f32, destinations: &[Vec2]) -> Nav {
        let half = play_half + 6.0;
        let n = (half * 2.0 / NAV_CELL) as usize + 1;
        let origin = Vec2::splat(-half);
        let mut walkable = vec![true; n * n];
        for j in 0..n {
            for i in 0..n {
                let p = origin + Vec2::new(i as f32, j as f32) * NAV_CELL;
                let normal = terrain.normal(p.x, p.y);
                let mut ok = normal.y > 0.66 && !terrain.underwater(p.x, p.y);
                if ok {
                    ok = !layout
                        .blocks
                        .iter()
                        .any(|b| b.solid && b.half.y > 0.5 && b.contains_xz(p, 0.45));
                }
                if ok {
                    ok = !layout.props.iter().any(|pr| {
                        pr.collision_radius().is_some_and(|r| {
                            r > 0.9 && (Vec2::new(pr.pos.x, pr.pos.z) - p).length() < r + 0.4
                        })
                    });
                }
                walkable[j * n + i] = ok;
            }
        }
        let mut nav = Nav {
            origin,
            n,
            walkable,
            fields: Vec::new(),
        };
        nav.fields = destinations.iter().map(|&d| dijkstra(&nav, d)).collect();
        nav
    }

    fn dijkstra(nav: &Nav, target: Vec2) -> Vec<u32> {
        let n = nav.n;
        let mut dist = vec![u32::MAX; n * n];
        let mut heap = BinaryHeap::new();
        // Seed the walkable cells near the destination.
        if let Some((ti, tj)) = nav.cell_of(target) {
            for dj in -2i32..=2 {
                for di in -2i32..=2 {
                    let (i, j) = (ti as i32 + di, tj as i32 + dj);
                    if i < 0 || j < 0 || i >= n as i32 || j >= n as i32 {
                        continue;
                    }
                    let k = j as usize * n + i as usize;
                    if nav.walkable[k] {
                        let d = ((di * di + dj * dj) as f32).sqrt() as u32 * 10;
                        dist[k] = d;
                        heap.push(Reverse((d, k)));
                    }
                }
            }
        }
        while let Some(Reverse((d, k))) = heap.pop() {
            if d > dist[k] {
                continue;
            }
            let (i, j) = ((k % n) as i32, (k / n) as i32);
            for (di, dj, cost) in NEIGHBOURS {
                let (ni, nj) = (i + di, j + dj);
                if ni < 0 || nj < 0 || ni >= n as i32 || nj >= n as i32 {
                    continue;
                }
                let nk = nj as usize * n + ni as usize;
                if !nav.walkable[nk] {
                    continue;
                }
                // No cutting corners past blocked cells.
                if di != 0 && dj != 0 {
                    let a = j as usize * n + ni as usize;
                    let b = nj as usize * n + i as usize;
                    if !nav.walkable[a] || !nav.walkable[b] {
                        continue;
                    }
                }
                let nd = d + cost;
                if nd < dist[nk] {
                    dist[nk] = nd;
                    heap.push(Reverse((nd, nk)));
                }
            }
        }
        dist
    }

    fn ground(map: MapId) -> (Terrain, Layout, f32, Vec<Vec2>) {
        let spec = maps::spec(map);
        let terrain = Terrain::generate(&spec);
        let layout = crate::layout::build(&spec, &terrain);
        let mut destinations: Vec<Vec2> = spec.points.iter().map(|p| p.at).collect();
        destinations.extend(spec.bases);
        (terrain, layout, spec.play_half, destinations)
    }

    /// Client and server walk the same paths, so every cell of every map is as the plain
    /// computation has it.
    #[test]
    fn every_map_is_as_the_plain_computation_has_it() {
        for map in MapId::ALL {
            let (terrain, layout, half, mut destinations) = ground(map);
            // Off the map, on its edge and in its corner too.
            destinations.extend([
                Vec2::splat(1e4),
                Vec2::new(half, 0.0),
                Vec2::splat(-half - 6.0),
            ]);
            let plain = reference(&terrain, &layout, half, &destinations);
            let nav = Nav::new(&terrain, &layout, half, &destinations);
            assert!(plain.walkable.contains(&false), "{map:?}");
            assert_eq!(nav.walkable, plain.walkable, "{map:?}");
            assert!(nav.fields == plain.fields, "{map:?}");
        }
    }

    /// A wall costs the cells around it, not the map's.
    #[test]
    fn obstacles_look_at_the_cells_they_reach() {
        for map in MapId::ALL {
            let (terrain, layout, half, _) = ground(map);
            COVER_TESTS.set(0);
            let nav = Nav::new(&terrain, &layout, half, &[]);
            let obstacles = layout.blocks.len() + layout.props.len();
            let (tests, all) = (COVER_TESTS.get(), nav.n * nav.n * obstacles);
            assert!(tests > 0 && tests * 50 < all, "{map:?}: {tests} of {all}");
        }
    }

    /// `cargo test --release -p crusader-sim time_navigation -- --ignored --nocapture`
    #[test]
    #[ignore = "release benchmark"]
    fn time_navigation() {
        for map in MapId::ALL {
            let (terrain, layout, half, destinations) = ground(map);
            let best = |build: &dyn Fn() -> Nav| -> Duration {
                (0..15)
                    .map(|_| {
                        let start = Instant::now();
                        std::hint::black_box(build());
                        start.elapsed()
                    })
                    .min()
                    .unwrap()
            };
            println!(
                "{map:?}: plain {:.2?}, now {:.2?}",
                best(&|| reference(&terrain, &layout, half, &destinations)),
                best(&|| Nav::new(&terrain, &layout, half, &destinations)),
            );
        }
    }
}
