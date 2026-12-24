//! Who stands near a place.

use glam::{Vec2, Vec3};

use crate::army::{Army, Role};

/// A living soldier as the grid holds it. Nobody moves between two rebuilds, so `pos` is where
/// the soldier still stands; whether it still lives is the army's to say.
#[derive(Clone, Copy, Debug)]
pub struct Neighbour {
    pub role: Role,
    pub pos: Vec3,
}

impl Neighbour {
    pub fn id(&self) -> usize {
        self.role.id as usize
    }
}

/// Uniform grid of soldiers for neighbourhood queries. Each cell holds them by ascending id.
pub struct Grid {
    origin: Vec2,
    cell: f32,
    n: usize,
    cells: Vec<Vec<Neighbour>>,
    occupied: Vec<usize>,
}

impl Grid {
    pub(super) fn new(half: f32) -> Self {
        let cell = 6.0;
        let n = (half * 2.0 / cell) as usize + 3;
        Self {
            origin: Vec2::splat(-half - cell),
            cell,
            n,
            cells: vec![Vec::new(); n * n],
            occupied: Vec::new(),
        }
    }

    fn key(&self, p: Vec3) -> (usize, usize) {
        let f = (Vec2::new(p.x, p.z) - self.origin) / self.cell;
        (
            (f.x.max(0.0) as usize).min(self.n - 1),
            (f.y.max(0.0) as usize).min(self.n - 1),
        )
    }

    pub(super) fn rebuild(&mut self, soldiers: &Army) {
        for index in self.occupied.drain(..) {
            self.cells[index].clear();
        }
        for s in soldiers.stands() {
            if s.vitals.alive {
                let pos = s.motion.pos;
                let (x, z) = self.key(pos);
                let index = z * self.n + x;
                if self.cells[index].is_empty() {
                    self.occupied.push(index);
                }
                self.cells[index].push(Neighbour { role: *s.role, pos });
            }
        }
    }

    /// Calls `f` with every soldier in the cells overlapping the disc.
    pub fn near(&self, p: Vec3, r: f32, mut f: impl FnMut(&Neighbour)) {
        let (x0, z0) = self.key(p - Vec3::new(r, 0.0, r));
        let (x1, z1) = self.key(p + Vec3::new(r, 0.0, r));
        for z in z0..=z1 {
            for x in x0..=x1 {
                for neighbour in &self.cells[z * self.n + x] {
                    f(neighbour);
                }
            }
        }
    }
}
