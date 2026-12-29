use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;
use rtx_prim::Vec4;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

use crate::Spectrum;

/// Wavelength the quadratic is centered on, in micrometers.
pub(crate) const CENTER: F = 0.58;

/// Distance from `CENTER` to either end of visible light, in micrometers. The quadratic
/// is in units of it.
pub(crate) const HALF_WIDTH: F = 0.2;

/// A smooth spectrum with values between zero and one: a quadratic in wavelength,
/// squashed by a sigmoid.
///
/// See "A Low-Dimensional Function Space for Efficient Spectral Upsampling" by Jakob
/// and Hanika.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Curve {
    /// The quadratic, highest power first.
    coefficients: [F; 3],
}

impl Curve {
    pub const fn new(coefficients: [F; 3]) -> Self {
        Self { coefficients }
    }

    /// The value of the curve at each of four wavelengths, in micrometers.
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

/// The value of the curve with coefficients `a`, `b` and `c` at one wavelength.
fn sigmoid(a: F, b: F, c: F, wavelength: F) -> F {
    let l = (wavelength - CENTER) / HALF_WIDTH;
    let x = (a * l + b) * l + c;

    0.5 + 0.5 * x / (1. + x * x).sqrt()
}
