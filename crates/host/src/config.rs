use std::error::Error;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use glam::Vec3;
use rtx_bench::CameraPath;
use rtx_bench::CatmullRomSpline;
use serde::Deserialize;

/// The file listing the benchmarks to run when none is named.
pub const BENCH_MANIFEST: &str = "bench.toml";

/// Fewest keyframes that define a camera path. The first and last only shape its ends.
const MIN_KEYFRAMES: usize = 4;

/// Parse a TOML file, naming the file in any error.
fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, Box<dyn Error>> {
    let contents = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;

    toml::from_str(&contents)
        .map_err(|e| format!("Failed to parse {}: {}", path.display(), e).into())
}

/// Fail if a label cannot be part of a file name.
fn check_label(label: &str, name: &str) -> Result<(), Box<dyn Error>> {
    if label.is_empty() || label.contains(['/', '\\']) {
        return Err(format!(
            "{name} has the label \"{label}\", but a label names files, \
             so it cannot be empty or contain slashes"
        )
        .into());
    }

    Ok(())
}

/// One benchmark: a scene and the video config that films it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchEntry {
    pub scene: PathBuf,
    pub config: PathBuf,
}

/// The contents of `bench.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchManifest {
    #[serde(rename = "benchmark")]
    pub benchmarks: Vec<BenchEntry>,
}

impl BenchManifest {
    /// Read the manifest at `path`. Fails if it lists no benchmarks.
    pub fn load(path: &Path) -> Result<Self, Box<dyn Error>> {
        let manifest: Self = read(path)?;
        if manifest.benchmarks.is_empty() {
            return Err(format!("{} lists no benchmarks", path.display()).into());
        }

        Ok(manifest)
    }
}

/// What a config file describes, from the `type` at the top of it.
#[derive(Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum ConfigType {
    Image,
    Video,
}

/// A still image: a fixed camera and what to produce with it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageConfig {
    #[serde(rename = "type")]
    pub kind: ConfigType,

    /// What a render is called when it is not given an output path.
    pub label: String,
    pub camera: Camera,
    pub quality: Quality,
    pub output: Output,

    /// Settings for `live` mode, which are optional in the file.
    #[serde(default)]
    pub live: Live,
}

/// A camera at one moment.
#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub position: [f32; 3],
    pub look_at: [f32; 3],

    /// The direction that appears as up in the image.
    pub vup: [f32; 3],

    /// Vertical field of view in degrees.
    pub fov: f32,

    /// Aperture angle in degrees. Zero disables depth of field.
    pub defocus_angle: f32,

    /// Distance to the plane of perfect focus.
    pub focus_dist: f32,
}

/// How much work goes into each pixel.
#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Quality {
    /// Rays per pixel.
    pub samples: u32,

    /// Maximum ray bounce depth.
    pub bounces: u32,
}

/// How `live` mode draws a scene. Any field left out of the file keeps its default.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Live {
    /// Rays per pixel in each frame.
    pub samples: u32,

    /// Maximum ray bounce depth.
    pub bounces: u32,

    /// Whether frames are summed while the camera is still.
    pub accumulate: bool,

    /// Rays per pixel at which a still view stops being refined. Zero never stops.
    pub max_samples: u32,

    /// Fraction of the window's resolution to trace at while the camera moves, above 0 and
    /// at most 1.
    pub moving_scale: f32,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            samples: 2,
            bounces: 10,
            accumulate: true,
            max_samples: 0,
            moving_scale: 1.0,
        }
    }
}

impl Live {
    pub fn quality(&self) -> Quality {
        Quality {
            samples: self.samples,
            bounces: self.bounces,
        }
    }
}

/// Size of the image to produce, in pixels.
#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub width: u32,
    pub height: u32,
}

