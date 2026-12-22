# Icons built into the app

The app draws its icons from Phosphor (https://phosphoricons.com), Regular
weight, taken from the npm package `@phosphor-icons/core` 2.1.1. Phosphor
is under the MIT licence; its text is in `LICENSE` here, and
`packaging/windows/Icon licence.txt` carries it in the folder a user
unzips.

The Kit asks for icons by their Lucide names. `src/icons.rs` maps each
name to one of these files. `star-fill.svg` is the Fill weight; every
other file is Regular.

An icon is never scaled to its box: it is drawn at 16 units a pixel, as
Phosphor draws it at 16 px, cropped to the box, and moved by a part of a
pixel so most of its edges land on whole pixels. Each row of `PHOSPHOR`
carries that shift and where the drawing's ink is; `measure.py` prints
both.

To add an icon: copy it from `@phosphor-icons/core/assets/regular/`, run
`python measure.py <file>`, and add a row to `PHOSPHOR` with what it prints.
