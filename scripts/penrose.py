#!/usr/bin/env python3
"""Generate a Penrose rhombus tiling, extruded into a relief.

Two rhombi - one with a 72 degree corner, one with 36 - tile the plane and can
only tile it without ever repeating. That is the whole surprise of the thing:
until Penrose found these in 1974 the expectation was that a set of shapes that
tiles the plane at all can be made to tile it periodically. Then in 1982
Shechtman found a metal whose diffraction pattern had five-fold symmetry, which
a repeating crystal cannot have and an aperiodic packing can; it cost him his
place on the research team and, eventually, the 2011 Nobel in chemistry.

The construction here is de Bruijn's, from 1981, and is the reason this scene
is a few dozen lines rather than a tiling engine. Take five families of parallel
lines, each family turned a fifth of a turn from the last, and offset so that no
three lines ever meet. Every crossing of two lines becomes one rhombus: which
two families crossed decides its shape and its orientation, and where the
crossing sits between the lines of the other three decides where the rhombus
goes. There is no matching, no backtracking and no growth from a seed - each
tile is computed from its crossing alone and they fit.

That the tiles come out as rhombi is what makes this scene possible at all. A
quad in this renderer is a corner and two edges leading away from it, which is
to say any parallelogram, so a tile is one quad with no meshing in between: the
two edge vectors are simply the two line directions that crossed. Extruding one
into a prism is five more of the same quad - a top and four sides, with the
bottom left off because it sits on the floor.

The two shapes are given different heights and different colours, so the tiling
is legible as the two-shape thing it is, and the light rakes across so the
relief throws the tiles' edges into shadow. Colour drifts with position in Oklab
on top of the split, which keeps a field this size from reading as two flat
tones.
"""

import argparse
import math
from pathlib import Path

NAME = "penrose"

_args = argparse.ArgumentParser(description=__doc__.splitlines()[0])
_args.add_argument("--name", default=NAME)
_opts = _args.parse_args()
NAME = _opts.name

# The tiling. EDGE is a rhombus side; RADIUS is how far from the origin tiles
# are laid, which has to cover everything the camera can see of the floor.
EDGE = 1.6
RADIUS = 20.0

# The five offsets, one per family of lines. Their sum must not be a whole
# number: when it is, five lines meet at a point instead of two, the tiling
# gains a perfect five-fold centre, and this construction - which assumes a
# crossing belongs to exactly two families - produces overlapping rhombi there.
GAMMA = (0.30, 0.20, -0.10, 0.15, 0.25)

# How tall each shape stands. The fat one is taller, so the two are told apart
# by their shadows as well as their colour.
FAT_HEIGHT = 0.55
THIN_HEIGHT = 0.32
# A slow swell across the field, so the relief is not one flat step everywhere.
HEIGHT_SWING = 0.35
HEIGHT_SCALE = 0.11

# Colour, in Oklab. The two shapes take two hues; each drifts with position so a
# field this size does not read as two flat tones.
FAT_HUE = 28.0
THIN_HUE = 250.0
HUE_DRIFT = 26.0
CHROMA = 0.10
LIGHTNESS = 0.68
LIGHTNESS_SWING = 0.10
DRIFT_SCALE = 0.075

FLOOR_COLOR = (0.05, 0.05, 0.06)
FLOOR_HALF = 90.0
BACKGROUND = (0.020, 0.025, 0.040)

# The key light, placed by the direction it lies in from the origin. Low, so it
# rakes across the relief and the tiles shadow one another.
LIGHT_ELEVATION = 34.0
LIGHT_AZIMUTH = -52.0
LIGHT_DISTANCE = 44.0
LIGHT_SIZE = 18.0
LIGHT_RADIANCE = 30.0

# Camera. Steep enough that the tiling is legible as a pattern, shallow enough
# that the relief and its shadows still read.
ELEVATION = 58.0
DISTANCE = 30.0
FOV = 40.0
VUP = (0.0, 1.0, 0.0)
DEFOCUS_ANGLE = 0.0

WIDTH = 420
HEIGHT = 594
SAMPLES = 500
BOUNCES = 24

# The five line directions, a fifth of a turn apart.
AXES = [
    (math.cos(2 * math.pi * j / 5), math.sin(2 * math.pi * j / 5)) for j in range(5)
]


def vec(v):
    return "[" + ", ".join(f"{x:.4g}" for x in v) + "]"


