use rtx_prim::F;
use rtx_prim::Range;
use rtx_prim::Ray;

use crate::HitRecord;

pub trait Hit {
    fn hit(&self, ray: &Ray, t_int: &mut Range<F>, rec: &mut HitRecord) -> bool;
}
