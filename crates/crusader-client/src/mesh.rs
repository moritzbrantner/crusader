//! Procedural geometry into render-engine's [`MeshData`]: boxes with world-scaled UVs, solids of
//! revolution, lofts, cones and their merging under transforms, with vertex colours.

use glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::mesh::MeshData;

#[derive(Default, Clone)]
pub struct Builder {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub colors: Vec<Vec4>,
    pub indices: Vec<u32>,
}

impl Builder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn vertex(&mut self, p: Vec3, n: Vec3, uv: Vec2, c: Vec4) -> u32 {
        self.positions.push(p);
        self.normals.push(n);
        self.uvs.push(uv);
        self.colors.push(c);
        (self.positions.len() - 1) as u32
    }

    pub fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    pub fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Appends `other` transformed by `m`.
    pub fn append(&mut self, other: &Builder, m: Mat4) {
        let base = self.positions.len() as u32;
        let nm = m.inverse().transpose();
        let flip = m.determinant() < 0.0;
        for k in 0..other.positions.len() {
            self.positions.push(m.transform_point3(other.positions[k]));
            self.normals
                .push(nm.transform_vector3(other.normals[k]).normalize_or_zero());
            self.uvs.push(other.uvs[k]);
            self.colors.push(other.colors[k]);
        }
        for t in other.indices.chunks(3) {
            if flip {
                self.indices
                    .extend_from_slice(&[base + t[0], base + t[2], base + t[1]]);
            } else {
                self.indices
                    .extend_from_slice(&[base + t[0], base + t[1], base + t[2]]);
            }
        }
    }

    pub fn build(self) -> MeshData {
        let mut mesh = MeshData {
            positions: self.positions,
            normals: self.normals,
            uvs: self.uvs,
            colors: self.colors,
            indices: self.indices,
            ..MeshData::default()
        };
        if mesh.indices.is_empty() {
            // A degenerate triangle keeps the engine's mesh valid.
            mesh.positions = vec![Vec3::ZERO; 3];
            mesh.normals = vec![Vec3::Y; 3];
            mesh.uvs = vec![Vec2::ZERO; 3];
            mesh.colors = vec![Vec4::ONE; 3];
            mesh.indices = vec![0, 1, 2];
        }
        mesh
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// An axis-aligned box of half extents `h` centred on the origin; UVs in metres times
/// `uv_scale`, so textures keep their size whatever the box.
pub fn cuboid(h: Vec3, color: Vec4, uv_scale: f32) -> Builder {
    let mut b = Builder::new();
    let faces: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
    ];
    for (n, u, v) in faces {
        let c = n * h;
        let du = u * h;
        let dv = v * h;
        let su = (du.length() * 2.0) * uv_scale;
        let sv = (dv.length() * 2.0) * uv_scale;
        let a = b.vertex(c - du - dv, n, Vec2::new(0.0, sv), color);
        let bb = b.vertex(c + du - dv, n, Vec2::new(su, sv), color);
        let cc = b.vertex(c + du + dv, n, Vec2::new(su, 0.0), color);
        let d = b.vertex(c - du + dv, n, Vec2::new(0.0, 0.0), color);
        b.quad(a, bb, cc, d);
    }
    b
}

