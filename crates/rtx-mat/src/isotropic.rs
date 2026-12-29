use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;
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

/// A medium of constant density, such as smoke or fog, that scatters light equally in
/// every direction. It fills a solid primitive rather than covering its surface.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct Isotropic {
    /// The fraction of light kept at each scattering event.
    tex: TextureInfo,

    /// Average number of scattering events per unit of distance.
    density: F,

    /// Fills the type out to 16 bytes.
    _pad: F,
}

const _: () = assert!(core::mem::size_of::<Isotropic>() == 16);

impl Isotropic {
    pub const fn new(tex: TextureInfo, density: F) -> Self {
        Self {
            tex,
            density,
            _pad: 0.,
        }
    }

    pub fn density(&self) -> F {
        self.density
    }
}

impl Material for Isotropic {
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
        *scattered = Ray::new(hit.p, Vec3::rand_unit(state), incoming.time());
        *attenuation = tex_table.value(self.tex, wavelengths.micrometers, hit.u, hit.v, hit.p);

        true
    }
}
