use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_mat::HitRecord;
use rtx_mat::MaterialInfo;
use rtx_prim::F;
use rtx_prim::PI;
use rtx_prim::Point3;
use rtx_prim::RandState;
use rtx_prim::Vec3;
use rtx_prim::rand;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

use crate::unit_sphere_surface;

/// The values of `Light::kind`. Integers rather than an enum because every bit pattern
/// of an uploaded type has to be valid.
pub mod light_kind {
    pub const QUAD: u32 = 0;
    pub const TRIANGLE: u32 = 1;
    pub const SPHERE: u32 = 2;
}

pub use rtx_mat::NOT_A_LIGHT;

/// Cosine at the light below which a sample is dropped as too grazing.
const EPSILON_COS: F = 1e-6;

/// An emitter that rays can be aimed at, as geometry in world space. It duplicates a
/// surface that is also in the scene as an instance.
///
/// Vectors are arrays because `Vec3` differs in size between the host and the
/// shader, and each is followed by a scalar to fill out its 16 byte alignment.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Light {
    /// Corner the two edges lead away from, or the center of a sphere.
    pub q: [F; 3],

    /// Surface area.
    pub area: F,

    /// First edge. A sphere has its radius in the first component instead.
    pub u: [F; 3],

    /// Which primitive this is, from `light_kind`.
    pub kind: u32,

    /// Second edge. Unused by a sphere.
    pub v: [F; 3],

    /// The `kind` of the material. See `Light::material`.
    pub mat_kind: u32,

    /// Unit normal of the side that emits. Unused by a sphere, which emits all around.
    pub norm: [F; 3],

    /// The `index` of the material. See `Light::material`.
    pub mat_index: u32,
}

// SAFETY: `repr(C)` over floats and integers, with no padding and every bit pattern
// valid.
unsafe impl Zeroable for Light {}
unsafe impl Pod for Light {}

const _: () = assert!(core::mem::size_of::<Light>() == 64);

impl Light {
    /// A parallelogram light with a corner at `q` and edges `u` and `v`, emitting along
    /// `u` cross `v`.
    pub fn quad(q: Point3, u: Vec3, v: Vec3, material: MaterialInfo) -> Self {
        let cross = u.cross(v);
        let norm = cross.normalize();

        Self {
            q: [q.x, q.y, q.z],
            area: cross.length(),
            u: [u.x, u.y, u.z],
            kind: light_kind::QUAD,
            v: [v.x, v.y, v.z],
            mat_kind: material.kind,
            norm: [norm.x, norm.y, norm.z],
            mat_index: material.index,
        }
    }

    /// A triangle light, emitting from the side that sees `a`, `b` and `c` in
    /// counterclockwise order.
    pub fn triangle(a: Point3, b: Point3, c: Point3, material: MaterialInfo) -> Self {
        let ab = b - a;
        let ac = c - a;
        let cross = ab.cross(ac);
        let norm = cross.normalize();

        Self {
            q: [a.x, a.y, a.z],
            area: cross.length() / 2.,
            u: [ab.x, ab.y, ab.z],
            kind: light_kind::TRIANGLE,
            v: [ac.x, ac.y, ac.z],
            mat_kind: material.kind,
            norm: [norm.x, norm.y, norm.z],
            mat_index: material.index,
        }
    }

    /// A sphere light, emitting outwards.
    pub fn sphere(center: Point3, radius: F, material: MaterialInfo) -> Self {
        Self {
            q: [center.x, center.y, center.z],
            area: 4. * PI * radius * radius,
            u: [radius, 0., 0.],
            kind: light_kind::SPHERE,
            v: [0.; 3],
            mat_kind: material.kind,
            norm: [0.; 3],
            mat_index: material.index,
        }
    }

    /// The material of the light's surface.
    pub fn material(&self) -> MaterialInfo {
        MaterialInfo {
            kind: self.mat_kind,
            index: self.mat_index,
        }
    }

    pub fn norm(&self) -> Vec3 {
        vec(self.norm)
    }
}

/// A point picked on a light, as seen from the point being lit.
#[derive(Clone, Copy, Default)]
pub struct LightSample {
    /// Unit vector towards the light.
    pub dir: Vec3,

    /// Distance to the sampled point.
    pub dist: F,

    /// Probability density per unit solid angle, including the choice of light. Zero
    /// when the sample carries no light, so check before dividing.
    pub pdf: F,

    /// Which light was picked.
    pub index: usize,

    /// Surface coordinates of the sampled point.
    pub u: F,
    pub v: F,
}

/// The lights of a scene.
#[derive(Default)]
pub struct Lights<'a> {
    pub lights: &'a [Light],

    /// Number of real entries in `lights`.
    count: usize,
}

impl<'a> Lights<'a> {
    pub fn new(lights: &'a [Light]) -> Self {
        Self {
            lights,
            count: lights.len(),
        }
    }

