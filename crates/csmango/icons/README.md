# Icons built into the app

The app draws its icons from Phosphor (https://phosphoricons.com), Regular
weight, taken from the npm package `@phosphor-icons/core` 2.1.1. Phosphor
is under the MIT licence; its text is in `LICENSE` here, and
`packaging/windows/Icon licence.txt` carries it in the folder a user
unzips.

The Kit asks for icons by their Lucide names. `src/icons.rs` maps each
name to one of these files. `star-fill.svg` is the Fill weight; every
other file is Regular. To add one: copy it from
`@phosphor-icons/core/assets/regular/`, then add a row to `PHOSPHOR`.
