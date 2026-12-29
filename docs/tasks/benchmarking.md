# Benchmarking Infrastructure

Track rendering performance across commits to detect regressions.

## Relevant Files

- `crates/rtx-bench/src/spline.rs` - `CatmullRomSpline` implementation
- `crates/rtx-bench/src/camera_path.rs` - `CameraPath` and `CameraFrame` types (frame = position + look-at target)
- `crates/rtx-bench/src/types.rs` - `BenchmarkMetadata`, `FrameRecord`, `GpuInfo` types
- `crates/host/src/bench_app.rs` - Benchmark application with render loop
- `crates/host/src/cli.rs` - CLI definitions including `bench` subcommand
- `crates/host/src/config.rs` - The config formats, including `VideoConfig`
- `projects/*/bench.toml` - The camera paths benchmarks run
- `bench.toml` in the root - Which scene each of those cameras flies through

## Overview

Run `cargo run --release -- bench` to execute all benchmarks. The camera follows a predefined spline path through a scene, recording frame timing data. Results are saved to `bench/results/<git-sha>/<datetime>-<label>.jsonl`.

## Status

### Core Infrastructure

- [x] `CatmullRomSpline` - interpolates through control points
- [x] `CameraPath` - combines position and look-at splines with duration
- [x] `bench` CLI subcommand - runs benchmark with animated camera
- [x] Benchmark exits after camera path completes
- [x] `--headless` renders into an offscreen texture instead of a window, at the
      config's exact size. Recorded as `headless` in the metadata

### Output & Metadata

- [x] Benchmark output file (JSONL format with metadata + per-frame records)
- [x] Git SHA baked in at build time (7 characters)
- [x] GPU info capture from wgpu adapter
- [x] Frame timing (wall-clock)
- [x] Datetime in output filename

### Benchmark Definitions

- [x] Benchmark definitions as video configs in `projects/*/bench.toml` (scene + camera path)
- [x] `--scene` CLI argument for single benchmark
- [x] Output filename uses the config's label instead of scene name
- [x] Run all benchmarks when no name specified

### Future Enhancements

- [ ] Automated regression detection: compare results across commits
- [x] Present without vsync, and wait on the queue before recording, so frame times
      measure the render rather than the refresh interval
- [ ] GPU timestamps: use wgpu timestamp queries for more accurate GPU timing

Every frame is recorded, including the first ones that pay for pipeline compilation
and a GPU still at idle clocks. Discarding them was tried and dropped: it hides real
startup cost, and a spike at the head of a run is easy enough to read past in the
per-frame chart. Expect the first run after a build to be slower than a repeat run.

## Benchmark Definition Format

A benchmark is a video config: a scene, a camera that moves, and a frame count.
The frames are timed and thrown away rather than saved, which is the only thing
that separates `bench` from rendering the same file out.

Definitions are video configs, by convention `bench.toml` in a project's
directory, and the config's `label` is used in the output filename
(`bench/results/<git-sha>/<datetime>-<label>.jsonl`). The scene a config is flown
through is the `--scene` path, or its partner in `bench.toml`:

```toml
type = "video"
label = "cornell_box"

[camera]
# A list is keyframes on a spline; a single value is held for the whole path.
position = [
    [5.0, 2.0, 5.0],
    [5.0, 1.5, 0.0],
    [5.0, 2.0, -5.0],
    # ... more control points
]
look_at = [0.0, 0.5, 0.0]
vup = [0.0, 1.0, 0.0]
fov = 40.0
defocus_angle = 0.0
focus_dist = 5.0

# Set these explicitly: they decide how long a run takes, and results are only
# comparable across commits when they match.
[quality]
samples = 8
bounces = 10

[output]
width = 400
height = 300
frames = 60
```

Any camera field given as a list needs at least 4 keyframes, which is what a
Catmull-Rom spline needs before it describes a curve.

## Output Format

Single JSONL file per benchmark run: `bench/results/<git-sha>/<datetime>-<label>.jsonl`

**Every line is a single JSON object, including the first line (metadata).** This allows streaming writes and easy parsing.

### File Structure

**Line 1: Benchmark metadata**
```json
{"version": 1, "timestamp": "2024-01-15T10:30:00Z", "git_sha": "abc123def456", "scene": "projects/cornell_box/scene.toml", "resolution": [800, 600], "gpu": {"name": "NVIDIA GeForce RTX 3080", "driver": "535.154.05", "backend": "Vulkan"}, "camera_path": {"duration_secs": 10.0, "position_points": [[5.0, 2.0, 5.0], ...], "look_at_points": [[0.0, 0.5, 0.0], ...]}}
```

**Lines 2+: Per-frame data**
```json
{"frame": 0, "t": 0.0, "time_us": 16234, "cam_pos": [5.0, 2.0, 5.0], "cam_dir": [-0.7, -0.1, -0.7], "cam_vup": [0.0, 1.0, 0.0]}
{"frame": 1, "t": 0.003, "time_us": 15891, "cam_pos": [5.1, 2.0, 4.9], "cam_dir": [-0.7, -0.1, -0.7], "cam_vup": [0.0, 1.0, 0.0]}
...
```

### Field Descriptions

**Metadata:**
- `version` - format version for future compatibility
- `timestamp` - ISO 8601 when benchmark started
- `git_sha` - commit hash (from `git rev-parse HEAD`)
- `scene` - path to the scene file the video looks at
- `resolution` - window dimensions `[width, height]`
- `gpu.name` - adapter name from wgpu
- `gpu.driver` - driver version string
- `gpu.backend` - Vulkan/Metal/DX12/etc
- `camera_path` - full spline data for reproducibility

**Per-frame:**
- `frame` - frame number (0-indexed)
- `t` - spline parameter (0.0 to 1.0)
- `time_us` - frame render time in microseconds
- `cam_pos` - camera position `[x, y, z]`
- `cam_dir` - camera direction `[x, y, z]`
- `cam_vup` - camera up vector `[x, y, z]`
