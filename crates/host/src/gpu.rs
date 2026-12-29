use std::error::Error;
use std::ops::Range;
use std::time::Instant;

use wgpu::InstanceDescriptor;
use wgpu::include_spirv;
use wgpu::include_spirv_raw;
use wgpu::{self};

use crate::band_height::BandHeight;

const ACCUM_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

pub struct AccumulatedRender<'a> {
    pub scene: &'a SceneBuffers,
    pub width: u32,
    pub height: u32,
    pub passes: u32,
    pub samples_per_pass: u32,
    pub constants: shared::ShaderConstants,
}

pub const FRAGMENT_ENTRY: &str = "trace_fs";

const SCENE_BINDINGS: u32 = 8;

pub struct GpuContext {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub shader_module: wgpu::ShaderModule,
    pub scene_layout: wgpu::BindGroupLayout,
}

pub struct SceneBuffers {
    pub bind_group: wgpu::BindGroup,
    _buffers: Vec<wgpu::Buffer>,
}

fn storage_buffer<T: bytemuck::Pod + bytemuck::Zeroable>(
    device: &wgpu::Device,
    label: &str,
    data: &[T],
) -> wgpu::Buffer {
    use wgpu::util::DeviceExt;

    let fallback = [T::zeroed()];
    let contents = if data.is_empty() { &fallback[..] } else { data };

    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(contents),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

impl GpuContext {
    pub fn create_instance() -> wgpu::Instance {
        let mut instance_flags = wgpu::InstanceFlags::default();
        instance_flags.remove(wgpu::InstanceFlags::VALIDATION);
        instance_flags.remove(wgpu::InstanceFlags::DEBUG);

        wgpu::Instance::new(&InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            flags: instance_flags,
            ..Default::default()
        })
    }

    pub async fn new(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, Box<dyn Error>> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                force_fallback_adapter: false,
            })
            .await?;

        let mut required_features = wgpu::Features::PUSH_CONSTANTS;
        if adapter
            .features()
            .contains(wgpu::Features::SPIRV_SHADER_PASSTHROUGH)
        {
            required_features |= wgpu::Features::SPIRV_SHADER_PASSTHROUGH;
        }
        if adapter
            .features()
            .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
        {
            required_features |= wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;
        }

        let required_limits = wgpu::Limits {
            max_push_constant_size: 256,
            ..adapter.limits()
        };

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: None,
                required_features,
                required_limits,
                ..Default::default()
            })
            .await?;

        let info = adapter.get_info();
        log::debug!(
            "Adapter: {} ({:?}, {})",
            info.name,
            info.backend,
            info.driver
        );

        let shader_module = if device
            .features()
            .contains(wgpu::Features::SPIRV_SHADER_PASSTHROUGH)
        {
            let spirv = include_spirv_raw!(env!("shader.spv"));
            unsafe { device.create_shader_module_passthrough(spirv) }
        } else {
            device.create_shader_module(include_spirv!(env!("shader.spv")))
        };

        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene_layout"),
            entries: &(0..SCENE_BINDINGS)
                .map(|binding| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                })
                .collect::<Vec<_>>(),
        });

        Ok(Self {
            adapter,
            device,
            queue,
            shader_module,
            scene_layout,
        })
    }

    pub fn wait(&self) -> Result<(), Box<dyn Error>> {
        let idle = unsafe {
            self.device
                .as_hal::<wgpu::hal::api::Vulkan, _, _>(|device| {
                    device.map(|device| device.raw_device().device_wait_idle())
                })
        };

        if let Some(Err(e)) = idle {
            return Err(format!(
                "The GPU stopped before finishing its work ({e}). The driver may have reset it \
                 for running too long; the kernel log has the details"
            )
            .into());
        }

        self.device.poll(wgpu::PollType::Wait)?;

        Ok(())
    }

    pub fn upload_scene(&self, scene: &crate::scene_data::SceneData) -> SceneBuffers {
        let covered: u32 = scene.bvh.iter().map(|node| node.count).sum();
        assert_eq!(
            covered as usize,
            scene.instances.len(),
            "the hierarchy covers {covered} of {} instances, so it was built \
             before the last of them was added",
            scene.instances.len(),
        );

        let buffers = vec![
            storage_buffer(&self.device, "instances", &scene.instances),
            storage_buffer(&self.device, "lambertians", &scene.lambertians),
            storage_buffer(&self.device, "metals", &scene.metals),
            storage_buffer(&self.device, "dielectrics", &scene.dielectrics),
            storage_buffer(&self.device, "diffuse_lights", &scene.diffuse_lights),
            storage_buffer(&self.device, "solids", &scene.solids),
            storage_buffer(&self.device, "lights", &scene.lights),
            storage_buffer(&self.device, "bvh", &scene.bvh),
        ];

        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene"),
            layout: &self.scene_layout,
            entries: &buffers
                .iter()
                .enumerate()
                .map(|(i, buffer)| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: buffer.as_entire_binding(),
                })
                .collect::<Vec<_>>(),
        });

        SceneBuffers {
            bind_group,
            _buffers: buffers,
        }
    }

    pub fn create_pipeline(&self, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        self.create_pipeline_with_blend(format, Some(wgpu::BlendState::REPLACE))
    }

    pub fn create_pipeline_with_blend(
        &self,
        format: wgpu::TextureFormat,
        blend: Option<wgpu::BlendState>,
    ) -> wgpu::RenderPipeline {
        let pipeline_layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[&self.scene_layout],
                push_constant_ranges: &[wgpu::PushConstantRange {
                    stages: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    range: 0..std::mem::size_of::<shared::ShaderConstants>() as u32,
                }],
            });

        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &self.shader_module,
                    entry_point: Some("main_vs"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader_module,
                    entry_point: Some(FRAGMENT_ENTRY),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
    }

    pub async fn render_to_image_accumulated(
        &self,
        req: &AccumulatedRender<'_>,
        mut on_tile_pass: impl FnMut(&Accumulator),
        mut on_tile_done: impl FnMut(&Accumulator),
    ) -> Result<Vec<f32>, Box<dyn Error>> {
        let tiling = Tiling::new(&self.device, req.width, req.height);
        let mut accumulator = Accumulator::tiled(self, &tiling)?;

        let pixels = (req.width as usize) * (req.height as usize) * 4;
        let mut image = vec![0.0; pixels];

        for tile in tiling.tiles() {
            accumulator.start_tile(tile);

            for _ in 0..req.passes {
                accumulator.pass(self, req.scene, &req.constants, req.samples_per_pass)?;
                on_tile_pass(&accumulator);
            }

            accumulator.read_into(self, &mut image)?;
            on_tile_done(&accumulator);
        }

        Ok(image)
    }

    fn check_can_accumulate(&self) -> Result<(), Box<dyn Error>> {
        let features = self.adapter.get_texture_format_features(ACCUM_FORMAT);

        if !features
            .allowed_usages
            .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        {
            return Err(format!("This adapter cannot render to {ACCUM_FORMAT:?}").into());
        }
        if !features
            .flags
            .contains(wgpu::TextureFormatFeatureFlags::BLENDABLE)
            || !self
                .device
                .features()
                .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
        {
            return Err(format!("This adapter cannot blend into {ACCUM_FORMAT:?}").into());
        }

        Ok(())
    }

    fn copy_texture_to_buffer(
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        buffer: &wgpu::Buffer,
        width: u32,
        height: u32,
        padded_bytes_per_row: u32,
    ) {
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    fn read_floats(
        &self,
        buffer: &wgpu::Buffer,
        width: u32,
        height: u32,
        padded_bytes_per_row: u32,
        unpadded_bytes_per_row: u32,
    ) -> Result<Vec<f32>, Box<dyn Error>> {
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            tx.send(result).unwrap();
        });

        self.wait()?;
        rx.recv()??;

        let data = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);

        for row in 0..height {
            let start = (row * padded_bytes_per_row) as usize;
            let end = start + unpadded_bytes_per_row as usize;
            pixels.extend_from_slice(bytemuck::cast_slice::<u8, f32>(&data[start..end]));
        }

        drop(data);
        buffer.unmap();

        Ok(pixels)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Copy, Clone, Debug)]
