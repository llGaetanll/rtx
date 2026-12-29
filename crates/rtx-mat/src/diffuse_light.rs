use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::RandState;
use rtx_spectrum::Spectrum;
use rtx_spectrum::Wavelengths;
use rtx_tex::Texture;
use rtx_tex::TextureInfo;
use rtx_tex::TextureTable;

use crate::Material;

/// A surface that emits its texture's color from its front face and scatters
/// nothing.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct DiffuseLight {
    tex: TextureInfo,
}

impl DiffuseLight {
    pub fn from_texture(tex: TextureInfo) -> Self {
        Self { tex }
    }
}

impl Material for DiffuseLight {
    fn emitted(
        &self,
        _state: &mut RandState,
        tex_table: &TextureTable<'_>,
        wavelengths: &Wavelengths,
        rec: &crate::HitRecord,
    ) -> Spectrum {
        if !rec.front_face {
            return Spectrum::ZERO;
        }

        tex_table.value(self.tex, wavelengths.micrometers, rec.u, rec.v, rec.p)
    }
}
