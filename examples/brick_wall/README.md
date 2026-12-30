# Brick wall

[Overhead preview](maps/preview.png) · [Editable material](wall.matdesk) · [Compact alternative](compact.matdesk)

A seamless square tile: 24 courses alternating 7 stretchers and 14 headers, set in pale lime mortar. Most bricks are crisp, some are weathered, and dirt is confined to a few bricks and short runs of joint. The graph uses only Matdesk nodes, with no input images.

The included maps come from `wall.matdesk`. For a shorter recipe using `@Bricks` and per-piece randomness, see [material authoring](../../docs/authoring.md). The two graphs produce different walls.

## Rebuild from the Matdesk repository root

```sh
cargo build --release
target/release/matdesk examples/brick_wall/wall.matdesk --pbr 3072 3072 examples/brick_wall/maps
target/release/matdesk examples/brick_wall/wall.matdesk dirt 1024 1024 target/dirt.png
```

In `wall.matdesk`, `dirt` scales the staining (0 is clean), `wear` rounds and roughens the weathered bricks, `joint` is nominal joint width in course heights and `seed` moves the head joints. To change where the dirt goes, edit the thresholds in `stained` (which bricks) and `grimy` (which joints), then inspect the `dirt` mask from the last command.

Use `maps/base_color.png` as sRGB. The other five maps are linear data: tangent normal (+Y up), roughness, AO (white is open), metallic (black) and 16-bit height. The normal uses a height scale of 0.0095 tile widths. The preview is not a material input.
