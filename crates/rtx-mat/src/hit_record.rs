use rtx_prim::F;
use rtx_prim::Point3;
use rtx_prim::Ray;
use rtx_prim::Vec3;

use crate::MaterialInfo;

pub const NOT_A_LIGHT: u32 = u32::MAX;

#[derive(Clone)]
#[repr(C)]
pub struct HitRecord {
    pub p: Point3,

    pub norm: Vec3,

    pub mat: MaterialInfo,

    pub t: F,

    pub u: F,

    pub v: F,

    pub front_face: bool,

    pub light_index: u32,
}

impl Default for HitRecord {
    fn default() -> Self {
        Self {
            p: Point3::default(),
            norm: Vec3::default(),
            mat: MaterialInfo::default(),
            t: 0.,
            u: 0.,
            v: 0.,
            front_face: false,
            light_index: NOT_A_LIGHT,
        }
    }
}

impl HitRecord {
    pub fn set_norm(&mut self, ray: &Ray, norm: Vec3) {
        self.front_face = ray.dir().dot(norm) < 0.;
        self.norm = if self.front_face { norm } else { -norm };
    }
}
