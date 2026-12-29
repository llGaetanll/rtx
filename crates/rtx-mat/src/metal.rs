use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::Color;
use rtx_prim::F;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_prim::Vec3Ext;
use rtx_tex::TextureTable;

use crate::HitRecord;
use crate::Material;

/// A reflective surface, from a perfect mirror to a rough gloss.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Metal {
    /// Reflected color, as an array because `Vec3` differs in size between the host and
    /// the shader.
    albedo: [F; 3],

    /// Radius of the random offset added to the reflection. Zero is a mirror.
    fuzz: F,
}

// SAFETY: `repr(C)` over four floats, with no padding and every bit pattern valid.
unsafe impl Zeroable for Metal {}
unsafe impl Pod for Metal {}

const _: () = assert!(core::mem::size_of::<Metal>() == 16);

impl Metal {
    pub fn new(albedo: Color, fuzz: F) -> Self {
        Self {
            albedo: [albedo.x, albedo.y, albedo.z],
            fuzz,
        }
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
        incoming: &Ray,
        hit: &HitRecord,
        scattered: &mut Ray,
        attenuation: &mut Color,
    ) -> bool {
        let reflected = incoming.dir().reflect(hit.norm);
        let reflected = reflected.normalize() + self.fuzz * Vec3::rand_unit(state);

        *scattered = Ray::new(hit.p, reflected, incoming.time());
        *attenuation = Color::new(self.albedo[0], self.albedo[1], self.albedo[2]);

        scattered.dir().dot(hit.norm) > 0.
    }
}
