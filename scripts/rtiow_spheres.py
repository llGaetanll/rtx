#!/usr/bin/env python3
"""Generate the scene that closes the first Ray Tracing in One Weekend book.

Three large spheres - one glass, one diffuse, one metal - standing on a ground
so large it reads as a plane, with a field of small ones scattered around them
on a lattice, each given its material at random. It is the book's cover image
and the thing everyone who has followed the book has rendered, which is the
whole reason to have it: it is the picture that says what this program is.

The book's camera is landscape and wide enough to hold all three large spheres
across the frame. A portrait frame cannot do both, so this one stands further
back and looks further down: the three still sit across the middle, and what
fills the rest is the field receding rather than empty sky. Where the book has
a horizon a third of the way up, this has one near the top.

There is no sun. The background colour is the only light in the scene, which is
also true of the book at this point - it shades a ray that escapes by its
direction and nothing else - except that a background here is one colour rather
than a gradient, so the sky is flat and the light from it even.

The small spheres are placed on a lattice with a random offset inside each cell,
so they read as scattered without ever landing on top of one another, and any
that would touch one of the large spheres is dropped. Their materials are drawn
in the book's proportions: mostly diffuse, some metal, a few glass.

The layout comes from a seeded generator, so the scene is the same file every
time it is written and a render can be repeated.
"""

import argparse
import math
import random
from pathlib import Path

NAME = "rtiow_spheres"
SEED = 7

_args = argparse.ArgumentParser(description=__doc__.splitlines()[0])
_args.add_argument("--name", default=NAME)
_args.add_argument("--seed", type=int, default=SEED)
_opts = _args.parse_args()
NAME, SEED = _opts.name, _opts.seed

# The ground, as the book has it: a sphere big enough that its curve is a
# horizon rather than a ball.
GROUND_RADIUS = 1000.0
GROUND_COLOR = (0.5, 0.5, 0.5)

# The three that the small ones are scattered around.
BIG_RADIUS = 1.0
GLASS_CENTRE = (0.0, 1.0, 0.0)
GLASS_IOR = 1.5
DIFFUSE_CENTRE = (-4.0, 1.0, 0.0)
DIFFUSE_COLOR = (0.4, 0.2, 0.1)
METAL_CENTRE = (4.0, 1.0, 0.0)
METAL_COLOR = (0.7, 0.6, 0.5)
METAL_FUZZ = 0.0

# The field: one small sphere per lattice cell, offset at random within it.
SMALL_RADIUS = 0.2
# The book runs the lattice from -11 to 11, which is as much as its landscape
# frame holds. A portrait frame standing further back sees past that on three
# sides at once, so the field is grown until its edge is out of shot rather than
# a line of bare ground across the picture.
FIELD_HALF = 20
JITTER = 0.9
# How far a small sphere has to keep from each large one, centre to centre.
CLEARANCE = 0.9

# The book's proportions: diffuse below the first, metal up to the second, glass
# above it.
P_DIFFUSE = 0.8
P_METAL = 0.95

SKY = (0.70, 0.80, 1.00)

# Camera. The book stands almost along the line the three large spheres sit on,
# which strings them one behind another; from a portrait frame that reads as one
# lump rather than three. This stands across that line instead, far enough back
# that all three fit the narrower width, and keeps the book's side to side order
# - diffuse, glass, metal - by standing on the positive z side, where +x falls to
# the right of frame.
POSITION = (2.0, 4.6, 22.0)
LOOK_AT = (0.0, 0.3, 0.0)
VUP = (0.0, 1.0, 0.0)
FOV = 46.0
# The book's shallow depth of field, focused on the three.
DEFOCUS_ANGLE = 0.5

WIDTH = 420
HEIGHT = 594
SAMPLES = 500
BOUNCES = 40


def dist(a, b):
    return math.dist(a, b)


def vec(v):
    return "[" + ", ".join(f"{x:.4g}" for x in v) + "]"


def focus_dist():
    return dist(POSITION, LOOK_AT)


def fixed_materials():
    return (
        f'[materials.ground]\ntype = "lambertian"\ncolor = {vec(GROUND_COLOR)}\n\n'
        f'[materials.glass]\ntype = "dielectric"\nior = {GLASS_IOR:.4g}\n\n'
        f'[materials.brown]\ntype = "lambertian"\ncolor = {vec(DIFFUSE_COLOR)}\n\n'
        f'[materials.steel]\ntype = "metal"\ncolor = {vec(METAL_COLOR)}\n'
        f"fuzz = {METAL_FUZZ:.4g}\n"
    )


