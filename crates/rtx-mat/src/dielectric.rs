use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::Color;
use rtx_prim::F;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_prim::rand;
use rtx_tex::TextureTable;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

use crate::HitRecord;
use crate::Material;

/// A clear material, such as glass, that reflects or refracts without tinting.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct Dielectric {
    /// Index of refraction, relative to the surrounding medium.
    r: F,
}

impl Default for Dielectric {
    fn default() -> Self {
        Self { r: 1.0 }
    }
}

impl Dielectric {
    pub fn new(r: F) -> Self {
        Self { r }
    }

    /// Schlick's approximation of the reflectance at an angle with cosine `cos`.
    fn schlick(cos: F, r: F) -> F {
        let r0 = (1. - r) / (1. + r);
        let r0 = r0 * r0;

        r0 + (1. - r0) * (1. - cos).powi(5)
    }
}

impl Material for Dielectric {
    fn is_specular(&self, _rec: &HitRecord) -> bool {
        true
    }

    fn scatter(
        &self,
        state: &mut RandState,
        _tex_table: &TextureTable<'_>,
        incoming: &Ray,
        hit: &HitRecord,
        scattered: &mut Ray,
        attenuation: &mut Color,
    ) -> bool {
        let r = if hit.front_face { 1.0 / self.r } else { self.r };

        let unit_dir = incoming.dir().normalize();

        let cos_theta = (-unit_dir).dot(hit.norm).min(1.);
        let sin_theta = (1. - cos_theta * cos_theta).sqrt();

        let cannot_refract = r * sin_theta > 1.0;
        let d: F = rand::rand_f(state);
        let dir = if cannot_refract || Self::schlick(cos_theta, r) > d {
            unit_dir.reflect(hit.norm)
        } else {
            unit_dir.refract(hit.norm, r)
        };

        *scattered = Ray::new(hit.p, dir, incoming.time());
        *attenuation = Color::new(1., 1., 1.);

        true
    }
}
