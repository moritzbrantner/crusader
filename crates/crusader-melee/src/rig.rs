//! The figure's skeleton posed by a [`Body`]: one matrix a joint, taking the model from its rest
//! pose to where it stands. Rest rotations are the identity (see art/figures/body.py), so a
//! joint's matrix is its world rotation about its rest position.

use crate::body::{Body, Seat};
use glam::{Mat3, Mat4, Quat, Vec3};
use std::f32::consts::PI;
use std::sync::OnceLock;

const FINGERS: [&str; 5] = ["thumb", "index", "middle", "ring", "little"];
const SKIRTS: [&str; 6] = ["fr", "r", "br", "bl", "l", "fl"];
const AZIMUTH: [f32; 6] = [35.0, 90.0, 145.0, 215.0, 270.0, 325.0];

struct Arm {
    clavicle: usize,
    shoulder: usize,
    upper: usize,
    fore: usize,
    wrist: usize,
    hand: usize,
    fingers: [[usize; 3]; 5],
    /// Rest directions: toward the fingers, and along a held grip toward the thumb.
    finger: Vec3,
    grip: Vec3,
    /// Which way round the grip the fingers close.
    close: f32,
}

struct Leg {
    thigh: usize,
    shin: usize,
    foot: usize,
    toe: usize,
}

pub struct Rig {
    pub names: Vec<String>,
    pub rest: Vec<Vec3>,
    arms: [Arm; 2],
    legs: [Leg; 2],
    spine: [usize; 6],
    skirts: [[usize; 2]; 6],
    capes: [[usize; 3]; 3],
    pub weapon: usize,
    pub shield: usize,
    pub bow: usize,
    limbs: [usize; 2],
    string: usize,
    arrow: usize,
}

/// The one skeleton every soldier shares.
pub fn rig() -> &'static Rig {
    static RIG: OnceLock<Rig> = OnceLock::new();
    RIG.get_or_init(|| {
        Rig::read(include_str!(
            "../../crusader-client/assets/figures/skeleton.json"
        ))
    })
}

/// A rotation taking the rest frame (`a` exactly, `b` as nearly as it can) to the posed one.
fn frame(rest_a: Vec3, rest_b: Vec3, a: Vec3, b: Vec3) -> Quat {
    let basis = |a: Vec3, b: Vec3| {
        let a = a.normalize_or(Vec3::Y);
        let c = a.cross(b).normalize_or(a.any_orthonormal_vector());
        Mat3::from_cols(a, c.cross(a), c)
    };
    Quat::from_mat3(&(basis(a, b) * basis(rest_a, rest_b).transpose())).normalize()
}

/// The part of `q` that turns about `axis`.
fn twist(q: Quat, axis: Vec3) -> Quat {
    let d = Vec3::new(q.x, q.y, q.z).dot(axis);
    let t = Quat::from_xyzw(axis.x * d, axis.y * d, axis.z * d, q.w);
    if t.length_squared() < 1e-6 {
        Quat::IDENTITY
    } else {
        t.normalize()
    }
}

impl Rig {
    fn read(text: &str) -> Self {
        let doc: serde_json::Value = serde_json::from_str(text).expect("skeleton.json is JSON");
        let joints = doc["joints"].as_array().expect("joints");
        let names: Vec<String> = joints
            .iter()
            .map(|j| j["name"].as_str().unwrap_or_default().to_string())
            .collect();
        let rest: Vec<Vec3> = joints
            .iter()
            .map(|j| {
                let at = |k: usize| j["rest"][k].as_f64().unwrap_or(0.0) as f32;
                Vec3::new(at(0), at(1), at(2))
            })
            .collect();
        let find = |n: &str| {
            names
                .iter()
                .position(|x| x == n)
                .unwrap_or_else(|| panic!("the skeleton has no joint {n}"))
        };
        let arm = |s: &str| {
            let j = |n: &str| find(&format!("{n}.{s}"));
            let fingers = FINGERS.map(|f| [1, 2, 3].map(|k| j(&format!("{f}{k}"))));
            let hand = j("hand");
            let knuckles = (rest[fingers[1][0]] + rest[fingers[3][0]]) * 0.5;
            let finger = (knuckles - rest[hand]).normalize();
            let across = rest[fingers[1][0]] - rest[fingers[4][0]];
            let grip = (across - finger * across.dot(finger)).normalize();
            let bow = |f: [usize; 3]| (rest[f[1]] - rest[f[0]]).cross(rest[f[2]] - rest[f[1]]);
            Arm {
                clavicle: j("clavicle"),
                shoulder: j("shoulder"),
                upper: j("upperarm"),
                fore: j("forearm"),
                wrist: j("wrist"),
                hand,
                finger,
                grip,
                close: (bow(fingers[2]) + bow(fingers[3])).dot(grip).signum(),
                fingers,
            }
        };
        let leg = |s: &str| Leg {
            thigh: find(&format!("thigh.{s}")),
            shin: find(&format!("shin.{s}")),
            foot: find(&format!("foot.{s}")),
            toe: find(&format!("toe.{s}")),
        };
        Rig {
            arms: [arm("r"), arm("l")],
            legs: [leg("r"), leg("l")],
            spine: ["pelvis", "belly", "ribs", "chest", "neck", "head"].map(find),
            skirts: SKIRTS.map(|s| [1, 2].map(|k| find(&format!("skirt{k}.{s}")))),
            capes: ["r", "c", "l"].map(|s| [1, 2, 3].map(|k| find(&format!("cape{k}.{s}")))),
            weapon: find("weapon"),
            shield: find("shield"),
            bow: find("bow"),
            limbs: [find("limb.u"), find("limb.l")],
            string: find("string"),
            arrow: find("arrow"),
            names,
            rest,
        }
    }
}

