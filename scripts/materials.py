"""Pack 1K Poly Haven texture data for the runtime. Optional offline build tool.
Usage from repository root with Pillow and NumPy installed:
    python3 scripts/materials.py out/scans
Inputs are the original {name}_{Diffuse,nor_dx,AO}.jpg files in that directory.
"""
import sys
from pathlib import Path
import numpy as np
from PIL import Image

for name in ("cliff_side", "aerial_grass_rock", "aerial_rocks_02", "river_small_rocks"):
    def read(channel, mode):
        path = Path(sys.argv[1]) / f"{name}_{channel}.jpg"
        with Image.open(path) as source:
            assert source.size == (1024, 1024)
            return np.asarray(source.convert(mode))

    # The shader colours each biome. Scale the scanned luminance to a shared
    # midpoint so mossy rock and bare rock can blend without an exposure jump.
    grey = read("Diffuse", "L")
    height = np.clip(128 + (grey - grey.mean()) * 1.63, 0, 255)
    normal = read("nor_dx", "RGB")
    data = np.dstack([normal[:, :, :2], height, read("AO", "L")])
    Image.fromarray(data.astype(np.uint8)).save(f"assets/materials/{name}.png")
