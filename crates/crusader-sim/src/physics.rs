//! The battle's physics world over physics-engine's `approximate::World`: the terrain as a
//! heightfield, walls, houses and trunks as static boxes, and every living soldier as an
//! upright capsule character moved in one `move_characters_parallel` batch per tick.
//!
//! The engine never integrates gravity here (its gravity is zero): the simulation owns each
//! soldier's vertical speed and asks the engine to resolve the motion against the world and
//! the other soldiers, as the owner's shooter does.

use std::collections::HashMap;

use glam::{Quat, Vec3};
use physics_engine::BodyId;
use physics_engine::CollisionLayers3d;
use physics_engine::approximate::{
    Autostep, Body, CharacterMove, CharacterMoveResult, CharacterSettings, Config, HeightfieldDesc,
    Material, Quaternion, QueryFilter, QueryPose, RayCast, Shape, Vector, World,
};

use crate::layout::Layout;
use crate::march::Step;
use crate::terrain::Terrain;

/// Static scenery: terrain, walls and trunks.
const SCENERY: u32 = 1;
/// Soldiers' capsules.
const SOLDIERS: u32 = 2;

pub const SOLDIER_RADIUS: f32 = 0.32;
/// A rider's, with his horse.
pub const RIDER_RADIUS: f32 = 0.62;
pub const SOLDIER_HEIGHT: f32 = 1.8;

/// The most threads that move soldiers in this process, whatever number of battles it fights.
#[cfg(not(target_arch = "wasm32"))]
pub const MOVERS: usize = 4;

/// Runs one movement batch on the movers, which all battles of the process share: they take
/// turns there instead of each filling the machine with threads of its own. Called from a rayon
/// pool, it stays in that one. The outcome is the same on any number of threads.
#[cfg(not(target_arch = "wasm32"))]
fn on_movers<R: Send>(batch: impl FnOnce() -> R + Send) -> R {
    static SHARED: std::sync::LazyLock<rayon::ThreadPool> = std::sync::LazyLock::new(|| {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        rayon::ThreadPoolBuilder::new()
            .num_threads(cores.min(MOVERS))
            .thread_name(|k| format!("movers-{k}"))
            .build()
            .expect("threads to move soldiers on")
    });
    if rayon::current_thread_index().is_some() {
        batch()
    } else {
        SHARED.install(batch)
    }
}

/// The browser gives the simulation one thread.
#[cfg(target_arch = "wasm32")]
fn on_movers<R>(batch: impl FnOnce() -> R) -> R {
    batch()
}

fn vector(v: Vec3) -> Vector {
    Vector(v.x, v.y, v.z)
}

fn vec3(v: Vector) -> Vec3 {
    Vec3::new(v.0, v.1, v.2)
}

#[derive(Clone, Copy, Debug)]
pub struct MoveOutcome {
    /// The capsule's new feet position.
    pub feet: Vec3,
    pub grounded: bool,
    /// The actual horizontal displacement, for blocked detection.
    pub moved: Vec3,
    /// What of it he went himself or was pushed: his speed. Being put out of something he stood
    /// in is no speed.
    pub walked: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct WorldHit {
    pub point: Vec3,
    pub normal: Vec3,
    pub fraction: f32,
}

pub struct Physics {
    world: World,
    settings: CharacterSettings,
    /// Soldier id to its capsule body.
    soldiers: HashMap<u32, BodyId>,
    radii: HashMap<u32, f32>,
    batch: Vec<CharacterMove>,
    order: Vec<usize>,
    results: Vec<CharacterMoveResult>,
}

impl Physics {
    pub fn new(terrain: &Terrain, layout: &Layout) -> Self {
        let mut world = World::new(Config {
            gravity: Vector::ZERO,
            ..Config::default()
        })
        .expect("the battle's physics configuration is valid");
        let settings = CharacterSettings {
            max_slope: 50f32.to_radians(),
            snap_to_ground: Some(0.45),
            max_push: Some(0.04),
            ..world.character_settings()
        };
        let scenery = CollisionLayers3d::new(SCENERY, SCENERY | SOLDIERS);
        let half = terrain.half_size();
        let ground = world
            .add_heightfield(
                HeightfieldDesc {
                    origin: Vector(terrain.origin.x, 0.0, terrain.origin.y),
                    cell_size: (terrain.cell, terrain.cell),
                    columns: terrain.n,
                    rows: terrain.n,
                    heights: terrain.heights.clone(),
                    removed_cells: None,
                    material: Material::default(),
                },
                Some(1),
            )
            .expect("terrain heightfield is valid");
        let _ = (ground, half);
        let mut key = 10u64;
        for block in layout.blocks.iter().filter(|b| b.solid) {
            let mut body = Body::keyed(
                key,
                Shape::Box(vector(block.half)),
                vector(block.center),
                0.0,
            );
            let q = Quat::from_rotation_y(block.yaw);
            body.orientation = Quaternion(q.x, q.y, q.z, q.w);
            body.layers = scenery;
            world.add_body(body).expect("static block is valid");
            key += 1;
        }
        for prop in &layout.props {
            if let Some(r) = prop.collision_radius() {
                let tall = match prop.kind {
                    crate::layout::PropKind::Boulder | crate::layout::PropKind::Rock => r * 0.8,
                    _ => 2.0,
                };
                let mut body = Body::keyed(
                    key,
                    Shape::Box(Vector(r * 0.8, tall, r * 0.8)),
                    vector(prop.pos + Vec3::Y * (tall * 0.6)),
                    0.0,
                );
                let q = Quat::from_rotation_y(prop.yaw);
                body.orientation = Quaternion(q.x, q.y, q.z, q.w);
                body.layers = scenery;
                world.add_body(body).expect("prop collider is valid");
                key += 1;
            }
        }
        Self {
            world,
            settings,
            soldiers: HashMap::new(),
            radii: HashMap::new(),
            batch: Vec::new(),
            order: Vec::new(),
            results: Vec::new(),
        }
    }

