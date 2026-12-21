//! The materials every battle draws with: the layered terrain, masonry, canvas, wood, foliage,
//! and the arms, armour and cloth of the soldiers.

use glam::Vec3;
use render_engine::layered::{
    Cover, LayerChannel, LayerLibrary, LayeredSurface, Overlay, SurfaceLayer,
};
use render_engine::material::{
    HexTiling, Mapping, Sampling, StandardMaterial, Stochastic, WaterMaterial,
};
use render_engine::world::{MaterialId, World};

use crate::textures::Library;

pub struct Materials {
    pub terrain: MaterialId,
    pub ashlar: MaterialId,
    pub basalt: MaterialId,
    pub plaster: MaterialId,
    pub mudbrick: MaterialId,
    pub rubble: MaterialId,
    /// Lead sheeting over a great dome.
    pub lead: MaterialId,
    pub wood: MaterialId,
    pub canvas: MaterialId,
    pub rock: MaterialId,
    pub foliage: MaterialId,
    pub bark: MaterialId,
    pub hay: MaterialId,
    /// Vertex-coloured plain surfaces (props).
    pub mail: MaterialId,
    pub plate: MaterialId,
    pub cloth: MaterialId,
    pub skin: MaterialId,
    pub leather: MaterialId,
    pub steel: MaterialId,
    pub brass: MaterialId,
    pub shaft: MaterialId,
    pub fire: MaterialId,
    pub water: MaterialId,
    pub dark: MaterialId,
    pub blood: MaterialId,
    /// Palm fronds and other thin leaves seen from both sides.
    pub frond: MaterialId,
    /// Painted shields and banners.
    pub arms: crate::heraldry::Arms,
}

fn triplanar(tile: f32) -> Option<Sampling> {
    Some(Sampling {
        mapping: Mapping::Triplanar {
            metres_per_tile: tile,
            sharpness: 4.0,
            skip_below: 0.05,
        },
        stochastic: Stochastic::None,
        macro_variation: Default::default(),
    })
}

fn textured(lib: &Library, name: &str, tint: Vec3, tile: f32, roughness: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: tint.extend(1.0),
        base_color_texture: lib.color.get(name).copied(),
        normal_map_texture: lib.normal.get(name).copied(),
        perceptual_roughness: roughness,
        sampling: triplanar(tile),
        ..StandardMaterial::default()
    }
}

fn plain(color: Vec3, roughness: f32, metallic: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: color.extend(1.0),
        perceptual_roughness: roughness,
        metallic,
        ..StandardMaterial::default()
    }
}

