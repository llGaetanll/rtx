use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::Color;
use rtx_prim::F;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_prim::Vec3Ext;
use rtx_tex::Texture;
use rtx_tex::TextureInfo;
use rtx_tex::TextureTable;

use crate::HitRecord;
use crate::Material;

#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct Isotropic {
    tex: TextureInfo,
    density: F,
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
        incoming: &Ray,
        hit: &HitRecord,
        scattered: &mut Ray,
        attenuation: &mut Color,
    ) -> bool {
        *scattered = Ray::new(hit.p, Vec3::rand_unit(state), incoming.time());
        *attenuation = tex_table.value(self.tex, hit.u, hit.v, hit.p);

        true
    }
}
