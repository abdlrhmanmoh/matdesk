"""Run after cargo build --release. Requires Pillow."""
import hashlib
import subprocess
import tempfile
from pathlib import Path
from PIL import Image

# Only use actual graph outputs. Compare decoded display bytes, not PNG encoding.
MAPS = {
    'processors': ('height', 'base_color'),
    'curve_map': ('height', 'base_color', 'normal', 'ao', 'roughness'),
    'oak/planks': ('height', 'base_color', 'normal'),
    'marble/slab': ('height', 'base_color', 'normal'),
    'concrete/panel': ('height', 'base_color', 'normal'),
}
with tempfile.TemporaryDirectory() as tmp:
    output = Path(tmp) / 'map.png'
    for graph, targets in MAPS.items():
        for target in targets:
            mode = 'RGB' if target in ('base_color', 'normal') else 'L'
            for w, h in ((384, 256), (512, 512), (2048, 2048)):
                subprocess.run(['target/release/matdesk', f'examples/{graph}.matdesk',
                                target, str(w), str(h), output], check=True,
                               stdout=subprocess.DEVNULL)
                with Image.open(output) as img:
                    if img.size != (w, h) or img.mode != mode:
                        raise ValueError(f'{graph}.{target}: expected {w}x{h} {mode}')
                    print(graph, target, f'{w}x{h}', hashlib.sha256(img.tobytes()).hexdigest())
