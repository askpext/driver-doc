# Nook artwork

Created with built-in image generation. `nook-icon.png` and `nook-background.png`
are the original generated assets; their exact prompts are saved alongside them.
The icon's alpha is preserved. The previous city artwork remains at
`assets/background.png` for reference; the app now loads this ASCII background.

Run `python scripts/compile-nook-brand.py` (Pillow required for development only)
to package the generated icon into a multi-size Windows ICO and a tintable SVG
sidebar mark. `build.rs` compiles the ICO with the Windows SDK resource compiler.
Rune loads resource 101 directly for the window and taskbar icon. Normal builds
do not need Python, an image model, or network access.

The background is a single static image. No animated wallpaper or polling was added.
The visible app name is Nook; the Cargo target, repository, and existing DriverDoc
data directories are retained for compatibility with existing installs and vaults.
