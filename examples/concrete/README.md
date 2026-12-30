# Cracked cast concrete

![Default square concrete preview](preview.png)

[Panel](panel.matdesk) uses [Fractures](../materials/fractures.matdesk) for connected shrinkage cracks and [Palette](../materials/palette.matdesk) for the cement. Exposed aggregate, pits and cast mottling share the same relief. No bitmap inputs.

From the repository root, after `cargo build --release`:

```sh
target/release/matdesk examples/concrete/panel.matdesk --pbr 512 512 target/concrete
target/release/matdesk examples/concrete/panel.matdesk --set seed=117 --set wear=.45 --view tiled 512 target/concrete-repeat.png
target/release/matdesk examples/concrete/panel.matdesk --view plane 512 target/concrete-relief.png
```

`target/concrete/preview.png` is the image above. The [six maps](../../docs/pbr.md) describe a tile one meter high and square by default, with 14 mm of relief and tangent +Y up ([`surface`](../../docs/pbr.md#real-world-size)). Set `aspect` to physical width/height. `width` is crack width in primary cell units; `depth` scales the cut and `wear` controls edge chipping. `aggregate` exposes pebbles and `dust` adds pale residue. `seed` changes the crack network, not the cast grain. Width, depth and wear are intended for their default scale; aggregate and dust work over 0–1.

Inspect `crack`, `branches`, `chips` and `aggregate` separately. `dust` affects color only. Depth edits preserve the crack mask, while width and seed change it. Hairline branches are pruned unless they touch a primary crack, and the thinnest ones can disappear on coarse preview grids. Tiny broken bits of aggregate are not separate pieces and the tile is one repeating patch, not an unbounded slab.
