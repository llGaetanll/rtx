use std::cell::RefCell;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use chrono::Utc;
use futures::executor::block_on;

use crate::config::ImageConfig;
use crate::gpu::AccumulatedRender;
use crate::gpu::GpuContext;
use crate::scene_data;

/// Most rays per pixel to trace in one pass.
const SAMPLES_PER_PASS: u32 = 8;

/// Directory images are saved to.
const OUTPUT_DIR: &str = "renders";

/// How a sample count is divided into passes.
#[derive(Copy, Clone)]
pub struct RenderPlan {
    pub passes: u32,
    pub samples_per_pass: u32,

    /// Rays per pixel over all passes, which can exceed the number requested.
    pub samples: u32,
}

impl RenderPlan {
    /// Divide `requested` samples into equal passes, rounding the total up as needed.
    fn new(name: &str, requested: u32) -> Self {
        let passes = requested.div_ceil(SAMPLES_PER_PASS);
        let samples_per_pass = requested.div_ceil(passes);
        let samples = passes * samples_per_pass;

        if samples != requested {
            log::debug!(
                "{name}: rounded {requested} samples up to {samples} ({passes} passes of {samples_per_pass})"
            );
        }

        Self {
            passes,
            samples_per_pass,
            samples,
        }
    }
}

/// Convert linear RGBA floats to an opaque 8 bit sRGB image.
fn encode_srgb(accumulated: &[f32], width: u32, height: u32) -> image::RgbaImage {
    let mut bytes = Vec::with_capacity((width * height * 4) as usize);

    for pixel in accumulated.chunks_exact(4) {
        for channel in &pixel[..3] {
            bytes.push((linear_to_srgb(*channel) * 255.0 + 0.5) as u8);
        }
        bytes.push(255);
    }

    image::RgbaImage::from_raw(width, height, bytes).expect("Failed to build image from pixel data")
}

