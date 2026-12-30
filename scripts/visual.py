"""Run after cargo build --release. Requires Pillow."""
import hashlib
import subprocess
import tempfile
from pathlib import Path
from PIL import Image

with tempfile.TemporaryDirectory() as tmp:
    output = Path(tmp) / 'height.png'
    for graph in ('processors', 'curve_map'):
        for w, h in ((384, 256), (512, 512), (2048, 2048)):
            subprocess.run(['target/release/matdesk', f'examples/{graph}.matdesk',
                            'height', str(w), str(h), output], check=True,
                           stdout=subprocess.DEVNULL)
            with Image.open(output) as img:
                assert img.size == (w, h) and img.mode == 'L'
                print(graph, f'{w}x{h}', hashlib.sha256(img.tobytes()).hexdigest())
