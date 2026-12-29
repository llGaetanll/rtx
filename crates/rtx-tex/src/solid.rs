use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::Color;
use rtx_prim::F;
use rtx_prim::Point3;

use crate::Texture;
use crate::TextureInfo;

/// A texture that is the same color everywhere.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct SolidTexture {
    /// An array because `Vec3` differs in size between the host and the shader.
    color: [F; 3],

    /// Fills the type out to its 16 byte GPU alignment.
    _pad: F,
}

// SAFETY: `repr(C)` over four floats, with no padding and every bit pattern valid.
unsafe impl Zeroable for SolidTexture {}
unsafe impl Pod for SolidTexture {}

const _: () = assert!(core::mem::size_of::<SolidTexture>() == 16);

impl SolidTexture {
    pub const fn from_color(color: Color) -> Self {
        Self::rgb(color.x, color.y, color.z)
    }

    pub const fn rgb(r: F, g: F, b: F) -> Self {
        Self {
            color: [r, g, b],
            _pad: 0.,
        }
    }
}

impl Texture for SolidTexture {
    fn value(&self, _info: TextureInfo, _u: F, _v: F, _point: Point3) -> Color {
        Color::new(self.color[0], self.color[1], self.color[2])
    }
}
