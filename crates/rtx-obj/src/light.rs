use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_mat::MaterialInfo;
use rtx_prim::F;
use rtx_prim::Point3;
use rtx_prim::RandState;
use rtx_prim::Vec3;
use rtx_prim::rand;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

pub mod light_kind {
    pub const QUAD: u32 = 0;
}

pub use rtx_mat::NOT_A_LIGHT;

const EPSILON_COS: F = 1e-6;

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Light {
    pub q: [F; 3],

    pub area: F,

    pub u: [F; 3],

    pub kind: u32,

    pub v: [F; 3],

    pub mat_kind: u32,

    pub norm: [F; 3],

    pub mat_index: u32,
}

unsafe impl Zeroable for Light {}
unsafe impl Pod for Light {}

const _: () = assert!(core::mem::size_of::<Light>() == 64);

impl Light {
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

#[derive(Clone, Copy, Default)]
pub struct LightSample {
    pub dir: Vec3,

    pub dist: F,

    pub pdf: F,

    pub index: usize,

    pub u: F,
    pub v: F,
}

#[derive(Default)]
pub struct Lights<'a> {
    pub lights: &'a [Light],

    count: usize,
}

impl<'a> Lights<'a> {
    pub fn new(lights: &'a [Light]) -> Self {
        Self {
            lights,
            count: lights.len(),
        }
    }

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

    pub fn sample(&self, state: &mut RandState, from: Point3) -> LightSample {
        if self.is_empty() {
            return LightSample::default();
        }

        let index = rand::rand_u32(state) as usize % self.count;
        let light = &self.lights[index];

        let mut sample = quad_sample(light, state, from);

        sample.index = index;
        sample.pdf /= self.count as F;

        sample
    }

    pub fn pdf(&self, index: usize, from: Point3, dir: Vec3, dist: F) -> F {
        if index >= self.count {
            return 0.;
        }

        quad_pdf(&self.lights[index], from, dir, dist) / self.count as F
    }
}

fn vec(v: [F; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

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
        pdf: quad_pdf(light, from, dir, dist),
        index: 0,
        u: a,
        v: b,
    }
}

fn quad_pdf(light: &Light, _from: Point3, dir: Vec3, dist: F) -> F {
    let cos_light = light.norm().dot(-dir);

    if cos_light <= EPSILON_COS || light.area <= 0. {
        return 0.;
    }

    dist * dist / (cos_light * light.area)
}