/// A video: a moving camera and what to produce with it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoConfig {
    #[serde(rename = "type")]
    pub kind: ConfigType,

    /// What benchmark results are filed under.
    pub label: String,
    pub camera: VideoCamera,
    pub quality: Quality,
    pub output: VideoOutput,
}

/// A camera whose settings can change over time.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoCamera {
    pub position: Animated<[f32; 3]>,
    pub look_at: Animated<[f32; 3]>,
    pub vup: Animated<[f32; 3]>,
    pub fov: Animated<f32>,
    pub defocus_angle: Animated<f32>,
    pub focus_dist: Animated<f32>,
}

/// Size in pixels and length of the video to produce.
#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct VideoOutput {
    pub width: u32,
    pub height: u32,
    pub frames: u32,
}

/// A camera setting over the length of a video.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Animated<T> {
    /// One value throughout.
    Fixed(T),

    /// Values to interpolate through, evenly spaced in time.
    Keyframes(Vec<T>),
}

impl Animated<[f32; 3]> {
    /// The control points of the setting's spline.
    fn points(&self) -> Vec<Vec3> {
        match self {
            Self::Fixed(v) => vec![Vec3::from(*v); MIN_KEYFRAMES],
            Self::Keyframes(vs) => vs.iter().map(|v| Vec3::from(*v)).collect(),
        }
    }
}

impl Animated<f32> {
    /// The control points of the setting's spline, with the value in `x`.
    fn points(&self) -> Vec<Vec3> {
        match self {
            Self::Fixed(v) => vec![Vec3::new(*v, 0.0, 0.0); MIN_KEYFRAMES],
            Self::Keyframes(vs) => vs.iter().map(|v| Vec3::new(*v, 0.0, 0.0)).collect(),
        }
    }
}

impl<T> Animated<T> {
    /// How many control points the setting's spline has.
    fn keyframes(&self) -> usize {
        match self {
            Self::Fixed(_) => MIN_KEYFRAMES,
            Self::Keyframes(vs) => vs.len(),
        }
    }
}

/// Every camera setting of a video as a spline.
pub struct CameraTracks {
    position: CatmullRomSpline,
    look_at: CatmullRomSpline,
    vup: CatmullRomSpline,
    fov: CatmullRomSpline,
    defocus_angle: CatmullRomSpline,
    focus_dist: CatmullRomSpline,
}

impl CameraTracks {
    /// The camera at time `t`, from 0 at the start of the video to 1 at the end.
    pub fn at(&self, t: f32) -> Camera {
        Camera {
            position: self.position.evaluate(t).into(),
            look_at: self.look_at.evaluate(t).into(),
            vup: self.vup.evaluate(t).into(),
            fov: self.fov.evaluate(t).x,
            defocus_angle: self.defocus_angle.evaluate(t).x,
            focus_dist: self.focus_dist.evaluate(t).x,
        }
    }
}

impl VideoCamera {
    /// The splines the camera follows. Every setting must have at least `MIN_KEYFRAMES`.
    pub fn tracks(&self) -> CameraTracks {
        CameraTracks {
            position: CatmullRomSpline::new(self.position.points()),
            look_at: CatmullRomSpline::new(self.look_at.points()),
            vup: CatmullRomSpline::new(self.vup.points()),
            fov: CatmullRomSpline::new(self.fov.points()),
            defocus_angle: CatmullRomSpline::new(self.defocus_angle.points()),
            focus_dist: CatmullRomSpline::new(self.focus_dist.points()),
        }
    }

    /// The camera's position and target over `frames` frames, as recorded in benchmark
    /// results.
    pub fn path(&self, frames: u32) -> CameraPath {
        CameraPath::new(self.position.points(), self.look_at.points(), frames)
    }

