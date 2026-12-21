//! Navigation: a walkability grid over the playable square and one flow field per
//! destination (every banner and both camps), so hundreds of soldiers find their way through
//! gates, breaches and streets with one lookup each.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::Vec2;

use crate::layout::Layout;
use crate::terrain::Terrain;

pub const NAV_CELL: f32 = 2.0;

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
        let mut nav = Self {
            origin,
            n,
            walkable,
            fields: Vec::new(),
        };
        for &d in destinations {
            let field = nav.dijkstra(d);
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

    fn dijkstra(&self, target: Vec2) -> Vec<u32> {
        let n = self.n;
        let mut dist = vec![u32::MAX; n * n];
        let mut heap = BinaryHeap::new();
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
                    heap.push(Reverse((nd, nk)));
                }
            }
        }
        dist
    }

    /// Remaining path length to destination `field` in metres (approximate).
    pub fn distance(&self, field: usize, p: Vec2) -> Option<f32> {
        let (i, j) = self.cell_of(p)?;
        let d = self.fields[field][j * self.n + i];
        (d != u32::MAX).then(|| d as f32 / 10.0 * NAV_CELL)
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
                let q = p + Vec2::new(a.cos(), a.sin()) * (r as f32 * NAV_CELL * 0.5);
                if self.is_walkable(q) {
                    return q;
                }
            }
        }
        p
    }
}
