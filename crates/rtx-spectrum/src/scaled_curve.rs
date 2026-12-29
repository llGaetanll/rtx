use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;

use crate::Curve;
use crate::Spectrum;

/// A curve times a scale, for spectra that can exceed one, such as emitted light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct ScaledCurve {
    curve: Curve,
    scale: F,
}

impl ScaledCurve {
    /// The three coefficients of the curve followed by the scale, as laid out in
    /// memory.
    pub const fn from_array([a, b, c, scale]: [F; 4]) -> Self {
        Self {
            curve: Curve::new([a, b, c]),
            scale,
        }
    }

    /// The value at each of four wavelengths, in micrometers.
    pub fn at(&self, micrometers: Spectrum) -> Spectrum {
        self.curve.at(micrometers) * self.scale
    }
}

#[cfg(not(target_arch = "spirv"))]
impl ScaledCurve {
    /// The spectrum of a surface of the given color, whose channels are clamped to
    /// between zero and one.
    pub fn reflectance(color: rtx_prim::Color) -> Self {
        Self {
            curve: Curve::fit(color),
            scale: 1.,
        }
    }

    /// The spectrum of a light of the given color, which can be brighter than one. A
    /// color with no positive channel gives no light.
    pub fn emission(color: rtx_prim::Color) -> Self {
        let scale = 2. * color.max_element();
        if scale <= 0. {
            return Self::default();
        }

        Self {
            curve: Curve::fit(color / scale),
            scale,
        }
    }
}
