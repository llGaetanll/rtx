use std::error::Error;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use futures::executor::block_on;
use glam::Mat3;
use glam::Quat;
use glam::Vec3;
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
use crate::scene_data;
use crate::window_surface::WindowSurface;
use crate::window_surface::WindowSurfaceBuilder;

/// How often the window title is refreshed.
const TITLE_INTERVAL: Duration = Duration::from_millis(250);

/// How long the camera has to be still before the view returns to full resolution.
const MOVING_HOLD: Duration = Duration::from_millis(100);

/// Which movement keys are held down.
#[derive(Default)]
struct KeysHeld {
    w: bool,
    a: bool,
    s: bool,
    d: bool,
    space: bool,
    c: bool,
}

impl KeysHeld {
    fn any(&self) -> bool {
        self.w || self.a || self.s || self.d || self.space || self.c
    }
}

/// The interactive window: a camera flown around a scene.
pub struct LiveApp {
    /// The config the view started from, which still supplies the lens settings.
    image: ImageConfig,
    scene_path: PathBuf,
    gpu: Option<GpuContext>,
    config: Option<wgpu::SurfaceConfiguration>,

    /// Sums frames while the camera is still.
    accumulator: Option<Accumulator>,
    blit: Option<Blit>,
    scene_buffers: Option<SceneBuffers>,
    scene: crate::scene_data::SceneInfo,

    /// Declared after everything that holds a GPU handle, so that it is dropped last.
    window_surface: Option<WindowSurface>,
    close_requested: bool,
    start: Instant,
    cursor_x: f32,
    cursor_y: f32,
    cam_pos: Vec3,

    /// Rotation of the camera, which looks down its own negative Z axis.
    cam_orientation: Quat,
    keys_held: KeysHeld,
    last_cursor_x: f32,
    last_cursor_y: f32,
    last_frame: Instant,

    /// The camera the accumulated frames were drawn from.
    drawn_pos: Vec3,
    drawn_orientation: Quat,

    /// When the title was last refreshed.
    title_updated: Instant,

    /// Frames drawn since then.
    frames_since_title: u32,

    /// Whether the still view has reached `max_samples`, so tracing has stopped.
    converged: bool,

    /// When the camera last moved, or `None` if it never has.
    last_moved: Option<Instant>,
}

impl LiveApp {
    pub fn new(config: ImageConfig, scene_path: PathBuf) -> Self {
        let camera = config.camera;
        let cam_pos = Vec3::from(camera.position);

        Self {
            image: config,
            scene_path,
            gpu: None,
            window_surface: None,
            config: None,
            accumulator: None,
            blit: None,
            scene_buffers: None,
            scene: Default::default(),
            close_requested: false,
            start: Instant::now(),
            cursor_x: 0.0,
            cursor_y: 0.0,
            cam_pos,
            cam_orientation: orientation(camera),
            keys_held: KeysHeld::default(),
            last_cursor_x: 0.0,
            last_cursor_y: 0.0,
            last_frame: Instant::now(),
            drawn_pos: cam_pos,
            drawn_orientation: orientation(camera),
            title_updated: Instant::now(),
            frames_since_title: 0,
            converged: false,
            last_moved: None,
        }
    }

    /// Move and turn the camera according to the keys held and the cursor's movement since
    /// the last call.
    fn update_camera(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;

        let first_frame = self.last_cursor_x == 0.0 && self.last_cursor_y == 0.0;
        let mouse_dx = if first_frame {
            0.0
        } else {
            self.cursor_x - self.last_cursor_x
        };
        let mouse_dy = if first_frame {
            0.0
        } else {
            self.cursor_y - self.last_cursor_y
        };
        self.last_cursor_x = self.cursor_x;
        self.last_cursor_y = self.cursor_y;

        let sensitivity = 0.003;

        let yaw_delta = Quat::from_rotation_y(-mouse_dx * sensitivity);

        let pitch_delta = Quat::from_rotation_x(-mouse_dy * sensitivity);

        self.cam_orientation = yaw_delta * self.cam_orientation * pitch_delta;

        self.cam_orientation = self.cam_orientation.normalize();

        let forward = self.cam_orientation * Vec3::NEG_Z;
        let right = self.cam_orientation * Vec3::X;

        let forward_horizontal = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
        let right_horizontal = Vec3::new(right.x, 0.0, right.z).normalize_or_zero();

        let speed = 5.0 * dt;

        if self.keys_held.w {
            self.cam_pos += forward_horizontal * speed;
        }
        if self.keys_held.s {
            self.cam_pos -= forward_horizontal * speed;
        }
        if self.keys_held.a {
            self.cam_pos -= right_horizontal * speed;
        }
        if self.keys_held.d {
            self.cam_pos += right_horizontal * speed;
        }
        if self.keys_held.space {
            self.cam_pos.y += speed;
        }
        if self.keys_held.c {
            self.cam_pos.y -= speed;
        }

        let cam_dir = self.cam_dir();
        log::debug!(
            "Camera: pos=({:.1}, {:.1}, {:.1}) dir=({:.2}, {:.2}, {:.2})",
            self.cam_pos.x,
            self.cam_pos.y,
            self.cam_pos.z,
            cam_dir.x,
            cam_dir.y,
            cam_dir.z,
        );
    }

