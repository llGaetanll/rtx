use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;

use crate::Curve;
use crate::Spectrum;

#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct ScaledCurve {
    curve: Curve,
    scale: F,
}

impl ScaledCurve {
    pub const fn from_array([a, b, c, scale]: [F; 4]) -> Self {
        Self {
            curve: Curve::new([a, b, c]),
            scale,
        }
    }

    pub fn at(&self, micrometers: Spectrum) -> Spectrum {
        self.curve.at(micrometers) * self.scale
    }
}

#[cfg(not(target_arch = "spirv"))]
impl ScaledCurve {
    pub fn reflectance(color: rtx_prim::Color) -> Self {
        Self {
            curve: Curve::fit(color),
            scale: 1.,
        }
    }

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
