use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::Color;
use rtx_prim::F;

/// An entry of the wavelength table.
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
#[repr(C)]
pub struct Wavelength {
    /// The linear RGB that light of one at this wavelength contributes. Channels can be
    /// negative.
    pub rgb: [F; 3],
    pub micrometers: F,
}

impl Wavelength {
    pub fn color(&self) -> Color {
        Color::new(self.rgb[0], self.rgb[1], self.rgb[2])
    }
}
