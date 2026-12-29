use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;
use rtx_prim::Point3;
use rtx_spectrum::ScaledCurve;
use rtx_spectrum::Spectrum;

use crate::Texture;
use crate::TextureInfo;

/// A texture that is the same color everywhere.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct SolidTexture {
    curve: ScaledCurve,
}

const _: () = assert!(core::mem::size_of::<SolidTexture>() == 16);

impl SolidTexture {
    pub const fn new(curve: ScaledCurve) -> Self {
        Self { curve }
    }
}

impl Texture for SolidTexture {
    fn value(
        &self,
        _info: TextureInfo,
        micrometers: Spectrum,
        _u: F,
        _v: F,
        _point: Point3,
    ) -> Spectrum {
        self.curve.at(micrometers)
    }
}
