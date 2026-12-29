use std::error::Error;
use std::path::PathBuf;

use futures::executor::block_on;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::ElementState;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::event_loop::ControlFlow;
use winit::event_loop::EventLoop;
use winit::keyboard::Key;
use winit::keyboard::NamedKey;
use winit::window::WindowAttributes;
use winit::window::WindowId;

use crate::blit::Blit;
use crate::config::ImageConfig;
use crate::gpu::Accumulator;
use crate::gpu::GpuContext;
use crate::gpu::SceneBuffers;
use crate::gpu::Tiling;
use crate::render_app::Progress;
use crate::render_app::RenderPlan;
use crate::scene_data;
use crate::window_surface::WindowSurface;
use crate::window_surface::WindowSurfaceBuilder;

/// Largest size the window opens at.
const MAX_WINDOW: (f64, f64) = (1280.0, 720.0);

/// Largest size of the preview image.
const MAX_PREVIEW: (f64, f64) = (1600.0, 1600.0);

const PREVIEW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The size of the preview of a `width` by `height` image. It keeps the aspect ratio and
/// is never larger than the image.
fn preview_size(width: u32, height: u32) -> (u32, u32) {
    let (max_width, max_height) = MAX_PREVIEW;
    let scale = (max_width / width as f64)
        .min(max_height / height as f64)
        .min(1.0);

    (
        ((width as f64 * scale) as u32).max(1),
        ((height as f64 * scale) as u32).max(1),
    )
}

/// A small copy of the whole image, which tiles are shrunk into as they are drawn.
struct Preview {
    /// Keeps the texture behind `view` alive.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    width: u32,
    height: u32,
}

impl Preview {
    /// A black preview of an image of the given size.
    fn new(gpu: &GpuContext, image_width: u32, image_height: u32) -> Self {
        let (width, height) = preview_size(image_width, image_height);

        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("preview_texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PREVIEW_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("tile_blit_layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                }],
            });

        let pipeline_layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("tile_blit_pipeline_layout"),
                bind_group_layouts: &[&layout],
                push_constant_ranges: &[wgpu::PushConstantRange {
                    stages: wgpu::ShaderStages::FRAGMENT,
                    range: 0..std::mem::size_of::<shared::TileBlitConstants>() as u32,
                }],
            });

        let pipeline = gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("tile_blit_pipeline"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &gpu.shader_module,
                    entry_point: Some("main_vs"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &gpu.shader_module,
                    entry_point: Some("tile_blit_fs"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: PREVIEW_FORMAT,
                        blend: Some(wgpu::BlendState::REPLACE),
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
            });

        let preview = Self {
            _texture: texture,
            view,
            pipeline,
            layout,
            width,
            height,
        };
        preview.clear(gpu);

        preview
    }

    /// Fill the preview with black.
    fn clear(&self, gpu: &GpuContext) {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("preview_clear_encoder"),
            });

        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("preview_clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        gpu.queue.submit(Some(encoder.finish()));
    }

    /// Copy the accumulator's current tile into its place in the preview. `image` is the size
    /// of the whole image.
    fn update_tile(&self, gpu: &GpuContext, accumulator: &Accumulator, image: (u32, u32)) {
        let tile = accumulator.tile();
        let done = accumulator.passes_done();

        let scale_x = self.width as f32 / image.0 as f32;
        let scale_y = self.height as f32 / image.1 as f32;

        let constants = shared::TileBlitConstants {
            dst_x: tile.x as f32 * scale_x,
            dst_y: tile.y as f32 * scale_y,
            dst_width: tile.width as f32 * scale_x,
            dst_height: tile.height as f32 * scale_y,
            tile_width: tile.width,
            tile_height: tile.height,
            scale: if done == 0 { 0.0 } else { 1.0 / done as f32 },
        };

        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tile_blit"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(accumulator.view()),
            }],
        });

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("tile_blit_encoder"),
            });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tile_blit_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, &bind_group, &[]);
            rpass.set_push_constants(
                wgpu::ShaderStages::FRAGMENT,
                0,
                bytemuck::bytes_of(&constants),
            );
            rpass.draw(0..3, 0..1);
        }

        gpu.queue.submit(Some(encoder.finish()));
    }
}