pub struct Tiling {
    pub image_width: u32,
    pub image_height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
}

impl Tiling {
    pub fn new(device: &wgpu::Device, image_width: u32, image_height: u32) -> Self {
        let limits = device.limits();

        let max_dimension = std::env::var("RTX_MAX_TILE")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|&v| v > 0)
            .unwrap_or(limits.max_texture_dimension_2d);

        Self::within(
            image_width,
            image_height,
            max_dimension,
            limits.max_buffer_size,
        )
    }

    fn within(
        image_width: u32,
        image_height: u32,
        max_dimension: u32,
        max_buffer_size: u64,
    ) -> Self {
        let tile_width = image_width.min(max_dimension);

        let bytes_per_pixel = ACCUM_FORMAT.block_copy_size(None).expect("Sized format");
        let padded_row = (tile_width * bytes_per_pixel).div_ceil(256) * 256;
        let rows_that_fit = (max_buffer_size / padded_row as u64).max(1);

        let tile_height = image_height
            .min(max_dimension)
            .min(rows_that_fit.try_into().unwrap_or(u32::MAX));

        Self {
            image_width,
            image_height,
            tile_width,
            tile_height,
        }
    }

    pub fn tiles_across(&self) -> u32 {
        self.image_width.div_ceil(self.tile_width)
    }

    pub fn tiles_down(&self) -> u32 {
        self.image_height.div_ceil(self.tile_height)
    }

    pub fn tile_count(&self) -> u32 {
        self.tiles_across() * self.tiles_down()
    }

    pub fn tiles(&self) -> impl Iterator<Item = Tile> + '_ {
        (0..self.tiles_down()).flat_map(move |row| {
            (0..self.tiles_across()).map(move |col| {
                let x = col * self.tile_width;
                let y = row * self.tile_height;

                Tile {
                    x,
                    y,
                    width: self.tile_width.min(self.image_width - x),
                    height: self.tile_height.min(self.image_height - y),
                }
            })
        })
    }
}

