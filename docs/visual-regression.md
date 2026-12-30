# Visual regression checks

The [baseline](visual-baseline.txt) records decoded display pixels (Linux x86-64, rustc 1.100.1). The six original height checks from `72fd8a5` matched exactly when the suite expanded at `aaf214c`. Both examples cover height and base color; trim also covers normal, AO and roughness. It covers the [processor](../examples/processors.matdesk) and [trim](../examples/curve_map.matdesk) at 384×256, 512² and 2048². These checks are not timings or speed targets.

From the root, with Python 3 and Pillow installed:

```sh
cargo build --release
python scripts/visual.py > target/visual-current.txt
diff -u docs/visual-baseline.txt target/visual-current.txt
```

Each row is graph, target, dimensions and SHA-256 of row-major gray8 or interleaved RGB8 pixels. Dimensions and mode must match. Tolerance is zero changed bytes on the reference platform, independent of PNG compression. This does not detect differences below export quantization or changes to untracked channels. Investigate mismatches on other platforms before drawing conclusions. To generate a candidate baseline, run the same commands on a reviewed reference build. Inspect any changed renders before replacing the file; do not update it to accommodate changes to version 1 results.
