# Volumes

Constant-density participating media: smoke, fog, and the two boxes of the book's
Cornell smoke scene, which is `projects/cornell_smoke/scene.toml`.

## Relevant Files

- `crates/rtx-mat/src/isotropic.rs` - the material: a color and a density
- `crates/rtx-obj/src/instance.rs` - the solid cube, and `cross_unit_cube` and
  `cross_unit_sphere`, which find where a ray enters and leaves a solid
- `crates/rtx-obj/src/scene.rs` - `scatters_within` and the medium half of `surface`
- `crates/rtx-util/src/cam.rs` - `scatter_pdf`
- `crates/rtx-util/tests/medium_tests.rs` - the physical checks

## How It Works

A medium is an ordinary instance of a solid primitive, a cube or a sphere, whose
material is isotropic. A box, a quad, a triangle or a mesh is a surface with no
inside, so the scene loader refuses an isotropic material on one.

When the walk reaches a medium it finds the part of the ray inside it and draws a
random distance to travel before scattering:

```
free_path = -ln(rand) / density
```

If that ends inside the medium it counts as a hit there, and otherwise the ray
passes through. Overlapping media each draw their own distance and the nearest
wins, which is the right answer for their combined density.

A hit record says whether it is a scattering event with `medium`. There is no
normal in that case, and light leaves equally in every direction, so
`scatter_pdf` is `1 / (4 * PI)` rather than the cosine lobe of a matte surface.

Shadow rays make the same random draw. One is blocked with exactly the
probability that light is lost along it, so media cast correct shadows on average
at the price of some noise.

Scenes with no isotropic material have all of this removed from their shader.

## Future Work

- [ ] Less noise in shadows through media, by multiplying light by the fraction
      that gets through (ratio tracking) instead of drawing yes or no
- [ ] Density that varies through space, once there is a noise texture
- [ ] Scattering that favors a direction, such as Henyey-Greenstein, for fog lit
      from behind
- [ ] Media filling a mesh, which needs every crossing of its surface rather than
      the nearest
