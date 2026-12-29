#!/usr/bin/env python3
"""Generate a Penrose rhombus tiling, extruded into a relief."""

import argparse
import math
from pathlib import Path

NAME = "penrose"

_args = argparse.ArgumentParser(description=__doc__.splitlines()[0])
_args.add_argument("--name", default=NAME)
_opts = _args.parse_args()
NAME = _opts.name

EDGE = 1.6
RADIUS = 20.0

GAMMA = (0.30, 0.20, -0.10, 0.15, 0.25)

FAT_HEIGHT = 0.55
THIN_HEIGHT = 0.32
HEIGHT_SWING = 0.35
HEIGHT_SCALE = 0.11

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

LIGHT_ELEVATION = 34.0
LIGHT_AZIMUTH = -52.0
LIGHT_DISTANCE = 44.0
LIGHT_SIZE = 18.0
LIGHT_RADIANCE = 30.0

ELEVATION = 58.0
DISTANCE = 30.0
FOV = 40.0
VUP = (0.0, 1.0, 0.0)
DEFOCUS_ANGLE = 0.0

WIDTH = 420
HEIGHT = 594
SAMPLES = 500
BOUNCES = 24

AXES = [
    (math.cos(2 * math.pi * j / 5), math.sin(2 * math.pi * j / 5)) for j in range(5)
]


def vec(v):
    return "[" + ", ".join(f"{x:.4g}" for x in v) + "]"


def crossing(r, s, kr, ks):
    (ar, br), (as_, bs) = AXES[r], AXES[s]
    det = ar * bs - br * as_
    if abs(det) < 1e-9:
        return None
    cr, cs = kr - GAMMA[r], ks - GAMMA[s]
    return ((cr * bs - cs * br) / det, (cs * ar - cr * as_) / det)


def tile_corner(point, r, s, kr, ks):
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
                    fat = (s - r) % 5 in (1, 4)
                    out.append((corner, AXES[r], AXES[s], fat))
    return out


def oklab_to_rgb(lightness, a, b):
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
