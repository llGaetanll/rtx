#![no_std]

use rtx_mat::Dielectric;
use rtx_mat::DiffuseLight;
use rtx_mat::Isotropic;
use rtx_mat::Lambertian;
use rtx_mat::MaterialTable;
use rtx_mat::Metal;
use rtx_mat::material_kind;
use rtx_obj::BvhNode;
use rtx_obj::Instance;
use rtx_obj::Light;
use rtx_obj::Lights;
use rtx_obj::Scene;
use rtx_prim::KindSet;
use rtx_prim::Vec3;
use rtx_spectrum::Observer;
use rtx_spectrum::ScaledCurve;
use rtx_spectrum::Wavelength;
use rtx_tex::SolidTexture;
use rtx_tex::TextureTable;
use rtx_util::CameraParams;
use shared::BlitConstants;
use shared::ShaderConstants;
use shared::TileBlitConstants;
use spirv_std::glam::Vec4;
use spirv_std::glam::uvec2;
use spirv_std::glam::vec2;
use spirv_std::glam::vec4;
use spirv_std::image::Image2d;
use spirv_std::spirv;

/// The camera described by the push constants.
fn cam_params_from_constants(constants: &ShaderConstants) -> CameraParams {
    let lookfrom = Vec3::new(
        constants.cam_pos[0],
        constants.cam_pos[1],
        constants.cam_pos[2],
    );
    let cam_dir = Vec3::new(
        constants.cam_dir[0],
        constants.cam_dir[1],
        constants.cam_dir[2],
    );

    CameraParams {
        lookfrom,
        lookat: lookfrom + cam_dir,
        vup: Vec3::new(
            constants.cam_vup[0],
            constants.cam_vup[1],
            constants.cam_vup[2],
        ),
        fov_v: constants.fov_v,
        defocus_angle: constants.defocus_angle,
        focus_dist: constants.focus_dist,
        px_samples: constants.px_samples,
        max_ray_bounce: constants.max_ray_bounce,
        img_width: constants.width as usize,
        img_height: constants.height as usize,
        background: ScaledCurve::from_array(constants.background),
    }
}

/// The PCG hash of a value.
fn pcg(state: u32) -> u32 {
    let state = state.wrapping_mul(747796405).wrapping_add(2891336453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277803737);
    (word >> 22) ^ word
}

/// The random state for one pixel of one pass, never zero.
///
/// `x` and `y` are coordinates in the whole image. Tile coordinates would repeat the
/// same noise in every tile.
fn gen_state(x: u32, y: u32, seed: u32) -> u32 {
    pcg(x ^ pcg(y ^ pcg(seed))).max(1)
}

/// A single triangle covering the whole target.
#[spirv(vertex)]
pub fn main_vs(#[spirv(vertex_index)] vert_id: i32, #[spirv(position)] out_pos: &mut Vec4) {
    let uv = vec2(((vert_id << 1) & 2) as f32, (vert_id & 2) as f32);
    let pos = uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    *out_pos = vec4(pos.x, pos.y, 0.0, 1.0);
}

