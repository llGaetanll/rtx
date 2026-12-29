use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;
use rtx_prim::Vec4;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

use crate::Spectrum;

pub(crate) const CENTER: F = 0.58;
pub(crate) const HALF_WIDTH: F = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Curve {
    coefficients: [F; 3],
}

impl Curve {
    pub const fn new(coefficients: [F; 3]) -> Self {
        Self { coefficients }
    }

    pub fn at(&self, wavelengths: Vec4) -> Spectrum {
        let [a, b, c] = self.coefficients;

        Spectrum::new(
            sigmoid(a, b, c, wavelengths.x),
            sigmoid(a, b, c, wavelengths.y),
            sigmoid(a, b, c, wavelengths.z),
            sigmoid(a, b, c, wavelengths.w),
        )
    }
}

fn sigmoid(a: F, b: F, c: F, wavelength: F) -> F {
    let l = (wavelength - CENTER) / HALF_WIDTH;
    let x = (a * l + b) * l + c;

    0.5 + 0.5 * x / (1. + x * x).sqrt()
}
