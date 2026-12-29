# `rtx`

A ray tracing sandbox written in Rust, compiled to SPIR-V shaders using [rust-gpu](https://github.com/rust-gpu/rust-gpu). The ray tracing logic runs entirely on the GPU as a compute shader.

## Requirements

A Vulkan-capable driver (for example `vulkan-intel` or `vulkan-radeon` on Arch
derivatives). Without one, wgpu falls back to its GL backend, where the shader
is translated by naga instead of being passed through as SPIR-V - on that path
most scene entry points silently misrender or hang the GPU.

## Crates

- **host** - The host application that sets up the GPU, manages buffers, and displays the rendered image.
- **shader** - The GPU shader entry point compiled to SPIR-V via rust-gpu.
- **shared** - Types shared between host and shader (e.g., push constants).
- **rtx-prim** - Primitive types: `Array`, `List`, `Ray`, `HitRecord`, `Interval`, etc.
- **rtx-obj** - Scene objects that can be hit by rays (e.g., `Sphere`).
- **rtx-mat** - Materials (Lambertian, Metal, Dielectric) and the material dispatch table.
- **rtx-spectrum** - Light as wavelengths: converting colors to spectra and back.
- **rtx-tex** - Textures (solid colors) and the texture table.
- **rtx-util** - Utilities including the camera and random number generation.

## Scenes and configs

A scene is a TOML file listing materials and objects. It says what exists and
nothing about where it is viewed from, so the same scene can back a still image,
a benchmark fly-through and a video without being copied.

Cameras live in configs, which come in two kinds:

- an image config - a fixed camera and what to produce. Read by `render`, and by
  `live` for its starting view.
- a video config - the same, with a camera that moves. Read by `bench`.

Neither file names the other. Every command takes both as paths:

```sh
cargo run --release -- render --scene projects/cornell_box/scene.toml --config projects/cornell_box/final.toml
```

The ones that come with the repository are kept one project per directory:

```
projects/mirror_room/
  scene.toml     what exists
  final.toml     image config at full quality
  draft.toml     image config for quick iterations, where there is one
  bench.toml     video config, for the scenes that are benchmarked
  generate.py    writes the files above, for the scenes that are generated
  renders/       drafts, not tracked
renders/         final renders, not tracked
```

That is a convention: nothing resolves a name against those directories, so a
scene and a config can live anywhere and any camera can be pointed at any scene.

See [docs/tasks/scene-definitions.md](docs/tasks/scene-definitions.md) for both
formats.

## Commands

### `live` - Interactive rendering

Open a window and fly around a scene, starting from an image config's camera.

```sh
cargo run --release -- live -s projects/cornell_box/scene.toml -c projects/cornell_box/final.toml
```

Controls:
- **WASD** - Move horizontally (forward/back/strafe)
- **Space/C** - Move up/down
- **Mouse** - Look around
- **Q/Escape** - Quit

### `render` - High-quality still images

Render a single image, accumulating samples over many passes. `--output` says
which PNG file to save it to, replacing any that is there. Without it the image
goes to `renders/<label>-<timestamp>.png`, with the label from the config.

```sh
cargo run --release -- render -s projects/cornell_box/scene.toml -c projects/cornell_box/final.toml -o renders/cornell_box.png
```

Pass `--preview` to watch the image accumulate in a window. The window shows a
scaled down copy of the render itself, so it stays a comfortable size whatever
the output size is. Closing it before the end abandons the render and saves
nothing.

The output size is not limited by what the GPU will accept as a texture. An image
larger than that is rendered as tiles and assembled as they finish, which is what
makes print sizes like A1 at 300dpi possible. Tiles are an implementation detail
and do not change the picture: the same config renders identically however many
tiles it happens to be cut into. Setting `RTX_MAX_TILE` to a small number forces
tiling on an image that would not otherwise need it, which is how that is tested.

A config holds a label, the camera, the quality and the output size. Every setting is
required - the shader has no defaults of its own:

```toml
type = "image"
label = "cornell_box"  # names the output when no path is given

[camera]
position = [278.0, 278.0, -800.0]
look_at = [278.0, 278.0, 0.0]
vup = [0.0, 1.0, 0.0]
fov = 40.0           # vertical field of view in degrees
defocus_angle = 0.0  # aperture angle in degrees, 0 disables depth of field
focus_dist = 10.0

[quality]
samples = 500     # rays per pixel
bounces = 50      # maximum ray bounce depth

[output]
width = 1920
height = 1080
```

Samples are split into passes of 8, which means the requested sample count rounds
up to the next multiple of the pass size. Each pass is drawn in horizontal bands
whose height adapts to how fast the GPU gets through them, so no single draw call
runs long enough to trip the GPU watchdog whatever the output size. Progress is logged per pass with throughput and
an ETA.

### `bench` - Performance benchmarking

Run benchmarks with an animated camera path. Results are saved to `bench/results/<git-sha>/<timestamp>-<label>.jsonl`,
with the label from the config.

Run a specific benchmark:

```sh
cargo run --release -- bench -s projects/vertex_cubes/scene.toml -c projects/vertex_cubes/bench.toml
```

Run every benchmark listed in `bench.toml`, which is where a benchmark camera is
paired with the scene it flies through:

```sh
cargo run --release -- bench
```

Add `--headless` to render offscreen instead of opening a window, so a run can go
on in the background while the machine is used for other things:

```sh
cargo run --release -- bench --headless
```

Headless runs also render at exactly the size the config asks for, where a window
may be resized by the window manager.

Benchmarks are video configs: a benchmark is a video whose frames are timed and
thrown away rather than saved. See [docs/tasks/benchmarking.md](docs/tasks/benchmarking.md)
for the output format.

## Testing

```sh
cargo test
```
