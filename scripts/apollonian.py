#!/usr/bin/env python3
"""Generate an Apollonian gasket as a field of spheres sunk into a plane.

Three mutually tangent circles leave a curved triangle between them, and there
is exactly one circle that fits it touching all three. Doing that to every gap
it makes, forever, is the Apollonian gasket. Descartes' circle theorem is what
makes it computable: for four mutually tangent circles the curvatures satisfy
2(k1^2 + k2^2 + k3^2 + k4^2) = (k1 + k2 + k3 + k4)^2, which is a quadratic in
k4 whose two roots are the two circles that fit a given three - the one already
there and the new one. Subtracting one root from the sum of the other three
gives the new one directly, with no square root left to take, so the whole
construction is addition once it is started.

The same identity holds for the products of curvature and centre if the centre
is read as a complex number, which is the part that makes this practical: a
circle is carried as the pair (k, kz), each new one is 2(a + b + c) - d on both
halves at once, and the centre falls out as kz/k. Descartes knew the curvature
half in 1643; the centre half is much later and is why gaskets are usually drawn
by this recursion rather than by solving for tangency.

The gasket is a plane figure and this is a ray tracer, so each circle becomes a
sphere, sunk to its equator in the floor. Sitting them on top of it instead
looks like the obvious thing and is not: a sphere on the floor stands as high as
it is wide, and the handful of large ones then hide most of the gasket from any
viewpoint low enough to see that they are spheres at all. Cut in half they are a
relief of the figure rather than a pile of balls - the silhouettes are the
gasket exactly, and what the tracer adds is that each dome shades itself and
drops a little shadow into the cusps it wedges into.

The camera is nearly overhead for the same reason. The gasket is a drawing, and
the tilt is only enough to tell that these are domes.

Colour runs with size rather than position, in Oklab so the sweep is even to the
eye: the few large spheres are deep and the many small ones are pale, which is
what keeps the smallest legible where they crowd into the cusps.

The bounding circle is the one circle of the construction with no sphere: its
curvature is negative because the gasket is inside it rather than outside, and a
sphere of negative radius is not a thing. It is still in the recursion, where it
does all the work of keeping the gasket bounded.

The script writes the config as well as the scene, because the two have to
agree: the gasket's radius decides where the camera goes to hold it in frame.
"""

import argparse
import math
from pathlib import Path

NAME = "apollonian"

# How small a circle is still worth a sphere, as a fraction of the bounding
# circle. The count grows steeply as this drops: the gasket's circles of radius
# above r go up roughly as r to the -1.3.
MIN_RADIUS = 0.003

_args = argparse.ArgumentParser(description=__doc__.splitlines()[0])
_args.add_argument("--name", default=NAME)
_args.add_argument("--min-radius", type=float, default=MIN_RADIUS)
_opts = _args.parse_args()
NAME, MIN_RADIUS = _opts.name, _opts.min_radius

# World size of the bounding circle.
SCALE = 10.0

# Colour, in Oklab, indexed by where a sphere's size falls between the largest
# and the smallest. Large spheres are deep and small ones pale.
LIGHTNESS = (0.45, 0.92)
CHROMA = (0.16, 0.10)
# Wound down from violet through blue, green and on to yellow, so the sweep
# covers enough of the wheel that the four large domes are told apart by it.
HUE = (295.0, 65.0)

FLOOR_COLOR = (0.03, 0.03, 0.035)
FLOOR_HALF = 60.0
BACKGROUND = (0.010, 0.012, 0.020)

# The panel overhead: wide, so the packing is lit evenly and its shadows are
# soft enough not to fill the gaps the small spheres sit in.
LIGHT_HEIGHT = 45.0
LIGHT_SIZE = 50.0
LIGHT_RADIANCE = 2.5

# Camera. Nearly overhead, so the silhouettes are the gasket and nothing hides
# behind anything, and far enough back that it spans the width of a portrait
# frame. Straight down would do as well but leaves `vup` with no meaning.
ELEVATION = 78.0
DISTANCE = 40.0
FOV = 40.0
VUP = (0.0, 1.0, 0.0)
DEFOCUS_ANGLE = 0.0

WIDTH = 420
HEIGHT = 594
SAMPLES = 600
BOUNCES = 24


def vec(v):
    return "[" + ", ".join(f"{x:.4g}" for x in v) + "]"


def combine(a, b, c, d):
    """The other circle tangent to a, b and c, given that d is one of them.

    Both halves of a circle - its curvature and its curvature times its centre -
    obey the same identity, so this is one expression applied twice.
    """
    return (
        2 * (a[0] + b[0] + c[0]) - d[0],
        2 * (a[1] + b[1] + c[1]) - d[1],
    )


def radius_of(circle):
    return abs(1.0 / circle[0])


def centre_of(circle):
    return circle[1] / circle[0]


def key_of(circle):
    """What counts as the same circle, for dropping the duplicates.

    Every circle is reachable through more than one of the triples around it, so
    the recursion finds each of them several times over.
    """
    z = centre_of(circle)
    return (round(circle[0], 6), round(z.real, 6), round(z.imag, 6))


