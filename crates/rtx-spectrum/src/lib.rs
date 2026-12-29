#![cfg_attr(target_arch = "spirv", no_std)]

mod curve;
#[cfg(not(target_arch = "spirv"))]
mod fit;
mod observer;
#[cfg(not(target_arch = "spirv"))]
mod response;
mod scaled_curve;
mod wavelength;
mod wavelengths;

pub use curve::*;
pub use observer::*;
#[cfg(not(target_arch = "spirv"))]
pub use response::*;
pub use scaled_curve::*;
pub use wavelength::*;
pub use wavelengths::*;

pub type Spectrum = rtx_prim::Vec4;
