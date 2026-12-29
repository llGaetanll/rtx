use rtx_prim::F;
use rtx_prim::RandState;
use rtx_prim::Range;
use rtx_prim::Ray;

use crate::HitRecord;

/// Something a ray can be tested against.
pub trait Hit {
    /// Whether the ray hits within `t_int`. On a hit, `rec` describes the closest one.
    fn hit(
        &self,
        state: &mut RandState,
        ray: &Ray,
        t_int: &mut Range<F>,
        rec: &mut HitRecord,
    ) -> bool;
}