def big_spheres():
    return (
        f'[[objects]]\nname = "ground"\ntype = "sphere"\nmaterial = "ground"\n'
        f"center = {vec((0.0, -GROUND_RADIUS, 0.0))}\n"
        f"radius = {GROUND_RADIUS:.4g}\n\n"
        f'[[objects]]\nname = "glass sphere"\ntype = "sphere"\n'
        f'material = "glass"\ncenter = {vec(GLASS_CENTRE)}\n'
        f"radius = {BIG_RADIUS:.4g}\n\n"
        f'[[objects]]\nname = "diffuse sphere"\ntype = "sphere"\n'
        f'material = "brown"\ncenter = {vec(DIFFUSE_CENTRE)}\n'
        f"radius = {BIG_RADIUS:.4g}\n\n"
        f'[[objects]]\nname = "metal sphere"\ntype = "sphere"\n'
        f'material = "steel"\ncenter = {vec(METAL_CENTRE)}\n'
        f"radius = {BIG_RADIUS:.4g}\n"
    )


def small(rng, a, b):
    """One small sphere for lattice cell (a, b), or None if it is in the way."""
    centre = (
        a + JITTER * rng.random(),
        SMALL_RADIUS,
        b + JITTER * rng.random(),
    )
    for big in (GLASS_CENTRE, DIFFUSE_CENTRE, METAL_CENTRE):
        if dist(centre, big) < BIG_RADIUS + CLEARANCE:
            return None

    name = f"small {a},{b}"
    choice = rng.random()
    if choice < P_DIFFUSE:
        # The book squares a uniform albedo, which pulls the field dark and
        # keeps the bright ones rare enough to read as highlights.
        color = tuple(rng.random() * rng.random() for _ in range(3))
        material = (
            f'[materials."{name}"]\ntype = "lambertian"\ncolor = {vec(color)}\n'
        )
    elif choice < P_METAL:
        color = tuple(rng.uniform(0.5, 1.0) for _ in range(3))
        fuzz = rng.uniform(0.0, 0.5)
        material = (
            f'[materials."{name}"]\ntype = "metal"\ncolor = {vec(color)}\n'
            f"fuzz = {fuzz:.4g}\n"
        )
    else:
        material = f'[materials."{name}"]\ntype = "dielectric"\nior = 1.5\n'

    obj = (
        f'[[objects]]\nname = "{name}"\ntype = "sphere"\nmaterial = "{name}"\n'
        f"center = {vec(centre)}\nradius = {SMALL_RADIUS:.4g}\n"
    )
    return material, obj


def config():
    return (
        f"# Generated by scripts/{NAME}.py - edit that, not this.\n\n"
        'type = "image"\n\n'
        f"[camera]\nposition = {vec(POSITION)}\nlook_at = {vec(LOOK_AT)}\n"
        f"vup = {vec(VUP)}\nfov = {FOV:.4g}\n"
        f"defocus_angle = {DEFOCUS_ANGLE:.4g}\nfocus_dist = {focus_dist():.4g}\n\n"
        f"[quality]\nsamples = {SAMPLES}\nbounces = {BOUNCES}\n\n"
        f"[output]\nwidth = {WIDTH}\nheight = {HEIGHT}\n"
    )


def main():
    rng = random.Random(SEED)
    smalls = [
        s
        for a in range(-FIELD_HALF, FIELD_HALF)
        for b in range(-FIELD_HALF, FIELD_HALF)
        if (s := small(rng, a, b)) is not None
    ]
    parts = [
        f"# Generated by scripts/{NAME}.py - edit that, not this.\n",
        f"background = {vec(SKY)}\n",
        fixed_materials(),
        *(m for m, _ in smalls),
        big_spheres(),
        *(o for _, o in smalls),
    ]
    root = Path(__file__).resolve().parent.parent
    (root / "scenes" / f"{NAME}.toml").write_text("\n".join(parts))
    (root / "configs" / "image" / f"{NAME}.toml").write_text(config())
    print(f"{len(smalls)} small spheres, seed {SEED}")


if __name__ == "__main__":
    main()
