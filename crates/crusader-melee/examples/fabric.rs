//! Emit the same posed body and cloth skin matrices used by the game for offline comparisons.
use crusader_melee::body::{Body, Intent, SHIN, Seat, THIGH, bend};
use crusader_melee::cloth::{Cloth, Cushion, Detail, Seams};
use crusader_melee::rig::{Held, palette};
use glam::Vec3;
use serde_json::json;

// A bench trial on the same anatomical skeleton. Keep both feet planted.
// The seated pose is a prescribed comparison, independent of combat rules.
fn sit(body: &mut Body, share: f32) {
    let j = &mut body.joints;
    let offset = Vec3::new(0.0, 0.54 - j.pelvis.y, 0.35 - j.pelvis.z) * share;
    j.pelvis += offset;
    j.chest += offset;
    j.neck += offset;
    j.head += offset;
    for k in 0..2 {
        j.shoulder[k] += offset;
        j.elbow[k] += offset;
        j.wrist[k] += offset;
        j.hand[k] += offset;
        j.hip[k] += offset;
        let pole = Vec3::new(if k == 0 { 0.15 } else { -0.15 }, 0.0, -1.0);
        let (knee, ankle) = bend(j.hip[k], j.foot[k], THIGH, SHIN, pole);
        j.toe[k] += ankle - j.foot[k];
        j.knee[k] = knee;
        j.foot[k] = ankle;
    }
}

fn main() {
    let motion = std::env::args().nth(1).expect("motion name");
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
            "swerve" | "mirror" => {
                let sign = if motion == "swerve" { 1.0 } else { -1.0 };
                let pulse = sign * (std::f32::consts::TAU * (t / 1.35).clamp(0.0, 1.0)).sin();
                intent.vel.x = 1.65 * pulse;
                intent.vel.z = -0.65 * pulse.abs();
                intent.yaw = 0.8 * pulse;
            }
            "sit" | "bench" => {}
            "saddle" => {
                let turn = (t * 2.0).clamp(0.0, 1.0);
                intent.yaw = turn;
                intent.seat = Some(Seat {
                    height: 1.55,
                    heading: turn,
                    pace: 0.65,
                    beat: t * 1.5,
                });
            }
            "step" => intent.kick = (t * 1.9).clamp(0.0, 1.0),
            _ => panic!("unknown motion"),
        }
        pos += intent.vel * dt;
        intent.pos = pos;
        body.update(&intent, dt);
        if matches!(motion.as_str(), "sit" | "bench") {
            let v = (t.min(1.7 - t) * 1.8).clamp(0.0, 1.0);
            sit(&mut body, v * v * (3.0 - 2.0 * v));
        }
        let bench = (motion == "bench").then_some(Cushion {
            left: Vec3::new(-0.2, 0.31, 0.36),
            right: Vec3::new(0.2, 0.31, 0.36),
            radius: 0.14,
        });
        cloth.update_seated(&body, intent.seat, bench, 0.0, dt);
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
