"""Compile image-model artwork into tiny themeable Rune masks; Pillow is build-time only.

The generated PNGs remain the authoritative artwork. This performs format/size
compilation, not a replacement drawing: every filled cell comes from source ink.
The application embeds only the resulting SVG masks, never full-size PNG decodes.
"""
from pathlib import Path
import json
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets" / "ascii"


def compile_mask(source, side):
    image = Image.open(source).convert("RGB").convert("L")
    bounds = image.point(lambda n: 255 if n >= 144 else 0).getbbox()
    if not bounds:
        raise ValueError(f"Empty source artwork: {source}")
    image = image.crop(bounds)
    available = side - 4 if side == 32 else side - 8
    factor = min(available / image.width, available / image.height)
    fitted = image.resize((max(1, round(image.width * factor)), max(1, round(image.height * factor))), Image.Resampling.BOX)
    canvas = Image.new("L", (side, side))
    canvas.paste(fitted, ((side - fitted.width) // 2, (side - fitted.height) // 2))
    mask = canvas.point(lambda n: 255 if n >= 72 else 0)
    rects, active = [], {}
    for y in range(side):
        runs, x = [], 0
        while x < side:
            if not mask.getpixel((x, y)):
                x += 1
                continue
            start = x
            while x < side and mask.getpixel((x, y)):
                x += 1
            runs.append((start, x))
        next_active = {}
        for run in runs:
            if run in active:
                index = active[run]
                rects[index][3] += 1
            else:
                index = len(rects)
                rects.append([run[0], y, run[1] - run[0], 1])
            next_active[run] = index
        active = next_active
    if not rects or len(rects) > 1400:
        raise ValueError(f"Unexpected icon complexity: {source}")
    data = "".join(f"M{x} {y}h{w}v{h}h-{w}Z" for x, y, w, h in rects)
    stroke = "0.55" if side == 32 else "0.2"
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}" fill="currentColor" stroke="currentColor" stroke-width="{stroke}" stroke-linejoin="miter"><path d="{data}"/></svg>\n'
    return svg, mask


def main():
    manifest = json.loads((ASSETS / "manifest.json").read_text(encoding="utf-8"))
    preview = Image.new("RGB", (8 * 160, ((len(manifest["icons"]) + 7) // 8) * 158 + 64), "#101a25")
    draw = ImageDraw.Draw(preview)
    try:
        font = ImageFont.truetype("C:/Windows/Fonts/consola.ttf", 12)
        heading = ImageFont.truetype("C:/Windows/Fonts/consola.ttf", 20)
    except OSError:
        font = ImageFont.load_default(size=12)
        heading = ImageFont.load_default(size=20)
    draw.text((22, 18), "DRIVER DOC / CUSTOM ASCII ICONS", font=heading, fill="#f1e8dc")
    compiled_bytes = 0
    for i, entry in enumerate(manifest["icons"]):
        source = ASSETS / entry["file"]
        for folder, side in [("regular", 64), ("small", 32)]:
            svg, mask = compile_mask(source, side)
            target = ASSETS / folder / f'{entry["key"]}.svg'
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(svg, encoding="utf-8")
            compiled_bytes += len(svg.encode())
            if side == 64:
                x, y = (i % 8) * 160 + 32, (i // 8) * 158 + 71
                tint = ["#f6aa93", "#afd1fa", "#b3dbc2", "#cdbff0"][i % 4]
                preview.paste(Image.new("RGB", (88, 88), tint), (x, y), mask.resize((88, 88), Image.Resampling.NEAREST))
                draw.text((x - 20, y + 99), entry["key"], font=font, fill="#b9c3cc")
    preview.save(ASSETS / "preview.png", optimize=True)
    print(f'Compiled {len(manifest["icons"])} generated icons, two sizes, {compiled_bytes:,} SVG bytes total.')


if __name__ == "__main__":
    main()