    /// The direction the camera faces.
    fn cam_dir(&self) -> Vec3 {
        self.cam_orientation * Vec3::NEG_Z
    }

    /// The camera's up direction.
    fn cam_vup(&self) -> Vec3 {
        self.cam_orientation * Vec3::Y
    }

    /// Open the window and upload the scene.
    async fn init(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let window_attributes = WindowAttributes::default()
            .with_title("rtx live")
            .with_inner_size(LogicalSize::new(800.0, 600.0));
        let window_box = event_loop.create_window(window_attributes)?;

        let instance = GpuContext::create_instance();

        let window_surface = WindowSurfaceBuilder {
            window: Box::new(window_box),
            surface_builder: |window| {
                instance
                    .create_surface(window)
                    .expect("Failed to create surface")
            },
        }
        .build();

        window_surface.borrow_window().set_cursor_visible(false);
        let window_size = window_surface.borrow_window().inner_size();
        let surface = window_surface.borrow_surface();

        let gpu = GpuContext::new(instance, Some(surface)).await?;

        let swapchain_format = crate::blit::surface_format(surface, &gpu.adapter);

        let scene = scene_data::load(&self.scene_path)?;
        self.scene = scene.info();
        let scene_buffers = gpu.upload_scene(&scene);

        let width = window_size.width.max(1);
        let height = window_size.height.max(1);
        let accumulator = Accumulator::tiled(
            &gpu,
            &Tiling::new(&gpu.device, width, height),
            scene_buffers.specialization,
        )?;
        let blit = Blit::new(&gpu, accumulator.view(), swapchain_format);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: swapchain_format,
            width: window_size.width,
            height: window_size.height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: Default::default(),
        };
        surface.configure(&gpu.device, &config);

        self.gpu = Some(gpu);
        self.window_surface = Some(window_surface);
        self.config = Some(config);
        self.accumulator = Some(accumulator);
        self.blit = Some(blit);
        self.scene_buffers = Some(scene_buffers);
        self.start = Instant::now();
        Ok(())
    }

    /// Update the camera and draw one frame, adding to the accumulated image if the view is
    /// unchanged.
    fn render(&mut self) {
        self.update_camera();
        let cam_dir = self.cam_dir();
        let cam_vup = self.cam_vup();

        let (Some(window_surface), Some(gpu), Some(config)) =
            (&self.window_surface, &self.gpu, &self.config)
        else {
            return;
        };
        let (Some(accumulator), Some(blit), Some(scene_buffers)) =
            (&mut self.accumulator, &self.blit, &self.scene_buffers)
        else {
            return;
        };

        if config.width == 0 || config.height == 0 {
            return;
        }

        let moved =
            self.cam_pos != self.drawn_pos || self.cam_orientation != self.drawn_orientation;
        if moved || !self.image.live.accumulate {
            accumulator.reset();
            self.drawn_pos = self.cam_pos;
            self.drawn_orientation = self.cam_orientation;
        }
        if moved {
            self.last_moved = Some(Instant::now());
        }

        let live = self.image.live;
        let low_res = live.moving_scale < 1.0
            && self
                .last_moved
                .is_some_and(|moved| moved.elapsed() < MOVING_HOLD);
        let (width, height) = if low_res {
            (
                scaled(config.width, live.moving_scale),
                scaled(config.height, live.moving_scale),
            )
        } else {
            (config.width, config.height)
        };
        accumulator.set_image_size(width, height);

        let surface = window_surface.borrow_surface();
        let frame = match surface.get_current_texture() {
            Ok(frame) => frame,
            Err(e) => {
                eprintln!("Error getting next frame: {e:?}");
                return;
            }
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });

        let constants = shared::ShaderConstants {
            time: self.start.elapsed().as_secs_f32(),
            cursor_x: self.cursor_x,
            cursor_y: self.cursor_y,
            cam_pos: self.cam_pos.into(),
            cam_dir: cam_dir.into(),
            cam_vup: cam_vup.into(),
            ..self
                .image
                .camera
                .constants(config.width, config.height, live.quality(), self.scene)
        };

        let samples_before = accumulator.passes_done() * live.samples;
        let capped = live.max_samples > 0 && samples_before >= live.max_samples;
        if !capped {
            accumulator.record_pass(&mut encoder, scene_buffers, &constants, live.samples);
        }

        let passes = accumulator.passes_done();
        let samples = passes * live.samples;
        self.converged = !low_res && live.max_samples > 0 && samples >= live.max_samples;
        blit.draw(
            &mut encoder,
            &view,
            &shared::BlitConstants {
                image_width: width,
                image_height: height,
                surface_width: config.width,
                surface_height: config.height,
                scale: 1.0 / passes as f32,
            },
        );

        gpu.queue.submit(Some(encoder.finish()));
        frame.present();

        self.frames_since_title += 1;
        let since = self.title_updated.elapsed();
        if self.converged {
            window_surface
                .borrow_window()
                .set_title(&format!("rtx live: converged, {samples} samples/px"));
        } else if since >= TITLE_INTERVAL {
            let fps = self.frames_since_title as f32 / since.as_secs_f32();
            window_surface
                .borrow_window()
                .set_title(&format!("rtx live: {fps:.0} fps, {samples} samples/px"));
            self.title_updated = Instant::now();
            self.frames_since_title = 0;
        }
    }
}

