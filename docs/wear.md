# Map-driven wear

[SurfaceWear](../examples/materials/surface_wear.matdesk) is an editable graph with three required gray inputs. It does not generate its own dirt or infer exposure from a color image. Unlike [Grunge](../library/grunge.matdesk), it returns **zero on a flat, fully exposed surface**, regardless of the variation input.

| Input | Convention |
|---|---|
| `bend` | Curvature: .5 neutral, bright on convex edges, dark in valleys. |
| `visibility` | Ambient visibility: white open, black occluded. Invert an occlusion map if white means occluded. |
| `variation` | White preserves evidence. Dark areas reduce it by `breakup` (default .45). Use constant 1 for no breakup in a calling graph. |

`abrasion` multiplies convexity by visibility. `deposits` takes the larger of concavity and occlusion. Both are modulated by variation and clamped after gain. Adjust `edge_gain` (default 3) and `cavity_gain` (default 2) independently. Use nonnegative gains and a breakup in [0,1]. These are artist controls, not measured physical wear. Calibrate the source maps first: curvature is particularly sensitive to scale and high-frequency detail.

## Procedural example

[Worn paint](../examples/wear.matdesk) uses height-derived maps, with Grunge only as breakup. Its abrasion reveals metal while deposits darken it and increase roughness. Swapping the variation does not rerun the height, normals or visibility. See [tests](../tests/wear.rs).

```sh
cargo run -- examples/wear.matdesk --pbr 384 256 target/wear
cargo run -- examples/wear.matdesk abrasion 384 256 target/wear/abrasion.png
cargo run -- examples/wear.matdesk deposits 384 256 target/wear/deposits.png
```

## Supplied maps

Use the same graph directly with [bitmap bindings](raster.md). The following continues from the example above, using its intermediate maps to demonstrate the input conventions:

```sh
cargo run -- examples/wear.matdesk bend 384 256 target/wear/bend.png
cargo run -- examples/wear.matdesk variation 384 256 target/wear/grain.png
cargo run -- --bitmap bend gray bilinear target/wear/bend.png \
  --bitmap visibility gray bilinear target/wear/ao.png \
  --bitmap variation gray bilinear target/wear/grain.png \
  examples/materials/surface_wear.matdesk deposits 384 256 target/wear/from_maps.png
```

The intermediate PNGs quantize the fields; do not expect bit equality with the procedural path. Use linear grayscale data rather than a shaded preview. The graph is imported by path, not registered as a bundled generator because it requires external fields.
