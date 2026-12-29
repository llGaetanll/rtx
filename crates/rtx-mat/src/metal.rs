use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_prim::Vec3Ext;
use rtx_spectrum::Curve;
use rtx_spectrum::Spectrum;
use rtx_spectrum::Wavelengths;
use rtx_tex::TextureTable;

use crate::HitRecord;
use crate::Material;

/// A reflective surface, from a perfect mirror to a rough gloss.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct Metal {
    /// Reflected color.
    albedo: Curve,

    /// Radius of the random offset added to the reflection. Zero is a mirror.
    fuzz: F,
}

const _: () = assert!(core::mem::size_of::<Metal>() == 16);

impl Metal {
    pub const fn new(albedo: Curve, fuzz: F) -> Self {
        Self { albedo, fuzz }
    }
}

impl Material for Metal {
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
        let reflected = incoming.dir().reflect(hit.norm);
        let reflected = reflected.normalize() + self.fuzz * Vec3::rand_unit(state);

        *scattered = Ray::new(hit.p, reflected, incoming.time());
        *attenuation = self.albedo.at(wavelengths.micrometers);

        scattered.dir().dot(hit.norm) > 0.
    }
}
