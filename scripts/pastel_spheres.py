#!/usr/bin/env python3
"""Generate a small group of pastel spheres on a white floor.

A studio still life rather than a landscape: one peach sphere in the middle of
the frame, a handful of larger ones crowding in from the edges, and a single
small yellow one on the floor for scale. Everything sits on a sweep lit by one
panel high up and off to the left, which blows the floor to paper white and
leaves the shadows as the only thing with any tone in the lower half of the
picture.

The spheres are placed by where they should land in the frame rather than by
world position. Each entry below is (screen x, screen y, screen radius) in
fractions of the frame, measured off the picture this scene is copying, and
`place` inverts the camera to find the sphere on the floor that projects there.
That is the only way to hit a composition: a sphere resting on the ground has
two degrees of freedom left once its size is fixed, and solving for them by
hand from a world position is guesswork.

The palette is flat linear RGB read off the same picture. Everything glossy is
a metal with the reflection barely roughened - there is no coated diffuse
material here, and in a white room a tinted metal is a close enough stand-in
for a plastic ball: it keeps the small hard highlight and the smeared
reflection of its neighbours, which is what reads as glossy. The matte ones are
lambertian.

The lens is focused on the middle sphere with the aperture open wide enough
that the ones nearest the camera are soft without dissolving.
"""

import argparse
import math
from pathlib import Path

NAME = "pastel_spheres"

_args = argparse.ArgumentParser(description=__doc__.splitlines()[0])
_args.add_argument("--name", default=NAME)
NAME = _args.parse_args().name

WIDTH = 500
HEIGHT = 500
SAMPLES = 2400
BOUNCES = 24

# Camera. Standing height for a sphere a metre across: just above the middle
# sphere's equator, aimed a shade down so the horizon sits above centre.
EYE = 1.18
FOV = 40.0
PITCH = 2.5
DEFOCUS_ANGLE = 2.0

# Half the frame, as a slope. Everything below works in these units: a point at
# world (x, y, z) lands at screen x of 0.5 - (x / z) / (2 * TAN_HALF). The sign
# is the camera's: its horizontal viewport vector runs towards -x when it looks
# down +z, so world x grows to the left of the frame.
TAN_HALF = math.tan(math.radians(FOV / 2))
# The camera's axis drops by this much per unit of depth.
DROP = math.tan(math.radians(PITCH))

# The floor is a dark grey lit far past white rather than a white lit to it.
# The sky here is both the backdrop and the only fill, so a shadow can never be
# darker than sky times albedo; a white floor under this sky would put its
# shadows at nine tenths of its lit value, which is no shadow at all. Dropping
# the albedo and winding the panel up to match keeps the lit floor clipped and
# leaves the shadows somewhere to go.
FLOOR_COLOR = (0.32, 0.315, 0.31)
FLOOR_NEAR = -20.0
FLOOR_FAR = 130.0
FLOOR_HALF = 80.0

SKY = (0.80, 0.84, 0.92)

# The panel. High and well off to the left of the frame, which is +x in world
# terms, so its shadows fall to the right of everything and slightly towards the
# camera. Placing it this high is what keeps the far floor as white as the near
# floor; a lower panel falls off across the sweep and leaves the horizon grey.
LIGHT_CENTRE = (11.0, 25.0, 3.0)
LIGHT_SIZE = 5.0
LIGHT_RADIANCE = 300.0

# The cast. Each is (name, screen x, screen y, screen radius, material, colour,
# fuzz), where the three screen figures are fractions of the frame with the
# origin at the top left corner, and the colour is linear RGB.
#
# The order is back to front. "hero" is the one the lens is focused on and the
# only one wholly inside the frame; the four big ones are cut by an edge.
CAST = [
    ("blush", -0.12, 0.446, 0.215, "lambertian", (0.74, 0.41, 0.48), None),
    ("lemon", 0.10, 0.560, 0.035, "lambertian", (1.00, 0.85, 0.45), None),
    ("magenta", 1.02, 0.350, 0.238, "metal", (1.00, 0.33, 0.55), 0.12),
    ("hero", 0.50, 0.485, 0.246, "metal", (1.00, 0.40, 0.29), 0.16),
    ("apricot", 0.98, 0.720, 0.190, "metal", (1.00, 0.62, 0.52), 0.15),
    ("rose", 0.00, 0.716, 0.188, "lambertian", (0.90, 0.21, 0.26), None),
    ("butter", 0.29, 0.820, 0.092, "lambertian", (0.95, 0.68, 0.24), None),
]

HERO = "hero"


