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

## Water that follows the relief

`runoff(height,scale)` lets drops run over a height field and returns three masks in one color: red where water ran, green where it stood on ledges and in hollows, blue where it dried and left its dirt. `@WaterPaths(height=...,scale=$surface.scale)` gives them by name with ragged edges.

- A drop follows gravity along the surface. On a wall (`fall=1`) a ledge slows it and leads it sideways, on a level floor (`fall=0`) it seeks the low places, and a full place sends the next drops on. `scale` counts like in `normal`; a larger one steers more.
- `source` shares out the starting points: a joint, a pipe, a row of bolts. `count` is the number of drops, whatever the source covers.
- `length` is how far they get, in tile heights, a different way for each. `drop` is their size and the width of a stream. `join` makes them follow each other.
- The water runs on a grid of 1024 by 1024 cells, over a relief made 2048 texels wide whatever size is rendered, so the paths stay the same. A run takes 0.1 to 1 second.
