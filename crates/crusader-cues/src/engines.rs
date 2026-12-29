//! The siege engines at work: where the parts of each stand while its arm throws, swings out,
//! is wound down again and waits loaded. The simulation launches a stone and knows a reload; the
//! rest follows from the time since. The parts are pieces of the scenery kit
//! (`art/scenery/kit.py`), which names the same measures.

use std::f32::consts::{FRAC_PI_2, PI};

use crusader_sim::layout::{Layout, PropKind};
use crusader_sim::siege::Stone;
use crusader_sim::terrain::Terrain;
use glam::{Mat4, Quat, Vec3};

/// An engine's measures in its own frame (metres, thrown toward +z), and how it moves. Angles
/// lift the arm's long end, which points behind the engine at zero.
struct Build {
    frame: &'static str,
    arm: &'static str,
    axle: Vec3,
    length: f32,
    /// Where the drum turns that winds the arm down.
    drum: Vec3,
    cocked: f32,
    /// The angle it lets go at, and the seconds from the launch until then.
    release: f32,
    swing: f32,
    /// When the crew begins to wind, has it down, and has laid the next stone.
    wind: (f32, f32),
    loaded: f32,
}

const TREBUCHET: Build = Build {
    frame: "trebuchet",
    arm: "trebuchet_arm",
    axle: Vec3::new(0.0, 4.95, 0.0),
    length: 7.0,
    drum: Vec3::new(0.0, 0.92, -2.7),
    cocked: -0.53,
    release: 1.6,
    swing: 1.0,
    wind: (5.5, 13.0),
    loaded: 14.2,
};
/// From the axle to the weight's hinge, on the arm's short side.
const HINGE: f32 = 1.9;
/// The sling's cords, and where its pouch lies in the trough.
const TROUGH: Vec3 = Vec3::new(0.0, 0.56, -1.3);

const MANGONEL: Build = Build {
    frame: "mangonel",
    arm: "mangonel_arm",
    axle: Vec3::new(0.0, 0.62, 0.05),
    length: 2.25,
    drum: Vec3::new(0.0, 0.7, -1.5),
    cocked: 0.23,
    release: 1.35,
    swing: 0.2,
    wind: (2.4, 7.6),
    loaded: 8.6,
};

/// Seconds a stone takes from where its engine lets it go onto the course the simulation
/// flies it on.
const JOIN: f32 = 1.3;

/// A piece of the scenery kit and where it stands in the world.
pub type Part = (&'static str, Mat4);

/// Every piece an engine is made of.
pub const PIECES: [&str; 9] = [
    "trebuchet",
    "trebuchet_arm",
    "trebuchet_weight",
    "sling_pouch",
    "mangonel",
    "mangonel_arm",
    "windlass",
    "cord",
    "boulder4",
];

struct Engine {
    heavy: bool,
    foot: Vec3,
    frame: Mat4,
    /// When it last threw.
    fired: Option<f32>,
}

/// The engines of a field.
#[derive(Default)]
pub struct Engines(Vec<Engine>);

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `angle` round from straight behind, up over the engine.
fn away(angle: f32) -> Vec3 {
    Vec3::new(0.0, angle.sin(), -angle.cos())
}

/// A cord from `a` to `b`: the kit's is a metre long along y.
fn cord(a: Vec3, b: Vec3) -> Mat4 {
    let d = b - a;
    Mat4::from_scale_rotation_translation(
        Vec3::new(1.0, d.length().max(0.01), 1.0),
        Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y)),
        a,
    )
}

/// An engine's pose `t` seconds after it threw.
struct Pose {
    arm: f32,
    /// The sling's pouch.
    pouch: Vec3,
    drum: f32,
    /// How far the weight swings from plumb.
    weight: f32,
    /// Whether the rope to the drum is fast, and a stone lies ready or on its way.
    fast: bool,
    stone: bool,
}

impl Build {
    fn heavy(&self) -> bool {
        self.length > 5.0
    }

    fn tip(&self, arm: f32) -> Vec3 {
        self.axle + away(arm) * self.length
    }

    fn arm(&self, t: f32) -> f32 {
        if t < self.swing {
            return self.cocked + (self.release - self.cocked) * (t / self.swing).powf(2.2);
        }
        let on = t - self.swing;
        let free = if self.heavy() {
            // The long arm rocks past upright until the weight hangs still.
            FRAC_PI_2 + (0.03 + 0.62 * (2.5 * on).sin()) * (-0.62 * on).exp()
        } else {
            // It drives into the padded beam and shakes.
            1.54 - 0.19 * (-9.0 * on).exp() * (30.0 * on).cos().abs()
        };
        let wound = smooth((t - self.wind.0) / (self.wind.1 - self.wind.0));
        free + (self.cocked - free) * wound
    }