/// How the things in the hands lie, in the world. What is not held is not drawn.
#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    /// Grip, direction of the point, and of the leading edge.
    pub weapon: Option<(Vec3, Vec3, Vec3)>,
    /// Fist, the way the shield faces, and its upward edge.
    pub shield: Option<(Vec3, Vec3, Vec3)>,
    pub bow: Option<HeldBow>,
    /// Lying by him rather than in his hands.
    pub dropped: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct HeldBow {
    pub at: Vec3,
    pub aim: Vec3,
    pub up: Vec3,
    /// Where the string is drawn to.
    pub nock: Vec3,
    /// 0 slack to 1 at full draw.
    pub draw: f32,
    pub arrow: bool,
    pub crossbow: bool,
}

/// Cloth that lags behind the body.
#[derive(Clone, Debug, Default)]
pub struct Cloth {
    lag: Vec3,
    speed: Vec3,
    flutter: f32,
}

impl Cloth {
    pub fn update(&mut self, vel: Vec3, dt: f32) {
        let n = (dt / 0.01).ceil().clamp(1.0, 10.0);
        for _ in 0..n as usize {
            let pull = (-vel * 0.052 - self.lag) * 70.0 - self.speed * 9.0;
            self.speed += pull * dt / n;
            self.lag += self.speed * dt / n;
        }
        self.lag = self.lag.clamp_length_max(0.6);
        self.flutter += dt * (2.2 + vel.length() * 1.1);
    }
}

