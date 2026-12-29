#![cfg_attr(target_arch = "spirv", no_std)]

use bytemuck::Pod;
use bytemuck::Zeroable;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct ShaderConstants {
    pub width: u32,
    pub height: u32,
    pub time: f32,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub cam_pos: [f32; 3],
    pub cam_dir: [f32; 3],
    pub cam_vup: [f32; 3],

    pub fov_v: f32,

    pub defocus_angle: f32,

    pub focus_dist: f32,

    pub px_samples: u32,

    pub max_ray_bounce: u32,

    pub seed: u32,

    pub background: [f32; 3],

    pub light_count: u32,

    pub tile_x: u32,
    pub tile_y: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct BlitConstants {
    pub image_width: u32,
    pub image_height: u32,
    pub surface_width: u32,
    pub surface_height: u32,

    pub scale: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct TileBlitConstants {
    pub dst_x: f32,
    pub dst_y: f32,
    pub dst_width: f32,
    pub dst_height: f32,

    pub tile_width: u32,
    pub tile_height: u32,

    pub scale: f32,
}
