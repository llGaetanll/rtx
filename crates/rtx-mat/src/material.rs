use rtx_prim::Color;
use rtx_prim::F;
use rtx_prim::Point3;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_tex::TextureTable;

use crate::HitRecord;

pub trait Material {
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

    fn is_specular(&self, _rec: &HitRecord) -> bool {
        false
    }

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
