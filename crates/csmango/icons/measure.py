"""Prints the shift and ink of Phosphor icons, for the PHOSPHOR table in src/icons.rs.

    pip install cairosvg numpy pillow
    python measure.py pulse.svg folder-plus.svg

Shift: the units (0, 4, 8 or 12 on each axis) that move the drawing so the
fewest of its edge pixels are half covered at 16 px. Kept at 0 unless it
cuts that share by more than 2 points. Ink: the drawing's left, top, right
and bottom, in units of Phosphor's 256-unit square.
"""

import io
import sys

import cairosvg
import numpy as np
from PIL import Image

VIEW = 'viewBox="0 0 256 256"'
STEPS = (0, 4, 8, 12)


def alpha(svg, px):
    png = cairosvg.svg2png(bytestring=svg.encode(), output_width=px, output_height=px)
    return np.asarray(Image.open(io.BytesIO(png)).convert("RGBA"))[:, :, 3] / 255.0


def half_covered(coverage):
    ink = coverage > 0.02
    part = (coverage > 0.15) & (coverage < 0.85)
    return part.sum() / max(ink.sum(), 1)


def measure(svg):
    shifted = [
        (round(half_covered(alpha(svg.replace(VIEW, f'viewBox="{-x} {-y} 256 256"'), 16)), 4), x, y)
        for x in STEPS
        for y in STEPS
    ]
    unmoved = shifted[0][0]
    best = min(shifted)
    shift = (best[1], best[2]) if best[0] < unmoved - 0.02 else (0, 0)
    ys, xs = np.nonzero(alpha(svg, 256) > 0.01)
    return shift, (int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1)


for name in sys.argv[1:]:
    svg = open(name).read()
    assert VIEW in svg, f"{name} is not on Phosphor's 256-unit square"
    (x, y), (left, top, right, bottom) = measure(svg)
    print(f"{name}: [{x}, {y}], [{left}, {top}, {right}, {bottom}]")
