//! The functions a processor or a system library may each compute in its own way, here from the
//! same code everywhere, so that a battle comes out alike to the bit on a server and in a browser.
//! The standard library's (`f32::sin` and the like) are refused in this crate by `clippy.toml`,
//! and so is turning by a `Quat`, whose sums a vector unit takes in another order.

use glam::Vec3;

pub trait Exact {
    fn sine(self) -> Self;
    fn cosine(self) -> Self;
    fn sine_cosine(self) -> (Self, Self)
    where
        Self: Sized;
    /// The angle of the point (`x`, `self`).
    fn angle(self, x: Self) -> Self;
    fn arctangent(self) -> Self;
    fn power(self, by: Self) -> Self;
    fn exponential(self) -> Self;
}

impl Exact for f32 {
    fn sine(self) -> f32 {
        libm::sinf(self)
    }

    fn cosine(self) -> f32 {
        libm::cosf(self)
    }

    fn sine_cosine(self) -> (f32, f32) {
        libm::sincosf(self)
    }

    fn angle(self, x: f32) -> f32 {
        libm::atan2f(self, x)
    }

    fn arctangent(self) -> f32 {
        libm::atanf(self)
    }

    fn power(self, by: f32) -> f32 {
        libm::powf(self, by)
    }

    fn exponential(self) -> f32 {
        libm::expf(self)
    }
}

/// A turn about the upright axis.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    sine: f32,
    cosine: f32,
}

impl Turn {
    pub fn by(yaw: f32) -> Self {
        let (sine, cosine) = yaw.sine_cosine();
        Self { sine, cosine }
    }

    pub fn inverse(self) -> Self {
        Self {
            sine: -self.sine,
            ..self
        }
    }
}

impl std::ops::Mul<Vec3> for Turn {
    type Output = Vec3;

    fn mul(self, v: Vec3) -> Vec3 {
        Vec3::new(
            self.cosine * v.x + self.sine * v.z,
            v.y,
            self.cosine * v.z - self.sine * v.x,
        )
    }
}

#[test]
fn a_turn_is_the_quaternions() {
    let v = Vec3::new(0.3, -1.2, 2.5);
    for k in -20..20 {
        let yaw = k as f32 * 0.37;
        let q = glam::Quat::from_rotation_y(yaw);
        #[allow(clippy::disallowed_methods)]
        let expected = q.mul_vec3(v);
        assert!((Turn::by(yaw) * v).distance(expected) < 1e-5);
        assert!((Turn::by(yaw).inverse() * expected).distance(v) < 1e-5);
    }
}