    fn capsule(radius: f32) -> Shape {
        Shape::Capsule {
            half_segment: SOLDIER_HEIGHT / 2.0 - radius,
            radius,
        }
    }

    /// A rider's capsule is wider (the horse); the height stays a man's, so feet sit alike.
    pub fn set_soldier_radius(&mut self, id: u32, radius: f32) {
        self.radii.insert(id, radius);
    }

    /// Adds soldier `id`'s capsule standing with its feet at `feet`.
    pub fn add_soldier(&mut self, id: u32, feet: Vec3) {
        self.remove_soldier(id);
        let mut body = Body::keyed(
            1_000_000 + id as u64,
            Self::capsule(self.radii.get(&id).copied().unwrap_or(SOLDIER_RADIUS)),
            vector(feet + Vec3::Y * (SOLDIER_HEIGHT / 2.0 + self.settings.offset)),
            1.0,
        );
        body.external = true;
        body.layers = CollisionLayers3d::new(SOLDIERS, SCENERY | SOLDIERS);
        let handle = self.world.add_body(body).expect("soldier capsule is valid");
        self.world
            .add_character(handle, self.settings)
            .expect("soldier character is valid");
        self.soldiers.insert(id, handle);
    }

    /// Whether a soldier of `radius` can stand with his feet at `feet`: not in the ground, a wall,
    /// a trunk or anybody else.
    pub fn is_free(&self, feet: Vec3, radius: f32) -> bool {
        let pose = QueryPose {
            // The gap the engine keeps around a character is not anybody else's either.
            shape: Self::capsule(radius + self.settings.offset),
            position: vector(feet + Vec3::Y * (SOLDIER_HEIGHT / 2.0 + self.settings.offset)),
            orientation: Quaternion(0.0, 0.0, 0.0, 1.0),
        };
        let mut hits = Vec::new();
        let asked = self
            .world
            .overlap_shape(pose, QueryFilter::default(), &mut hits);
        asked.is_ok() && hits.is_empty()
    }

    pub fn remove_soldier(&mut self, id: u32) {
        if let Some(handle) = self.soldiers.remove(&id) {
            self.world.remove_body(handle);
        }
    }

    pub fn has_soldier(&self, id: u32) -> bool {
        self.soldiers.contains_key(&id)
    }

    /// Where soldier `id`'s capsule has its feet.
    pub fn feet(&self, id: u32) -> Option<Vec3> {
        let body = self.world.body(*self.soldiers.get(&id)?)?;
        Some(vec3(body.position) - Vec3::Y * (SOLDIER_HEIGHT / 2.0 + self.settings.offset))
    }

    /// Moves every listed soldier by its desired displacement in one batch; returns the
    /// outcomes in the same order.
    pub fn move_soldiers(&mut self, moves: &[Step], out: &mut Vec<MoveOutcome>) {
        self.batch.clear();
        self.order.clear();
        out.clear();
        out.resize(
            moves.len(),
            MoveOutcome {
                feet: Vec3::ZERO,
                grounded: false,
                moved: Vec3::ZERO,
                walked: Vec3::ZERO,
            },
        );
        for (slot, step) in moves.iter().enumerate() {
            if let Some(&body) = self.soldiers.get(&step.id) {
                self.batch.push(CharacterMove {
                    body,
                    desired: vector(step.desired),
                    exclude: None,
                    autostep: step.grounded.then_some(Autostep {
                        max_height: 0.45,
                        min_width: 0.2,
                    }),
                });
                self.order.push(slot);
            }
        }
        let mut results = std::mem::take(&mut self.results);
        let (world, batch) = (&mut self.world, &self.batch);
        if on_movers(|| world.move_characters_parallel(batch, &mut results)).is_err() {
            results.clear();
        }
        for (k, result) in results.iter().enumerate() {
            let slot = self.order[k];
            let body = self.world.body(result.body);
            let center = body.map(|b| vec3(b.position)).unwrap_or(Vec3::ZERO);
            let walked = vec3(result.translation) + vec3(result.pushed);
            out[slot] = MoveOutcome {
                feet: center - Vec3::Y * (SOLDIER_HEIGHT / 2.0 + self.settings.offset),
                grounded: result.grounded,
                moved: walked + vec3(result.depenetration),
                walked,
            };
        }
        self.results = results;
    }

    /// Places a soldier's capsule at `feet` without sliding (respawn, teleport).
    pub fn place_soldier(&mut self, id: u32, feet: Vec3) {
        self.add_soldier(id, feet);
    }

    /// The first scenery hit along the segment from `from` by `along`.
    pub fn ray(&self, from: Vec3, along: Vec3) -> Option<WorldHit> {
        if along.length_squared() < 1e-10 {
            return None;
        }
        let filter = QueryFilter {
            layers: CollisionLayers3d::new(SOLDIERS, SCENERY),
            ..QueryFilter::default()
        };
        let hit = self
            .world
            .cast_ray_first(RayCast::new(vector(from), vector(along)), filter)
            .ok()??;
        Some(WorldHit {
            point: vec3(hit.point),
            normal: vec3(hit.normal),
            fraction: hit.fraction,
        })
    }

    /// Whether the line between two points is free of scenery.
    pub fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool {
        self.ray(a, b - a).is_none()
    }
}