pub struct Accumulator {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    image_width: u32,
    image_height: u32,
    tile: Tile,
    passes_done: u32,
    band: BandHeight,
}

impl Accumulator {
    pub fn tiled(gpu: &GpuContext, tiling: &Tiling) -> Result<Self, Box<dyn Error>> {
        let first = tiling
            .tiles()
            .next()
            .expect("An image has at least one tile");

        Self::for_tiles(
            gpu,
            tiling.image_width,
            tiling.image_height,
            tiling.tile_width,
            tiling.tile_height,
            first,
        )
    }

    fn for_tiles(
        gpu: &GpuContext,
        image_width: u32,
        image_height: u32,
        tile_width: u32,
        tile_height: u32,
        tile: Tile,
    ) -> Result<Self, Box<dyn Error>> {
        let (width, height) = (tile_width, tile_height);

        gpu.check_can_accumulate()?;

        let additive = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = gpu.create_pipeline_with_blend(
            ACCUM_FORMAT,
            Some(wgpu::BlendState {
                color: additive,
                alpha: additive,
            }),
        );

        let (texture, view) = Self::target(gpu, width, height);

        Ok(Self {
            texture,
            view,
            pipeline,
            image_width,
            image_height,
            tile,
            passes_done: 0,
            band: BandHeight::new(),
        })
    }

    fn target(gpu: &GpuContext, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("accumulation_texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: ACCUM_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        (texture, view)
    }

    pub fn resize(&mut self, gpu: &GpuContext, width: u32, height: u32) {
        let (texture, view) = Self::target(gpu, width, height);

        self.texture = texture;
        self.view = view;
        self.image_width = width;
        self.image_height = height;
        self.start_tile(Tile {
            x: 0,
            y: 0,
            width,
            height,
        });
    }

    pub fn set_image_size(&mut self, width: u32, height: u32) {
        assert!(
            width <= self.texture.width() && height <= self.texture.height(),
            "{width}x{height} does not fit a {}x{} accumulator",
            self.texture.width(),
            self.texture.height(),
        );

        if (width, height) == (self.image_width, self.image_height) {
            return;
        }

        self.image_width = width;
        self.image_height = height;
        self.start_tile(Tile {
            x: 0,
            y: 0,
            width,
            height,
        });
    }

    pub fn reset(&mut self) {
        self.passes_done = 0;
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub fn passes_done(&self) -> u32 {
        self.passes_done
    }

    pub fn tile(&self) -> Tile {
        self.tile
    }

    pub fn start_tile(&mut self, tile: Tile) {
        self.tile = tile;
        self.passes_done = 0;
    }

    pub fn pass(
        &mut self,
        gpu: &GpuContext,
        scene: &SceneBuffers,
        constants: &shared::ShaderConstants,
        samples_per_pass: u32,
    ) -> Result<(), Box<dyn Error>> {
        let mut top = 0;

        while top < self.tile.height {
            let rows = self.band.rows().min(self.tile.height - top);
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("accumulation_encoder"),
                });

            self.record_rows(
                &mut encoder,
                scene,
                constants,
                samples_per_pass,
                top..top + rows,
            );

            let start = Instant::now();
            gpu.queue.submit(Some(encoder.finish()));
            gpu.wait()?;

            self.band.adapt(rows, start.elapsed());
            top += rows;
        }

        self.passes_done += 1;

        Ok(())
    }

    pub fn record_pass(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &SceneBuffers,
        constants: &shared::ShaderConstants,
        samples_per_pass: u32,
    ) {
        let rows = 0..self.tile.height;
        self.record_rows(encoder, scene, constants, samples_per_pass, rows);

        self.passes_done += 1;
    }

