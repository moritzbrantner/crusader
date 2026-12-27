//! The figure's skeleton posed by a [`Body`]: one matrix a joint, taking the model from its rest
//! pose to where it stands. Rest rotations are the identity (see art/figures/body.py), so a
//! joint's matrix is its world rotation about its rest position.

use crate::body::{Body, Seat};
use crate::cloth::Cloth;
use glam::{Mat3, Mat4, Quat, Vec3};
use std::f32::consts::PI;
use std::sync::OnceLock;

const FINGERS: [&str; 5] = ["thumb", "index", "middle", "ring", "little"];
const SKIRTS: [&str; 8] = ["fr", "rf", "rb", "br", "bl", "lb", "lf", "fl"];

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
    pub(crate) spine: [usize; 6],
    pub(crate) skirts: [[usize; 3]; 8],
    pub(crate) capes: [[usize; 3]; 3],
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
            skirts: SKIRTS.map(|s| [1, 2, 3].map(|k| find(&format!("skirt{k}.{s}")))),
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

/// A hand's fingers from the forefinger on, each joint's bend in degrees, and the thumb: how it
/// turns at the wrist, about the ways of the fingers, the palm and the thumb's side, and how its
/// two joints bend, radians.
#[derive(Clone, Copy)]
struct Clasp {
    fingers: [[f32; 3]; 4],
    thumb: [f32; 5],
}

/// Closed on a haft of 27 mm, by the haft's slant from square across the palm toward the
/// fingers. Found on the hand's own surface: every finger bends until it touches, and the thumb
/// comes round the other way onto the haft and the forefinger, short of a sword's guard.
const CLASPS: [(f32, Clasp); 6] = [
    clasp(
        -0.1,
        [
            [80.0, 8.0, 62.0],
            [75.0, 19.0, 75.0],
            [58.0, 20.0, 71.0],
            [21.0, 24.0, 38.0],
        ],
        [-0.98, -0.71, -0.17, 0.36, 0.66],
    ),
    clasp(
        0.1,
        [
            [79.0, 6.0, 68.0],
            [78.0, 17.0, 75.0],
            [72.0, 8.0, 70.0],
            [50.0, 11.0, 45.0],
        ],
        [-1.1, -0.5, -0.12, 0.22, 0.67],
    ),
    clasp(
        0.3,
        [
            [65.0, 21.0, 66.0],
            [80.0, 16.0, 73.0],
            [84.0, 2.0, 61.0],
            [79.0, 8.0, 35.0],
        ],
        [-1.0, -0.35, -0.13, 0.28, 0.56],
    ),
    clasp(
        0.5,
        [
            [44.0, 40.0, 58.0],
            [80.0, 20.0, 64.0],
            [80.0, 20.0, 40.0],
            [80.0, 20.0, 40.0],
        ],
        [-0.88, -0.25, -0.14, 0.37, 0.49],
    ),
    clasp(
        0.7,
        [
            [17.0, 44.0, 62.0],
            [78.0, 29.0, 50.0],
            [78.0, 29.0, 40.0],
            [78.0, 29.0, 40.0],
        ],
        [-0.78, -0.14, -0.18, 0.35, 0.52],
    ),
    clasp(
        0.84,
        [
            [4.0, 27.0, 68.0],
            [74.0, 41.0, 33.0],
            [74.0, 41.0, 33.0],
            [74.0, 41.0, 33.0],
        ],
        [-0.73, -0.02, -0.18, 0.29, 0.49],
    ),
];
/// With nothing in it: half open, the little finger bent most, the thumb by the forefinger.
const EASY: Clasp = Clasp {
    fingers: [
        [22.0, 30.0, 20.0],
        [27.0, 34.0, 22.0],
        [31.0, 38.0, 24.0],
        [36.0, 42.0, 26.0],
    ],
    thumb: [-0.01, 0.18, -0.24, 0.11, 0.1],
};
/// What the thumb's joints bend about, toward the fingers, the palm and the thumb's side.
const THUMB_BENDS: Vec3 = Vec3::new(-0.44, 0.82, 0.37);

const fn clasp(slant: f32, fingers: [[f32; 3]; 4], thumb: [f32; 5]) -> (f32, Clasp) {
    (slant, Clasp { fingers, thumb })
}

impl Clasp {
    fn on(slant: f32) -> Self {
        let n = CLASPS
            .iter()
            .rposition(|c| c.0 <= slant)
            .unwrap_or(0)
            .min(CLASPS.len() - 2);
        let (a, b) = (&CLASPS[n], &CLASPS[n + 1]);
        a.1.toward(&b.1, ((slant - a.0) / (b.0 - a.0)).clamp(0.0, 1.0))
    }