/// Traces one pixel of the scene.
///
/// `primitives` and `materials` are the bits of the `KindSet`s the scene uses. The host
/// writes them into the compiled module, and by default they include every kind.
#[spirv(fragment)]
#[allow(clippy::too_many_arguments)]
pub fn trace_fs(
    #[spirv(frag_coord)] frag_coord: Vec4,
    #[spirv(push_constant)] constants: &ShaderConstants,
    #[spirv(spec_constant(id = 0, default = 0xffff_ffff))] primitives: u32,
    #[spirv(spec_constant(id = 1, default = 0xffff_ffff))] materials: u32,
    #[spirv(descriptor_set = 0, binding = 0, storage_buffer)] instances: &[Instance],
    #[spirv(descriptor_set = 0, binding = 1, storage_buffer)] lambertians: &[Lambertian],
    #[spirv(descriptor_set = 0, binding = 2, storage_buffer)] metals: &[Metal],
    #[spirv(descriptor_set = 0, binding = 3, storage_buffer)] dielectrics: &[Dielectric],
    #[spirv(descriptor_set = 0, binding = 4, storage_buffer)] diffuse_lights: &[DiffuseLight],
    #[spirv(descriptor_set = 0, binding = 5, storage_buffer)] solids: &[SolidTexture],
    #[spirv(descriptor_set = 0, binding = 6, storage_buffer)] lights: &[Light],
    #[spirv(descriptor_set = 0, binding = 7, storage_buffer)] bvh: &[BvhNode],
    #[spirv(descriptor_set = 0, binding = 8, storage_buffer)] isotropics: &[Isotropic],
    #[spirv(descriptor_set = 0, binding = 9, storage_buffer)] wavelengths: &[Wavelength],
    output: &mut Vec4,
) {
    let cam = rtx_util::Camera::new(cam_params_from_constants(constants));

    let materials = KindSet::from_bits(materials);
    let world = Scene {
        instances,
        nodes: bvh,
        isotropics,
        primitives: KindSet::from_bits(primitives),
        materials,
    };

    let light_count = if materials.contains(material_kind::DIFFUSE_LIGHT) {
        constants.light_count as usize
    } else {
        0
    };
    let lights = Lights::bounded(lights, light_count);
    let mat_table = MaterialTable {
        lambertians,
        metals,
        dielectrics,
        diffuse_lights,
        isotropics,
        kinds: materials,
    };
    let tex_table = TextureTable { solids };
    let observer = Observer { wavelengths };

    let x = frag_coord.x as u32 + constants.tile_x;
    let y = frag_coord.y as u32 + constants.tile_y;

    let i = y as usize;
    let j = x as usize;

    let mut state = gen_state(x, y, constants.seed);

    let color = cam.render(
        &mut state, i, j, &mat_table, &tex_table, &observer, &world, &lights,
    );

    *output = vec4(color.x, color.y, color.z, 1.0);
}

/// Shrinks one tile into its rectangle of the preview image, leaving the rest of
/// the preview untouched.
#[spirv(fragment)]
pub fn tile_blit_fs(
    #[spirv(frag_coord)] frag_coord: Vec4,
    #[spirv(push_constant)] constants: &TileBlitConstants,
    #[spirv(descriptor_set = 0, binding = 0)] tile: &Image2d,
    output: &mut Vec4,
) {
    let x = frag_coord.x - constants.dst_x;
    let y = frag_coord.y - constants.dst_y;

    if x < 0.0 || y < 0.0 || x >= constants.dst_width || y >= constants.dst_height {
        spirv_std::arch::kill();
    }

    let u = (x / constants.dst_width * constants.tile_width as f32) as u32;
    let v = (y / constants.dst_height * constants.tile_height as f32) as u32;

    let sum: Vec4 = tile.fetch(uvec2(
        u.min(constants.tile_width - 1),
        v.min(constants.tile_height - 1),
    ));
    let color = sum.truncate() * constants.scale;

    *output = vec4(color.x, color.y, color.z, 1.0);
}

/// Draws an accumulated image into a window, scaled to fit with black margins.
#[spirv(fragment)]
pub fn blit_fs(
    #[spirv(frag_coord)] frag_coord: Vec4,
    #[spirv(push_constant)] constants: &BlitConstants,
    #[spirv(descriptor_set = 0, binding = 0)] accumulated: &Image2d,
    output: &mut Vec4,
) {
    let image = vec2(constants.image_width as f32, constants.image_height as f32);
    let surface = vec2(
        constants.surface_width as f32,
        constants.surface_height as f32,
    );

    let zoom = (surface.x / image.x).min(surface.y / image.y);
    let origin = (surface - image * zoom) * 0.5;
    let texel = (vec2(frag_coord.x, frag_coord.y) - origin) / zoom;

    if texel.x < 0.0 || texel.y < 0.0 || texel.x >= image.x || texel.y >= image.y {
        *output = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }

    let sum: Vec4 = accumulated.fetch(uvec2(texel.x as u32, texel.y as u32));
    let color = sum.truncate() * constants.scale;

    *output = vec4(color.x, color.y, color.z, 1.0);
}
