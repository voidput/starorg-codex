//! Three numbers in metres and the few operations the crate needs.

use serde::{Deserialize, Serialize};

/// A point or an offset, metres.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec3(pub [f64; 3]);

impl Vec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self([x, y, z])
    }

    pub fn x(self) -> f64 {
        self.0[0]
    }

    pub fn y(self) -> f64 {
        self.0[1]
    }

    pub fn z(self) -> f64 {
        self.0[2]
    }

    pub fn dot(self, o: Self) -> f64 {
        self.x() * o.x() + self.y() * o.y() + self.z() * o.z()
    }

    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y() * o.z() - self.z() * o.y(),
            self.z() * o.x() - self.x() * o.z(),
            self.x() * o.y() - self.y() * o.x(),
        )
    }

    pub fn len(self) -> f64 {
        self.x().hypot(self.y()).hypot(self.z())
    }

    pub fn distance(self, o: Self) -> f64 {
        (self - o).len()
    }

    pub fn is_finite(self) -> bool {
        self.0.iter().all(|v| v.is_finite())
    }

    /// Length 1 in the same direction; `None` for a zero (or not finite) one.
    pub fn unit(self) -> Option<Self> {
        let l = self.len();
        (l.is_finite() && l > 0.0).then(|| self * (1.0 / l))
    }

    /// Turned about the z axis, counterclockwise seen from +z.
    pub fn rotate_z(self, degrees: f64) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Self::new(
            self.x() * c - self.y() * s,
            self.x() * s + self.y() * c,
            self.z(),
        )
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x() + o.x(), self.y() + o.y(), self.z() + o.z())
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x() - o.x(), self.y() - o.y(), self.z() - o.z())
    }
}

impl std::ops::Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self::new(self.x() * k, self.y() * k, self.z() * k)
    }
}
