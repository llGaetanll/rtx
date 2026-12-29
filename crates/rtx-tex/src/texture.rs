use rtx_prim::F;
use rtx_prim::Point3;
use rtx_spectrum::Spectrum;

use crate::TextureInfo;

/// A color that can vary over a surface.
pub trait Texture {
    /// The color at surface coordinates `u` and `v`, or at `point` in world space, as its
    /// value at each of four wavelengths.
    fn value(
        &self,
        info: TextureInfo,
        micrometers: Spectrum,
        u: F,
        v: F,
        point: Point3,
    ) -> Spectrum;
}