    fn pose(&self, since: Option<f32>) -> Pose {
        let t = since.unwrap_or(f32::MAX).min(self.loaded + 1.0);
        let arm = self.arm(t);
        let tip = self.tip(arm);
        let wound = smooth((t - self.wind.0) / (self.wind.1 - self.wind.0));
        let pouch = if self.heavy() {
            let start = TROUGH - self.tip(self.cocked);
            let reach = start.length();
            // The sling's angle from straight ahead of the tip, down, behind and over it.
            let first = (-start.y).atan2(start.z);
            let last = 1.5 * PI + 0.1;
            let on = t - self.swing;
            let angle = if on < 0.0 {
                first + (last - first) * (t / self.swing).powf(1.8)
            } else {
                // Empty, it falls and hangs from the tip.
                let fall = 1.0 - (-2.4 * on).exp();
                last + (2.5 * PI - last) * fall + 0.35 * (4.0 * on).sin() * (-0.8 * on).exp()
            };
            let mut p = tip + Vec3::new(0.0, -angle.sin(), angle.cos()) * reach;
            p = p.lerp(TROUGH, smooth((wound - 0.5) * 2.0));
            p.with_y(p.y.max(TROUGH.y))
        } else {
            // The spoon holds the stone against the arm's upper side.
            tip + Vec3::new(0.0, arm.cos(), arm.sin()) * 0.2
        };
        Pose {
            arm,
            pouch,
            drum: wound * 26.0,
            weight: 0.17 * (3.0 * t).sin() * (1.0 - (-3.0 * t).exp()) * (-0.4 * t).exp(),
            fast: t < 0.02 || t > self.wind.0,
            stone: t < self.swing || t > self.loaded,
        }
    }
}

impl Engine {
    fn build(&self) -> &'static Build {
        if self.heavy { &TREBUCHET } else { &MANGONEL }
    }

    fn since(&self, time: f32) -> Option<f32> {
        self.fired.map(|f| (time - f).max(0.0))
    }
}

/// How large the kit's boulder is drawn as a stone of either engine.
fn size(heavy: bool) -> f32 {
    if heavy { 0.3 } else { 0.18 }
}

fn stone_at(p: Vec3, heavy: bool, turn: Quat) -> Mat4 {
    let r = size(heavy);
    // The kit's boulder stands on its foot.
    Mat4::from_scale_rotation_translation(Vec3::splat(r), turn, p)
        * Mat4::from_translation(Vec3::Y * -0.6)
}

impl Engines {
    pub fn new(layout: &Layout, terrain: &Terrain) -> Self {
        let engines = layout.props.iter().filter_map(|p| {
            let heavy = match p.kind {
                PropKind::Trebuchet => true,
                PropKind::Mangonel => false,
                _ => return None,
            };
            let up = Vec3::Y.lerp(terrain.normal(p.pos.x, p.pos.z), 0.8);
            let turn =
                Quat::from_rotation_arc(Vec3::Y, up.normalize()) * Quat::from_rotation_y(p.yaw);
            Some(Engine {
                heavy,
                foot: p.pos,
                frame: Mat4::from_scale_rotation_translation(Vec3::splat(p.scale), turn, p.pos),
                fired: None,
            })
        });
        Self(engines.collect())
    }

    /// All there is to draw at `time`: the engines and the `stone` one of them threw.
    pub fn at_work(&mut self, stone: Option<Stone>, time: f32) -> Vec<Part> {
        self.watch(stone);
        let mut parts = self.parts(time);
        parts.extend(stone.map(|s| ("boulder4", self.flying(s, time))));
        parts
    }

    /// Notes which engine threw `stone`.
    fn watch(&mut self, stone: Option<Stone>) {
        let Some(stone) = stone else { return };
        let threw = self
            .0
            .iter_mut()
            .filter(|e| e.heavy == stone.heavy)
            .min_by(|a, b| {
                let far = |e: &Engine| e.foot.distance_squared(stone.from);
                far(a).total_cmp(&far(b))
            });
        if let Some(engine) = threw {
            engine.fired = Some(stone.launched);
        }
    }