    fn record_rows(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &SceneBuffers,
        constants: &shared::ShaderConstants,
        samples_per_pass: u32,
        rows: Range<u32>,
    ) {
        let push_constants = shared::ShaderConstants {
            width: self.image_width,
            height: self.image_height,
            tile_x: self.tile.x,
            tile_y: self.tile.y,
            px_samples: samples_per_pass,
            seed: self.passes_done + 1,
            ..*constants
        };

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("accumulation_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if self.passes_done == 0 && rows.start == 0 {
                            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, &scene.bind_group, &[]);
            rpass.set_scissor_rect(0, rows.start, self.tile.width, rows.end - rows.start);
            rpass.set_push_constants(
                wgpu::ShaderStages::VERTEX_FRAGMENT,
                0,
                bytemuck::bytes_of(&push_constants),
            );
            rpass.draw(0..3, 0..1);
        }
    }

    pub fn read(&self, gpu: &GpuContext) -> Result<Vec<f32>, Box<dyn Error>> {
        let tile = self.tile;
        let bytes_per_pixel = ACCUM_FORMAT.block_copy_size(None).expect("Sized format");
        let unpadded_bytes_per_row = tile.width * bytes_per_pixel;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(256) * 256;

        let output_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("accumulation_readback"),
            size: (padded_bytes_per_row as u64) * (tile.height as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("accumulation_readback_encoder"),
            });
        GpuContext::copy_texture_to_buffer(
            &mut encoder,
            &self.texture,
            &output_buffer,
            tile.width,
            tile.height,
            padded_bytes_per_row,
        );
        gpu.queue.submit(Some(encoder.finish()));
        gpu.wait()?;

        let mut accum = gpu.read_floats(
            &output_buffer,
            tile.width,
            tile.height,
            padded_bytes_per_row,
            unpadded_bytes_per_row,
        )?;

        let scale = if self.passes_done == 0 {
            0.0
        } else {
            1.0 / self.passes_done as f32
        };
        for value in &mut accum {
            *value *= scale;
        }

        Ok(accum)
    }

    pub fn read_into(&self, gpu: &GpuContext, image: &mut [f32]) -> Result<(), Box<dyn Error>> {
        const CHANNELS: usize = 4;

        let tile = self.tile;
        let pixels = self.read(gpu)?;

        for row in 0..tile.height as usize {
            let src = row * tile.width as usize * CHANNELS;
            let dst =
                ((tile.y as usize + row) * self.image_width as usize + tile.x as usize) * CHANNELS;
            let len = tile.width as usize * CHANNELS;

            image[dst..dst + len].copy_from_slice(&pixels[src..src + len]);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_DIM: u32 = 16384;
    const MAX_BUFFER: u64 = 1 << 31;

    #[test]
    fn small_image_is_a_single_tile() {
        let tiling = Tiling::within(800, 600, MAX_DIM, MAX_BUFFER);

        assert_eq!(tiling.tile_count(), 1);
        assert_eq!(
            tiling.tiles().collect::<Vec<_>>(),
            vec![Tile {
                x: 0,
                y: 0,
                width: 800,
                height: 600
            }]
        );
    }

    #[test]
    fn a1_is_tiled_under_portable_limits() {
        let tiling = Tiling::within(7016, 9933, 8192, MAX_BUFFER);

        assert_eq!(tiling.tile_width, 7016, "width already fits");
        assert_eq!(tiling.tile_height, 8192);
        assert_eq!(tiling.tiles_across(), 1);
        assert_eq!(tiling.tiles_down(), 2);
    }

    #[test]
    fn tiles_cover_the_image_exactly() {
        for (w, h) in [(7016, 9933), (100, 100), (1, 1), (513, 97), (4096, 4096)] {
            let tiling = Tiling::within(w, h, 256, MAX_BUFFER);
            let mut covered = vec![0u8; (w as usize) * (h as usize)];

            for tile in tiling.tiles() {
                for row in 0..tile.height {
                    for col in 0..tile.width {
                        let x = tile.x + col;
                        let y = tile.y + row;

                        assert!(x < w && y < h, "{w}x{h}: tile runs past the image");
                        covered[(y as usize) * (w as usize) + x as usize] += 1;
                    }
                }
            }

            assert!(
                covered.iter().all(|&n| n == 1),
                "{w}x{h}: every pixel belongs to exactly one tile"
            );
        }
    }

    #[test]
    fn tiles_never_exceed_the_tile_size() {
        let tiling = Tiling::within(7016, 9933, 4096, MAX_BUFFER);

        for tile in tiling.tiles() {
            assert!(tile.width <= tiling.tile_width);
            assert!(tile.height <= tiling.tile_height);
        }
    }

    #[test]
    fn readback_limit_shortens_tiles() {
        let tiling = Tiling::within(4096, 4096, MAX_DIM, 64 << 20);

        assert_eq!(tiling.tile_width, 4096);
        assert_eq!(tiling.tile_height, 1024);
        assert_eq!(tiling.tile_count(), 4);
    }
}