    /// The name of each setting and how many keyframes it has.
    fn tracks_with_names(&self) -> [(&'static str, usize); 6] {
        [
            ("position", self.position.keyframes()),
            ("look_at", self.look_at.keyframes()),
            ("vup", self.vup.keyframes()),
            ("fov", self.fov.keyframes()),
            ("defocus_angle", self.defocus_angle.keyframes()),
            ("focus_dist", self.focus_dist.keyframes()),
        ]
    }
}

impl VideoConfig {
    /// Read and validate the video config at `path`.
    pub fn load(path: &Path) -> Result<Self, Box<dyn Error>> {
        let config: Self = read(path)?;
        config.validate(&path.display().to_string())?;

        Ok(config)
    }

    fn validate(&self, name: &str) -> Result<(), Box<dyn Error>> {
        if self.kind != ConfigType::Video {
            return Err(format!("{name} is an image config, not a video").into());
        }
        check_label(&self.label, name)?;
        if self.output.frames < 1 {
            return Err(format!("Video {name} needs at least 1 frame").into());
        }
        if self.quality.samples < 1 {
            return Err(format!("Video {name} needs at least 1 sample").into());
        }
        if self.quality.bounces < 1 {
            return Err(format!("Video {name} needs at least 1 bounce").into());
        }
        if self.output.width < 1 || self.output.height < 1 {
            return Err(format!("Video {name} needs a non-zero output size").into());
        }

        self.check_camera(name)
    }

    /// Fail if any setting has too few keyframes to make a spline.
    fn check_camera(&self, name: &str) -> Result<(), Box<dyn Error>> {
        for (field, keyframes) in self.camera.tracks_with_names() {
            if keyframes < MIN_KEYFRAMES {
                return Err(format!(
                    "Video {name} gives camera.{field} {keyframes} keyframes, \
                     but a path needs at least {MIN_KEYFRAMES}"
                )
                .into());
            }
        }

        Ok(())
    }
}

impl Camera {
    /// The vector from the camera to its target, not normalized.
    pub fn direction(&self) -> [f32; 3] {
        let (p, t) = (self.position, self.look_at);

        [t[0] - p[0], t[1] - p[1], t[2] - p[2]]
    }

    /// Push constants for viewing a scene through this camera, covering the whole image.
    pub fn constants(
        &self,
        width: u32,
        height: u32,
        quality: Quality,
        scene: crate::scene_data::SceneInfo,
    ) -> shared::ShaderConstants {
        shared::ShaderConstants {
            width,
            height,
            tile_x: 0,
            tile_y: 0,
            time: 0.0,
            cursor_x: 0.0,
            cursor_y: 0.0,
            cam_pos: self.position,
            cam_dir: self.direction(),
            cam_vup: self.vup,
            fov_v: self.fov,
            defocus_angle: self.defocus_angle,
            focus_dist: self.focus_dist,
            px_samples: quality.samples,
            max_ray_bounce: quality.bounces,
            seed: 0,
            background: bytemuck::cast(scene.background),
            light_count: scene.light_count,
        }
    }
}

impl ImageConfig {
    /// Read and validate the image config at `path`.
    pub fn load(path: &Path) -> Result<Self, Box<dyn Error>> {
        let config: Self = read(path)?;
        config.validate(&path.display().to_string())?;

        Ok(config)
    }

