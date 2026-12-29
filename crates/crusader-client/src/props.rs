//! Painted cloth: the flags over the capture points, waving, and the standards of the camps.

use glam::{Vec2, Vec3, Vec4};
use render_engine::mesh::MeshData;
use render_engine::world::{MeshId, World};

use crate::mesh::Builder;

/// A sheet of cloth over a `cols` × `rows` grid: `shape` places each (u, v) in 0..1 (u across
/// from the hoist, v down), the normals from its neighbours, the UVs fixed so a re-shaped copy
/// keeps the painted device.
fn sheet(cols: usize, rows: usize, shape: &dyn Fn(f32, f32) -> Vec3) -> MeshData {
    let mut b = Builder::new();
    let mut index = vec![0u32; (cols + 1) * (rows + 1)];
    let e = 0.01;
    for r in 0..=rows {
        for c in 0..=cols {
            let u = c as f32 / cols as f32;
            let v = r as f32 / rows as f32;
            let p = shape(u, v);
            let du = shape(u + e, v) - shape(u - e, v);
            let dv = shape(u, v + e) - shape(u, v - e);
            let n = dv.cross(du).normalize_or(Vec3::Z);
            index[r * (cols + 1) + c] = b.vertex(p, n, Vec2::new(u, v), Vec4::ONE);
        }
    }
    for r in 0..rows {
        for c in 0..cols {
            let a = index[r * (cols + 1) + c];
            let bb = index[r * (cols + 1) + c + 1];
            let cc = index[(r + 1) * (cols + 1) + c + 1];
            let d = index[(r + 1) * (cols + 1) + c];
            b.quad(a, d, cc, bb);
        }
    }
    b.build()
}

const FLAG_COLS: usize = 20;
const FLAG_ROWS: usize = 12;

/// Cloth topology and scratch streams live as long as the shared banner mesh.
pub struct Flag {
    pub mesh: MeshId,
    cloth: MeshData,
    phase: f32,
}

impl Flag {
    pub fn new(world: &mut World, phase: f32) -> Self {
        let cloth = sheet(FLAG_COLS, FLAG_ROWS, &|u, v| {
            flag_surface(u, v, 0.0, phase).0
        });
        Self {
            mesh: world.add_mesh(&cloth),
            cloth,
            phase,
        }
    }

    pub fn update(&mut self, world: &mut World, t: f32) {
        deform(&mut self.cloth, t, self.phase);
        world.set_mesh_positions_normals(self.mesh, &self.cloth.positions, &self.cloth.normals);
    }
}

fn deform(cloth: &mut MeshData, t: f32, phase: f32) {
    for (i, uv) in cloth.uvs.iter().enumerate() {
        (cloth.positions[i], cloth.normals[i]) = flag_surface(uv.x, uv.y, t, phase);
    }
}

/// Evaluate the cloth and its two tangents together. Neighbour differences across a
/// whole grid cell flatten the tight folds, particularly along the top and bottom hems.
fn flag_surface(u: f32, v: f32, t: f32, phase: f32) -> (Vec3, Vec3) {
    let (w, h) = (2.2, 1.3);
    let (wave, d_wave) = (u * 6.0 - t * 4.0 + phase).sin_cos();
    let (ripple, d_ripple) = (u * 13.0 - t * 6.7 + v * 2.5 + phase * 1.7).sin_cos();
    let (fold, d_fold) = (v * 19.0 + phase).sin_cos();
    let billow = (t * 0.9 + phase).sin() * 0.1;
    let sag = 0.1 + 0.04 * (t * 1.3 + phase).sin();
    let point = Vec3::new(
        u * w * (1.0 - 0.05 * u),
        -v * h - u * u * sag * (0.5 + 0.5 * v),
        wave * 0.2 * u + ripple * 0.07 * u + billow * u * u + fold * 0.06 * (1.0 - u).powi(2),
    );
    let du = Vec3::new(
        w * (1.0 - 0.1 * u),
        -u * sag * (1.0 + v),
        0.2 * (wave + 6.0 * u * d_wave) + 0.07 * (ripple + 13.0 * u * d_ripple) + 2.0 * billow * u
            - 0.12 * fold * (1.0 - u),
    );
    let dv = Vec3::new(
        0.0,
        -h - u * u * sag * 0.5,
        0.07 * u * 2.5 * d_ripple + 0.06 * 19.0 * d_fold * (1.0 - u).powi(2),
    );
    (point, dv.cross(du).normalize_or(Vec3::Z))
}

/// A camp's standard hanging still from its crossbar: 1.1 m wide, 1.8 m long, in loose
/// vertical folds, the foot cut in a swallowtail.
pub fn standard_mesh(phase: f32) -> MeshData {
    let (w, h) = (1.1, 1.8);
    sheet(12, 14, &|u, v| {
        let notch = 0.3 * (1.0 - (u * 2.0 - 1.0).abs());
        let y = v * (h - notch * v.powi(6).min(1.0));
        let fold = (u * std::f32::consts::TAU * 2.5 + phase).sin() * 0.05 * (0.4 + 0.6 * v);
        let swing = (v * v) * 0.08 * phase.sin();
        Vec3::new(u * w, -y, fold + swing)
    })
}

#[test]
fn waving_cloth_keeps_its_topology_and_tracks_the_surface() {
    let mut cloth = sheet(FLAG_COLS, FLAG_ROWS, &|u, v| flag_surface(u, v, 0.0, 0.0).0);
    for (time, phase) in [(0.8, 2.1), (2.3, 4.2)] {
        let reference = sheet(FLAG_COLS, FLAG_ROWS, &|u, v| {
            flag_surface(u, v, time, phase).0
        });
        deform(&mut cloth, time, phase);
        assert_eq!(cloth.indices, reference.indices);
        assert_eq!(cloth.positions, reference.positions);
        assert!(
            cloth
                .normals
                .iter()
                .zip(reference.normals)
                .all(|(a, b)| a.dot(b) > 0.999)
        );
    }
}