def crossing(r, s, kr, ks):
    """Where line kr of family r meets line ks of family s."""
    (ar, br), (as_, bs) = AXES[r], AXES[s]
    det = ar * bs - br * as_
    if abs(det) < 1e-9:
        return None
    cr, cs = kr - GAMMA[r], ks - GAMMA[s]
    return ((cr * bs - cs * br) / det, (cs * ar - cr * as_) / det)


def tile_corner(point, r, s, kr, ks):
    """The rhombus that crossing belongs to, as its corner in the plane.

    Each of the other three families contributes the index of the line the
    crossing falls just past, and the corner is those five indices read as
    lengths along the five directions.
    """
    x = y = 0.0
    for j, (ax, ay) in enumerate(AXES):
        if j == r:
            k = kr
        elif j == s:
            k = ks
        else:
            k = math.ceil(point[0] * ax + point[1] * ay + GAMMA[j])
        x += k * ax
        y += k * ay
    return (x, y)


def tiles():
    """Every rhombus within RADIUS of the origin, as (corner, u, v, fat)."""
    # A crossing at distance d from the origin lands its tile at about 5d/2,
    # because the five directions sum to five halves of the identity, so this is
    # how far out the line indices have to run.
    reach = int(2 * RADIUS / (5 * EDGE)) + 3
    out = []
    for r in range(5):
        for s in range(r + 1, 5):
            for kr in range(-reach, reach + 1):
                for ks in range(-reach, reach + 1):
                    point = crossing(r, s, kr, ks)
                    if point is None:
                        continue
                    corner = tile_corner(point, r, s, kr, ks)
                    corner = (corner[0] * EDGE, corner[1] * EDGE)
                    if math.hypot(*corner) > RADIUS:
                        continue
                    # Neighbouring families give the fat rhombus, families two
                    # apart the thin one.
                    fat = (s - r) % 5 in (1, 4)
                    out.append((corner, AXES[r], AXES[s], fat))
    return out


def oklab_to_rgb(lightness, a, b):
    """Oklab to linear RGB, which is what an albedo is."""
    l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (lightness - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    )


def in_gamut(rgb):
    return all(-1e-6 <= x <= 1.0 for x in rgb)


def albedo(lightness, a, b):
    """The colour, with chroma pulled in until it is a colour that exists."""
    if in_gamut(oklab_to_rgb(lightness, a, b)):
        return oklab_to_rgb(lightness, a, b)
    lo, hi = 0.0, 1.0
    for _ in range(24):
        mid = (lo + hi) / 2
        if in_gamut(oklab_to_rgb(lightness, a * mid, b * mid)):
            lo = mid
        else:
            hi = mid
    return tuple(max(x, 0.0) for x in oklab_to_rgb(lightness, a * lo, b * lo))


def colour(centre, fat):
    x, y = centre
    drift = math.sin(DRIFT_SCALE * x + 0.7) * math.cos(DRIFT_SCALE * y - 0.4)
    hue = math.radians((FAT_HUE if fat else THIN_HUE) + HUE_DRIFT * drift)
    lightness = LIGHTNESS + LIGHTNESS_SWING * math.sin(
        DRIFT_SCALE * (x - y) * 0.8 + 1.3
    )
    return albedo(lightness, CHROMA * math.cos(hue), CHROMA * math.sin(hue))


def height(centre, fat):
    x, y = centre
    swell = math.sin(HEIGHT_SCALE * x - 0.5) * math.cos(HEIGHT_SCALE * y + 0.9)
    return (FAT_HEIGHT if fat else THIN_HEIGHT) * (1 + HEIGHT_SWING * swell)


def prism(name, corner, u, v, tall):
    """A rhombus raised into a prism: a top and four sides.

    The bottom is left off. It sits on the floor, so nothing can see it, and a
    quad the renderer never reaches is still a quad it has to sort into the
    hierarchy and step over.
    """
    ux, uy = u[0] * EDGE, u[1] * EDGE
    vx, vy = v[0] * EDGE, v[1] * EDGE
    p = [
        (corner[0], corner[1]),
        (corner[0] + ux, corner[1] + uy),
        (corner[0] + ux + vx, corner[1] + uy + vy),
        (corner[0] + vx, corner[1] + vy),
    ]
    quads = [
        (
            (p[0][0], tall, p[0][1]),
            (ux, 0.0, uy),
            (vx, 0.0, vy),
        )
    ]
    for a, b in ((0, 1), (1, 2), (2, 3), (3, 0)):
        quads.append(
            (
                (p[a][0], 0.0, p[a][1]),
                (p[b][0] - p[a][0], 0.0, p[b][1] - p[a][1]),
                (0.0, tall, 0.0),
            )
        )
    return "\n".join(
        f'[[objects]]\ntype = "quad"\nmaterial = "{name}"\n'
        f"corner = {vec(q)}\nu = {vec(a)}\nv = {vec(b)}\n"
        for q, a, b in quads
    )


