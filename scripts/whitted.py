#!/usr/bin/env python3
"""Generate the Whitted scene: two spheres of glass over a checkerboard.

The image from Turner Whitted's 1980 paper "An Improved Illumination Model for
Shaded Display", the one that introduced recursive ray tracing. Two spheres
stand on a checked plane in an empty sky, and what the paper was demonstrating
is entirely in them: each turns the floor beneath it upside down and holds the
other's edge inside its own.

Three things carry the look of the original, and all three are the scene rather
than the renderer:

The plane is finite. It is a square of checks laid on the ground with nothing
under it and nothing around it, so its two far edges converge to a corner part
way up the frame and the sky begins there. The camera looks along the square's
diagonal, which is what puts that corner dead ahead.

The sky is a flat cyan and the light is one large panel high overhead, wide
enough that it is almost a sky of its own. Whitted's model had no bounced light
at all - a surface was lit by point lights and an ambient constant - so the way
to look like it is to leave a path tracer almost nothing to bounce: light that
arrives from everywhere at once casts the soft shallow shadow the original has
under its near sphere and nothing more.

The checks are red and yellow, and bright enough to clip in their strong
channel. The light is sized to just saturate the red, which is what keeps the
red from going pink and the yellow from going cream once the cyan sky adds its
own blue to everything.

The checkerboard is not a texture. This renderer has none, so the floor is a
tile per check, each a quad of one of two colours, which the BVH swallows
without noticing. Whitted's floor was a texture on one plane because in 1980 a
thousand extra surfaces was the expensive way round; here it is the cheap one.
The whole square is laid down rather than only the part in frame, because the
spheres refract floor that the camera cannot see directly.

One thing the renderer cannot do: the near sphere in the original is tinted, and
a dielectric here is a single index of refraction with no colour to it. It is
told apart by being denser instead.

The script writes the config as well as the scene, because the two have to
agree: the camera looks down the square's diagonal, so where the square is
decides where the camera goes.
"""

import argparse
import math
from pathlib import Path

NAME = "whitted"

_args = argparse.ArgumentParser(description=__doc__.splitlines()[0])
_args.add_argument("--name", default=NAME)
_opts = _args.parse_args()
NAME = _opts.name

# The floor: a square of SIDE by SIDE checks, each TILE across, with its near
# corner at the origin. Everything else is placed relative to its centre.
TILE = 1.0
SIDE = 40

# The two colours of the check. Saturated, with almost nothing in the third
# channel, so the light can clip the strong channels without dragging the weak
# ones up with them.
CHECK_A = (0.85, 0.05, 0.04)
CHECK_B = (0.95, 0.80, 0.06)

# The sky, which is also an ambient light arriving from every direction above.
# Roughly the cyan of the original once the renderer's gamma is undone.
SKY = (0.02, 0.50, 0.67)

# The panel: nearly a sky in its own right, so the shadows are soft and shallow
# and the scene has no strong direction to its light. Sized and aimed to clear
# the top of the frame. RADIANCE is set so the red check just saturates.
LIGHT_HEIGHT = 60.0
LIGHT_SIZE = 80.0
LIGHT_RADIANCE = 2.0

# The spheres, as offsets from the floor's centre along the camera's right and
# forward axes, since that is how they read in the frame. Both sit on the floor.
# The far one is the larger and clearer; the near one is smaller, denser and set
# to the right, overlapping the far one's edge.
FAR_RADIUS = 4.5
FAR_OFFSET = (-2.5, -2.0)
FAR_IOR = 1.5

NEAR_RADIUS = 3.2
NEAR_OFFSET = (3.2, -8.0)
NEAR_IOR = 1.7

# Camera. It stands back along the floor's diagonal so the square's far corner
# is straight ahead, and is pitched down by PITCH so that corner lands a little
# above the middle of a portrait frame with the sky above it.
#
# DISTANCE has to clear the square's half diagonal, or the camera stands on the
# floor it is looking at: the near corner ends up behind it, the two side edges
# never enter the frame, and the checks run to the bottom corners instead of
# converging to a wedge.
HEIGHT = 15.0
DISTANCE = 40.0
PITCH = 17.0
FOV = 42.0
DEFOCUS_ANGLE = 0.0
VUP = (0.0, 1.0, 0.0)

WIDTH = 420
HEIGHT_PX = 594
SAMPLES = 400
BOUNCES = 40

EXTENT = SIDE * TILE
CENTRE = (EXTENT / 2, 0.0, EXTENT / 2)
# Along the diagonal, towards the far corner.
FORWARD = (1 / math.sqrt(2), 0.0, 1 / math.sqrt(2))
# The floor's other diagonal, which is the camera's right.
RIGHT = (1 / math.sqrt(2), 0.0, -1 / math.sqrt(2))


