//! What the browser draws of every soldier: his skeleton's matrices as one row of numbers.
use crusader_cues::figures::Figures;
use crusader_melee::rig::rig;
use crusader_sim::Battle;
use glam::Vec3;

/// Numbers before each soldier's matrices: shown, x, y, z, footsteps taken, and the root of the
/// neck relative to x, y, z.
pub const HEAD: usize = 8;

/// Poses everyone within `far` of `eye`, `late` seconds before the last tick.
pub fn pose(all: &mut Figures, b: &Battle, dt: f32, late: f32, eye: Vec3, far: f32) -> Vec<f32> {
    let block = HEAD + rig().names.len() * 16;
    let mut out = vec![0.0; block * b.soldiers.len()];
    all.pose(b, dt, late, (eye, far), |i, at, puppet, joints| {
        let out = &mut out[i * block..][..block];
        out[0] = 1.0;
        out[1..4].copy_from_slice(&at.pos.to_array());
        out[4] = (puppet.body.steps % 4096) as f32;
        out[5..8].copy_from_slice(&(puppet.body.joints.neck - at.pos).to_array());
        for (m, o) in joints.iter().zip(out[HEAD..].as_chunks_mut::<16>().0) {
            o.copy_from_slice(&m.to_cols_array());
        }
    });
    out
}
