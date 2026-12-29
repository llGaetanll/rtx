use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::Color;
use rtx_prim::F;
use rtx_prim::Point3;

use crate::Texture;
use crate::TextureInfo;

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct SolidTexture {
    color: [F; 3],
    _pad: F,
}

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