    fn validate(&self, name: &str) -> Result<(), Box<dyn Error>> {
        if self.kind != ConfigType::Image {
            return Err(format!("{name} is a video config, not an image").into());
        }
        check_label(&self.label, name)?;
        if self.quality.samples < 1 {
            return Err(format!("Image {name} needs at least 1 sample").into());
        }
        if self.quality.bounces < 1 {
            return Err(format!("Image {name} needs at least 1 bounce").into());
        }
        if self.output.width < 1 || self.output.height < 1 {
            return Err(format!("Image {name} needs a non-zero output size").into());
        }
        if self.live.samples < 1 {
            return Err(format!("Image {name} needs at least 1 live sample").into());
        }
        if self.live.bounces < 1 {
            return Err(format!("Image {name} needs at least 1 live bounce").into());
        }
        if !(self.live.moving_scale > 0.0 && self.live.moving_scale <= 1.0) {
            return Err(format!(
                "Image {name} needs a live moving_scale above 0 and at most 1, not {}",
                self.live.moving_scale
            )
            .into());
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::scene_data;

    #[test]
    fn every_image_config_loads() {
        let mut paths = scene_data::project_files("final.toml");
        paths.extend(scene_data::project_files("draft.toml"));
        assert!(!paths.is_empty(), "no image configs");

        let mut labels = HashSet::new();
        for path in paths {
            let config = ImageConfig::load(&path).unwrap_or_else(|e| panic!("{e}"));

            assert!(
                labels.insert(config.label.clone()),
                "{} reuses the label \"{}\"",
                path.display(),
                config.label
            );
        }
    }

    #[test]
    fn the_bench_manifest_points_at_files_that_exist() {
        let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let manifest = BenchManifest::load(&root.join(BENCH_MANIFEST)).unwrap();

        for entry in &manifest.benchmarks {
            let config = root.join(&entry.config);
            let scene = root.join(&entry.scene);

            assert!(scene.is_file(), "{} is not a file", entry.scene.display());
            VideoConfig::load(&config).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test]
    fn a_video_is_not_an_image() {
        let source = r#"
            type = "video"
            label = "test"
            [camera]
            position = [0.0, 1.0, 5.0]
            look_at = [0.0, 0.0, 0.0]
            vup = [0.0, 1.0, 0.0]
            fov = 40.0
            defocus_angle = 0.0
            focus_dist = 5.0
            [quality]
            samples = 8
            bounces = 10
            [output]
            width = 400
            height = 300
        "#;

        let config: ImageConfig = toml::from_str(source).unwrap();
        assert_eq!(config.kind, ConfigType::Video);
    }

    const IMAGE_WITHOUT_LIVE: &str = r#"
        type = "image"
        label = "test"
        [camera]
        position = [0.0, 1.0, 5.0]
        look_at = [0.0, 0.0, 0.0]
        vup = [0.0, 1.0, 0.0]
        fov = 40.0
        defocus_angle = 0.0
        focus_dist = 5.0
        [quality]
        samples = 100
        bounces = 20
        [output]
        width = 400
        height = 300
    "#;

    #[test]
    fn live_settings_default_when_absent() {
        let config: ImageConfig = toml::from_str(IMAGE_WITHOUT_LIVE).unwrap();

        assert_eq!(config.live, Live::default());
    }

    #[test]
    fn live_settings_default_field_by_field() {
        let source = format!("{IMAGE_WITHOUT_LIVE}\n[live]\nsamples = 4\naccumulate = false\n");
        let config: ImageConfig = toml::from_str(&source).unwrap();

        assert_eq!(
            config.live,
            Live {
                samples: 4,
                accumulate: false,
                ..Live::default()
            }
        );
    }

    #[test]
    fn the_sample_cap_is_off_unless_set() {
        assert_eq!(Live::default().max_samples, 0);

        let source = format!("{IMAGE_WITHOUT_LIVE}\n[live]\nmax_samples = 4096\n");
        let config: ImageConfig = toml::from_str(&source).unwrap();

        assert_eq!(config.live.max_samples, 4096);
    }

    #[test]
    fn moving_scale_is_off_unless_set() {
        assert_eq!(Live::default().moving_scale, 1.0);

        let source = format!("{IMAGE_WITHOUT_LIVE}\n[live]\nmoving_scale = 0.5\n");
        let config: ImageConfig = toml::from_str(&source).unwrap();

        assert_eq!(config.live.moving_scale, 0.5);
        config.validate("half").unwrap();
    }

    #[test]
    fn moving_scale_out_of_range_is_rejected() {
        for scale in ["0.0", "-0.5", "1.5", "nan"] {
            let source = format!("{IMAGE_WITHOUT_LIVE}\n[live]\nmoving_scale = {scale}\n");
            let config: ImageConfig = toml::from_str(&source).unwrap();
            let error = config.validate("bad").unwrap_err().to_string();

            assert!(error.contains("moving_scale"), "{scale}: {error}");
        }
    }

    #[test]
    fn zero_live_samples_are_rejected() {
        let source = format!("{IMAGE_WITHOUT_LIVE}\n[live]\nsamples = 0\n");
        let config: ImageConfig = toml::from_str(&source).unwrap();
        let error = config.validate("zero").unwrap_err().to_string();

        assert!(error.contains("live sample"), "{error}");
    }

    #[test]
    fn every_bench_config_loads() {
        let paths = scene_data::project_files("bench.toml");
        assert!(!paths.is_empty(), "no bench configs");

        let mut labels = HashSet::new();
        for path in paths {
            let config = VideoConfig::load(&path).unwrap_or_else(|e| panic!("{e}"));

            assert!(
                labels.insert(config.label.clone()),
                "{} reuses the label \"{}\"",
                path.display(),
                config.label
            );
        }
    }

    #[test]
    fn a_label_is_required() {
        let source = IMAGE_WITHOUT_LIVE.replace("label = \"test\"", "");
        let error = match toml::from_str::<ImageConfig>(&source) {
            Ok(_) => panic!("a config with no label was accepted"),
            Err(e) => e.to_string(),
        };

        assert!(error.contains("label"), "{error}");
    }

    #[test]
    fn a_label_that_cannot_name_a_file_is_rejected() {
        for label in ["", "a/b"] {
            let source =
                IMAGE_WITHOUT_LIVE.replace("label = \"test\"", &format!("label = \"{label}\""));
            let config: ImageConfig = toml::from_str(&source).unwrap();
            let error = config.validate("bad").unwrap_err().to_string();

            assert!(error.contains("label"), "{error}");
        }
    }

    fn camera(look_at: &str) -> VideoCamera {
        let source = format!(
            r#"
            position = [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [3.0, 0.0, 0.0],
            ]
            look_at = {look_at}
            vup = [0.0, 1.0, 0.0]
            fov = 40.0
            defocus_angle = 0.0
            focus_dist = 5.0
            "#
        );

        toml::from_str(&source).unwrap()
    }

    #[test]
    fn a_fixed_field_does_not_move() {
        let tracks = camera("[7.0, 8.0, 9.0]").tracks();

        for t in [0.0, 0.25, 0.5, 1.0] {
            assert_eq!(tracks.at(t).look_at, [7.0, 8.0, 9.0], "at t={t}");
            assert_eq!(tracks.at(t).fov, 40.0, "at t={t}");
        }
    }

    #[test]
    fn keyframes_are_interpolated_across_the_path() {
        let tracks =
            camera("[[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 2.0, 0.0], [0.0, 3.0, 0.0]]").tracks();

        assert_eq!(tracks.at(0.0).look_at[1], 1.0);
        assert_eq!(tracks.at(1.0).look_at[1], 2.0);
        assert!((tracks.at(0.5).look_at[1] - 1.5).abs() < 1e-5);
    }

    #[test]
    fn a_short_keyframe_list_is_rejected() {
        let source = r#"
            type = "video"
            label = "test"
            [camera]
            position = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]
            look_at = [0.0, 0.0, 0.0]
            vup = [0.0, 1.0, 0.0]
            fov = 40.0
            defocus_angle = 0.0
            focus_dist = 5.0
            [quality]
            samples = 8
            bounces = 10
            [output]
            width = 400
            height = 300
            frames = 60
        "#;

        let config: VideoConfig = toml::from_str(source).unwrap();
        let error = config.check_camera("short").unwrap_err().to_string();

        assert!(error.contains("position"), "{error}");
        assert!(error.contains("3 keyframes"), "{error}");
    }
}
