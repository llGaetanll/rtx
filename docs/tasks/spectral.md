# Spectral Rendering

Paths carry light at four wavelengths rather than as red, green and blue. Scene
files are still written in RGB and images are still accumulated in RGB; only what
happens along a path is spectral. `projects/prism/scene.toml` shows what it is for.

## Relevant Files

- `crates/rtx-spectrum/src/response.rs` - builds the table of wavelengths
- `crates/rtx-spectrum/src/fit.rs` - finds the spectrum for an RGB color
- `crates/rtx-spectrum/src/observer.rs` - picks wavelengths for a path, and turns
  the light found at them back into RGB
- `crates/rtx-mat/src/dielectric.rs` - dispersion
- `crates/rtx-util/src/cam.rs` - `ray_color`

## How It Works

**The table.** The host builds 1024 wavelengths, spaced so that those the eye
responds to most are the most common, each with the RGB it contributes. The
contributions average to exactly white, and daylight (D65) is folded into them, so
a white light in a scene file is daylight. A path picks a random entry and the
three a quarter, a half and three quarters of the table further on.

**Colors.** A color becomes a smooth curve of three coefficients (Jakob and
Hanika, "A Low-Dimensional Function Space for Efficient Spectral Upsampling"). The
host fits them, and the shader only evaluates the curve. Lights and the background
have a scale as well, since they can be brighter than one.

**Dispersion.** Each wavelength bends differently, so a path entering dispersive
glass keeps one of its four and counts it four times over. Glass without
dispersion keeps all four, which is much less noisy.

## Measurements

Compared with the RGB renderer it replaced, most benchmarks took 6 to 9% longer, and the
small sphere scenes about the same. Converged images moved by less than half a level out of 255 on
average in most scenes. Saturated colors lit by tinted light move further, because
spectra multiply differently than RGB does.

## Future Work

- [ ] Rainbows cast by glass are noisy, since a path only finds a light through
      glass by luck. Photon mapping or tracing paths from the light would fix this
- [ ] Keep all four wavelengths when a dispersive surface reflects, since only
      refraction separates them
- [ ] Lights given as a temperature
- [ ] Metals from measured data, such as gold and copper
- [ ] Glass that absorbs light with distance
