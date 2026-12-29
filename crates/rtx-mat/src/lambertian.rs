use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_prim::Vec3Ext;
use rtx_spectrum::Spectrum;
use rtx_spectrum::Wavelengths;
use rtx_tex::Texture;
use rtx_tex::TextureInfo;
use rtx_tex::TextureTable;

use crate::HitRecord;
use crate::Material;

/// A matte surface, scattering in proportion to the cosine from its normal.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct Lambertian {
    tex: TextureInfo,
}

impl Lambertian {
    pub const fn from_texture(tex: TextureInfo) -> Self {
        Self { tex }
    }
}

impl Material for Lambertian {
    fn scatter(
        &self,
        state: &mut RandState,
        tex_table: &TextureTable<'_>,
        wavelengths: &mut Wavelengths,
        incoming: &Ray,
        hit: &HitRecord,
        scattered: &mut Ray,
        attenuation: &mut Spectrum,
    ) -> bool {
        let mut scatter_dir = hit.norm + Vec3::rand_unit(state);

        if scatter_dir.near_zero() {
            scatter_dir = hit.norm;
        }

        *scattered = Ray::new(hit.p, scatter_dir, incoming.time());
        *attenuation = tex_table.value(self.tex, wavelengths.micrometers, hit.u, hit.v, hit.p);

        true
    }
}
