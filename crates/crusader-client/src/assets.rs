//! Everything the game loads once and draws every battle with.

use glam::{Vec2, Vec3, Vec4};
use render_engine::world::{MeshId, World};

use crate::content::Materials;
use crate::figures;
use crate::fx::Effects;
use crate::textures::Library;
use crate::ui::Fonts;

pub struct Assets {
    pub sky: crate::atmosphere::CloudBank,
    pub bindings: crate::bindings::Bindings,
    /// The surfaces' handles, kept with the world's textures.
    #[allow(dead_code)]
    pub lib: Library,
    pub mats: Materials,
    pub figures: figures::Figures,
    pub fonts: Fonts,
    pub fx: Effects,
    pub flags: [crate::props::Flag; 3],
    pub vignette: render_engine::world::TextureId,
    pub pole: MeshId,
    pub camel: crate::camel::Camel,
    pub stone: MeshId,
    pub pool: MeshId,
    pub vegetation: Option<crate::vegetation::Vegetation>,
    pub houses: Option<crate::houses::HouseKit>,
}

impl Assets {
    pub fn new(world: &mut World, profile: &str) -> Self {
        let lib = Library::load(world);
        let mats = Materials::new(world, &lib);
        let figures = figures::Figures::load(world);
        let fonts = Fonts::new(world);
        let fx = Effects::new(world, lib.puff);
        let flags = std::array::from_fn(|i| crate::props::Flag::new(world, i as f32 * 2.1));
        let pole = world.add_mesh(&crate::mesh::limb(0.05, 0.04, 6.5, 6, Vec4::ONE).build());
        let pool = world.add_mesh(&blood_pool());
        let vegetation = crate::vegetation::Vegetation::load(world);
        let houses = crate::houses::HouseKit::load(world);
        Self {
            sky: crate::atmosphere::CloudBank::new(world),
            bindings: crate::bindings::Bindings::load(profile),
            lib,
            mats,
            figures,
            fonts,
            fx,
            flags,
            vignette: crate::hud::vignette(world),
            pole,
            camel: crate::camel::Camel::new(world),
            stone: world.add_mesh(&crate::mesh::rock(0.37, 91, Vec4::ONE).build()),
            pool,
            vegetation,
            houses,
        }
    }
}

/// A pool of blood: an irregular disc lying flat, its alpha fading toward the rim.
fn blood_pool() -> render_engine::mesh::MeshData {
    let mut b = crate::mesh::Builder::new();
    let center = b.vertex(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::Y,
        Vec2::splat(0.5),
        Vec4::new(1.0, 1.0, 1.0, 0.92),
    );
    let n = 18;
    let first = b.positions.len() as u32;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let r = 1.0 + 0.25 * (a * 3.0).sin() + 0.15 * (a * 7.0 + 1.3).sin();
        b.vertex(
            Vec3::new(a.cos() * r, 0.0, a.sin() * r),
            Vec3::Y,
            Vec2::ZERO,
            Vec4::new(1.0, 1.0, 1.0, 0.0),
        );
    }
    for k in 0..n as u32 {
        b.tri(center, first + (k + 1) % n as u32, first + k);
    }
    b.build()
}