/// The state of a render once its window is open.
struct Ready {
    gpu: GpuContext,
    surface_config: wgpu::SurfaceConfiguration,
    scene: SceneBuffers,
    constants: shared::ShaderConstants,
    accumulator: Accumulator,
    tiling: Tiling,

    /// Index of the tile being drawn, or the tile count once finished.
    tile: u32,

    /// The whole image as linear RGBA floats, filled in as tiles finish.
    image: Vec<f32>,
    preview: Preview,
    blit: Blit,
    progress: Progress,

    /// Declared after everything that holds a GPU handle, so that it is dropped last.
    window_surface: WindowSurface,
}

impl Ready {
    /// The tile being drawn, or `None` once every tile is finished.
    fn current_tile(&self) -> Option<crate::gpu::Tile> {
        self.tiling.tiles().nth(self.tile as usize)
    }
}

/// A window showing a still image as it renders.
pub struct PreviewApp {
    scene_path: PathBuf,
    image: ImageConfig,

    /// Where to save the image, or `None` for the default.
    output: Option<PathBuf>,
    plan: RenderPlan,

    /// `None` until the window is open.
    ready: Option<Ready>,
    saved: bool,

    /// The failure that ended the event loop, for `run_preview` to return.
    error: Option<Box<dyn Error>>,
}

impl PreviewApp {
    fn new(
        scene_path: PathBuf,
        image: ImageConfig,
        output: Option<PathBuf>,
        plan: RenderPlan,
    ) -> Self {
        Self {
            scene_path,
            image,
            output,
            plan,
            ready: None,
            saved: false,
            error: None,
        }
    }

    /// Open the window, upload the scene and prepare the render.
    fn init(&mut self, event_loop: &ActiveEventLoop) -> Result<Ready, Box<dyn Error>> {
        let width = self.image.output.width;
        let height = self.image.output.height;

        let window_attributes = WindowAttributes::default()
            .with_title(format!("rtx render: {}", self.image.label))
            .with_inner_size(window_size(width, height));
        let window = event_loop.create_window(window_attributes)?;

        let instance = GpuContext::create_instance();
        let window_surface = WindowSurfaceBuilder {
            window: Box::new(window),
            surface_builder: |window| {
                instance
                    .create_surface(window)
                    .expect("Failed to create surface")
            },
        }
        .build();

        let surface = window_surface.borrow_surface();
        let gpu = block_on(GpuContext::new(instance, Some(surface)))?;

        let format = crate::blit::surface_format(surface, &gpu.adapter);

        let window_size = window_surface.borrow_window().inner_size();
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: window_size.width,
            height: window_size.height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: Default::default(),
        };
        surface.configure(&gpu.device, &surface_config);

        let scene_data = scene_data::load(&self.scene_path)?;
        let constants =
            self.image
                .camera
                .constants(width, height, self.image.quality, scene_data.info());
        let scene = gpu.upload_scene(&scene_data);

        let tiling = Tiling::new(&gpu.device, width, height);
        let accumulator = Accumulator::tiled(&gpu, &tiling, scene.specialization)?;

        let preview = Preview::new(&gpu, width, height);
        let blit = Blit::new(&gpu, &preview.view, format);

        crate::render_app::log_start(&self.scene_path, &self.image, self.plan);

        let progress = Progress::new(self.plan, width, height, tiling.tile_count());
        progress.log_tiling(tiling.tile_width, tiling.tile_height);