def place(screen_x, screen_y, screen_r):
    """The sphere on the floor that projects to a given disc in the frame.

    Its radius and depth come out of the vertical: how far below the camera's
    axis the centre of a sphere of a given apparent size falls fixes how big it
    is, because the taller it is the further away it has to be to look that
    size, and the further away it is the closer to the axis its centre sits.
    The horizontal then only says how far off to the side it is.
    """
    # Apparent radius and the drop of the centre below the axis, as slopes.
    ar = screen_r * 2 * TAN_HALF
    ad = (screen_y - 0.5) * 2 * TAN_HALF
    # radius / z = ar, and (EYE - DROP * z - radius) / z = ad. Eliminate z.
    radius = EYE / (ad / ar + DROP / ar + 1)
    z = radius / ar
    x = -(screen_x - 0.5) * 2 * TAN_HALF * z
    return x, z, radius


def vec(v):
    return "[" + ", ".join(f"{x:.4g}" for x in v) + "]"


def material(name, kind, color, fuzz):
    out = f'[materials."{name}"]\ntype = "{kind}"\ncolor = {vec(color)}\n'
    if fuzz is not None:
        out += f"fuzz = {fuzz:.4g}\n"
    return out


def sphere(name, x, z, radius):
    return (
        f'[[objects]]\nname = "{name}"\ntype = "sphere"\nmaterial = "{name}"\n'
        f"center = {vec((x, radius, z))}\nradius = {radius:.4g}\n"
    )


def floor_quad():
    return (
        f'[materials.floor]\ntype = "lambertian"\ncolor = {vec(FLOOR_COLOR)}\n\n'
        f'[[objects]]\nname = "floor"\ntype = "quad"\nmaterial = "floor"\n'
        f"corner = {vec((-FLOOR_HALF, 0.0, FLOOR_FAR))}\n"
        f"u = {vec((2 * FLOOR_HALF, 0.0, 0.0))}\n"
        f"v = {vec((0.0, 0.0, FLOOR_NEAR - FLOOR_FAR))}\n"
    )


def light():
    half = LIGHT_SIZE / 2
    corner = (LIGHT_CENTRE[0] - half, LIGHT_CENTRE[1], LIGHT_CENTRE[2] - half)
    # cross(u, v) points down, which is the side a diffuse light emits from.
    return (
        f'[materials.lamp]\ntype = "diffuse_light"\n'
        f"color = [{LIGHT_RADIANCE:.4g}, {LIGHT_RADIANCE:.4g}, {LIGHT_RADIANCE:.4g}]\n\n"
        f'[[objects]]\nname = "key light"\ntype = "quad"\nmaterial = "lamp"\n'
        f"corner = {vec(corner)}\nu = {vec((LIGHT_SIZE, 0.0, 0.0))}\n"
        f"v = {vec((0.0, 0.0, LIGHT_SIZE))}\n"
    )


def config(hero):
    x, z, radius = hero
    focus = math.dist((0.0, EYE, 0.0), (x, radius, z))
    look_at = (0.0, EYE - DROP * z, z)
    return (
        f"# Generated by scripts/{NAME}.py - edit that, not this.\n\n"
        'type = "image"\n\n'
        f"[camera]\nposition = {vec((0.0, EYE, 0.0))}\nlook_at = {vec(look_at)}\n"
        f"vup = [0, 1, 0]\nfov = {FOV:.4g}\n"
        f"defocus_angle = {DEFOCUS_ANGLE:.4g}\nfocus_dist = {focus:.4g}\n\n"
        f"[quality]\nsamples = {SAMPLES}\nbounces = {BOUNCES}\n\n"
        f"[output]\nwidth = {WIDTH}\nheight = {HEIGHT}\n"
    )


def main():
    balls = {name: place(sx, sy, sr) for name, sx, sy, sr, _, _, _ in CAST}

    for a, b in ((a, b) for i, a in enumerate(CAST) for b in CAST[i + 1 :]):
        ax, az, ar = balls[a[0]]
        bx, bz, br = balls[b[0]]
        if math.hypot(ax - bx, az - bz) < ar + br:
            print(f"warning: {a[0]} and {b[0]} intersect")

    parts = [
        f"# Generated by scripts/{NAME}.py - edit that, not this.\n",
        f"background = {vec(SKY)}\n",
        floor_quad(),
        light(),
        *(material(name, kind, color, fuzz) for name, _, _, _, kind, color, fuzz in CAST),
        *(sphere(name, *balls[name]) for name, *_ in CAST),
    ]
    root = Path(__file__).resolve().parent.parent
    (root / "scenes" / f"{NAME}.toml").write_text("\n".join(parts))
    (root / "configs" / "image" / f"{NAME}.toml").write_text(config(balls[HERO]))
    for name, *_ in CAST:
        x, z, radius = balls[name]
        print(f"{name:10} x {x:7.3f}  z {z:7.3f}  r {radius:6.3f}")


if __name__ == "__main__":
    main()
