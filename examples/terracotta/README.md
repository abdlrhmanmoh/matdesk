# Terracotta floor

[Daylight view](daylight.jpg) · [Overhead preview](preview.jpg) · [Editable material](floor.matdesk)

One repeat spans five tile pitches in both directions. The diamond inserts wrap at the boundaries. Both graphs use only Matdesk nodes, with no input images. The perspective and window light in `daylight.matdesk` are for inspection only.

## Make the maps

The repository keeps the graph and small pictures. From its root:

```sh
cargo build --release
target/release/matdesk examples/terracotta/floor.matdesk --pbr 4096 4096 target/terracotta
target/release/matdesk examples/terracotta/daylight.matdesk view 4096 2048 target/daylight.png
```

In `floor.matdesk`, `joint` is nominal grout width as a fraction of tile pitch, `cut` controls the size of the corner inserts, `firing` is the seed for tile color, and `porosity` scales the depth and contrast of the pits. To inspect an intermediate, replace `--pbr 4096 4096 target/terracotta` with e.g. `pores 1536 1536 target/pores.png`.

Use `base_color.png` as sRGB. The other five maps are linear data: tangent normal (+Y up), roughness, AO (white is open), metallic (black), and 16-bit height. The normal uses a height scale of 0.022 times the width of the full five-tile repeat per unit of height. Neither preview is a material input.