/// Every joint's matrix for this body, relative to `origin`.
pub fn palette(
    body: &Body,
    held: &Held,
    cloth: &Cloth,
    seat: Option<Seat>,
    origin: Vec3,
) -> Vec<Mat4> {
    let r = rig();
    let j = &body.joints;
    let f = &body.frames;
    let n = r.rest.len();
    let mut rot = vec![Quat::IDENTITY; n];
    let mut pos = vec![Vec3::ZERO; n];
    let mut show = vec![true; n];
    let rest = |k: usize| r.rest[k];

    // The spine bends evenly from the hips to the chest.
    let [pelvis, belly, ribs, chest, neck, head] = r.spine;
    rot[pelvis] = f.hips;
    rot[belly] = f.hips.slerp(f.trunk, 0.35);
    rot[ribs] = f.hips.slerp(f.trunk, 0.7);
    rot[chest] = f.trunk;
    rot[neck] = f.trunk.slerp(f.head, 0.5);
    rot[head] = f.head;
    pos[pelvis] = j.pelvis;
    pos[belly] = pos[pelvis] + rot[pelvis] * (rest(belly) - rest(pelvis));
    pos[ribs] = pos[belly] + rot[belly] * (rest(ribs) - rest(belly));
    pos[chest] = j.chest;
    // What the bend leaves over between hips and chest, each joint takes a part of.
    let left = j.chest - (pos[ribs] + rot[ribs] * (rest(chest) - rest(ribs)));
    pos[belly] += left * 0.33;
    pos[ribs] += left * 0.67;
    pos[neck] = j.neck;
    pos[head] = pos[neck] + rot[neck] * (rest(head) - rest(neck));

    for (k, a) in r.arms.iter().enumerate() {
        let (s, e, w) = (j.shoulder[k], j.elbow[k], j.wrist[k]);
        pos[a.clavicle] = pos[chest] + rot[chest] * (rest(a.clavicle) - rest(chest));
        let collar = rest(a.shoulder) - rest(a.clavicle);
        rot[a.clavicle] = Quat::from_rotation_arc(
            (rot[chest] * collar).normalize(),
            (s - pos[a.clavicle]).normalize_or(Vec3::X),
        ) * rot[chest];
        let (ru, rf) = (rest(a.fore) - rest(a.upper), rest(a.wrist) - rest(a.fore));
        let (pu, pf) = (e - s, w - e);
        rot[a.upper] = frame(ru, rf, pu, pf);
        rot[a.fore] = frame(rf, -ru, pf, -pu);
        // The shoulder swings with the arm but does not roll with it.
        rot[a.shoulder] =
            Quat::from_rotation_arc((rot[chest] * ru).normalize(), pu.normalize_or(Vec3::NEG_Y))
                * rot[chest];
        rot[a.hand] = frame(a.finger, a.grip, f.fingers[k], f.grip[k]);
        let axis = rf.normalize();
        let roll = twist(rot[a.fore].inverse() * rot[a.hand], axis);
        rot[a.wrist] = rot[a.fore] * Quat::IDENTITY.slerp(roll, 0.75);
        pos[a.shoulder] = s;
        pos[a.upper] = s;
        pos[a.fore] = e;
        pos[a.wrist] = w;
        pos[a.hand] = w;
        let holds = if held.dropped {
            false
        } else if k == 0 {
            held.weapon.is_some() || held.bow.is_some()
        } else {
            held.shield.is_some() || held.bow.is_some() || held.weapon.is_some()
        };
        for (i, finger) in a.fingers.iter().enumerate() {
            let bends = match (i, holds) {
                (0, true) => [0.25, 0.45, 0.5],
                // An empty hand curls, the little finger most.
                (0, false) => [0.3, 0.3, 0.3],
                (_, true) => [0.95, 1.25, 0.65],
                (n, false) => {
                    let n = n as f32;
                    [0.3 + 0.08 * n, 0.45 + 0.07 * n, 0.3 + 0.04 * n]
                }
            };
            let mut turn = 0.0;
            let (mut up, mut at) = (a.hand, pos[a.hand]);
            for (b, &q) in finger.iter().enumerate() {
                at += rot[up] * (rest(q) - rest(up));
                turn += bends[b];
                let axis = if i == 0 {
                    (a.grip * 0.5 + a.finger * 0.6).normalize()
                } else {
                    a.grip
                };
                rot[q] = rot[a.hand] * Quat::from_axis_angle(axis, a.close * turn);
                pos[q] = at;
                up = q;
            }
        }
    }

    for (k, l) in r.legs.iter().enumerate() {
        let (h, n, a, t) = (j.hip[k], j.knee[k], j.foot[k], j.toe[k]);
        let (rt, rs) = (rest(l.shin) - rest(l.thigh), rest(l.foot) - rest(l.shin));
        // The knee's bend plane, held forward when the leg is straight.
        let ahead = f.hips * Vec3::NEG_Z;
        let knee = (n - (h + a) * 0.5).normalize_or(ahead) + ahead * 0.02;
        rot[l.thigh] = frame(rt, Vec3::NEG_Z, n - h, knee);
        rot[l.shin] = frame(rs, Vec3::NEG_Z, a - n, knee);
        let sole = rest(l.toe) - rest(l.foot);
        rot[l.foot] = frame(sole, Vec3::Y, t - a, Vec3::Y.lerp(n - a, 0.4));
        rot[l.toe] = rot[l.foot];
        pos[l.thigh] = h;
        pos[l.shin] = n;
        pos[l.foot] = a;
        pos[l.toe] = a + rot[l.foot] * sole;
    }

    // Skirts: each fall of cloth hangs, is carried by the leg nearest it, and lags.
    let inv = f.hips.inverse();
    let lag = inv * cloth.lag;
    for (k, s) in r.skirts.iter().enumerate() {
        let a = AZIMUTH[k].to_radians();
        let out = Vec3::new(a.sin(), 0.0, -a.cos());
        let mut push = lag * 0.9;
        push += out * 0.02 * (cloth.flutter * 1.3 + k as f32 * 1.7).sin();
        let mut low = lag * 0.6;
        // How far out the cloth must hang, a metre down, to clear the leg behind it: at the
        // thigh and at the shin.
        let (mut clear, mut clear_low) = (0.0f32, 0.0f32);
        for side in 0..2 {
            let sign = if side == 0 { 1.0 } else { -1.0 };
            let near = if out.x * sign > 0.0 { 1.0 } else { 0.45 };
            let bone = |a: Vec3, b: Vec3, ra: usize, rb: usize| {
                (inv * (b - a) - (rest(rb) - rest(ra))).dot(out) * near
            };
            let l = &r.legs[side];
            let thigh = bone(j.hip[side], j.knee[side], l.thigh, l.shin);
            let shin = bone(j.knee[side], j.foot[side], l.shin, l.foot);
            // A knee driven high lifts the cloth right up with it.
            clear = clear.max(thigh * (2.75 + 2.4 * thigh.max(0.0)));
            clear_low = clear_low.max((thigh + shin * 0.8) * 1.5);
        }
        let hangs = push.dot(out);
        push += out * (clear - hangs).max(0.0) * (clear * 20.0).clamp(0.0, 1.0);
        let hangs = low.dot(out);
        low += out * (clear_low - hangs).max(0.0) * (clear_low * 20.0).clamp(0.0, 1.0);
        if seat.is_some() {
            // Spread over the saddle and the rider's thighs.
            push = Vec3::new(
                out.x * 0.75,
                0.0,
                out.z * if out.z > 0.0 { 0.9 } else { 0.35 },
            );
            low = Vec3::new(out.x * 0.15, 0.0, out.z * 0.3);
        }
        let hang = |p: Vec3| {
            let down = (Vec3::NEG_Y
                * (1.0 - p.length() * 0.25 - (p.length() - 0.8).max(0.0) * 0.45).max(0.2)
                + p.clamp_length_max(1.3))
            .normalize();
            Quat::from_rotation_arc(Vec3::NEG_Y, down)
        };
        rot[s[0]] = f.hips * hang(push);
        rot[s[1]] = f.hips * hang(push * 0.55 + low);
        pos[s[0]] = pos[pelvis] + rot[pelvis] * (rest(s[0]) - rest(pelvis));
        pos[s[1]] = pos[s[0]] + rot[s[0]] * (rest(s[1]) - rest(s[0]));
    }

    // The cloak hangs from the shoulders and streams behind.
    let level = Quat::from_rotation_y({
        let d = f.trunk * Vec3::NEG_Z;
        (-d.x).atan2(-d.z)
    });
    let behind = (level.inverse() * cloth.lag).z.max(0.0);
    let aside = (level.inverse() * cloth.lag).x;
    for (k, c) in r.capes.iter().enumerate() {
        let mut up = chest;
        for (i, &q) in c.iter().enumerate() {
            let wave = 0.05 * (cloth.flutter * 1.7 - i as f32 * 1.1 + k as f32 * 0.8).sin();
            let mut lift = behind * (0.7 + 0.45 * i as f32) + wave * (0.4 + behind * 2.0);
            if seat.is_some() {
                lift = lift.max(if i == 0 { 0.1 } else { 0.55 });
            }
            let hang =
                level * Quat::from_rotation_x(-lift.min(1.2)) * Quat::from_rotation_z(aside * 0.5);
            // It cannot fall through a leaning back, and lies with him on the ground.
            let lies = 1.0 - ((f.trunk * Vec3::Y).y * 1.6).clamp(0.0, 1.0);
            let hang = hang.slerp(rot[chest], lies);
            rot[q] = if i == 0 {
                hang.slerp(rot[chest], 0.5)
            } else {
                hang
            };
            pos[q] = pos[up] + rot[up] * (rest(q) - rest(up));
            up = q;
        }
    }

    let mut place = |k: usize, it: Option<(Vec3, Quat)>| {
        if let Some((p, q)) = it {
            pos[k] = p;
            rot[k] = q;
        } else {
            show[k] = false;
        }
    };
    place(
        r.weapon,
        held.weapon
            .map(|(p, point, edge)| (p, frame(Vec3::Y, Vec3::X, point, edge))),
    );
    place(
        r.shield,
        held.shield
            .map(|(p, face, up)| (p, frame(Vec3::NEG_Z, Vec3::Y, face, up))),
    );
    let bow = held
        .bow
        .map(|b| (b, frame(Vec3::NEG_Z, Vec3::Y, b.aim, b.up)));
    place(r.bow, bow.map(|(b, q)| (b.at, q)));
    place(
        r.string,
        bow.map(|(b, q)| {
            // Where the string's middle was drawn, see dress.py.
            let middle = if b.crossbow {
                Vec3::new(0.0, 0.012, -0.33)
            } else {
                Vec3::Z * 0.095
            };
            (b.nock - q * middle, q)
        }),
    );
    for (k, sign) in [(0usize, 1.0f32), (1, -1.0)] {
        place(
            r.limbs[k],
            bow.map(|(b, q)| {
                // Limbs bend back about the ends of the grip.
                let (axis, root, most) = if b.crossbow {
                    (Vec3::Y * sign, Vec3::new(0.02 * sign, 0.0, -0.44), 0.32)
                } else {
                    (Vec3::X * sign, Vec3::new(0.0, 0.1 * sign, -0.05), 0.42)
                };
                let turn =
                    Quat::from_axis_angle(axis, if b.crossbow { -most } else { most } * b.draw);
                // The limb's rest position is its joint's, the grip's in the model.
                (b.at + q * (root - turn * root), q * turn)
            }),
        );
    }
    place(
        r.arrow,
        bow.filter(|(b, _)| b.arrow).map(|(b, q)| (b.nock, q)),
    );

    // Bow parts are modelled about the grip, not about their own joints.
    let grip = rest(r.bow);
    (0..n)
        .map(|k| {
            if !show[k] {
                return Mat4::from_scale(Vec3::ZERO);
            }
            let about = if r.limbs.contains(&k) { grip } else { rest(k) };
            Mat4::from_rotation_translation(rot[k], pos[k] - origin - rot[k] * about)
        })
        .collect()
}

