//! Emit the same posed body and cloth skin matrices used by the game for offline comparisons.
use crusader_melee::body::{Body, Intent};
use crusader_melee::cloth::{Cloth, Detail, Seams};
use crusader_melee::rig::{Held, palette};
use glam::Vec3;
use serde_json::json;

fn main() {
    let motion = std::env::args().nth(1).expect("stop, reverse or crouch");
    let (mut body, mut cloth) = (Body::default(), Cloth::default());
    let seams = match std::env::args().nth(2).as_deref() {
        Some("closed") => Seams::Closed,
        Some("riding") | None => Seams::Riding,
        _ => panic!("unknown pattern"),
    };
    cloth.configure(seams, Detail::Full);
    let mut pos = Vec3::ZERO;
    let dt = 1.0 / 60.0;
    for frame in 0..150 {
        let t = (frame as f32 - 30.0) * dt;
        let mut intent = Intent::default();
        match motion.as_str() {
            "stop" => {
                intent.vel.z = -1.6 * (t * 5.0).clamp(0.0, 1.0) * ((0.8 - t) * 10.0).clamp(0.0, 1.0)
            }
            "reverse" => {
                if (0.0..1.0).contains(&t) {
                    intent.vel.x = 1.2 * (std::f32::consts::TAU * t).sin();
                    intent.yaw = -0.5 * (std::f32::consts::TAU * t).sin();
                }
            }
            "crouch" => intent.sink = 0.21 * (t.min(1.3 - t) * 3.0).clamp(0.0, 1.0),
            _ => panic!("unknown motion"),
        }
        pos += intent.vel * dt;
        intent.pos = pos;
        body.update(&intent, dt);
        cloth.update(&body, None, 0.0, dt);
        let matrices: Vec<_> = palette(&body, &Held::default(), &cloth, Vec3::ZERO)
            .iter()
            .map(|m| m.to_cols_array())
            .collect();
        let j = &body.joints;
        println!(
            "{}",
            json!({"frame": frame, "skin": matrices,
            "knee": j.knee.map(|p| p.to_array()), "pelvis": j.pelvis.to_array()})
        );
    }
}
