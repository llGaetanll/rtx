#![cfg_attr(target_arch = "spirv", no_std)]

use bytemuck::Pod;
use bytemuck::Zeroable;

/// The push constants of the tracing shader: camera, quality and scene settings
/// for one draw.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct ShaderConstants {
    /// Width of the whole image in pixels, even when drawing one tile of it.
    pub width: u32,

    /// Height of the whole image in pixels, even when drawing one tile of it.
    pub height: u32,
    pub time: f32,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub cam_pos: [f32; 3],

    /// Direction the camera faces, of any length.
    pub cam_dir: [f32; 3],

    /// The direction that appears as up in the image.
    pub cam_vup: [f32; 3],

    /// Vertical field of view in degrees.
    pub fov_v: f32,

    /// Aperture angle in degrees. Zero disables depth of field.
    pub defocus_angle: f32,

    /// Distance to the plane of perfect focus.
    pub focus_dist: f32,

    /// Rays per pixel.
    pub px_samples: u32,

    /// Maximum ray bounce depth.
    pub max_ray_bounce: u32,

    /// Mixed into each pixel's random state, so passes with different seeds have
    /// independent noise.
    pub seed: u32,

    /// Light seen by a ray that escapes the scene, as the array form of a
    /// `ScaledCurve`: three coefficients and a scale.
    pub background: [f32; 4],

    /// Number of real entries in the light buffer, which holds one zeroed placeholder
    /// when the scene has no lights.
    pub light_count: u32,

    /// Position in the whole image of this draw's top left pixel.
    pub tile_x: u32,
    pub tile_y: u32,
}

/// Push constants for drawing an accumulated image into a window.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct BlitConstants {
    /// Size of the accumulated image in pixels.
    pub image_width: u32,
    pub image_height: u32,

    /// Size of the window in pixels.
    pub surface_width: u32,
    pub surface_height: u32,

    /// Multiplier that turns the summed image into an average.
    pub scale: f32,
}

/// Push constants for shrinking one tile into the preview image.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct TileBlitConstants {
    /// Rectangle the tile covers in the preview image, in preview pixels.
    pub dst_x: f32,
    pub dst_y: f32,
    pub dst_width: f32,
    pub dst_height: f32,

    /// Size of the tile in texels.
    pub tile_width: u32,
    pub tile_height: u32,

    /// Multiplier that turns the summed tile into an average.
    pub scale: f32,
}