/// A solid of revolution about +Y through `profile` (radius, height) points, bottom to top.
pub fn lathe(profile: &[(f32, f32)], segments: u32, color: Vec4, caps: bool) -> Builder {
    let mut b = Builder::new();
    let rings = profile.len();
    for (k, &(r, y)) in profile.iter().enumerate() {
        // Normal from the profile's slope.
        let (r0, y0) = profile[k.saturating_sub(1)];
        let (r1, y1) = profile[(k + 1).min(rings - 1)];
        let slope = Vec2::new(r1 - r0, y1 - y0);
        let normal2 = Vec2::new(slope.y, -slope.x).normalize_or(Vec2::X);
        for s in 0..=segments {
            let a = s as f32 / segments as f32 * std::f32::consts::TAU;
            let (sn, cs) = a.sin_cos();
            let p = Vec3::new(cs * r, y, sn * r);
            let n = Vec3::new(cs * normal2.x, normal2.y, sn * normal2.x).normalize_or(Vec3::Y);
            b.vertex(p, n, Vec2::new(s as f32 / segments as f32, y), color);
        }
    }
    let row = segments + 1;
    for k in 0..rings as u32 - 1 {
        for s in 0..segments {
            let a = k * row + s;
            let c = (k + 1) * row + s;
            b.quad(a, c, c + 1, a + 1);
        }
    }
    if caps {
        let (r0, y0) = profile[0];
        if r0 > 1e-4 {
            let center = b.vertex(
                Vec3::new(0.0, y0, 0.0),
                Vec3::NEG_Y,
                Vec2::splat(0.5),
                color,
            );
            let first = b.positions.len() as u32;
            for s in 0..=segments {
                let a = s as f32 / segments as f32 * std::f32::consts::TAU;
                b.vertex(
                    Vec3::new(a.cos() * r0, y0, a.sin() * r0),
                    Vec3::NEG_Y,
                    Vec2::ZERO,
                    color,
                );
            }
            for s in 0..segments {
                b.tri(center, first + s, first + s + 1);
            }
        }
        let (r1, y1) = profile[rings - 1];
        if r1 > 1e-4 {
            let center = b.vertex(Vec3::new(0.0, y1, 0.0), Vec3::Y, Vec2::splat(0.5), color);
            let first = b.positions.len() as u32;
            for s in 0..=segments {
                let a = s as f32 / segments as f32 * std::f32::consts::TAU;
                b.vertex(
                    Vec3::new(a.cos() * r1, y1, a.sin() * r1),
                    Vec3::Y,
                    Vec2::ZERO,
                    color,
                );
            }
            for s in 0..segments {
                b.tri(center, first + s + 1, first + s);
            }
        }
    }
    b
}

/// A loft of elliptical sections (centre y, half width x, half depth z, z offset) bottom to
/// top, for torsos and skirts.
pub fn loft(
    sections: &[(f32, f32, f32, f32)],
    segments: u32,
    color: impl Fn(Vec3) -> Vec4,
) -> Builder {
    let mut b = Builder::new();
    let n = sections.len();
    for (k, &(y, rx, rz, oz)) in sections.iter().enumerate() {
        let (py, prx, prz, _) = sections[k.saturating_sub(1)];
        let (ny, nrx, nrz, _) = sections[(k + 1).min(n - 1)];
        let dy = (ny - py).max(1e-4);
        for s in 0..=segments {
            let a = s as f32 / segments as f32 * std::f32::consts::TAU;
            let (sn, cs) = a.sin_cos();
            let p = Vec3::new(cs * rx, y, sn * rz + oz);
            let dr = Vec2::new(nrx - prx, nrz - prz) / dy;
            let n = Vec3::new(
                cs / rx.max(1e-3),
                -(cs * dr.x * cs + sn * dr.y * sn) * 0.5,
                sn / rz.max(1e-3),
            )
            .normalize_or(Vec3::Y);
            b.vertex(p, n, Vec2::new(s as f32 / segments as f32, y), color(p));
        }
    }
    let row = segments + 1;
    for k in 0..n as u32 - 1 {
        for s in 0..segments {
            let a = k * row + s;
            let c = (k + 1) * row + s;
            b.quad(a, c, c + 1, a + 1);
        }
    }
    b
}

/// A capsule-ish limb from `a` to `b` with radii `ra`, `rb`, as a lathe oriented along the
/// segment (unit length along +Y before the transform).
pub fn limb(ra: f32, rb: f32, len: f32, segments: u32, color: Vec4) -> Builder {
    let profile = [
        (0.0, -ra * 0.6),
        (ra * 0.8, -ra * 0.35),
        (ra, 0.0),
        ((ra + rb) * 0.5 * 1.04, len * 0.5),
        (rb, len),
        (rb * 0.8, len + rb * 0.35),
        (0.0, len + rb * 0.6),
    ];
    lathe(&profile, segments, color, false)
}

/// Transform that maps +Y unit to the segment `a`→`b` (keeping lengths of the source).
pub fn along(a: Vec3, b: Vec3) -> Mat4 {
    let d = b - a;
    let len = d.length().max(1e-5);
    let dir = d / len;
    let rot = glam::Quat::from_rotation_arc(Vec3::Y, dir);
    Mat4::from_rotation_translation(rot, a)
}

pub fn srgb(r: u8, g: u8, b: u8) -> Vec4 {
    let f = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec4::new(f(r), f(g), f(b), 1.0)
}