def add(*vs):
    return tuple(sum(v[k] for v in vs) for k in range(3))


def scale(v, s):
    return tuple(x * s for x in v)


def vec(v):
    return "[" + ", ".join(f"{x:.4g}" for x in v) + "]"


POSITION = add(CENTRE, scale(FORWARD, -DISTANCE), (0.0, HEIGHT, 0.0))
# Aimed along the diagonal and pitched down, at a point far enough away that the
# pitch rather than the distance decides where the horizon falls.
AIM = 60.0
LOOK_AT = add(
    POSITION, scale(FORWARD, AIM), (0.0, -AIM * math.tan(math.radians(PITCH)), 0.0)
)


def sphere_at(offset, radius):
    """A sphere sitting on the floor, placed in the camera's own axes."""
    return add(
        CENTRE,
        scale(RIGHT, offset[0]),
        scale(FORWARD, offset[1]),
        (0.0, radius, 0.0),
    )


def materials():
    return (
        f'[materials.check_a]\ntype = "lambertian"\ncolor = {vec(CHECK_A)}\n\n'
        f'[materials.check_b]\ntype = "lambertian"\ncolor = {vec(CHECK_B)}\n\n'
        f'[materials.far_glass]\ntype = "dielectric"\nior = {FAR_IOR:.4g}\n\n'
        f'[materials.near_glass]\ntype = "dielectric"\nior = {NEAR_IOR:.4g}\n\n'
        f'[materials.lamp]\ntype = "diffuse_light"\n'
        f"color = [{LIGHT_RADIANCE:.4g}, {LIGHT_RADIANCE:.4g}, {LIGHT_RADIANCE:.4g}]\n"
    )


def light():
    half = LIGHT_SIZE / 2
    corner = (CENTRE[0] - half, LIGHT_HEIGHT, CENTRE[2] - half)
    # cross(u, v) points down, which is the side a diffuse light emits from.
    return (
        f'[[objects]]\nname = "sky panel"\ntype = "quad"\nmaterial = "lamp"\n'
        f"corner = {vec(corner)}\nu = {vec((LIGHT_SIZE, 0.0, 0.0))}\n"
        f"v = {vec((0.0, 0.0, LIGHT_SIZE))}\n"
    )


def spheres():
    far = sphere_at(FAR_OFFSET, FAR_RADIUS)
    near = sphere_at(NEAR_OFFSET, NEAR_RADIUS)
    return (
        f'[[objects]]\nname = "far sphere"\ntype = "sphere"\n'
        f'material = "far_glass"\ncenter = {vec(far)}\n'
        f"radius = {FAR_RADIUS:.4g}\n\n"
        f'[[objects]]\nname = "near sphere"\ntype = "sphere"\n'
        f'material = "near_glass"\ncenter = {vec(near)}\n'
        f"radius = {NEAR_RADIUS:.4g}\n"
    )


def check(i, j):
    x, z = i * TILE, j * TILE
    material = "check_a" if (i + j) % 2 == 0 else "check_b"
    return (
        f'[[objects]]\ntype = "quad"\nmaterial = "{material}"\n'
        f"corner = {vec((x, 0.0, z))}\nu = {vec((TILE, 0.0, 0.0))}\n"
        f"v = {vec((0.0, 0.0, TILE))}\n"
    )


def config():
    return (
        f"# Generated by scripts/{NAME}.py - edit that, not this.\n\n"
        'type = "image"\n\n'
        f"[camera]\nposition = {vec(POSITION)}\nlook_at = {vec(LOOK_AT)}\n"
        f"vup = {vec(VUP)}\nfov = {FOV:.4g}\n"
        f"defocus_angle = {DEFOCUS_ANGLE:.4g}\nfocus_dist = {DISTANCE:.4g}\n\n"
        f"[quality]\nsamples = {SAMPLES}\nbounces = {BOUNCES}\n\n"
        f"[output]\nwidth = {WIDTH}\nheight = {HEIGHT_PX}\n"
    )


def main():
    checks = [check(i, j) for i in range(SIDE) for j in range(SIDE)]
    parts = [
        f"# Generated by scripts/{NAME}.py - edit that, not this.\n",
        f"background = {vec(SKY)}\n",
        materials(),
        light(),
        spheres(),
        *checks,
    ]
    root = Path(__file__).resolve().parent.parent
    (root / "scenes" / f"{NAME}.toml").write_text("\n".join(parts))
    (root / "configs" / "image" / f"{NAME}.toml").write_text(config())
    print(f"{len(checks)} checks, camera at {vec(POSITION)} aimed at {vec(LOOK_AT)}")


if __name__ == "__main__":
    main()