        Ok(Ready {
            gpu,
            surface_config,
            scene,
            constants,
            accumulator,
            tiling,
            tile: 0,
            image: vec![0.0; (width as usize) * (height as usize) * 4],
            preview,
            blit,
            progress,
            window_surface,
        })
    }

    /// Whether every tile is finished.
    fn finished(&self) -> bool {
        self.ready
            .as_ref()
            .is_some_and(|ready| ready.tile >= ready.tiling.tile_count())
    }

    /// Draw one more pass of the current tile, moving to the next once it has them all.
    fn render_pass(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(ready) = self.ready.as_mut() else {
            return Ok(());
        };

        let Some(tile) = ready.current_tile() else {
            return Ok(());
        };

        if ready.accumulator.tile() != tile {
            ready.accumulator.start_tile(tile);
        }

        ready.accumulator.pass(
            &ready.gpu,
            &ready.scene,
            &ready.constants,
            self.plan.samples_per_pass,
        )?;

        let image = (self.image.output.width, self.image.output.height);
        ready
            .preview
            .update_tile(&ready.gpu, &ready.accumulator, image);

        let done = ready.accumulator.passes_done();
        ready.progress.log_pass(done);

        let total = ready.tiling.tile_count() * self.plan.passes;
        let so_far = ready.tile * self.plan.passes + done;

        if done >= self.plan.passes {
            ready.accumulator.read_into(&ready.gpu, &mut ready.image)?;
            ready.tile += 1;
            ready.progress.next_tile();
        }

        ready.window_surface.borrow_window().set_title(&format!(
            "rtx render: {} — {}%",
            self.image.label,
            so_far * 100 / total.max(1)
        ));

        Ok(())
    }

    /// Draw the preview into the window.
    fn present(&mut self) {
        let Some(ready) = self.ready.as_ref() else {
            return;
        };

        let surface = ready.window_surface.borrow_surface();
        let frame = match surface.get_current_texture() {
            Ok(frame) => frame,
            Err(e) => {
                log::warn!("could not get the next frame: {e:?}");
                return;
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let constants = shared::BlitConstants {
            image_width: ready.preview.width,
            image_height: ready.preview.height,
            surface_width: ready.surface_config.width,
            surface_height: ready.surface_config.height,
            scale: 1.0,
        };

        let mut encoder =
            ready
                .gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("preview_encoder"),
                });

        ready.blit.draw(&mut encoder, &view, &constants);

        ready.gpu.queue.submit(Some(encoder.finish()));
        frame.present();
    }

    /// Save the image if it is finished and has not been saved already.
    fn save(&mut self) {
        if self.saved || !self.finished() {
            return;
        }
        let Some(ready) = self.ready.as_ref() else {
            return;
        };
        self.saved = true;

        let saved = crate::render_app::save(
            &self.image.label,
            self.output.as_deref(),
            &ready.image,
            self.image.output.width,
            self.image.output.height,
        );

        match saved {
            Ok(path) => ready.progress.log_saved(&path),
            Err(e) => self.error = Some(e),
        }
    }
}

impl ApplicationHandler for PreviewApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        match self.init(event_loop) {
            Ok(ready) => self.ready = Some(ready),
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let closing = match &event {
            WindowEvent::CloseRequested => true,
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                matches!(event.logical_key, Key::Named(NamedKey::Escape))
                    || matches!(event.logical_key.as_ref(), Key::Character("q" | "Q"))
            }
            _ => false,
        };

        if closing {
            if !self.finished() {
                log::info!("closed before the render finished, nothing saved");
            }
            self.save();
            event_loop.exit();
            return;
        }

        match event {
            WindowEvent::Resized(new_size) => {
                if let Some(ready) = self.ready.as_mut() {
                    ready.surface_config.width = new_size.width.max(1);
                    ready.surface_config.height = new_size.height.max(1);
                    ready
                        .window_surface
                        .borrow_surface()
                        .configure(&ready.gpu.device, &ready.surface_config);
                }
            }
            WindowEvent::RedrawRequested => self.present(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.finished() {
            self.save();
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }

        if self.error.is_some() {
            return;
        }
        if let Err(e) = self.render_pass() {
            self.error = Some(e);
            event_loop.exit();
            return;
        }

        event_loop.set_control_flow(ControlFlow::Poll);

        if let Some(ready) = self.ready.as_ref() {
            ready.window_surface.borrow_window().request_redraw();
        }
    }
}

/// The window size for an image, keeping its aspect ratio within `MAX_WINDOW`.
fn window_size(width: u32, height: u32) -> LogicalSize<f64> {
    let (max_width, max_height) = MAX_WINDOW;
    let scale = (max_width / width as f64)
        .min(max_height / height as f64)
        .min(1.0);

    LogicalSize::new(width as f64 * scale, height as f64 * scale)
}

/// Render an image in a window that shows it accumulating, and save it once finished.
/// Closing the window early discards it.
pub fn run_preview(
    scene_path: PathBuf,
    image: ImageConfig,
    output: Option<PathBuf>,
    plan: RenderPlan,
) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    let mut app = PreviewApp::new(scene_path, image, output, plan);
    event_loop.run_app(&mut app)?;

    match app.error.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