impl Materials {
    pub fn new(world: &mut World, lib: &Library) -> Self {
        let layer = |index: u32, tile: f32, seed: u32, rough: f32| SurfaceLayer {
            normal: Some(index),
            stochastic: Stochastic::Hex(ground_tiling(seed)),
            perceptual_roughness: rough,
            ..SurfaceLayer::new(index, tile)
        };
        // trail (base), sand, drygrass, grass, mud, scree, rock: see textures::TERRAIN_LAYERS.
        let library = LayerLibrary {
            colors: lib.terrain_colors,
            normals: Some(lib.terrain_normals),
        };
        let surface = LayeredSurface {
            projection: render_engine::layered::LayerProjection::World,
            ..LayeredSurface::new(library, layer(0, 3.0, 1, 0.95))
        }
        .with(Overlay {
            layer: layer(1, 3.5, 2, 0.9),
            cover: Cover::mask(LayerChannel::R),
        })
        .with(Overlay {
            layer: layer(2, 3.0, 3, 0.95),
            cover: Cover::mask(LayerChannel::G),
        })
        .with(Overlay {
            layer: layer(3, 2.5, 4, 0.95),
            cover: Cover::mask(LayerChannel::B),
        })
        .with(Overlay {
            layer: layer(4, 3.0, 5, 0.9),
            cover: Cover::mask(LayerChannel::A),
        })
        .with(Overlay {
            layer: layer(5, 3.0, 6, 0.9),
            cover: Cover::mask(LayerChannel::R1),
        })
        .with(Overlay {
            layer: layer(6, 5.0, 7, 0.85),
            cover: Cover::mask(LayerChannel::G1),
        });
        let terrain = world.add_material(&StandardMaterial {
            layered: Some(surface),
            perceptual_roughness: 0.95,
            ..StandardMaterial::default()
        });
        let m = |world: &mut World, s: StandardMaterial| world.add_material(&s);
        let arms = crate::heraldry::Arms::new(world);
        Self {
            frond: m(
                world,
                StandardMaterial {
                    double_sided: true,
                    ..plain(Vec3::ONE, 0.8, 0.0)
                },
            ),
            arms,
            terrain,
            ashlar: m(
                world,
                textured(lib, "ashlar", Vec3::new(1.05, 0.88, 0.66), 3.2, 0.85),
            ),
            basalt: m(
                world,
                textured(lib, "ashlar", Vec3::new(0.33, 0.31, 0.30), 3.0, 0.8),
            ),
            plaster: m(
                world,
                textured(lib, "boulder", Vec3::new(1.15, 1.08, 0.95), 4.0, 0.9),
            ),
            mudbrick: m(
                world,
                textured(lib, "rubble", Vec3::new(0.95, 0.72, 0.52), 3.0, 0.95),
            ),
            rubble: m(
                world,
                textured(lib, "rubble", Vec3::new(1.0, 0.9, 0.75), 2.5, 0.9),
            ),
            lead: m(
                world,
                StandardMaterial {
                    normal_map_texture: lib.normal.get("tiles").copied(),
                    sampling: triplanar(1.2),
                    ..plain(Vec3::new(0.36, 0.37, 0.39), 0.5, 0.55)
                },
            ),
            wood: m(
                world,
                textured(lib, "planks", Vec3::new(0.9, 0.8, 0.7), 2.0, 0.8),
            ),
            canvas: m(
                world,
                StandardMaterial {
                    double_sided: true,
                    base_color_texture: Some(lib.weave),
                    ..plain(Vec3::new(0.92, 0.9, 0.84), 0.9, 0.0)
                },
            ),
            rock: m(
                world,
                textured(lib, "rock", Vec3::new(1.0, 0.95, 0.9), 4.0, 0.85),
            ),
            foliage: m(world, plain(Vec3::ONE, 0.75, 0.0)),
            bark: m(
                world,
                textured(lib, "trail", Vec3::new(0.55, 0.45, 0.38), 1.0, 0.9),
            ),
            hay: m(
                world,
                textured(lib, "drygrass", Vec3::new(1.3, 1.15, 0.7), 1.2, 0.95),
            ),
            mail: m(
                world,
                StandardMaterial {
                    normal_map_texture: lib.normal.get("tiles").copied(),
                    ..plain(Vec3::new(0.42, 0.42, 0.44), 0.5, 0.85)
                },
            ),
            plate: m(world, plain(Vec3::new(0.62, 0.62, 0.64), 0.32, 0.95)),
            cloth: m(
                world,
                StandardMaterial {
                    base_color_texture: Some(lib.weave),
                    ..plain(Vec3::ONE, 0.88, 0.0)
                },
            ),
            skin: m(world, plain(Vec3::new(0.72, 0.5, 0.38), 0.6, 0.0)),
            leather: m(world, plain(Vec3::new(0.28, 0.18, 0.1), 0.72, 0.0)),
            steel: m(world, plain(Vec3::new(0.82, 0.82, 0.84), 0.22, 1.0)),
            brass: m(world, plain(Vec3::new(0.85, 0.65, 0.3), 0.3, 1.0)),
            shaft: m(world, plain(Vec3::new(0.42, 0.28, 0.16), 0.7, 0.0)),
            fire: m(
                world,
                StandardMaterial {
                    emissive: Vec3::new(40.0, 14.0, 3.0),
                    ..plain(Vec3::new(1.0, 0.5, 0.1), 0.9, 0.0)
                },
            ),
            water: world.add_water_material(&WaterMaterial {
                absorption: Vec3::new(0.45, 0.09, 0.06),
                scattering: Vec3::new(0.006, 0.02, 0.022),
                ripple_strength: 0.035,
                waves: 0.05,
                wave_length: 2.5,
                foam: 0.6,
                ..WaterMaterial::default()
            }),
            dark: m(world, plain(Vec3::splat(0.04), 0.95, 0.0)),
            blood: m(
                world,
                StandardMaterial {
                    alpha_mode: render_engine::material::AlphaMode::Blend,
                    blend_shadow_alpha_cutoff: 1.0,
                    ..plain(Vec3::new(0.16, 0.012, 0.01), 0.25, 0.0)
                },
            ),
        }
    }
}

/// Team colours (linear), for tabards, shields and banners.
pub fn team_color(team: crusader_sim::Team) -> Vec3 {
    match team {
        crusader_sim::Team::Crusaders => Vec3::new(0.62, 0.035, 0.03),
        crusader_sim::Team::Saracens => Vec3::new(0.08, 0.32, 0.12),
    }
}

fn ground_tiling(seed: u32) -> HexTiling {
    // From above, sharply selecting one rotated copy outlines the lattice.
    // Blend over a broad shoulder and vary the spacing between ground layers.
    HexTiling {
        seed,
        scale: 1.24 + 0.09 * (seed % 4) as f32,
        exponent: 1.8,
        contrast: 0.47,
        skip_below: 0.01,
        ..HexTiling::default()
    }
}

#[test]
fn the_ground_keeps_both_texture_samples_across_a_seam() {
    let h = ground_tiling(3);
    for edge in [0.35, 0.65] {
        let w = render_engine::material::sampling::hex_weights(
            Vec3::new(edge, 1.0 - edge, 0.0),
            h.contrast,
            h.exponent,
            h.skip_below,
        );
        assert!(
            w.x.min(w.y) > 0.20,
            "abrupt ground texture transition: {w:?}"
        );
    }
}
