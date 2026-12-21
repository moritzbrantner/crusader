//! Woven cloth for untextured outfit panels and canvas. Project while the figure
//! is in bind pose so the seams and fabric follow the animation and both LODs.
use crate::textures::{Image, texture_data};
use glam::{Vec2, Vec3, Vec4};
use render_engine::{
    mesh::MeshData,
    world::{TextureId, World},
};
use std::f32::consts::TAU;

pub fn weave(world: &mut World) -> TextureId {
    const N: u32 = 256;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for j in 0..N {
        for i in 0..N {
            let x = i as f32 * TAU / N as f32;
            let y = j as f32 * TAU / N as f32;
            let thread = (x * 64.).sin() * (y * 64.).cos();
            let slub = (x * 31. + (y * 3.).sin()).sin() + (y * 57.).cos();
            let fold = (x * 4. + 0.55 * (y * 2.).sin()).sin();
            let ripple = (x * 9. - y + fold).sin();
            let grain = (i * 173 + j * 397 + i * j * 71) % 41;
            let value = (211. + 14. * thread + 6. * slub + 17. * fold + 10. * ripple + grain as f32
                - 20.)
                .clamp(0., 255.) as u8;
            rgba.extend_from_slice(&[value, value, value.saturating_sub(4), 255]);
        }
    }
    world.add_texture(&texture_data(
        &Image {
            width: N,
            height: N,
            rgba,
        },
        true,
    ))
}

pub fn dress(mesh: &mut MeshData) {
    let bottom = mesh
        .positions
        .iter()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min);
    mesh.uvs.reserve(mesh.positions.len());
    mesh.colors.resize(mesh.positions.len(), Vec4::ONE);
    for (p, c) in mesh.positions.iter().zip(&mut mesh.colors) {
        let hem = p.y - bottom;
        mesh.uvs.push(Vec2::new(p.x + 0.65 * p.z, hem) * 2.);
        let dirt = (hem / 0.18).clamp(0., 1.);
        let edge = if hem < 0.022 {
            0.44
        } else if hem < 0.050 {
            1.35
        } else if hem < 0.066 {
            0.55
        } else {
            1.
        };
        let belt = (p.y - 1.06 - p.x * 0.055).abs();
        let shade = if belt < 0.045 {
            0.24
        } else if belt < 0.065 {
            0.6
        } else {
            1.
        };
        let tint = Vec3::new(0.61, 0.49, 0.35).lerp(Vec3::ONE, dirt);
        *c *= (tint * shade * edge).extend(1.);
    }
}

#[test]
fn dressing_preserves_skin_and_shades_the_hem() {
    let mut mesh = MeshData {
        positions: vec![
            Vec3::new(0., 0.6, 0.),
            Vec3::new(0., 0.9, 0.),
            Vec3::new(0., 1.06, 0.),
        ],
        joints: vec![[1, 0, 0, 0]; 3],
        weights: vec![Vec4::X; 3],
        ..Default::default()
    };
    let original = mesh.positions.clone();
    dress(&mut mesh);
    assert_eq!(mesh.positions, original);
    assert_eq!(mesh.uvs.len(), 3);
    assert!(mesh.colors[0].x < mesh.colors[1].x && mesh.colors[2].x < mesh.colors[1].x);
    assert_eq!(mesh.joints, vec![[1, 0, 0, 0]; 3]);
    assert_eq!(mesh.weights, vec![Vec4::X; 3]);
}
