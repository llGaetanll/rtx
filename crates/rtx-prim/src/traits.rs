#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

use crate::F;
use crate::PI;
use crate::RandState;
use crate::Range;
use crate::Vec3;
use crate::rand;

/// Random sampling and other helpers for `Vec3`.
pub trait Vec3Ext {
    /// A vector with each component drawn from `range`.
    fn rand_range(state: &mut RandState, range: Range<F>) -> Self;

    /// A unit vector, uniform over the sphere.
    fn rand_unit(state: &mut RandState) -> Self;

    /// A unit vector, uniform over the hemisphere around `normal`.
    fn rand_hemisphere(state: &mut RandState, normal: Vec3) -> Self;

    /// A point uniform over the unit disk in the XY plane.
    fn rand_unit_disk(state: &mut RandState) -> Self;

    /// Whether every component is close enough to zero to be unusable as a direction.
    fn near_zero(&self) -> bool;
}

impl Vec3Ext for Vec3 {
    fn rand_range(state: &mut RandState, range: Range<F>) -> Self {
        let x = rand::rand_f_range(state, range);
        let y = rand::rand_f_range(state, range);
        let z = rand::rand_f_range(state, range);

        Self::new(x, y, z)
    }

    fn rand_unit(state: &mut RandState) -> Self {
        let theta = 2.0 * PI * rand::rand_f(state);
        let z = rand::rand_f_range(state, Range::new(-1.0, 1.0));
        let r = (1.0 - z * z).sqrt();

        Vec3::new(r * theta.cos(), r * theta.sin(), z)
    }

    fn rand_hemisphere(state: &mut RandState, normal: Vec3) -> Self {
        let v = Self::rand_unit(state);

        if v.dot(normal) > 0. { v } else { -v }
    }

    fn rand_unit_disk(state: &mut RandState) -> Self {
        let theta = 2.0 * PI * rand::rand_f(state);
        let r = rand::rand_f(state).sqrt();

        Vec3::new(r * theta.cos(), r * theta.sin(), 0.0)
    }

    fn near_zero(&self) -> bool {
        const ERR: F = 1e-8;

        (self.x.abs() < ERR) && (self.y.abs() < ERR) && (self.z.abs() < ERR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rand_unit() {
        let mut state: RandState = 73;

        for _ in 0..1000 {
            let p = Vec3::rand_unit(&mut state);

            let len_squared = p.x * p.x + p.y * p.y + p.z * p.z;
            assert!(
                (len_squared - 1.0).abs() < 1e-6,
                "Point not on unit sphere: length^2 = {len_squared}"
            );
        }
    }

    #[test]
    fn test_rand_unit_disk() {
        let mut state: RandState = 12345;

        for _ in 0..1000 {
            let p = Vec3::rand_unit_disk(&mut state);

            assert_eq!(p.z, 0.0);

            let r_squared = p.x * p.x + p.y * p.y;
            assert!(
                r_squared <= 1.0,
                "Point outside unit disk: r^2 = {r_squared}"
            );

            assert!(r_squared > 0.0, "Point at origin");
        }
    }
}