    fn toward(&self, o: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            fingers: std::array::from_fn(|n| {
                std::array::from_fn(|k| mix(self.fingers[n][k], o.fingers[n][k]))
            }),
            thumb: std::array::from_fn(|k| mix(self.thumb[k], o.thumb[k])),
        }
    }

    /// How each joint of each finger, the thumb first, is turned from the open hand's.
    fn turns(&self, a: &Arm) -> [[Quat; 3]; 5] {
        let palm = a.grip.cross(a.finger) * a.close;
        // The left hand is the right one in a mirror.
        let way = |v: Vec3| (a.finger * v.x + palm * v.y + a.grip * v.z) * a.close;
        let [x, y, z, first, second] = self.thumb;
        let root = Quat::from_scaled_axis(way(Vec3::new(x, y, z)));
        let axis = way(THUMB_BENDS).normalize();
        let middle = root * Quat::from_axis_angle(axis, first);
        let thumb = [root, middle, middle * Quat::from_axis_angle(axis, second)];
        let finger = |n: usize| {
            let mut turn = 0.0;
            self.fingers[n].map(|bend| {
                turn += bend.to_radians();
                Quat::from_axis_angle(a.grip, a.close * turn)
            })
        };
        [thumb, finger(0), finger(1), finger(2), finger(3)]
    }
}

/// Every joint's matrix for this body, relative to `origin`.
pub fn palette(body: &Body, held: &Held, cloth: &Cloth, origin: Vec3) -> Vec<Mat4> {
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
        let holds = if held.dropped { 0.0 } else { body.clasp[k] };
        let turns = EASY.toward(&Clasp::on(body.slant[k]), holds).turns(a);
        for (finger, turns) in a.fingers.iter().zip(turns) {
            let (mut up, mut at) = (a.hand, pos[a.hand]);
            for (&q, turn) in finger.iter().zip(turns) {
                at += rot[up] * (rest(q) - rest(up));
                rot[q] = rot[a.hand] * turn;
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

    // Coat and cloak go where their cloth fell.
    let falls = r.skirts.iter().chain(&r.capes).enumerate();
    for (i, joints) in falls {
        let (root, turn) = if i < r.skirts.len() {
            (pelvis, f.hips)
        } else {
            (chest, f.trunk)
        };
        let points = cloth.fall(i);
        let mut line = Vec3::NEG_Y;
        for (k, &q) in joints.iter().enumerate() {
            if k + 1 < joints.len() {
                line = rest(joints[k + 1]) - rest(q);
            }
            let out = (rest(q) - rest(root)).with_y(0.0).normalize_or(Vec3::Z);
            let to = points[k + 1] - points[k];
            let share = cloth.live_share();
            let fixed = pos[root] + turn * (rest(q) - rest(root));
            if share == 0.0 {
                rot[q] = turn;
                pos[q] = fixed;
            } else {
                let live = frame(line, out, to, turn * out);
                rot[q] = if share == 1.0 {
                    live
                } else {
                    turn.slerp(live, share)
                };
                pos[q] = fixed.lerp(points[k], share);
            }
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
    fn a_closed_hand_goes_round_what_it_holds() {
        let r = rig();
        for a in &r.arms {
            for slant in [-0.1f32, 0.0, 0.2, 0.4, 0.6, 0.84] {
                let palm = a.grip.cross(a.finger) * a.close;
                let haft = a.finger * slant.sin() + a.grip * slant.cos();
                let middle = a.finger * FIST + palm * PALM;
                let ends = Clasp::on(slant).turns(a).map(|t| t[1]);
                let mut round = [Vec3::ZERO; 5];
                for (n, (f, last)) in a.fingers.iter().zip(ends).enumerate() {
                    let turns = Clasp::on(slant).turns(a)[n];
                    let first = r.rest[f[0]] - r.rest[a.hand];
                    let second = first + turns[0] * (r.rest[f[1]] - r.rest[f[0]]);
                    let third = second + last * (r.rest[f[2]] - r.rest[f[1]]) - middle;
                    let along = third.dot(haft);
                    round[n] = third - haft * along;
                    let far = round[n].length();
                    assert!((0.014..0.045).contains(&far), "{slant} finger {n}: {far}");
                    // A sword's guard is 6 cm up.
                    assert!(n > 0 || along < 0.05, "{slant}: the thumb is at {along}");
                }
                // Over the palm's side of it, where the fingers come to meet it.
                assert!(round[0].dot(palm) > 0.01, "{slant}: {}", round[0]);
            }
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
        let mut cloth = Cloth::default();
        cloth.update(&body, None, 1.0, 1.0 / 60.0);
        let m = palette(&body, &Held::default(), &cloth, Vec3::ZERO);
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