impl ApplicationHandler for LiveApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(e) = block_on(self.init(event_loop)) {
            eprintln!("Initialization error: {e}");
            event_loop.exit();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let redraw = matches!(event, WindowEvent::RedrawRequested);

        match event {
            WindowEvent::CloseRequested => self.close_requested = true,
            WindowEvent::Resized(new_size) => {
                if let Some(config) = self.config.as_mut() {
                    config.width = new_size.width;
                    config.height = new_size.height;
                    let visible = new_size.width > 0 && new_size.height > 0;
                    if let (true, Some(ws), Some(gpu)) = (visible, &self.window_surface, &self.gpu)
                    {
                        ws.borrow_surface().configure(&gpu.device, config);

                        if let (Some(accumulator), Some(blit)) =
                            (&mut self.accumulator, &mut self.blit)
                        {
                            accumulator.resize(gpu, new_size.width, new_size.height);
                            blit.rebind(gpu, accumulator.view());
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_x = position.x as f32;
                self.cursor_y = position.y as f32;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                match &event.logical_key {
                    Key::Named(NamedKey::Escape) => {
                        if pressed {
                            self.close_requested = true;
                        }
                    }
                    Key::Named(NamedKey::Space) => self.keys_held.space = pressed,
                    Key::Character(c) => match c.as_str() {
                        "w" | "W" => self.keys_held.w = pressed,
                        "a" | "A" => self.keys_held.a = pressed,
                        "s" | "S" => self.keys_held.s = pressed,
                        "d" | "D" => self.keys_held.d = pressed,
                        "c" | "C" => self.keys_held.c = pressed,
                        "q" | "Q" => {
                            if pressed {
                                self.close_requested = true;
                            }
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => self.render(),
            _ => {}
        }

        if self.close_requested {
            event_loop.exit();
        } else if !redraw && let Some(ws) = &self.window_surface {
            ws.borrow_window().request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.close_requested {
            event_loop.exit();
            return;
        }

        if self.converged && !self.keys_held.any() {
            event_loop.set_control_flow(ControlFlow::Wait);
        } else {
            if let Some(ws) = &self.window_surface {
                ws.borrow_window().request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::Poll);
        }
    }
}

/// A dimension scaled down, never below one pixel.
fn scaled(size: u32, scale: f32) -> u32 {
    ((size as f32 * scale).round() as u32).max(1)
}

/// The rotation that points a camera from its position at its target.
fn orientation(camera: crate::config::Camera) -> Quat {
    let forward = Vec3::from(camera.direction()).normalize_or(Vec3::NEG_Z);
    let right = forward
        .cross(Vec3::from(camera.vup))
        .try_normalize()
        .unwrap_or(Vec3::X);
    let back = -forward;

    Quat::from_mat3(&Mat3::from_cols(right, back.cross(right), back)).normalize()
}

/// Fly around a scene in a window, starting from an image config's camera, until the
/// window is closed.
pub fn run_live(scene_path: &Path, config_path: &Path) -> Result<(), Box<dyn Error>> {
    let config = ImageConfig::load(config_path)?;
    log::debug!("Running live with scene: {}", scene_path.display());

    let event_loop = EventLoop::new()?;
    let mut app = LiveApp::new(config, scene_path.to_path_buf());
    event_loop.run_app(&mut app).map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Camera;

    fn camera(position: [f32; 3], look_at: [f32; 3]) -> Camera {
        Camera {
            position,
            look_at,
            vup: [0.0, 1.0, 0.0],
            fov: 40.0,
            defocus_angle: 0.0,
            focus_dist: 10.0,
        }
    }

    #[test]
    fn orientation_faces_the_target() {
        for (position, look_at) in [
            ([278.0, 278.0, -800.0], [278.0, 278.0, 0.0]),
            ([13.0, 2.0, 3.0], [0.0, 0.0, 0.0]),
            ([0.0, 2.0, 5.0], [0.0, 0.5, 0.0]),
        ] {
            let camera = camera(position, look_at);
            let rotation = orientation(camera);

            let wanted = Vec3::from(camera.direction()).normalize();
            let facing = rotation * Vec3::NEG_Z;
            assert!(
                (facing - wanted).length() < 1e-5,
                "looking {facing} instead of {wanted}"
            );

            let up = rotation * Vec3::Y;
            assert!(up.dot(Vec3::Y) > 0.0, "upside down: {up}");
            assert!(up.dot(facing).abs() < 1e-5, "up is not perpendicular: {up}");
        }
    }
}
