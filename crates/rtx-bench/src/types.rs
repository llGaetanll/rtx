use serde::Deserialize;
use serde::Serialize;

use crate::CameraPath;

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

#[derive(Serialize, Deserialize, Clone)]
pub struct BenchmarkMetadata {
    pub version: u32,
    pub timestamp: String,
    pub git_sha: String,
    pub scene: String,
    pub resolution: [u32; 2],
    pub samples: u32,
    pub bounces: u32,
    #[serde(default)]
    pub headless: bool,
    pub gpu: GpuInfo,
    pub camera_path: CameraPath,
}

#[derive(Serialize, Deserialize)]
pub struct FrameRecord {
    pub frame: u32,
    pub t: f32,
    pub time_us: u64,
    pub cam_pos: [f32; 3],
    pub cam_dir: [f32; 3],
    pub cam_vup: [f32; 3],
}