/// Where a bow's string rests and its full draw, from the grip along the aim (behind is
/// negative), and a crossbow's.
pub fn string_rest(crossbow: bool, draw: f32) -> f32 {
    if crossbow {
        // Spanned, the string is held at the nut.
        0.34 - 0.32 * draw
    } else {
        -0.095 - 0.5 * draw
    }
}

/// A saddle's height above the ground for this figure's hips.
pub fn seat(height: f32, heading: f32, speed: f32, gait: f32) -> Seat {
    Seat {
        height,
        heading,
        pace: (speed.abs() / 8.0).min(1.0),
        beat: (gait / (2.0 * PI) * 2.6).fract(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::*;

    #[test]
    fn the_body_has_the_skeletons_proportions() {
        let r = rig();
        let len = |a: &str, b: &str| {
            let at = |n: &str| r.rest[r.names.iter().position(|x| x == n).unwrap()];
            at(a).distance(at(b))
        };
        for (got, want) in [
            (len("upperarm.r", "forearm.r"), UPPER_ARM),
            (len("forearm.r", "wrist.r"), FOREARM),
            (len("thigh.r", "shin.r"), THIGH),
            (len("shin.r", "foot.r"), SHIN),
        ] {
            assert!((got - want).abs() < 0.004, "{got} {want}");
        }
    }

    #[test]
    fn every_joint_stays_where_its_parent_puts_it() {
        let r = rig();
        let mut body = Body::default();
        let intent = Intent {
            pos: Vec3::new(3.0, 1.0, -2.0),
            vel: Vec3::new(1.0, 0.0, -2.0),
            yaw: 0.8,
            hands: [Vec3::new(0.3, 1.3, -0.4), Vec3::new(-0.2, 1.1, -0.3)],
            holds: [Some(Vec3::new(0.0, 0.7, -0.7)), None],
            ..Intent::default()
        };
        for _ in 0..60 {
            body.update(&intent, 1.0 / 60.0);
        }
        let m = palette(&body, &Held::default(), &Cloth::default(), None, Vec3::ZERO);
        let at = |n: &str| {
            let k = r.names.iter().position(|x| x == n).unwrap();
            m[k].transform_point3(r.rest[k])
        };
        assert!(at("hand.r").distance(body.joints.wrist[0]) < 1e-3);
        assert!(at("shin.l").distance(body.joints.knee[1]) < 1e-3);
        // Both ends of each bone agree on where the next joint is.
        for (a, b) in [
            ("upperarm.r", "forearm.r"),
            ("forearm.r", "wrist.r"),
            ("thigh.l", "shin.l"),
            ("shin.l", "foot.l"),
            ("ribs", "chest"),
            ("neck", "head"),
        ] {
            let ka = r.names.iter().position(|x| x == a).unwrap();
            let kb = r.names.iter().position(|x| x == b).unwrap();
            let d = m[ka].transform_point3(r.rest[kb]).distance(at(b));
            assert!(d < 0.05, "{a} -> {b}: {d}");
        }
        assert!(m.iter().all(|m| m.is_finite()));
    }
}
