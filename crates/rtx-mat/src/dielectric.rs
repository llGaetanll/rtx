use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_prim::rand;
use rtx_spectrum::Spectrum;
use rtx_spectrum::Wavelengths;
use rtx_tex::TextureTable;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

use crate::HitRecord;
use crate::Material;

/// Wavelength at which `Dielectric::r` is given, in micrometers.
const REFERENCE: F = 0.5876;

/// A clear material, such as glass, that reflects or refracts without tinting.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct Dielectric {
    /// Index of refraction at `REFERENCE`, relative to the surrounding medium.
    r: F,

    /// How much the index varies with wavelength: Cauchy's B coefficient, in square
    /// micrometers. Unless it is zero, a path that scatters keeps only one wavelength.
    dispersion: F,
}

impl Dielectric {
    pub const fn new(r: F, dispersion: F) -> Self {
        Self { r, dispersion }
    }

    /// Index of refraction at a wavelength, by Cauchy's equation.
    fn index_at(&self, micrometers: F) -> F {
        self.r + self.dispersion * (1. / (micrometers * micrometers) - 1. / (REFERENCE * REFERENCE))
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
        wavelengths: &mut Wavelengths,
        incoming: &Ray,
        hit: &HitRecord,
        scattered: &mut Ray,
        attenuation: &mut Spectrum,
    ) -> bool {
        *attenuation = Spectrum::ONE;

        let index = if self.dispersion > 0. {
            *attenuation = wavelengths.isolate();
            self.index_at(wavelengths.primary())
        } else {
            self.r
        };
        let r = if hit.front_face { 1.0 / index } else { index };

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

        true
    }
}
