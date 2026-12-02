"""Package generated Nook artwork for Windows; Pillow is development-only."""
from pathlib import Path
import importlib.util
import sys
from PIL import Image

root = Path(__file__).resolve().parent.parent
brand = root / 'assets' / 'brand'
icon = Image.open(brand / 'nook-icon.png').convert('RGBA')
# Bitmap frames let Windows load the icon directly from the executable resource.
icon.save(brand / 'nook.ico', format='ICO', bitmap_format='bmp',
          sizes=[(n, n) for n in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)])
spec = importlib.util.spec_from_file_location('ascii_masks', root / 'scripts' / 'compile-ascii-icons.py')
masks = importlib.util.module_from_spec(spec)
sys.dont_write_bytecode = True
spec.loader.exec_module(masks)
svg, _ = masks.compile_mask(brand / 'nook-icon.png', 64)
(brand / 'nook-mark.svg').write_text(svg, encoding='utf-8')
print('Packaged Nook icon resource and native sidebar mark.')
