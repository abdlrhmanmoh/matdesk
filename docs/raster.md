# Bitmap inputs and linear data export

Supply explicit PNG snapshots to required `gray` and `color` inputs. To name a picture in the graph itself, with its opacity and a place on the tile, use [`image`](drawing.md) instead. Try a round trip using the [layered material](../examples/layers.matdesk) and the [bitmap surface](../examples/bitmap.matdesk):

```sh
cargo build --release
target/release/matdesk examples/layers.matdesk --pbr 384 256 target/layers
target/release/matdesk examples/bitmap.matdesk --interface
target/release/matdesk --bitmap relief gray bilinear target/layers/height.png \
  --bitmap pigment srgb bicubic target/layers/base_color.png \
  examples/bitmap.matdesk --pbr 512 256 target/resampled
target/release/matdesk --bitmap relief gray bilinear target/layers/height.png \
  examples/bitmap.matdesk --data packed 512 256 target/orm.png
```

Only ancestors of the requested target need bindings. `packed` in the last example does not depend on pigment. The same binding options work with stdin and `--view`. PNG paths are CLI arguments relative to the working directory, not graph imports.

## Inputs

Repeat `--bitmap NAME MODE FILTER FILE` once per required input. Duplicate names, unknown sockets, type mismatches and unsupported formats fail. Use an opaque, non-animated PNG up to 8192 per axis. No alpha, palettes or implicit format conversion. Transfer is explicit, independent of PNG metadata:

| Mode | PNG | Graph kind | Interpretation |
|---|---|---|---|
| `gray` | gray8 or gray16 | Gray | Linear normalized samples, including PBR height |
| `linear` | RGB8 | Color | Direct normalized channels, e.g. packed maps or encoded normals |
| `srgb` | RGB8 | Color | Decode sRGB to linear before sampling; use for base color |

`nearest`, `bilinear` and `bicubic` resample the source at normalized destination texel centers with periodic boundaries. At matching dimensions the samples are copied exactly. Nearest suits labels, bilinear softens edges and bicubic can overshoot. There is no mipmapping or implicit aspect correction. Decode normal data with `normal_decode` after importing as `linear`.

## Packing and output

`rgb_channels(ao,roughness,metallic)` constructs a Color field. `FILE --data NODE WIDTH HEIGHT OUTPUT.png` writes it as RGB8 without the sRGB transfer, clamping to [0,1] and rounding. Use this for packed numeric maps or for `normal_encode(n,green=down)` when a consumer needs flipped green. Ordinary Color exports remain sRGB; typed Normal exports remain +Y up. `--data` accepts only Color.

## Rust snapshots

Use `Bitmap::gray8`, `Bitmap::gray16` or `Bitmap::rgb8` with `BitmapFilter::{Nearest,Bilinear,Bicubic}` and `Session::bind_bitmap(name, bitmap)` after loading a graph with required sockets. The constructors copy row-major samples; RGB takes interleaved bytes and an explicit `srgb` boolean. `gray16` takes native `u16` values. Node construction via `Node::Bitmap` also works in a Rust graph.

Source pixels, dimensions, type and filter determine reuse, not filenames. Rebind a changed source explicitly. Failed edits keep the previous binding. Replacing the whole graph requires rebinding. Decoded sources live with the graph outside the evaluated-field cache budget. Removed sources are dropped from identity tracking even if a derived cache entry survives. Start small: a full 8192² RGB plane alone takes 768 MiB as floats, excluding decoder scratch and outputs. See [tests](../tests/bitmap.rs).
