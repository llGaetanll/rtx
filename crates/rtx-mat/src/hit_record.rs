use rtx_prim::F;
use rtx_prim::Point3;
use rtx_prim::Ray;
use rtx_prim::Vec3;

use crate::MaterialInfo;

/// The value of `HitRecord::light_index` for a surface that is not a light.
pub const NOT_A_LIGHT: u32 = u32::MAX;

/// Where and how a ray hit a surface, or scattered inside a medium.
#[derive(Clone)]
#[repr(C)]
pub struct HitRecord {
    /// The point that was hit.
    pub p: Point3,

    /// The unit surface normal there, facing against the ray.
    pub norm: Vec3,

    /// The material of the surface or medium.
    pub mat: MaterialInfo,

    /// The ray parameter at the hit.
    pub t: F,

    /// First surface coordinate of the hit.
    pub u: F,

    /// Second surface coordinate of the hit.
    pub v: F,

    /// Whether the ray arrived from the side the surface faces.
    pub front_face: bool,

    /// Index into the light buffer, or `NOT_A_LIGHT`.
    pub light_index: u32,

    /// Whether the ray scattered inside a medium rather than hitting a surface. `norm`
    /// and `front_face` are then not meaningful.
    pub medium: bool,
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
            medium: false,
        }
    }
}

impl HitRecord {
    /// Record the surface's outward normal, flipping it to face against the ray and
    /// noting which side was hit.
    pub fn set_norm(&mut self, ray: &Ray, norm: Vec3) {
        self.front_face = ray.dir().dot(norm) < 0.;
        self.norm = if self.front_face { norm } else { -norm };
    }
}
