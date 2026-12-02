# Driver Doc ASCII icons

39 original pictograms created with the built-in image model. Exact prompts and
source filenames are recorded in [manifest.json](manifest.json); unmodified model
outputs live in `generated/`.

The application embeds only the `regular/` (64-cell) and `small/` (32-cell) SVG
masks. Rune applies the existing theme tint and caches their native rasterization.
The PNG sources and preview sheet are development assets, never loaded at runtime.
There is no new runtime dependency, image service, timer, or network request.

To recompile after replacing generated artwork, install Pillow in your development
Python environment, then run `python scripts/compile-ascii-icons.py` from the repo.
This thresholds and downsamples the source ink, merges adjacent cells into paths,
and refreshes both mask sizes plus `preview.png`. Ordinary Rust builds need no Python.

The compact variant has a slightly heavier stroke for small controls. Both variants
retain the same generated silhouette and remain tintable with `currentColor`.