def floor_quad():
    return (
        f'[materials.floor]\ntype = "lambertian"\ncolor = {vec(FLOOR_COLOR)}\n\n'
        f'[[objects]]\nname = "floor"\ntype = "quad"\nmaterial = "floor"\n'
        f"corner = {vec((-FLOOR_HALF, 0.0, FLOOR_HALF))}\n"
        f"u = {vec((2 * FLOOR_HALF, 0.0, 0.0))}\n"
        f"v = {vec((0.0, 0.0, -2 * FLOOR_HALF))}\n"
    )


def unit(v):
    length = math.sqrt(sum(x * x for x in v))
    return tuple(x / length for x in v)


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def polar(elevation, azimuth, distance):
    el, az = math.radians(elevation), math.radians(azimuth)
    return (
        distance * math.cos(el) * math.sin(az),
        distance * math.sin(el),
        -distance * math.cos(el) * math.cos(az),
    )


def light():
    pos = polar(LIGHT_ELEVATION, LIGHT_AZIMUTH, LIGHT_DISTANCE)
    d = unit(pos)
    u = tuple(x * LIGHT_SIZE for x in unit(cross(d, VUP)))
    v = tuple(x * LIGHT_SIZE for x in unit(cross(d, u)))
    # A diffuse light only emits from the side its normal faces, so the edges
    # are ordered to point cross(u, v) back at the scene.
    if dot(cross(u, v), d) > 0:
        u, v = v, u
    corner = tuple(pos[k] - u[k] / 2 - v[k] / 2 for k in range(3))
    return (
        f'[materials.lamp]\ntype = "diffuse_light"\n'
        f"color = [{LIGHT_RADIANCE:.4g}, {LIGHT_RADIANCE:.4g}, {LIGHT_RADIANCE:.4g}]\n\n"
        f'[[objects]]\nname = "key light"\ntype = "quad"\nmaterial = "lamp"\n'
        f"corner = {vec(corner)}\nu = {vec(u)}\nv = {vec(v)}\n"
    )


def config():
    position = polar(ELEVATION, 0.0, DISTANCE)
    return (
        f"# Generated by scripts/{NAME}.py - edit that, not this.\n\n"
        'type = "image"\n\n'
        f"[camera]\nposition = {vec(position)}\nlook_at = {vec((0.0, 0.0, 0.0))}\n"
        f"vup = {vec(VUP)}\nfov = {FOV:.4g}\n"
        f"defocus_angle = {DEFOCUS_ANGLE:.4g}\nfocus_dist = {DISTANCE:.4g}\n\n"
        f"[quality]\nsamples = {SAMPLES}\nbounces = {BOUNCES}\n\n"
        f"[output]\nwidth = {WIDTH}\nheight = {HEIGHT}\n"
    )


def main():
    found = tiles()
    materials, objects = [], []
    for i, (corner, u, v, fat) in enumerate(found):
        centre = (
            corner[0] + (u[0] + v[0]) * EDGE / 2,
            corner[1] + (u[1] + v[1]) * EDGE / 2,
        )
        name = f"tile {i}"
        materials.append(
            f'[materials."{name}"]\ntype = "lambertian"\n'
            f"color = {vec(colour(centre, fat))}\n"
        )
        objects.append(prism(name, corner, u, v, height(centre, fat)))

    parts = [
        f"# Generated by scripts/{NAME}.py - edit that, not this.\n",
        f"background = {vec(BACKGROUND)}\n",
        floor_quad(),
        light(),
        *materials,
        *objects,
    ]
    root = Path(__file__).resolve().parent.parent
    (root / "scenes" / f"{NAME}.toml").write_text("\n".join(parts))
    (root / "configs" / "image" / f"{NAME}.toml").write_text(config())
    fat = sum(1 for *_, f in found if f)
    print(f"{len(found)} tiles: {fat} fat, {len(found) - fat} thin")


if __name__ == "__main__":
    main()
