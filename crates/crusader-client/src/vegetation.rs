//! Trees, bushes and rocks from asset-tooling's kits: Tabor and young oaks and dead oaks
//! (greyhaven-trees), juniper and hawthorn (woodland-bushes), limestone outcrops, blocks and
//! scree (limestone-rocks), read through render-engine's kit reader with their levels of
//! detail, the leaves under render-engine's foliage treatment (alpha to coverage, translucency,
//! wind). The battlefield's props of those kinds are drawn with them, each at the level its
//! distance selects; the procedural models stand in when the kits are not fetched.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::{Mat4, Quat, Vec3};
use render_engine::world::{Appearance, Instance, ShadowCasting, World};
use render_engine_kits::lod::{LodPolicy, LodView, Tier};
use render_engine_kits::presets::{Plant, foliage};
use render_engine_kits::{Dir, Kit, Loader, LodModel};

use crusader_sim::layout::{Prop, PropKind};
use crusader_sim::maps::Biome;

pub struct Species {
    lod: LodModel,
}

pub struct Vegetation {
    species: HashMap<&'static str, Species>,
    view: LodView,
}

const TREES: &[&str] = &[
    "greyhaven-trees.kit.oak",
    "greyhaven-trees.kit.oak-2",
    "greyhaven-trees.kit.oak-3",
    "greyhaven-trees.kit.oak-young",
    "greyhaven-trees.kit.oak-young-2",
    "greyhaven-trees.kit.oak-young-3",
    "greyhaven-trees.kit.dead-oak",
    "greyhaven-trees.kit.dead-oak-2",
];
const BUSHES: &[&str] = &[
    "woodland-bushes.kit.juniper-1",
    "woodland-bushes.kit.juniper-2",
    "woodland-bushes.kit.hawthorn-1",
    "woodland-bushes.kit.hawthorn-2",
];
const ROCKS: &[&str] = &[
    "limestone-rocks.kit.block-1",
    "limestone-rocks.kit.block-2",
    "limestone-rocks.kit.block-3",
    "limestone-rocks.kit.outcrop-1",
    "limestone-rocks.kit.outcrop-2",
    "limestone-rocks.kit.scree-1",
];

/// Where `scripts/fetch-kits.sh` puts the kits: `kits` in `CRUSADER_ASSETS`, or in the crate's
/// assets.
pub fn kits_dir() -> PathBuf {
    std::env::var_os("CRUSADER_ASSETS")
        .map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"),
            PathBuf::from,
        )
        .join("kits")
}

impl Vegetation {
    pub fn load(world: &mut World) -> Option<Self> {
        let root = kits_dir();
        let mut loader = Loader::new(render_engine_kits::texture::Encoding::Rgba8);
        let mut species = HashMap::new();
        for (kit_name, keys) in [
            ("greyhaven-trees", TREES),
            ("woodland-bushes", BUSHES),
            ("limestone-rocks", ROCKS),
        ] {
            let kit = match Kit::open(Dir(root.join(kit_name))) {
                Ok(k) => k,
                Err(e) => {
                    eprintln!(
                        "crusader: {kit_name} kit unavailable ({e:?}); run scripts/fetch-kits.sh. Drawing procedural plants."
                    );
                    return None;
                }
            };
            for &key in keys {
                let lod = match loader.lods(world, &kit, key, false) {
                    Ok(l) => l,
                    Err(e) => {
                        eprintln!("crusader: {key}: {e:?}");
                        continue;
                    }
                };
                if lod.levels.is_empty() {
                    continue;
                }
                if kit_name != "limestone-rocks" {
                    let full = &lod.levels[0];
                    for level in &lod.levels {
                        let plant = Plant::of(full, level).with_crown(&kit, key, full);
                        for part in &level.parts {
                            world.set_material(
                                part.material,
                                &foliage(&part.standard, &plant, None),
                            );
                        }
                    }
                }
                species.insert(key, Species { lod });
            }
        }
        Some(Self {
            species,
            view: LodView::reference(&LodPolicy::default(), Tier::High),
        })
    }

    /// Which kit piece draws `prop`, if any.
    fn pick(&self, prop: &Prop, biome: Biome) -> Option<(&Species, f32)> {
        let h = ((prop.pos.x * 12.9898 + prop.pos.z * 78.233).sin() * 43758.545)
            .fract()
            .abs();
        let choose = |keys: &[&'static str]| keys[(h * keys.len() as f32) as usize % keys.len()];
        let (key, scale) = match prop.kind {
            PropKind::Oak => (choose(&TREES[0..3]), 0.75),
            PropKind::Olive => (choose(&TREES[3..6]), 0.55),
            PropKind::Acacia => match biome {
                Biome::Arid | Biome::Desert => (choose(&TREES[6..8]), 0.6),
                _ => (choose(&TREES[3..6]), 0.6),
            },
            PropKind::Scrub => (choose(BUSHES), 0.8),
            PropKind::Rock => (choose(&ROCKS[0..3]), 0.9),
            PropKind::Boulder => (choose(&ROCKS[3..6]), 1.1),
            _ => return None,
        };
        self.species.get(key).map(|s| (s, scale))
    }

    /// Whether the kits draw props of `kind` (the scenery leaves them out).
    pub fn draws(&self, kind: PropKind) -> bool {
        matches!(
            kind,
            PropKind::Oak
                | PropKind::Olive
                | PropKind::Acacia
                | PropKind::Scrub
                | PropKind::Rock
                | PropKind::Boulder
        )
    }

    pub fn draw(
        &self,
        props: &[Prop],
        biome: Biome,
        eye: Vec3,
        view_dir: Vec3,
        out: &mut Vec<Instance>,
    ) {
        for prop in props {
            if !self.draws(prop.kind) {
                continue;
            }
            let d = prop.pos - eye;
            let dist = d.length();
            if dist > 30.0 && d.dot(view_dir) < -0.3 * dist {
                continue;
            }
            let Some((species, scale)) = self.pick(prop, biome) else {
                continue;
            };
            let scale = scale * prop.scale;
            let lod = &species.lod;
            let level = match &lod.chain {
                Some(chain) => match chain.select(dist / scale, self.view) {
                    Some(l) => l.min(lod.mesh_levels() - 1),
                    None => continue,
                },
                None => 0,
            };
            if dist > 420.0 {
                continue;
            }
            let m = Mat4::from_scale_rotation_translation(
                Vec3::splat(scale),
                Quat::from_rotation_y(prop.yaw),
                prop.pos - Vec3::Y * 0.05 * scale,
            );
            for (k, part) in lod.levels[level].parts.iter().enumerate() {
                let shadow = if dist > 160.0 {
                    ShadowCasting::NONE
                } else {
                    lod.shadow(level, k, 2)
                };
                out.push(Instance {
                    mesh: part.mesh,
                    material: part.material,
                    world_from_local: m,
                    skin: None,
                    shadow,
                    appearance: Appearance::DEFAULT,
                    previous_world_from_local: None,
                });
            }
        }
    }
}
