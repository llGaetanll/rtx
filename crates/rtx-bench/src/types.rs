use serde::Deserialize;
use serde::Serialize;

use crate::CameraPath;

/// The GPU a benchmark ran on.
#[derive(Serialize, Deserialize, Clone)]
pub struct GpuInfo {
    pub name: String,
    pub driver: String,
    pub backend: String,
}

impl GpuInfo {
    pub fn new(name: String, driver: String, backend: String) -> Self {
        Self {
            name,
            driver,
            backend,
        }
    }
}

/// The settings of a benchmark run, stored as the first line of its results file.
#[derive(Serialize, Deserialize, Clone)]
pub struct BenchmarkMetadata {
    pub version: u32,
    pub timestamp: String,
    pub git_sha: String,
    pub scene: String,
    pub resolution: [u32; 2],
    pub samples: u32,
    pub bounces: u32,

    /// Whether the run had no window. False if missing from the file.
    #[serde(default)]
    pub headless: bool,
    pub gpu: GpuInfo,
    pub camera_path: CameraPath,
}

/// The timing and camera of one frame, stored as one line of a results file.
#[derive(Serialize, Deserialize)]
pub struct FrameRecord {
    pub frame: u32,

    /// Time along the camera path, from 0 to 1.
    pub t: f32,

    /// Time taken to render, in microseconds.
    pub time_us: u64,
    pub cam_pos: [f32; 3],
    pub cam_dir: [f32; 3],
    pub cam_vup: [f32; 3],
}
