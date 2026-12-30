# Oiled oak planks

![Default square oak preview](preview.png)

[Planks](planks.matdesk) uses [OakGrain](../materials/oak_grain.matdesk) to lay out staggered boards. The wood bends around elliptical knots. Folded noise octaves follow the grain; short dark vessel streaks pick up the same bends. All inputs are procedural.

From the repository root, after `cargo build --release`:

```sh
target/release/matdesk examples/oak/planks.matdesk --pbr 512 512 target/oak
target/release/matdesk examples/oak/planks.matdesk --set seed=91 --set vertical=1 --view tiled 512 target/oak-repeat.png
target/release/matdesk examples/oak/planks.matdesk --view plane 512 target/oak-relief.png
```

`target/oak/preview.png` is the image above. The [six maps](../../docs/pbr.md) describe a tile one meter high and square by default, with 9 mm of relief and tangent +Y up ([`surface`](../../docs/pbr.md#real-world-size)). Set `aspect` to physical width/height. The default seven rows have two pieces per row; `rows` and `pieces` are whole counts. Gap is in board widths. `vertical=1` transposes board axes. `seed` varies the grain and knot placement, not the cuts. Try `rings=8` to `18` for growth bands per board-width of radial distance, and `knots`, `polish` and `stain` in 0–1. Stain is color only.

Inspect `board`, `grain`, `knots`, `pores` and `face` separately. Board IDs are integers, not normalized shades; use `random(board,0,7)` for a false-color mask. Very fine rings and pores need more than a few texels per board. Repeated rows are visible across many tiles; this is a single repeating patch, not an infinite board generator.
