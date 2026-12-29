use rtx_prim::Color;
use rtx_prim::F;
use rtx_prim::Point3;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_tex::TextureTable;

use crate::HitRecord;

/// How a surface responds to light.
pub trait Material {
    /// Whether the incoming ray bounces. When it does, `scattered` is the outgoing ray
    /// and `attenuation` the fraction of light each channel keeps.
    fn scatter(
        &self,
        _state: &mut RandState,
        _tex_table: &TextureTable<'_>,
        _incoming: &Ray,
        _rec: &HitRecord,
        _scattered: &mut Ray,
        _attenuation: &mut Color,
    ) -> bool {
        false
    }

    /// Whether the material scatters into essentially one direction. Such a surface is
    /// skipped when sampling lights directly.
    fn is_specular(&self, _rec: &HitRecord) -> bool {
        false
    }

    /// The light given off at the hit point. Black by default.
    fn emitted(
        &self,
        _state: &mut RandState,
        _tex_table: &TextureTable<'_>,
        _rec: &HitRecord,
        _u: F,
        _v: F,
        _point: Point3,
    ) -> Color {
        Color::new(0., 0., 0.)
    }
}