    /// The first `count` entries of a buffer that may be longer. The count is kept
    /// separately because rust-gpu cannot compile slicing by a range.
    pub fn bounded(lights: &'a [Light], count: usize) -> Self {
        let count = if count < lights.len() {
            count
        } else {
            lights.len()
        };

        Self { lights, count }
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Pick a light uniformly and a point on it, to light the point `from`. The density is
    /// zero when there are no lights or `from` cannot see the emitting side.
    pub fn sample(&self, state: &mut RandState, from: Point3) -> LightSample {
        if self.is_empty() {
            return LightSample::default();
        }

        let index = rand::rand_u32(state) as usize % self.count;
        let light = &self.lights[index];

        let mut sample = match light.kind {
            light_kind::QUAD => quad_sample(light, state, from),
            light_kind::SPHERE => sphere_sample(light, state, from),
            _ => triangle_sample(light, state, from),
        };

        sample.index = index;
        sample.pdf /= self.count as F;

        sample
    }

    /// The density `sample` has at `from` for picking direction `dir`, which reaches light
    /// `index` at distance `dist`. Zero when `index` is not a light.
    pub fn pdf(&self, index: usize, from: Point3, dir: Vec3, dist: F) -> F {
        if index >= self.count {
            return 0.;
        }

        let light = &self.lights[index];

        let pdf = match light.kind {
            light_kind::QUAD => quad_pdf(light, dir, dist),
            light_kind::SPHERE => sphere_pdf(light, from),
            _ => triangle_pdf(light, dir, dist),
        };

        pdf / self.count as F
    }
}

fn vec(v: [F; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

/// A uniformly chosen point on a parallelogram light, as seen from `from`.
fn quad_sample(light: &Light, state: &mut RandState, from: Point3) -> LightSample {
    let a = rand::rand_f(state);
    let b = rand::rand_f(state);

    let on_light = vec(light.q) + a * vec(light.u) + b * vec(light.v);
    let to_light = on_light - from;

    let dist_squared = to_light.length_squared();
    if dist_squared <= 0. {
        return LightSample::default();
    }

    let dist = dist_squared.sqrt();
    let dir = to_light / dist;

    LightSample {
        dir,
        dist,
        pdf: quad_pdf(light, dir, dist),
        index: 0,
        u: a,
        v: b,
    }
}

/// The density `quad_sample` has for picking `dir`, which reaches the light at
/// distance `dist`. Zero from behind the light or at a grazing angle.
fn quad_pdf(light: &Light, dir: Vec3, dist: F) -> F {
    let cos_light = light.norm().dot(-dir);

    if cos_light <= EPSILON_COS || light.area <= 0. {
        return 0.;
    }

    dist * dist / (cos_light * light.area)
}

/// A uniformly chosen point on a triangle light, as seen from `from`.
fn triangle_sample(light: &Light, state: &mut RandState, from: Point3) -> LightSample {
    let mut u = rand::rand_f(state);
    let mut v = rand::rand_f(state);

    if u + v > 1. {
        u = 1. - u;
        v = 1. - v;
    }

    let to_light = vec(light.q) + u * vec(light.u) + v * vec(light.v) - from;

    let dist = to_light.length();
    if dist <= 0. {
        return LightSample::default();
    }

    let dir = to_light / dist;

    LightSample {
        dir,
        dist,
        pdf: triangle_pdf(light, dir, dist),
        index: 0,
        u,
        v,
    }
}

/// The density `triangle_sample` has for picking `dir`, which reaches the light at
/// distance `dist`. Zero from behind the light or at a grazing angle.
fn triangle_pdf(light: &Light, dir: Vec3, dist: F) -> F {
    let cos_light = light.norm().dot(-dir);

    if cos_light <= EPSILON_COS || light.area <= 0. {
        return 0.;
    }

    dist * dist / (cos_light * light.area)
}

/// One minus the cosine of the angle from the center of a sphere light to its edge, as
/// seen from `from`. Zero from inside the sphere.
fn sphere_cone(light: &Light, from: Point3) -> F {
    let radius = light.u[0];
    let sin_squared = radius * radius / (vec(light.q) - from).length_squared();

    if sin_squared >= 1. {
        return 0.;
    }

    // Subtracting the cosine from one directly would lose a small sphere to rounding.
    sin_squared / (1. + (1. - sin_squared).sqrt())
}

/// A point on a sphere light, chosen uniformly from the disc it appears as from `from`.
fn sphere_sample(light: &Light, state: &mut RandState, from: Point3) -> LightSample {
    let cone = sphere_cone(light, from);
    if cone <= 0. {
        return LightSample::default();
    }

    let to_center = vec(light.q) - from;
    let center_dist = to_center.length();
    let w = to_center / center_dist;

    let one_minus_cos = rand::rand_f(state) * cone;
    let cos = 1. - one_minus_cos;
    let sin_squared = one_minus_cos * (1. + cos);
    let phi = 2. * PI * rand::rand_f(state);

    let side = if w.x.abs() > 0.9 { Vec3::Y } else { Vec3::X };
    let s = w.cross(side).normalize();
    let t = w.cross(s);
    let dir = (w * cos + (s * phi.cos() + t * phi.sin()) * sin_squared.sqrt()).normalize();

    let radius = light.u[0];
    let half_chord = (radius * radius - center_dist * center_dist * sin_squared)
        .max(0.)
        .sqrt();
    let dist = center_dist * cos - half_chord;

    let mut surface = HitRecord::default();
    unit_sphere_surface(
        ((from + dir * dist - vec(light.q)) / radius).normalize(),
        &mut surface,
    );

    LightSample {
        dir,
        dist,
        pdf: sphere_pdf(light, from),
        index: 0,
        u: surface.u,
        v: surface.v,
    }
}

/// The density `sphere_sample` has for every direction that reaches the light from
/// `from`. Zero from inside the sphere.
fn sphere_pdf(light: &Light, from: Point3) -> F {
    let cone = sphere_cone(light, from);

    if cone <= 0. {
        return 0.;
    }

    1. / (2. * PI * cone)
}
