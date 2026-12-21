//! Impact effects on render-engine's GPU particles: blood from wounds, sparks from blocked
//! steel and glancing blows, dust from footfalls, missiles and the dead hitting the ground.
//! One emitter per kind; every impact is a triggered burst at its point.

use glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::particles::*;
use render_engine::world::TextureId;
use render_engine::world::{EmitterId, World};

pub struct Effects {
    pub blood: EmitterId,
    pub sparks: EmitterId,
    pub dust: EmitterId,
    pub smoke: EmitterId,
    pub fire: EmitterId,
    pub plume: EmitterId,
}

fn gradient2(a: Vec2, b: Vec2) -> Gradient<Vec2> {
    Gradient::new(vec![(0.0, a), (1.0, b)])
}

impl Effects {
    pub fn new(world: &mut World, puff: TextureId) -> Self {
        let blood = world.add_emitter(&Emitter {
            capacity: 4096,
            spawner: Spawner::once(0.0),
            seed: 0xB100D,
            init: vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 0.05,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::new(-1.4, 0.3, -1.4),
                    max: Vec3::new(1.4, 2.6, 1.4),
                }),
                InitModifier::Lifetime(Value::Uniform {
                    min: 0.35,
                    max: 0.8,
                }),
            ],
            accel: Vec3::new(0.0, -9.81, 0.0),
            size_over_life: Some(gradient2(Vec2::splat(0.07), Vec2::splat(0.03))),
            color_over_life: Some(ColorOverLife {
                gradient: Gradient::new(vec![
                    (0.0, Vec4::new(0.3, 0.01, 0.01, 0.95)),
                    (1.0, Vec4::new(0.15, 0.0, 0.0, 0.0)),
                ]),
                blend: ColorBlend::Overwrite,
            }),
            orient: Orient::CameraPlane,
            texture: Some(ParticleTexture {
                texture: puff,
                mapping: TextureMapping::Modulate,
                flipbook: None,
            }),
            roundness: 1.0,
            depth_fade: 0.0,
            lighting: Some(ParticleLighting::diffuse()),
            fog: true,
            blend: ParticleBlend::Alpha,
            active: true,
            cosmetic: false,
        });
        let sparks = world.add_emitter(&Emitter {
            capacity: 2048,
            spawner: Spawner::once(0.0),
            seed: 0x5BA2C,
            init: vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 0.02,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::new(-3.5, -0.5, -3.5),
                    max: Vec3::new(3.5, 4.0, 3.5),
                }),
                InitModifier::Lifetime(Value::Uniform {
                    min: 0.12,
                    max: 0.35,
                }),
            ],
            accel: Vec3::new(0.0, -9.81, 0.0),
            size_over_life: Some(gradient2(Vec2::new(0.08, 0.012), Vec2::new(0.03, 0.008))),
            color_over_life: Some(ColorOverLife {
                gradient: Gradient::new(vec![
                    (0.0, Vec4::new(8.0, 5.0, 1.8, 1.0)),
                    (1.0, Vec4::new(2.0, 0.6, 0.1, 0.0)),
                ]),
                blend: ColorBlend::Overwrite,
            }),
            orient: Orient::AlongVelocity,
            texture: None,
            roundness: 0.0,
            depth_fade: 0.0,
            lighting: None,
            fog: true,
            blend: ParticleBlend::Add,
            active: true,
            cosmetic: false,
        });
        let dust = world.add_emitter(&Emitter {
            capacity: 4096,
            spawner: Spawner::once(0.0),
            seed: 0xD057,
            init: vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 0.15,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::new(-0.6, 0.2, -0.6),
                    max: Vec3::new(0.6, 1.0, 0.6),
                }),
                InitModifier::Lifetime(Value::Uniform { min: 0.8, max: 1.6 }),
            ],
            accel: Vec3::new(0.0, -0.3, 0.0),
            size_over_life: Some(gradient2(Vec2::splat(0.25), Vec2::splat(0.9))),
            color_over_life: Some(ColorOverLife {
                gradient: Gradient::new(vec![
                    (0.0, Vec4::new(0.55, 0.47, 0.36, 0.45)),
                    (1.0, Vec4::new(0.55, 0.48, 0.38, 0.0)),
                ]),
                blend: ColorBlend::Overwrite,
            }),
            orient: Orient::CameraPlane,
            texture: Some(ParticleTexture {
                texture: puff,
                mapping: TextureMapping::Modulate,
                flipbook: None,
            }),
            roundness: 1.0,
            depth_fade: 0.3,
            lighting: Some(ParticleLighting::diffuse()),
            fog: true,
            blend: ParticleBlend::Alpha,
            active: true,
            cosmetic: true,
        });
        let smoke = world.add_emitter(&Emitter {
            capacity: 2048,
            spawner: Spawner::once(0.0),
            seed: 0x5307E,
            init: vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 0.2,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::new(-0.2, 0.8, -0.2),
                    max: Vec3::new(0.3, 1.6, 0.3),
                }),
                InitModifier::Lifetime(Value::Uniform { min: 2.5, max: 4.5 }),
            ],
            accel: Vec3::new(0.25, 0.1, 0.0),
            size_over_life: Some(gradient2(Vec2::splat(0.4), Vec2::splat(2.2))),
            color_over_life: Some(ColorOverLife {
                gradient: Gradient::new(vec![
                    (0.0, Vec4::new(0.2, 0.19, 0.18, 0.35)),
                    (1.0, Vec4::new(0.4, 0.38, 0.36, 0.0)),
                ]),
                blend: ColorBlend::Overwrite,
            }),
            orient: Orient::CameraPlane,
            texture: Some(ParticleTexture {
                texture: puff,
                mapping: TextureMapping::Modulate,
                flipbook: None,
            }),
            roundness: 1.0,
            depth_fade: 0.4,
            lighting: Some(ParticleLighting::diffuse()),
            fog: true,
            blend: ParticleBlend::Alpha,
            active: true,
            cosmetic: true,
        });
        // Flames licking out of a burning house: bright, additive, short-lived tongues.
        let fire = world.add_emitter(&Emitter {
            capacity: 4096,
            spawner: Spawner::once(0.0),
            seed: 0xF12E,
            init: vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 0.9,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::new(-0.3, 1.2, -0.3),
                    max: Vec3::new(0.3, 2.8, 0.3),
                }),
                InitModifier::Lifetime(Value::Uniform {
                    min: 0.35,
                    max: 0.8,
                }),
            ],
            accel: Vec3::new(0.2, 1.5, 0.0),
            size_over_life: Some(gradient2(Vec2::new(0.75, 1.0), Vec2::new(0.15, 0.3))),
            color_over_life: Some(ColorOverLife {
                gradient: Gradient::new(vec![
                    (0.0, Vec4::new(3.2, 1.5, 0.4, 0.55)),
                    (0.5, Vec4::new(2.4, 0.7, 0.12, 0.45)),
                    (1.0, Vec4::new(0.6, 0.1, 0.02, 0.0)),
                ]),
                blend: ColorBlend::Overwrite,
            }),
            orient: Orient::CameraPlane,
            texture: Some(ParticleTexture {
                texture: puff,
                mapping: TextureMapping::Modulate,
                flipbook: None,
            }),
            roundness: 1.0,
            depth_fade: 0.3,
            lighting: None,
            fog: true,
            blend: ParticleBlend::Add,
            active: true,
            cosmetic: true,
        });
        // The column of black smoke over a burning house, seen from across the field.
        let plume = world.add_emitter(&Emitter {
            capacity: 4096,
            spawner: Spawner::once(0.0),
            seed: 0x91F3,
            init: vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 1.0,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::new(-0.4, 2.2, -0.4),
                    max: Vec3::new(0.4, 3.6, 0.4),
                }),
                InitModifier::Lifetime(Value::Uniform {
                    min: 9.0,
                    max: 14.0,
                }),
            ],
            accel: Vec3::new(0.35, 0.05, 0.12),
            size_over_life: Some(gradient2(Vec2::splat(2.2), Vec2::splat(12.0))),
            color_over_life: Some(ColorOverLife {
                gradient: Gradient::new(vec![
                    (0.0, Vec4::new(0.05, 0.045, 0.04, 0.8)),
                    (0.4, Vec4::new(0.12, 0.11, 0.1, 0.55)),
                    (1.0, Vec4::new(0.3, 0.29, 0.28, 0.0)),
                ]),
                blend: ColorBlend::Overwrite,
            }),
            orient: Orient::CameraPlane,
            texture: Some(ParticleTexture {
                texture: puff,
                mapping: TextureMapping::Modulate,
                flipbook: None,
            }),
            roundness: 1.0,
            depth_fade: 0.6,
            lighting: Some(ParticleLighting::diffuse()),
            fog: true,
            blend: ParticleBlend::Alpha,
            active: true,
            cosmetic: true,
        });
        Self {
            blood,
            sparks,
            dust,
            smoke,
            fire,
            plume,
        }
    }

    pub fn burst(world: &mut World, id: EmitterId, count: u32, at: Vec3) {
        world.burst(id, count, Mat4::from_translation(at));
    }
}