    /// Every part of every engine at `time`, the stones waiting on them too.
    fn parts(&self, time: f32) -> Vec<Part> {
        let mut out = Vec::new();
        for engine in &self.0 {
            let b = engine.build();
            let pose = b.pose(engine.since(time));
            let place = |at: Vec3, turn: f32| {
                engine.frame * Mat4::from_translation(at) * Mat4::from_rotation_x(turn)
            };
            out.push((b.frame, engine.frame));
            out.push((b.arm, place(b.axle, pose.arm)));
            out.push(("windlass", place(b.drum, -pose.drum)));
            let tip = b.tip(pose.arm);
            if engine.heavy {
                let hinge = b.axle - away(pose.arm) * HINGE;
                out.push(("trebuchet_weight", place(hinge, pose.weight)));
                let up = (tip - pose.pouch).normalize_or(Vec3::Y);
                let turn = Quat::from_rotation_arc(Vec3::Y, up);
                let pouch = Mat4::from_rotation_translation(turn, pose.pouch);
                out.push(("sling_pouch", engine.frame * pouch));
                for side in [-0.34, 0.34] {
                    let edge = pouch.transform_point3(Vec3::new(side, 0.06, 0.0));
                    out.push(("cord", engine.frame * cord(edge, tip)));
                }
            }
            if pose.fast {
                let hook = b.axle + away(pose.arm) * (b.length - 0.35);
                out.push(("cord", engine.frame * cord(b.drum, hook)));
            }
            if pose.stone && engine.since(time).is_none_or(|t| t > b.swing) {
                let at = engine.frame.transform_point3(pose.pouch);
                out.push(("boulder4", stone_at(at, engine.heavy, Quat::IDENTITY)));
            }
        }
        out
    }

    /// Where `stone` is seen: carried round by its engine until it lets go, then onto the course
    /// the simulation flies it on.
    fn flying(&self, stone: Stone, time: f32) -> Mat4 {
        let course = |time: f32| stone.position(time);
        let engine = self
            .0
            .iter()
            .find(|e| e.heavy == stone.heavy && e.fired == Some(stone.launched));
        let t = time - stone.launched;
        let at = match engine {
            Some(engine) => {
                let b = engine.build();
                let held = |t: f32| engine.frame.transform_point3(b.pose(Some(t)).pouch);
                if t < b.swing {
                    held(t)
                } else {
                    let go = stone.launched + b.swing;
                    let speed = (course(go + 0.05) - course(go)) / 0.05;
                    let on = held(b.swing - 1e-3) + speed * (time - go);
                    on.lerp(course(time), smooth((time - go) / JOIN))
                }
            }
            None => course(time),
        };
        stone_at(at, stone.heavy, Quat::from_rotation_x(t * 4.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crusader_sim::maps::{MapId, spec};

    fn field() -> (Engines, Stone) {
        let spec = spec(MapId::Kerak);
        let terrain = Terrain::generate(&spec);
        let engines = Engines::new(&crusader_sim::layout::build(&spec, &terrain), &terrain);
        let heavy = engines.0.iter().find(|e| e.heavy).expect("a trebuchet");
        let stone = Stone {
            from: heavy.foot + Vec3::Y * 6.0,
            target: heavy.foot + heavy.frame.transform_vector3(Vec3::Z) * 140.0,
            launched: 40.0,
            heavy: true,
        };
        (engines, stone)
    }

    #[test]
    fn a_stone_leaves_the_sling_without_a_jump_and_lands_where_the_simulation_says() {
        let (mut engines, stone) = field();
        for (name, _) in engines.at_work(Some(stone), stone.launched) {
            assert!(PIECES.contains(&name), "{name}");
        }
        let at = |time: f32| engines.flying(stone, time).transform_point3(Vec3::Y * 0.6);
        let mut before = at(stone.launched);
        for k in 1..=550 {
            let now = at(stone.launched + k as f32 * 0.01);
            assert!(before.distance(now) < 0.9, "jumped at {k}: {before} {now}");
            before = now;
        }
        assert!(before.distance(stone.target) < 0.01);
    }

    #[test]
    fn an_engine_is_ready_again_when_the_battery_is() {
        for (build, reload) in [(TREBUCHET, 16.0), (MANGONEL, 10.0)] {
            let (rest, ready) = (build.pose(None), build.pose(Some(reload)));
            assert!(ready.stone && (ready.arm - rest.arm).abs() < 1e-4);
            assert!(ready.pouch.distance(rest.pouch) < 0.01);
            // Nothing leaps between two frames, but as fast as a throw is.
            for k in 1..(reload * 60.0) as usize {
                let [a, b] = [k - 1, k].map(|k| build.pose(Some(k as f32 / 60.0)));
                assert!((a.arm - b.arm).abs() < 0.25, "{} at {k}", build.frame);
                let leap = b.pouch.distance(a.pouch);
                assert!(
                    a.pouch.y > 0.4 && leap < 1.8,
                    "{} {leap} at {k}",
                    build.frame
                );
            }
        }
    }
}