def gasket():
    """Every circle of the gasket down to MIN_RADIUS, largest first."""
    # The (-1, 2, 2, 3) gasket: a bounding circle of radius 1, two halves of it
    # side by side, and the circle that fits above them.
    outer = (-1.0, 0j)
    left = (2.0, 2.0 * -0.5 + 0j)
    right = (2.0, 2.0 * 0.5 + 0j)
    top = (3.0, 3.0 * (2 / 3) * 1j)
    bottom = combine(outer, left, right, top)

    found = {}
    for circle in (left, right, top, bottom):
        found[key_of(circle)] = circle

    def descend(a, b, c, d):
        """Fill the three gaps that opened when d joined a, b and c."""
        for x, y, z, w in ((a, b, d, c), (a, c, d, b), (b, c, d, a)):
            e = combine(x, y, z, w)
            if e[0] <= 0 or radius_of(e) < MIN_RADIUS:
                continue
            key = key_of(e)
            if key in found:
                continue
            found[key] = e
            descend(x, y, z, e)

    descend(outer, left, right, top)
    descend(outer, left, right, bottom)

    return sorted(found.values(), key=radius_of, reverse=True)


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


def mix(pair, t):
    return pair[0] + (pair[1] - pair[0]) * t


def colour(radius, largest, smallest):
    """Where a sphere of this radius sits in the sweep, by log of its size.

    Log, because the sizes span two decades and are packed towards the small
    end: on a linear scale every sphere but the first few would take the same
    colour.
    """
    span = math.log(largest) - math.log(smallest)
    t = (math.log(largest) - math.log(radius)) / span if span > 0 else 0.0
    hue = math.radians(mix(HUE, t))
    chroma = mix(CHROMA, t)
    return albedo(mix(LIGHTNESS, t), chroma * math.cos(hue), chroma * math.sin(hue))


def position():
    tilt = math.radians(ELEVATION)
    return (0.0, DISTANCE * math.sin(tilt), -DISTANCE * math.cos(tilt))


def scene(circles):
    largest = radius_of(circles[0])
    smallest = radius_of(circles[-1])
    materials, objects = [], []
    for i, circle in enumerate(circles):
        radius = radius_of(circle) * SCALE
        z = centre_of(circle)
        name = f"circle {i}"
        materials.append(
            f'[materials."{name}"]\ntype = "lambertian"\n'
            f"color = {vec(colour(radius_of(circle), largest, smallest))}\n"
        )
        # Centred on the floor, so what stands above it is the upper half.
        objects.append(
            f'[[objects]]\nname = "{name}"\ntype = "sphere"\nmaterial = "{name}"\n'
            f"center = {vec((z.real * SCALE, 0.0, z.imag * SCALE))}\n"
            f"radius = {radius:.5g}\n"
        )
    return materials, objects


def floor_quad():
    return (
        f'[materials.floor]\ntype = "lambertian"\ncolor = {vec(FLOOR_COLOR)}\n\n'
        f'[[objects]]\nname = "floor"\ntype = "quad"\nmaterial = "floor"\n'
        f"corner = {vec((-FLOOR_HALF, 0.0, FLOOR_HALF))}\n"
        f"u = {vec((2 * FLOOR_HALF, 0.0, 0.0))}\n"
        f"v = {vec((0.0, 0.0, -2 * FLOOR_HALF))}\n"
    )


def light():
    half = LIGHT_SIZE / 2
    # cross(u, v) points down, which is the side a diffuse light emits from.
    return (
        f'[materials.lamp]\ntype = "diffuse_light"\n'
        f"color = [{LIGHT_RADIANCE:.4g}, {LIGHT_RADIANCE:.4g}, {LIGHT_RADIANCE:.4g}]\n\n"
        f'[[objects]]\nname = "overhead"\ntype = "quad"\nmaterial = "lamp"\n'
        f"corner = {vec((-half, LIGHT_HEIGHT, -half))}\n"
        f"u = {vec((LIGHT_SIZE, 0.0, 0.0))}\nv = {vec((0.0, 0.0, LIGHT_SIZE))}\n"
    )


def config():
    return (
        f"# Generated by scripts/{NAME}.py - edit that, not this.\n\n"
        'type = "image"\n\n'
        f"[camera]\nposition = {vec(position())}\nlook_at = {vec((0.0, 0.0, 0.0))}\n"
        f"vup = {vec(VUP)}\nfov = {FOV:.4g}\n"
        f"defocus_angle = {DEFOCUS_ANGLE:.4g}\nfocus_dist = {DISTANCE:.4g}\n\n"
        f"[quality]\nsamples = {SAMPLES}\nbounces = {BOUNCES}\n\n"
        f"[output]\nwidth = {WIDTH}\nheight = {HEIGHT}\n"
    )


def main():
    circles = gasket()
    materials, objects = scene(circles)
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
    print(
        f"{len(circles)} circles, radii "
        f"{radius_of(circles[0]) * SCALE:.4g} down to "
        f"{radius_of(circles[-1]) * SCALE:.4g}"
    )


if __name__ == "__main__":
    main()