/// The sRGB encoding of a linear value, clamped to between 0 and 1.
fn linear_to_srgb(linear: f32) -> f32 {
    let linear = linear.clamp(0.0, 1.0);

    if linear <= 0.0031308 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// A duration in its largest one or two units, such as `1h05m` or `42s`.
pub fn format_duration(duration: Duration) -> String {
    let total = duration.as_secs();
    let (hours, minutes, seconds) = (total / 3600, (total % 3600) / 60, total % 60);

    if hours > 0 {
        format!("{hours}h{minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m{seconds:02}s")
    } else if total > 0 {
        format!("{seconds}s")
    } else {
        format!("{:.1}s", duration.as_secs_f64())
    }
}

/// Tracks and logs how far along a render is, counted in passes over single tiles.
pub struct Progress {
    plan: RenderPlan,
    tiles: u32,

    /// Rays traced by one pass over an average tile.
    samples_per_tile_pass: u64,

    /// Passes finished so far, over all tiles.
    tile_passes_done: u32,

    /// The tile being drawn, counted from one.
    tile: u32,
    start: Instant,
}

impl Progress {
    pub fn new(plan: RenderPlan, width: u32, height: u32, tiles: u32) -> Self {
        let per_pass = (width as u64) * (height as u64) * (plan.samples_per_pass as u64);

        Self {
            plan,
            tiles,
            samples_per_tile_pass: per_pass / tiles.max(1) as u64,
            tile_passes_done: 0,
            tile: 1,
            start: Instant::now(),
        }
    }

    /// Passes needed over all tiles.
    fn total_tile_passes(&self) -> u32 {
        self.plan.passes * self.tiles
    }

    /// Average speed so far, in millions of rays per second.
    fn msamples_per_second(&self) -> f64 {
        (self.samples_per_tile_pass * self.tile_passes_done as u64) as f64
            / self.start.elapsed().as_secs_f64()
            / 1e6
    }

    /// Log how the image is divided, if there is more than one tile.
    pub fn log_tiling(&self, tile_width: u32, tile_height: u32) {
        if self.tiles > 1 {
            log::info!(
                "rendering in {} tiles of up to {}x{}",
                self.tiles,
                tile_width,
                tile_height
            );
        }
    }

    /// Report later passes as belonging to the next tile.
    pub fn next_tile(&mut self) {
        self.tile += 1;
    }

    /// Record a finished pass and log it with an estimate of the time left. `done` is the
    /// number of passes finished on the current tile.
    pub fn log_pass(&mut self, done: u32) {
        self.tile_passes_done += 1;

        let total = self.total_tile_passes();
        let eta = self.start.elapsed() / self.tile_passes_done * (total - self.tile_passes_done);

        let where_ = if self.tiles > 1 {
            format!("tile {}/{}  ", self.tile, self.tiles)
        } else {
            String::new()
        };

        log::info!(
            "{}pass {}/{}  {}/{} spp  {}%  {:.1} Msamples/s  eta {}",
            where_,
            done,
            self.plan.passes,
            done * self.plan.samples_per_pass,
            self.plan.samples,
            self.tile_passes_done * 100 / total,
            self.msamples_per_second(),
            format_duration(eta)
        );
    }

    /// Log where the image was saved and how long it took.
    pub fn log_saved(&self, path: &Path) {
        log::info!(
            "saved {} ({} spp in {}, {:.1} Msamples/s avg)",
            path.display(),
            self.plan.samples,
            format_duration(self.start.elapsed()),
            self.msamples_per_second()
        );
    }
}

/// Fail if an image could not be saved to `path`, creating its directory if needed. Meant
/// to be called before rendering, so that a bad path does not cost a finished render.
fn check_output(path: &Path) -> Result<(), Box<dyn Error>> {
    if path.extension().is_none_or(|e| e != "png") {
        return Err(format!("Output {} is not a .png file", path.display()).into());
    }
    if path.is_dir() {
        return Err(format!("Output {} is a directory", path.display()).into());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    }

    Ok(())
}

/// Save linear RGBA floats as a PNG and return its path, which is a timestamped file in
/// `OUTPUT_DIR` named after `label` unless `output` says otherwise.
pub fn save(
    label: &str,
    output: Option<&Path>,
    accumulated: &[f32],
    width: u32,
    height: u32,
) -> Result<PathBuf, Box<dyn Error>> {
    let image = encode_srgb(accumulated, width, height);
    let path = match output {
        Some(path) => path.to_path_buf(),
        None => {
            fs::create_dir_all(OUTPUT_DIR)?;
            let timestamp = Utc::now().format("%Y-%m-%d-%H-%M-%S");
            Path::new(OUTPUT_DIR).join(format!("{label}-{timestamp}.png"))
        }
    };
    image.save(&path)?;

    Ok(path)
}

/// Log what is about to be rendered.
pub fn log_start(scene_path: &Path, def: &ImageConfig, plan: RenderPlan) {
    log::info!(
        "rendering {} ({}) {}x{} {} spp {} bounces",
        def.label,
        scene_path.display(),
        def.output.width,
        def.output.height,
        plan.samples,
        def.quality.bounces
    );
}

/// Render a scene through an image config and save the result as `save` does, showing it in
/// a window when `preview` is set.
pub fn run_render(
    scene_path: &Path,
    config_path: &Path,
    output: Option<PathBuf>,
    preview: bool,
) -> Result<(), Box<dyn Error>> {
    let def = ImageConfig::load(config_path)?;
    let plan = RenderPlan::new(&def.label, def.quality.samples);

    if let Some(output) = &output {
        check_output(output)?;
    }

    if preview {
        return crate::preview_app::run_preview(scene_path.to_path_buf(), def, output, plan);
    }

    let instance = GpuContext::create_instance();
    let gpu = block_on(GpuContext::new(instance, None))?;

    let width = def.output.width;
    let height = def.output.height;
    let RenderPlan {
        passes,
        samples_per_pass,
        ..
    } = plan;

    log_start(scene_path, &def, plan);

    let scene = scene_data::load(scene_path)?;
    let buffers = gpu.upload_scene(&scene);

    let request = AccumulatedRender {
        scene: &buffers,
        width,
        height,
        passes,
        samples_per_pass,
        constants: def
            .camera
            .constants(width, height, def.quality, scene.info()),
    };

    let tiling = crate::gpu::Tiling::new(&gpu.device, width, height);
    let progress = RefCell::new(Progress::new(plan, width, height, tiling.tile_count()));
    progress
        .borrow()
        .log_tiling(tiling.tile_width, tiling.tile_height);

    let accumulated = block_on(gpu.render_to_image_accumulated(
        &request,
        |accum| progress.borrow_mut().log_pass(accum.passes_done()),
        |_| progress.borrow_mut().next_tile(),
    ))?;

    let path = save(&def.label, output.as_deref(), &accumulated, width, height)?;
    progress.borrow().log_saved(&path);

    Ok(())
}
