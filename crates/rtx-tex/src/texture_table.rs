use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;
use rtx_prim::Point3;
use rtx_spectrum::Spectrum;

use crate::SolidTexture;
use crate::Texture;

/// The values of `TextureInfo::kind`. Integers rather than an enum because every bit
/// pattern of an uploaded type has to be valid.
pub mod texture_kind {
    pub const SOLID: u32 = 0;
}

/// A reference to a texture: its kind, and its index among textures of that kind.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct TextureInfo {
    pub kind: u32,
    pub index: u32,
}

impl TextureInfo {
    pub const fn solid(index: u32) -> Self {
        Self {
            kind: texture_kind::SOLID,
            index,
        }
    }
}

/// Every texture in a scene, grouped by kind.
#[derive(Default)]
pub struct TextureTable<'a> {
    pub solids: &'a [SolidTexture],
}

impl Texture for TextureTable<'_> {
    fn value(
        &self,
        info: TextureInfo,
        micrometers: Spectrum,
        u: F,
        v: F,
        point: Point3,
    ) -> Spectrum {
        self.solids[info.index as usize].value(info, micrometers, u, v, point)
    }
}
